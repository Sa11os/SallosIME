//! COM self-registration for the Windows x64 TSF server.
//! Only the standard InprocServer32 keys are written directly. TSF owns its
//! profile and categories. Enabling a profile for a user is a separate action.
use crate::{CLSID, PROFILE, module};
use windows::{
    Win32::{
        Foundation::{
            E_FAIL, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND,
            RPC_E_CHANGED_MODE, S_OK,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            LibraryLoader::GetModuleFileNameW,
            Registry::{
                HKEY, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_CREATED_NEW_KEY, REG_OPENED_EXISTING_KEY,
                REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW,
                RegDeleteKeyW, RegGetValueW, RegSetKeyValueW,
            },
        },
        UI::TextServices::{
            CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, GUID_TFCAT_TIP_KEYBOARD,
            ITfCategoryMgr, ITfInputProcessorProfileMgr,
        },
    },
    core::{Error, HRESULT, HSTRING, PCWSTR, Result, w},
};

const ZH_CN: u16 = 0x0804;
const NAME: &str = "Sallos的输入法";

struct Apartment(bool);

impl Apartment {
    fn enter() -> Result<Self> {
        // regsvr32 and setup hosts can already have initialized COM.
        let status = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if status == RPC_E_CHANGED_MODE {
            return Ok(Self(false));
        }
        status.ok()?;
        Ok(Self(true))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn module_path() -> Result<String> {
    let handle = module();
    if handle.is_invalid() {
        return Err(E_FAIL.into());
    }
    let mut buf = vec![0u16; 32768];
    let len = unsafe { GetModuleFileNameW(Some(handle), &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return Err(Error::from_thread());
    }
    String::from_utf16(&buf[..len]).map_err(|_| E_FAIL.into())
}

fn class_key() -> String {
    format!(r"SOFTWARE\Classes\CLSID\{{{CLSID:?}}}")
}

fn server_key() -> String {
    format!(r"{}\InprocServer32", class_key())
}

fn machine_string(key: &str, name: PCWSTR) -> Result<Option<String>> {
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(key),
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    status.ok()?;
    let value = String::from_utf16(&buf[..bytes as usize / 2]).map_err(|_| E_FAIL)?;
    Ok(Some(value.trim_end_matches('\0').to_owned()))
}

fn registered_server() -> Result<Option<String>> {
    machine_string(&server_key(), PCWSTR::null())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Vacant,
    Current,
    Development,
}

// Only Setup's fixed Program Files location can adopt the development
// registration. A stale DLL may never remove or reclaim a newer installation.
fn owner(install: bool, registered: Option<&str>, path: &str, programs: &str) -> Result<Owner> {
    let Some(old) = registered else {
        return Ok(Owner::Vacant);
    };
    if old.eq_ignore_ascii_case(path) {
        return Ok(Owner::Current);
    }
    if install
        && !programs.is_empty()
        && old.eq_ignore_ascii_case(&format!(r"{programs}\SallosIME-dev\sallos_ime_tsf.dll"))
        && path.eq_ignore_ascii_case(&format!(r"{programs}\SallosIME\sallos_ime_tsf.dll"))
    {
        return Ok(Owner::Development);
    }
    Err(ERROR_ALREADY_EXISTS.into())
}

// Keep the old class usable until the new profile and keyboard category are
// ready. Never unregister the language profile while upgrading, since that
// would discard the user's keyboard choice.
fn migrate(
    previous: &str,
    path: &str,
    register: impl Fn(&str) -> Result<()>,
    switch: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if let Err(error) = register(path).and_then(|_| switch()) {
        register(previous)?;
        return Err(error);
    }
    Ok(())
}

fn remove_com_class() -> Result<()> {
    let key = class_key();
    for name in [format!(r"{key}\InprocServer32"), key] {
        let status = unsafe { RegDeleteKeyW(HKEY_LOCAL_MACHINE, &HSTRING::from(name)) };
        if !matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
            status.ok()?;
        }
    }
    Ok(())
}

fn set_string(key: HKEY, subkey: PCWSTR, name: PCWSTR, value: &str) -> Result<()> {
    let data = HSTRING::from(value);
    unsafe {
        RegSetKeyValueW(
            key,
            subkey,
            name,
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            ((data.len() + 1) * 2) as u32,
        )
        .ok()
    }
}

fn create_com_class(path: &str) -> Result<()> {
    let mut key = HKEY::default();
    let mut disposition = REG_OPENED_EXISTING_KEY;
    unsafe {
        RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(class_key()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            Some(&mut disposition),
        )
        .ok()?;
    }
    let result = if disposition == REG_CREATED_NEW_KEY {
        set_string(key, PCWSTR::null(), PCWSTR::null(), NAME)
            .and_then(|_| set_string(key, w!("InprocServer32"), PCWSTR::null(), path))
            .and_then(|_| set_string(key, w!("InprocServer32"), w!("ThreadingModel"), "Apartment"))
    } else {
        Err(ERROR_ALREADY_EXISTS.into())
    };
    unsafe { RegCloseKey(key).ok()? };
    if result.is_err() && disposition == REG_CREATED_NEW_KEY {
        remove_com_class()?;
    }
    result
}

fn change_registration(install: bool) -> Result<()> {
    let _apartment = Apartment::enter()?;
    let path = module_path()?;
    let old = registered_server()?;
    // Use the native 64-bit machine setting, not a caller's environment.
    let programs = machine_string(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion",
        w!("ProgramFilesDir"),
    )?
    .unwrap_or_default();
    let state = owner(install, old.as_deref(), &path, &programs)?;
    if !install && state == Owner::Vacant {
        return Ok(());
    }
    let profiles: ITfInputProcessorProfileMgr =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)? };
    let categories: ITfCategoryMgr =
        unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)? };

    let add_keyboard =
        || unsafe { categories.RegisterCategory(&CLSID, &GUID_TFCAT_TIP_KEYBOARD, &CLSID) };
    let remove_keyboard =
        || unsafe { categories.UnregisterCategory(&CLSID, &GUID_TFCAT_TIP_KEYBOARD, &CLSID) };
    let remove_profile = || unsafe { profiles.UnregisterProfile(&CLSID, ZH_CN, &PROFILE, 0) };

    if !install {
        remove_keyboard()?;
        if let Err(err) = remove_profile() {
            add_keyboard()?;
            return Err(err);
        }
        return remove_com_class();
    }

    let register_profile = |icon_path: &str| unsafe {
        profiles.RegisterProfile(
            &CLSID,
            ZH_CN,
            &PROFILE,
            &HSTRING::from(NAME),
            &HSTRING::from(icon_path),
            0,
            Default::default(),
            0,
            false,
            0,
        )
    };

    if state == Owner::Development {
        let previous = old.as_deref().ok_or(E_FAIL)?;
        return migrate(
            previous,
            &path,
            |icon| register_profile(icon).and_then(|()| add_keyboard()),
            || {
                if registered_server()?.as_deref() != Some(previous) {
                    return Err(ERROR_ALREADY_EXISTS.into());
                }
                let key = HSTRING::from(server_key());
                set_string(
                    HKEY_LOCAL_MACHINE,
                    PCWSTR(key.as_ptr()),
                    PCWSTR::null(),
                    &path,
                )
            },
        );
    }

    let fresh = state == Owner::Vacant;
    if fresh {
        create_com_class(&path)?;
    }
    if let Err(err) = register_profile(&path) {
        if fresh {
            remove_com_class()?;
        }
        return Err(err);
    }
    if let Err(err) = add_keyboard() {
        if fresh {
            remove_profile()?;
            remove_com_class()?;
        }
        return Err(err);
    }
    Ok(())
}

fn entry(install: bool) -> HRESULT {
    match std::panic::catch_unwind(|| change_registration(install)) {
        Ok(Ok(())) => S_OK,
        Ok(Err(err)) => err.code(),
        Err(_) => E_FAIL,
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    entry(true)
}

#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    entry(false)
}

#[test]
fn installer_and_profile_switches_target_this_server() {
    let setup = include_str!("../../../packaging/SallosIME.iss");
    let manager = include_str!("../../../packaging/Manage-Ime.ps1");
    assert!(setup.contains(&format!(r"{}\InprocServer32", class_key())));
    assert!(manager.contains(&format!("{{{CLSID:?}}}")));
    assert!(manager.contains(&format!("{{{PROFILE:?}}}")));
    assert!(manager.contains(&format!("0x{ZH_CN:04X}:")));
    assert!(manager.contains(&format!("0x{ZH_CN:08X}")));
}

#[cfg(test)]
mod upgrade_tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    const ROOT: &str = r"C:\Program Files";
    const DEV: &str = r"C:\Program Files\SallosIME-dev\sallos_ime_tsf.dll";
    const SETUP: &str = r"C:\Program Files\SallosIME\sallos_ime_tsf.dll";

    #[test]
    fn setup_can_install_adopt_repair_and_remove_only_its_own_registration() {
        assert_eq!(owner(true, None, SETUP, ROOT).unwrap(), Owner::Vacant);
        assert_eq!(
            owner(true, Some(DEV), SETUP, ROOT).unwrap(),
            Owner::Development
        );
        assert_eq!(
            owner(true, Some(&DEV.to_uppercase()), SETUP, ROOT).unwrap(),
            Owner::Development
        );
        for path in [DEV, SETUP] {
            for install in [true, false] {
                assert_eq!(
                    owner(install, Some(path), path, ROOT).unwrap(),
                    Owner::Current
                );
            }
        }
        assert!(owner(false, Some(DEV), SETUP, ROOT).is_err());
        assert!(owner(false, Some(SETUP), DEV, ROOT).is_err());
        assert!(owner(true, Some(SETUP), DEV, ROOT).is_err());
        assert!(owner(true, Some(DEV), r"D:\SallosIME\sallos_ime_tsf.dll", ROOT).is_err());
        assert!(
            owner(
                true,
                Some(r"C:\Temp\SallosIME-dev\sallos_ime_tsf.dll"),
                SETUP,
                ROOT
            )
            .is_err()
        );
        assert!(
            owner(
                true,
                Some(r"C:\Program Files\SallosIME-dev\other.dll"),
                SETUP,
                ROOT
            )
            .is_err()
        );
    }

    #[test]
    fn migration_switches_last_and_restores_the_profile_on_failure() {
        for fail in [None, Some("profile"), Some("switch")] {
            let icons = RefCell::new(Vec::new());
            let called = Cell::new(false);
            let result = migrate(
                DEV,
                SETUP,
                |icon| {
                    icons.borrow_mut().push(icon.to_owned());
                    if icon == SETUP && fail == Some("profile") {
                        return Err(E_FAIL.into());
                    }
                    Ok(())
                },
                || {
                    assert_eq!(*icons.borrow(), [SETUP]);
                    called.set(true);
                    if fail == Some("switch") {
                        return Err(E_FAIL.into());
                    }
                    Ok(())
                },
            );
            assert_eq!(called.get(), fail != Some("profile"));
            assert_eq!(result.is_ok(), fail.is_none());
            if fail.is_some() {
                assert_eq!(icons.into_inner(), [SETUP, DEV]);
            } else {
                assert_eq!(icons.into_inner(), [SETUP]);
            }
        }
    }
}
