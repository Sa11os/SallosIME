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

fn check_owner(path: &str) -> Result<bool> {
    let server = HSTRING::from(format!(r"{}\InprocServer32", class_key()));
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &server,
            PCWSTR::null(),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(false);
    }
    status.ok()?;
    let value = String::from_utf16_lossy(&buf[..bytes as usize / 2]);
    if !value.trim_end_matches('\0').eq_ignore_ascii_case(path) {
        // Never replace another installation, or unregister it from a stale DLL.
        return Err(ERROR_ALREADY_EXISTS.into());
    }
    Ok(true)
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
    let exists = check_owner(&path)?;
    if !install && !exists {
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

    if !exists {
        create_com_class(&path)?;
    }
    let result = unsafe {
        profiles.RegisterProfile(
            &CLSID,
            ZH_CN,
            &PROFILE,
            &HSTRING::from(NAME),
            &HSTRING::from(path),
            0,
            Default::default(),
            0,
            false,
            0,
        )
    };
    if let Err(err) = result {
        if !exists {
            remove_com_class()?;
        }
        return Err(err);
    }
    if let Err(err) = add_keyboard() {
        // An in-place upgrade may already have a working profile. Roll back
        // only entries created for a fresh installation.
        if !exists {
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
