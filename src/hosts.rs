//! Windows Restart Manager inventory. Only the known SallosIME files
//! are registered. Never request shutdown or persist process information.
use anyhow::{Result, bail};
use std::{collections::BTreeSet, io, os::windows::ffi::OsStrExt, path::PathBuf, ptr::null};
use windows_sys::Win32::{
    Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS},
    System::RestartManager::{
        CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
        RmStartSession,
    },
};

struct Session(u32);

pub(crate) enum KeyboardStatus {
    Local(&'static str),
    Separate(Option<PathBuf>),
}

impl KeyboardStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Local(label) => label,
            Self::Separate(_) => "当前使用独立的试打资料。其他应用的输入记录和个人词由安装版管理。",
        }
    }
}

/// Only compare the COM path as text. Never open or launch a registry value.
fn registered_dll() -> Result<std::ffi::OsString, &'static str> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
    use windows_sys::{Win32::System::Registry::*, core::w};
    let mut buf = [0u16; 1024];
    let mut size = size_of_val(&buf) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Classes\\CLSID\\{2D194CCF-8B69-409D-8E7F-086629E09F5A}\\InprocServer32"),
            null(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status == 2 || status == 3 {
        return Err("尚未注册系统键盘。可先试打，安装后在 Windows 简体中文语言选项中添加键盘。");
    }
    if status != ERROR_SUCCESS || size < 2 || size as usize > size_of_val(&buf) {
        return Err("暂时无法读取 Windows 键盘注册状态。");
    }
    Ok(OsString::from_wide(&buf[..size as usize / 2 - 1]))
}

// The system keyboard can be managed only by its sibling application. Build
// the launch target from Windows' Program Files folder, not an environment
// variable, command line, or a previously registered path.
fn installed_desktop(registered: &std::ffi::OsStr) -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
    use windows_sys::Win32::UI::Shell::{CSIDL_PROGRAM_FILES, SHGetFolderPathW};
    let mut path = [0u16; 260];
    if unsafe {
        SHGetFolderPathW(
            null_mut(),
            CSIDL_PROGRAM_FILES as i32,
            null_mut(),
            0,
            path.as_mut_ptr(),
        )
    } != 0
    {
        return None;
    }
    let end = path.iter().position(|&v| v == 0)?;
    let root = PathBuf::from(OsString::from_wide(&path[..end]));
    if !root.is_absolute() {
        return None;
    }
    ["SallosIME", "SallosIME-dev"].into_iter().find_map(|name| {
        let dir = root.join(name);
        let dll = dir.join("sallos_ime_tsf.dll");
        let exe = dir.join("sallos-ime.exe");
        (sallos_ime_server::storage::same_local_path(dll.as_os_str(), registered)
            && dll.is_file()
            && exe.is_file()
            && dir.join("sallos-ime-server.exe").is_file())
        .then_some(exe)
    })
}

/// This reports registration, not whether a particular application loaded it.
pub(crate) fn keyboard_status() -> KeyboardStatus {
    use KeyboardStatus::{Local, Separate};
    use std::ptr::null_mut;
    use windows_sys::{Win32::System::Registry::*, core::w};
    if sallos_ime_ipc::isolated_dir().is_some() {
        return Local("临时验收配置，不改变正在使用的系统键盘。");
    }
    let registered = match registered_dll() {
        Ok(path) => path,
        Err(message) => return Local(message),
    };
    if sallos_ime_server::storage::separate_portable_profile() {
        return Separate(installed_desktop(&registered));
    }
    let matches = std::env::current_exe().is_ok_and(|app| {
        let dll = app.with_file_name("sallos_ime_tsf.dll");
        sallos_ime_server::storage::same_local_path(dll.as_os_str(), &registered) && dll.is_file()
    });
    if !matches {
        return Local(
            "系统键盘来自另一目录。本版记忆可在试打区体验，升级系统组件后才会用于其他应用。",
        );
    }
    let mut flag = 0u32;
    let mut size = size_of_val(&flag) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(
                "SOFTWARE\\Microsoft\\CTF\\TIP\\{2D194CCF-8B69-409D-8E7F-086629E09F5A}\\LanguageProfile\\0x00000804\\{B80B03CF-5386-45F3-AFA4-9343E6751CCA}"
            ),
            w!("Enable"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut flag).cast(),
            &mut size,
        )
    };
    if status == ERROR_SUCCESS && flag == 1 {
        Local("本版键盘已注册，当前用户已启用。按 Win + 空格切换输入法。")
    } else {
        Local("本版键盘已注册。请在 Windows 简体中文语言选项中添加或启用此键盘。")
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            RmEndSession(self.0);
        }
    }
}

fn check(code: u32) -> Result<()> {
    if code != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(code as i32).into());
    }
    Ok(())
}

fn holders(paths: &[PathBuf]) -> Result<BTreeSet<String>> {
    let files: Vec<Vec<u16>> = paths
        .iter()
        .filter(|p| p.is_file())
        .map(|p| p.as_os_str().encode_wide().chain([0]).collect())
        .collect();
    if files.is_empty() {
        return Ok(BTreeSet::new());
    }
    let names: Vec<_> = files.iter().map(|p| p.as_ptr()).collect();
    let mut id = 0;
    let mut key = [0; CCH_RM_SESSION_KEY as usize + 1];
    check(unsafe { RmStartSession(&mut id, 0, key.as_mut_ptr()) })?;
    let _session = Session(id);
    check(unsafe {
        RmRegisterResources(id, names.len() as u32, names.as_ptr(), 0, null(), 0, null())
    })?;
    let mut apps = vec![RM_PROCESS_INFO::default(); 16];
    for _ in 0..4 {
        let (mut needed, mut count, mut reasons) = (0, apps.len() as u32, 0);
        let status =
            unsafe { RmGetList(id, &mut needed, &mut count, apps.as_mut_ptr(), &mut reasons) };
        if status == ERROR_MORE_DATA {
            apps.resize(needed as usize + 8, RM_PROCESS_INFO::default());
            continue;
        }
        check(status)?;
        return Ok(apps
            .iter()
            .take(count as usize)
            .map(|app| {
                let name = &app.strAppName;
                let end = name.iter().position(|&ch| ch == 0).unwrap_or(name.len());
                let text = String::from_utf16_lossy(&name[..end]);
                if text.trim().is_empty() {
                    format!("进程 {}", app.Process.dwProcessId)
                } else {
                    text.trim().to_owned()
                }
            })
            .collect());
    }
    bail!("应用列表已变化，请重新查看")
}

pub(crate) fn report() -> Result<String> {
    let Some(root) = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    else {
        bail!("请检查 Program Files 路径")
    };
    let apps = holders(&[
        root.join(r"SallosIME\sallos-ime-server.exe"),
        root.join(r"SallosIME-dev\sallos-ime-server.exe"),
        root.join(r"SallosIME\sallos_ime_tsf.dll"),
        root.join(r"SallosIME-dev\sallos_ime_tsf.dll"),
        root.join(r"SallosIME-dev\sallos_ime_tsf.dll.previous"),
    ])?;
    if apps.is_empty() {
        return Ok("Windows 暂未发现占用输入组件的应用。安装时会再次检查。".into());
    }
    let list = apps.into_iter().collect::<Vec<_>>().join("、");
    Ok(format!(
        "保存工作，切换到其他键盘，退出以下应用（含托盘）后再安装。\n{list}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_installed_files_means_no_holders() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(holders(&[dir.path().join("missing.dll")])?.is_empty());
        Ok(())
    }

    #[test]
    fn restart_manager_finds_a_shared_file_and_releases_its_session() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("sallos-ime-test.dll");
        let paths = std::slice::from_ref(&path);
        let file = std::fs::File::create(&path)?;
        assert!(!holders(paths)?.is_empty());
        drop(file);
        assert!(holders(paths)?.is_empty());
        Ok(())
    }
}
