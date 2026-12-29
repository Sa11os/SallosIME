//! Windows TSF in-process COM server. The GPUI application is a separate process.
#![cfg(windows)]

mod edit;
mod keys;
mod popup;
mod registration;
mod service;
mod theme;

use std::{
    ffi::c_void,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    Win32::{
        Foundation::{
            CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, HMODULE, S_FALSE, S_OK,
        },
        System::{
            Com::{IClassFactory, IClassFactory_Impl},
            LibraryLoader::{
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW,
            },
        },
        UI::TextServices::ITfTextInputProcessorEx,
    },
    core::{BOOL, GUID, HRESULT, IUnknown, Interface, PCWSTR, Ref, Result, implement},
};

const CLSID: GUID = GUID::from_u128(0x2d194ccf_8b69_409d_8e7f_086629e09f5a);
const PROFILE: GUID = GUID::from_u128(0xb80b03cf_5386_45f3_afa4_9343e6751cca);

fn module() -> HMODULE {
    let mut dll = HMODULE::default();
    // Use an address in this image. No COM work or GUI initialization under the loader lock.
    unsafe {
        let _ = GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(DllGetClassObject as *const () as *const u16),
            &mut dll,
        );
    }
    dll
}

static OBJECTS: AtomicUsize = AtomicUsize::new(0);
static LOCKS: AtomicUsize = AtomicUsize::new(0);

// Construction increments the active COM object count, even for zero-sized objects.
struct Lifetime {
    _guard: (),
}
impl Default for Lifetime {
    fn default() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self { _guard: () }
    }
}
impl Drop for Lifetime {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

#[implement(IClassFactory)]
struct Factory {
    _lifetime: Lifetime,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        result: *mut *mut c_void,
    ) -> Result<()> {
        if result.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *result = std::ptr::null_mut();
        }
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let service: ITfTextInputProcessorEx = service::Service::default().into();
        unsafe { service.query(iid, result).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            let _ = LOCKS.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
        }
        Ok(())
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    result: *mut *mut c_void,
) -> HRESULT {
    if result.is_null() || clsid.is_null() || iid.is_null() {
        return E_POINTER;
    }
    unsafe {
        *result = std::ptr::null_mut();
        if *clsid != CLSID {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory {
            _lifetime: Lifetime::default(),
        }
        .into();
        factory.query(iid, result)
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::SeqCst) == 0 && LOCKS.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::TextServices::{ITfKeyEventSink, ITfTextInputProcessor};

    #[test]
    fn factory_exposes_tsf_and_handles_aggregation() -> Result<()> {
        unsafe {
            let mut raw = std::ptr::null_mut();
            assert_eq!(
                DllGetClassObject(&GUID::zeroed(), &IClassFactory::IID, &mut raw),
                CLASS_E_CLASSNOTAVAILABLE
            );
            assert!(raw.is_null());
            DllGetClassObject(&CLSID, &IClassFactory::IID, &mut raw).ok()?;
            let factory = IClassFactory::from_raw(raw);
            let processor: ITfTextInputProcessor = factory.CreateInstance(None)?;
            processor.cast::<ITfTextInputProcessorEx>()?;
            processor.cast::<ITfKeyEventSink>()?;
            let outer: IUnknown = factory.cast()?;
            assert_eq!(
                factory
                    .CreateInstance::<_, IUnknown>(&outer)
                    .unwrap_err()
                    .code(),
                CLASS_E_NOAGGREGATION
            );
            assert_eq!(DllCanUnloadNow(), S_FALSE);
            Ok(())
        }
    }
}
