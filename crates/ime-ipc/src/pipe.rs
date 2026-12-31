use super::{ADMIN_LIMIT, invalid};
use std::{
    ffi::{OsStr, OsString},
    fs::OpenOptions,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Error, ErrorKind, Result},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::{IO::*, Pipes::*, Threading::*},
};

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn handle(h: HANDLE) -> Result<OwnedHandle> {
    if h.is_null() || h == INVALID_HANDLE_VALUE {
        Err(Error::last_os_error())
    } else {
        Ok(unsafe { OwnedHandle::from_raw_handle(h) })
    }
}

// Do not derive access control from environment variables inherited from a host.
fn identity(process: HANDLE) -> Result<(String, u32, bool)> {
    unsafe {
        let mut raw = null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut raw) == 0 {
            return Err(Error::last_os_error());
        }
        let token = handle(raw)?;
        let mut used = 0;
        let mut info = [0usize; 64];
        let mut session = 0u32;
        let mut elevated = 0u32;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            info.as_mut_ptr().cast(),
            size_of_val(&info) as u32,
            &mut used,
        ) == 0
            || GetTokenInformation(
                token.as_raw_handle(),
                TokenSessionId,
                (&raw mut session).cast(),
                4,
                &mut used,
            ) == 0
            || GetTokenInformation(
                token.as_raw_handle(),
                TokenElevation,
                (&raw mut elevated).cast(),
                4,
                &mut used,
            ) == 0
        {
            return Err(Error::last_os_error());
        }
        let user = &*info.as_ptr().cast::<TOKEN_USER>();
        let mut sid = null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut sid) == 0 {
            return Err(Error::last_os_error());
        }
        let mut len = 0;
        while *sid.add(len) != 0 {
            len += 1
        }
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(sid, len));
        LocalFree(sid.cast());
        Ok((name, session, elevated != 0))
    }
}

/// Debug hosts get a random, private test root. Never honored in a release.
pub fn isolated_dir() -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let name = std::env::var("SALLOS_IME_PROBE").ok()?;
    let tag = name.strip_prefix("SallosIME-probe-")?;
    if !(6..=64).contains(&tag.len()) || !tag.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some(std::env::temp_dir().join(name))
}

#[derive(Clone)]
pub struct Endpoint {
    name: String,
    owner: String,
    session: u32,
    elevated: bool,
    dir: PathBuf,
}

impl Endpoint {
    pub fn new(dir: &Path) -> Result<Self> {
        if !dir.is_absolute() {
            return Err(invalid());
        }
        let dir = dir.canonicalize()?;
        let (owner, session, elevated) = identity(unsafe { GetCurrentProcess() })?;
        let mut key = DefaultHasher::new();
        dir.to_string_lossy().to_lowercase().hash(&mut key);
        isolated_dir().hash(&mut key);
        let name = format!(
            r"\\.\pipe\SallosIME-v1-{owner}-{session}-{:016x}",
            key.finish()
        );
        Ok(Self {
            name,
            owner,
            session,
            elevated,
            dir,
        })
    }

    pub fn local() -> Result<Self> {
        Self::new(std::env::current_exe()?.parent().ok_or_else(invalid)?)
    }

    pub fn elevated(&self) -> bool {
        self.elevated
    }

    fn verify(&self, channel: &Channel, admin: bool) -> Result<()> {
        unsafe {
            let mut pid = 0;
            let pipe = channel.0.as_raw_handle();
            let ok = if admin {
                GetNamedPipeClientProcessId(pipe, &mut pid)
            } else {
                GetNamedPipeServerProcessId(pipe, &mut pid)
            };
            if ok == 0 {
                return Err(Error::last_os_error());
            }
            let process = handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))?;
            let (sid, session, elevated) = identity(process.as_raw_handle())?;
            if sid != self.owner
                || session != self.session
                || (elevated && isolated_dir().is_none())
            {
                return Err(ErrorKind::PermissionDenied.into());
            }
            let mut path = vec![0; 32768];
            let mut n = path.len() as u32;
            if QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut n)
                == 0
            {
                return Err(Error::last_os_error());
            }
            let image = PathBuf::from(OsString::from_wide(&path[..n as usize])).canonicalize()?;
            let expected = if admin {
                "sallos-ime.exe"
            } else {
                "sallos-ime-server.exe"
            };
            if image != self.dir.join(expected)
                && !(admin
                    && (isolated_dir().is_some()
                        || image == self.dir.join("sallos-ime-server.exe")))
            {
                return Err(ErrorKind::PermissionDenied.into());
            }
        }
        Ok(())
    }

    pub fn authorize_admin(&self, channel: &Channel) -> Result<()> {
        self.verify(channel, true)
    }

    pub fn connect(&self, wait: Duration) -> Result<Channel> {
        let start = Instant::now();
        let mut launched = false;
        loop {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                )
                .open(&self.name);
            match file {
                Ok(f) => {
                    let channel = Channel(f.into());
                    self.verify(&channel, false)?;
                    return Ok(channel);
                }
                Err(err) if err.kind() == ErrorKind::NotFound => {
                    if !launched && !wait.is_zero() {
                        if self.elevated && isolated_dir().is_none() {
                            return Err(ErrorKind::PermissionDenied.into());
                        }
                        // Only the sibling image. Never use PATH or a previous COM registration.
                        Command::new(self.dir.join("sallos-ime-server.exe"))
                            .current_dir(&self.dir)
                            .creation_flags(CREATE_NO_WINDOW)
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()?;
                        launched = true;
                    }
                }
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {}
                Err(e) => return Err(e),
            }
            if start.elapsed() >= wait {
                return Err(ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(3));
        }
    }

    pub fn listen(&self, first: bool) -> Result<Channel> {
        unsafe {
            let acl = wide(format!("D:P(A;;GA;;;{})", self.owner));
            let mut sd = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                acl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut(),
            ) == 0
            {
                return Err(Error::last_os_error());
            }
            let attrs = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let flags = PIPE_ACCESS_DUPLEX
                | FILE_FLAG_OVERLAPPED
                | if first {
                    FILE_FLAG_FIRST_PIPE_INSTANCE
                } else {
                    0
                };
            let pipe = handle(CreateNamedPipeW(
                wide(&self.name).as_ptr(),
                flags,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                16384,
                16384,
                100,
                &attrs,
            ));
            LocalFree(sd);
            pipe.map(Channel)
        }
    }
}

pub struct Channel(OwnedHandle);

impl Channel {
    /// Server-side only. Resolve the pipe peer once per composition, never
    /// consult foreground windows, document titles or the application's UI.
    pub fn client_name(&self) -> Option<String> {
        unsafe {
            let mut pid = 0;
            if GetNamedPipeClientProcessId(self.0.as_raw_handle(), &mut pid) == 0 {
                return None;
            }
            let process = handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)).ok()?;
            let mut path = [0u16; 1024];
            let mut n = path.len() as u32;
            if QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut n)
                == 0
            {
                return None;
            }
            let name = path[..n as usize].rsplit(|c| *c == b'\\' as u16).next()?;
            String::from_utf16(name)
                .ok()
                .filter(|s| !s.is_empty())
                .map(|s| s.to_lowercase())
        }
    }

    // Every operation owns its event. Before returning on timeout we must reap
    // cancellation so the kernel never retains a pointer into a dead stack.
    fn pending(
        &self,
        timeout: Duration,
        stop: Option<&AtomicBool>,
        f: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
    ) -> Result<usize> {
        unsafe {
            let h = self.0.as_raw_handle();
            let event = handle(CreateEventW(null(), 1, 0, null()))?;
            let mut ov = OVERLAPPED {
                hEvent: event.as_raw_handle(),
                ..Default::default()
            };
            if f(h, &mut ov) == 0 {
                let err = GetLastError();
                if err == ERROR_PIPE_CONNECTED {
                    return Ok(0);
                }
                if err != ERROR_IO_PENDING {
                    return Err(Error::from_raw_os_error(err as i32));
                }
            }
            let mut n = 0;
            // Keep the same outstanding accept while idle. Replacing its
            // handle on each poll races clients connecting at the boundary.
            while GetOverlappedResultEx(
                h,
                &ov,
                &mut n,
                timeout.as_millis().min(u32::MAX as u128 - 1) as u32,
                0,
            ) == 0
            {
                let error = GetLastError();
                if error == WAIT_TIMEOUT && stop.is_some_and(|s| !s.load(Ordering::Acquire)) {
                    continue;
                }
                CancelIoEx(h, &ov);
                GetOverlappedResult(h, &ov, &mut n, 1);
                if error == WAIT_TIMEOUT {
                    return Err(ErrorKind::TimedOut.into());
                }
                return Err(Error::from_raw_os_error(error as i32));
            }
            Ok(n as usize)
        }
    }

    pub fn accept(&self, stop: &AtomicBool) -> Result<()> {
        self.pending(Duration::from_millis(250), Some(stop), |h, ov| unsafe {
            ConnectNamedPipe(h, ov)
        })
        .map(|_| ())
    }

    pub fn send(&self, kind: u8, data: &[u8], timeout: Duration) -> Result<()> {
        if data.len() > ADMIN_LIMIT {
            return Err(invalid());
        }
        let mut frame = Vec::with_capacity(5 + data.len());
        frame.push(kind);
        frame.extend((data.len() as u32).to_le_bytes());
        frame.extend_from_slice(data);
        let until = Instant::now() + timeout;
        let mut buf = &frame[..];
        while !buf.is_empty() {
            let n = self.pending(
                until.saturating_duration_since(Instant::now()),
                None,
                |h, ov| unsafe { WriteFile(h, buf.as_ptr(), buf.len() as u32, null_mut(), ov) },
            )?;
            if n == 0 {
                return Err(ErrorKind::WriteZero.into());
            }
            buf = &buf[n..];
        }
        Ok(())
    }

    fn read(&self, mut buf: &mut [u8], until: Instant) -> Result<()> {
        while !buf.is_empty() {
            let n = self.pending(
                until.saturating_duration_since(Instant::now()),
                None,
                |h, ov| unsafe { ReadFile(h, buf.as_mut_ptr(), buf.len() as u32, null_mut(), ov) },
            )?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            buf = &mut buf[n..];
        }
        Ok(())
    }

    pub fn header(&self, timeout: Duration) -> Result<(u8, usize)> {
        let mut h = [0; 5];
        self.read(&mut h, Instant::now() + timeout)?;
        Ok((
            h[0],
            u32::from_le_bytes(h[1..].try_into().unwrap()) as usize,
        ))
    }

    pub fn body(&self, n: usize, limit: usize, timeout: Duration) -> Result<Vec<u8>> {
        if n > limit || n > ADMIN_LIMIT {
            return Err(invalid());
        }
        let mut data = vec![0; n];
        self.read(&mut data, Instant::now() + timeout)?;
        Ok(data)
    }

    pub fn receive(&self, limit: usize, timeout: Duration) -> Result<(u8, Vec<u8>)> {
        let (kind, n) = self.header(timeout)?;
        Ok((kind, self.body(n, limit, timeout)?))
    }
}
