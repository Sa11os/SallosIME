//! Durable single-writer storage. Only the small encrypted manifest changes on
//! normal commits. Its digest selects one immutable, encrypted pack collection.
use crate::{
    catalog::{LIBRARY_LIMIT, Library, digest},
    profile::{BACKUP_LIMIT, Data, Preferences, Profile},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

/// Windows can preserve the extended path prefix passed to CreateProcess.
/// Compare local image names without touching a potentially untrusted path.
pub fn same_local_path(a: &std::ffi::OsStr, b: &std::ffi::OsStr) -> bool {
    fn normalized(name: &std::ffi::OsStr) -> &[u8] {
        let raw = name.as_encoded_bytes();
        raw.strip_prefix(br"\\?\").unwrap_or(raw)
    }
    normalized(a).eq_ignore_ascii_case(normalized(b))
}

// A portable management window must never take the installed Server's lock.
// Only recognize our fixed Program Files directories, never arbitrary COM paths.
pub fn separate_portable_profile() -> bool {
    if sallos_ime_ipc::isolated_dir().is_some() {
        return false;
    }
    static SEPARATE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SEPARATE.get_or_init(|| {
        let (Some(root), Ok(image)) = (std::env::var_os("ProgramFiles"), std::env::current_exe())
        else {
            return false;
        };
        let root = PathBuf::from(root);
        let dirs = [root.join("SallosIME"), root.join("SallosIME-dev")];
        let installed = dirs.iter().any(|p| {
            image
                .parent()
                .is_some_and(|dir| same_local_path(dir.as_os_str(), p.as_os_str()))
        });
        !installed
            && dirs.iter().any(|dir| {
                dir.join("sallos-ime-server.exe").is_file()
                    && dir.join("sallos_ime_tsf.dll").is_file()
            })
    })
}

pub fn preferences_directory() -> Result<PathBuf> {
    if let Some(path) = sallos_ime_ipc::isolated_dir() {
        return Ok(path);
    }
    Ok(std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .context("请检查本机用户目录")?
        .join("SallosIME"))
}

pub fn directory() -> Result<PathBuf> {
    let mut dir = preferences_directory()?;
    if separate_portable_profile() {
        dir.push("Portable");
    }
    Ok(dir)
}

/// Desktop preferences live outside the profile manifest. Coordinate their
/// writers across the desktop and tray without blocking the GPUI event loop.
pub fn lock_preferences(root: &Path) -> Result<File> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("preferences.lock"))?;
    file.try_lock().context("正在更新本机偏好，请稍后重试")?;
    Ok(file)
}

pub fn limited(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)?;
    ensure!(data.len() <= limit, "文件超过容量上限");
    Ok(data)
}

pub fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().context("缺少保存目录")?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn crypt(bytes: &[u8], seal: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        ensure!(
            ok != 0 && !output.pbData.is_null(),
            "Windows 无法处理此账户的加密数据"
        );
        let raw = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = raw.to_vec();
        if !seal {
            raw.fill(0)
        }
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

pub fn save_private(path: &Path, bytes: &[u8]) -> Result<()> {
    atomic(path, &crypt(bytes, true)?)
}
pub fn load_private(path: &Path) -> Result<Vec<u8>> {
    crypt(&limited(path, BACKUP_LIMIT + 65536)?, false)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    schema: u32,
    profile: Profile,
    library: String,
}

impl Manifest {
    pub(crate) fn preferences(&self) -> &Preferences {
        &self.profile.preferences
    }
}

pub struct Store {
    root: PathBuf,
    _exclusive: File,
    library: String,
}

impl Store {
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root)?;
        let file = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(root.join("server.lock"))?;
        file.try_lock().context("已有服务在管理此配置")?;
        Ok(Self {
            root,
            _exclusive: file,
            library: String::new(),
        })
    }

    fn packs(&self, key: &str) -> PathBuf {
        self.root.join(format!("library-{key}.dat"))
    }
    fn main_file(&self) -> PathBuf {
        self.root.join("personal.dat")
    }

    pub fn load(&mut self) -> Result<Data> {
        self.finish_load(self.read_manifest()?)
    }

    /// Read the personal file once. Only the validated display preferences
    /// may be used before the background library and profile checks complete.
    pub(crate) fn read_manifest(&self) -> Result<Option<Manifest>> {
        if !self.main_file().try_exists()? {
            return Ok(None);
        }
        let m: Manifest = serde_json::from_slice(&load_private(&self.main_file())?)?;
        ensure!(
            m.schema == 1
                && m.library.len() == 64
                && m.library.bytes().all(|c| c.is_ascii_hexdigit()),
            "配置格式无效"
        );
        m.profile.preferences.validate()?;
        Ok(Some(m))
    }

    pub(crate) fn finish_load(&mut self, manifest: Option<Manifest>) -> Result<Data> {
        let Some(m) = manifest else {
            return Ok(Data::default());
        };
        let bytes = load_private(&self.packs(&m.library))?;
        ensure!(
            bytes.len() <= LIBRARY_LIMIT && digest(&bytes) == m.library,
            "词库数据损坏"
        );
        let packs: Library = serde_json::from_slice(&bytes)?;
        let data = Data {
            profile: m.profile,
            library: packs.into(),
        };
        data.validate()?;
        self.library = m.library;
        Ok(data)
    }

    pub fn save(&mut self, d: &Data, changed: bool) -> Result<()> {
        let mut next = self.library.clone();
        if changed || next.is_empty() {
            let bytes = serde_json::to_vec(&d.library)?;
            next = digest(&bytes);
            if self.library != next {
                save_private(&self.packs(&next), &bytes)?;
            }
        }
        let manifest = Manifest {
            schema: 1,
            profile: d.profile.clone(),
            library: next.clone(),
        };
        save_private(&self.main_file(), &serde_json::to_vec(&manifest)?)?;
        let old = std::mem::replace(&mut self.library, next);
        if !old.is_empty() && old != self.library {
            let _ = fs::remove_file(self.packs(&old));
        }
        Ok(())
    }

    pub fn preserve_unreadable(&self) -> Result<()> {
        let bytes = limited(&self.main_file(), BACKUP_LIMIT + 65536)?;
        let hash = digest(&bytes);
        let dst = self.root.join(format!("unreadable-{hash}.dat"));
        atomic(&dst, &bytes)
    }
}
