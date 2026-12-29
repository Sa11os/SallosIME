//! Windows Restart Manager inventory. Only the three known SallosIME files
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
