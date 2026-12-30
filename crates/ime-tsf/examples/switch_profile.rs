//! Switch between already enabled keyboards for system acceptance checks.
//! No registration, enable/disable, persistent preference or input capture.
use windows::{
    Win32::{
        System::Com::*,
        UI::{Input::KeyboardAndMouse::HKL, TextServices::*},
    },
    core::{GUID, Result},
};
fn main() -> Result<()> {
    let name = std::env::args().nth(1).unwrap_or_default();
    let (id, profile) = match name.as_str() {
        "--microsoft" => (
            GUID::from_u128(0x81d4e9c9_1d3b_41bc_9e6c_4b40bf79e35e),
            GUID::from_u128(0xfa550b04_5ad7_411f_a5ac_ca038ec515d7),
        ),
        "--sallos" => (
            GUID::from_u128(0x2d194ccf_8b69_409d_8e7f_086629e09f5a),
            GUID::from_u128(0xb80b03cf_5386_45f3_afa4_9343e6751cca),
        ),
        _ => {
            eprintln!("switch_profile --microsoft | --sallos");
            std::process::exit(2)
        }
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        {
            let p: ITfInputProcessorProfileMgr =
                CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
            let mut active = TF_INPUTPROCESSORPROFILE::default();
            if p.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active)
                .is_ok()
            {
                println!("Previous input profile: {:?}", active.guidProfile);
            }
            let mut info = TF_INPUTPROCESSORPROFILE::default();
            p.GetProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                0x804,
                &id,
                &profile,
                HKL::default(),
                &mut info,
            )?;
            if info.dwFlags & TF_IPP_FLAG_ENABLED == 0 {
                eprintln!("Keyboard not enabled");
                std::process::exit(3)
            }
            p.ActivateProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                0x804,
                &id,
                &profile,
                HKL::default(),
                TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )?;
            p.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active)?;
            println!(
                "Requested {name}, current profile: {:?}",
                active.guidProfile
            );
        }
        CoUninitialize();
    }
    Ok(())
}
