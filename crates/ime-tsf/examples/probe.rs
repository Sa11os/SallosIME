//! Local integration host. Only synthetic input is sent to the loaded TSF
//! object's key sink. EDIT owns the text, selection and replacement operations.
//! This test adapter implements a single-line text store for the probe.
use sallos_ime_ipc::Endpoint;
use sallos_ime_server::{Isolated, Request, request};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    path::PathBuf,
    ptr,
};
use windows::{
    Win32::{
        Foundation::{
            E_FAIL, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_POINTER, FreeLibrary, HMODULE, HWND,
            LPARAM, POINT, RECT, S_OK, WPARAM,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize, FORMATETC, IClassFactory, IDataObject,
            },
            LibraryLoader::{
                GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
                LoadLibraryExW,
            },
        },
        UI::{
            Controls::{EM_GETSEL, EM_REPLACESEL, EM_SETSEL},
            TextServices::*,
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetWindowRect, GetWindowTextLengthW,
                GetWindowTextW, SendMessageW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    },
    core::{
        BOOL, GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, PWSTR, Ref, Result, implement,
        s, w,
    },
};

const CLSID: GUID = GUID::from_u128(0x2d194ccf_8b69_409d_8e7f_086629e09f5a);
type ProbeResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn text(hwnd: HWND) -> Vec<u16> {
    unsafe {
        let mut words = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
        let count = GetWindowTextW(hwnd, &mut words);
        words.truncate(count as usize);
        words
    }
}

#[implement(ITextStoreACP, ITfContextOwnerCompositionSink, Agile = false)]
struct Store {
    hwnd: HWND,
    sink: RefCell<Option<ITextStoreACPSink>>,
    locked: Cell<bool>,
}

impl Store {
    fn selection(&self) -> (i32, i32) {
        let (mut start, mut end) = (0i32, 0i32);
        unsafe {
            SendMessageW(
                self.hwnd,
                EM_GETSEL,
                Some(WPARAM(&raw mut start as usize)),
                Some(LPARAM(&raw mut end as isize)),
            );
        }
        (start, end)
    }

    fn select(&self, start: i32, end: i32) -> Result<()> {
        if start < 0 || end < start || end > unsafe { GetWindowTextLengthW(self.hwnd) } {
            return Err(TS_E_INVALIDPOS.into());
        }
        unsafe {
            SendMessageW(
                self.hwnd,
                EM_SETSEL,
                Some(WPARAM(start as usize)),
                Some(LPARAM(end as isize)),
            );
        }
        Ok(())
    }

    fn replace(&self, start: i32, end: i32, value: PCWSTR, len: u32) -> Result<TS_TEXTCHANGE> {
        if !self.locked.get() {
            return Err(TS_E_NOLOCK.into());
        }
        if len > 0 && value.is_null() {
            return Err(E_POINTER.into());
        }
        self.select(start, end)?;
        let mut wide = vec![0u16; len as usize + 1];
        if len > 0 {
            unsafe {
                ptr::copy_nonoverlapping(value.0, wide.as_mut_ptr(), len as usize);
            }
        }
        unsafe {
            SendMessageW(
                self.hwnd,
                EM_REPLACESEL,
                Some(WPARAM(1)),
                Some(LPARAM(wide.as_ptr() as isize)),
            );
        }
        Ok(TS_TEXTCHANGE {
            acpStart: start,
            acpOldEnd: end,
            acpNewEnd: start + len as i32,
        })
    }
}

// All output pointers below belong to the synchronous TSF call. Some are
// optional for TS_IAS_NOQUERY and for text-only or run-only requests.
unsafe fn output<T>(out: *mut T, value: T) {
    if !out.is_null() {
        unsafe { out.write(value) };
    }
}

impl ITextStoreACP_Impl for Store_Impl {
    fn AdviseSink(&self, iid: *const GUID, object: Ref<IUnknown>, _: u32) -> Result<()> {
        if iid.is_null() || unsafe { *iid } != ITextStoreACPSink::IID {
            return Err(E_NOINTERFACE.into());
        }
        self.sink.replace(Some(object.ok()?.cast()?));
        Ok(())
    }

    fn UnadviseSink(&self, _: Ref<IUnknown>) -> Result<()> {
        self.sink.take();
        Ok(())
    }

    fn RequestLock(&self, flags: u32) -> Result<HRESULT> {
        let sink = self.sink.borrow().clone().ok_or(E_FAIL)?;
        if self.locked.replace(true) {
            return Ok(TS_E_SYNCHRONOUS);
        }
        let result = unsafe { sink.OnLockGranted(TEXT_STORE_LOCK_FLAGS(flags)) };
        self.locked.set(false);
        Ok(result.err().map_or(S_OK, |e| e.code()))
    }

    fn GetStatus(&self) -> Result<TS_STATUS> {
        Ok(TS_STATUS {
            dwDynamicFlags: 0,
            dwStaticFlags: TS_SS_NOHIDDENTEXT,
        })
    }

    fn QueryInsert(
        &self,
        start: i32,
        end: i32,
        _: u32,
        first: *mut i32,
        last: *mut i32,
    ) -> Result<()> {
        if start < 0 || end < start || end > self.GetEndACP()? {
            return Err(TS_E_INVALIDPOS.into());
        }
        unsafe {
            output(first, start);
            output(last, end);
        }
        Ok(())
    }

    fn GetSelection(
        &self,
        index: u32,
        count: u32,
        selection: *mut TS_SELECTION_ACP,
        fetched: *mut u32,
    ) -> Result<()> {
        let (start, end) = self.selection();
        let one = count != 0 && matches!(index, 0 | TS_DEFAULT_SELECTION);
        unsafe {
            if one {
                output(
                    selection,
                    TS_SELECTION_ACP {
                        acpStart: start,
                        acpEnd: end,
                        style: TS_SELECTIONSTYLE {
                            ase: TS_AE_END,
                            fInterimChar: false.into(),
                        },
                    },
                );
            }
            output(fetched, u32::from(one));
        }
        Ok(())
    }

    fn SetSelection(&self, count: u32, selection: *const TS_SELECTION_ACP) -> Result<()> {
        if count != 1 || selection.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let s = unsafe { *selection };
        self.select(s.acpStart, s.acpEnd)
    }

    fn GetText(
        &self,
        start: i32,
        end: i32,
        dest: PWSTR,
        capacity: u32,
        copied: *mut u32,
        runs: *mut TS_RUNINFO,
        max_runs: u32,
        run_count: *mut u32,
        next: *mut i32,
    ) -> Result<()> {
        let words = text(self.hwnd);
        let end = if end == -1 { words.len() as i32 } else { end };
        if start < 0 || end < start || end as usize > words.len() {
            return Err(TS_E_INVALIDPOS.into());
        }
        let length = (end - start) as u32;
        let n = capacity.min(length);
        let covered = if capacity == 0 { length } else { n };
        let one = max_runs > 0 && covered > 0;
        unsafe {
            if n > 0 {
                if dest.is_null() {
                    return Err(E_POINTER.into());
                }
                ptr::copy_nonoverlapping(words.as_ptr().add(start as usize), dest.0, n as usize);
            }
            output(copied, n);
            if one {
                output(
                    runs,
                    TS_RUNINFO {
                        uCount: covered,
                        r#type: TS_RT_PLAIN,
                    },
                );
            }
            output(run_count, u32::from(one));
            output(next, start + covered as i32);
        }
        Ok(())
    }

    fn SetText(
        &self,
        _: u32,
        start: i32,
        end: i32,
        value: &PCWSTR,
        len: u32,
    ) -> Result<TS_TEXTCHANGE> {
        self.replace(start, end, *value, len)
    }

    fn InsertTextAtSelection(
        &self,
        flags: u32,
        value: &PCWSTR,
        len: u32,
        first: *mut i32,
        last: *mut i32,
        change: *mut TS_TEXTCHANGE,
    ) -> Result<()> {
        let (start, end) = self.selection();
        let mut finish = end;
        if flags & TS_IAS_QUERYONLY == 0 {
            let edit = self.replace(start, end, *value, len)?;
            finish = edit.acpNewEnd;
            unsafe {
                output(change, edit);
            }
        }
        if flags & TS_IAS_NOQUERY == 0 {
            unsafe {
                output(first, start);
                output(last, finish);
            }
        }
        Ok(())
    }

    fn GetEndACP(&self) -> Result<i32> {
        Ok(unsafe { GetWindowTextLengthW(self.hwnd) })
    }
    fn GetActiveView(&self) -> Result<u32> {
        Ok(1)
    }
    fn GetWnd(&self, _: u32) -> Result<HWND> {
        Ok(self.hwnd)
    }
    fn GetScreenExt(&self, _: u32) -> Result<RECT> {
        let mut bounds = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut bounds)?;
        }
        Ok(bounds)
    }
    fn GetTextExt(
        &self,
        view: u32,
        _: i32,
        _: i32,
        bounds: *mut RECT,
        clipped: *mut BOOL,
    ) -> Result<()> {
        // The EDIT is hidden. Supply a deterministic caret inside its client area.
        let mut caret = self.GetScreenExt(view)?;
        caret.right = caret.left + 1;
        caret.bottom = caret.top + 18;
        unsafe {
            output(bounds, caret);
            output(clipped, false.into());
        }
        Ok(())
    }

    fn GetACPFromPoint(&self, _: u32, _: *const POINT, _: u32) -> Result<i32> {
        Err(TS_E_INVALIDPOINT.into())
    }
    fn GetFormattedText(&self, _: i32, _: i32) -> Result<IDataObject> {
        Err(E_NOTIMPL.into())
    }
    fn GetEmbedded(&self, _: i32, _: *const GUID, _: *const GUID) -> Result<IUnknown> {
        Err(TS_E_NOOBJECT.into())
    }
    fn QueryInsertEmbedded(&self, _: *const GUID, _: *const FORMATETC) -> Result<BOOL> {
        Ok(false.into())
    }
    fn InsertEmbedded(&self, _: u32, _: i32, _: i32, _: Ref<IDataObject>) -> Result<TS_TEXTCHANGE> {
        Err(E_NOTIMPL.into())
    }
    fn InsertEmbeddedAtSelection(
        &self,
        _: u32,
        _: Ref<IDataObject>,
        _: *mut i32,
        _: *mut i32,
        _: *mut TS_TEXTCHANGE,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn RequestSupportedAttrs(&self, _: u32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn RequestAttrsAtPosition(&self, _: i32, _: u32, _: *const GUID, _: u32) -> Result<()> {
        Ok(())
    }
    fn RequestAttrsTransitioningAtPosition(
        &self,
        _: i32,
        _: u32,
        _: *const GUID,
        _: u32,
    ) -> Result<()> {
        Ok(())
    }
    fn FindNextAttrTransition(
        &self,
        _: i32,
        halt: i32,
        _: u32,
        _: *const GUID,
        _: u32,
        next: *mut i32,
        found: *mut BOOL,
        offset: *mut i32,
    ) -> Result<()> {
        unsafe {
            output(next, halt);
            output(found, false.into());
            output(offset, 0);
        }
        Ok(())
    }
    fn RetrieveRequestedAttrs(&self, _: u32, _: *mut TS_ATTRVAL, fetched: *mut u32) -> Result<()> {
        unsafe {
            output(fetched, 0);
        }
        Ok(())
    }
}

impl ITfContextOwnerCompositionSink_Impl for Store_Impl {
    fn OnStartComposition(&self, _: Ref<ITfCompositionView>) -> Result<BOOL> {
        Ok(true.into())
    }
    fn OnUpdateComposition(&self, _: Ref<ITfCompositionView>, _: Ref<ITfRange>) -> Result<()> {
        Ok(())
    }
    fn OnEndComposition(&self, _: Ref<ITfCompositionView>) -> Result<()> {
        Ok(())
    }
}

// Windows can reject AdviseKeyEventSink for a locally loaded, unregistered
// TIP. Only in this test process, retain that subscription in memory. The
// actual thread manager provides document focus and event subscriptions,
// and all edit locks still go through the real TSF context.
type Subscription = std::rc::Rc<RefCell<Option<ITfKeyEventSink>>>;

#[implement(ITfThreadMgr, ITfSource, ITfKeystrokeMgr, Agile = false)]
struct ProbeManager {
    mgr: ITfThreadMgr,
    source: ITfSource,
    client: u32,
    sink: Subscription,
}

impl ITfSource_Impl for ProbeManager_Impl {
    fn AdviseSink(&self, iid: *const GUID, object: Ref<IUnknown>) -> Result<u32> {
        unsafe { self.source.AdviseSink(iid, object.ok()?) }
    }
    fn UnadviseSink(&self, cookie: u32) -> Result<()> {
        unsafe { self.source.UnadviseSink(cookie) }
    }
}

impl ITfThreadMgr_Impl for ProbeManager_Impl {
    fn Activate(&self) -> Result<u32> {
        Err(E_NOTIMPL.into())
    }
    fn Deactivate(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn CreateDocumentMgr(&self) -> Result<ITfDocumentMgr> {
        unsafe { self.mgr.CreateDocumentMgr() }
    }
    fn EnumDocumentMgrs(&self) -> Result<IEnumTfDocumentMgrs> {
        unsafe { self.mgr.EnumDocumentMgrs() }
    }
    fn GetFocus(&self) -> Result<ITfDocumentMgr> {
        unsafe { self.mgr.GetFocus() }
    }
    fn SetFocus(&self, doc: Ref<ITfDocumentMgr>) -> Result<()> {
        unsafe { self.mgr.SetFocus(doc.as_ref()) }
    }
    fn AssociateFocus(&self, hwnd: HWND, doc: Ref<ITfDocumentMgr>) -> Result<ITfDocumentMgr> {
        unsafe { self.mgr.AssociateFocus(hwnd, doc.as_ref()) }
    }
    fn IsThreadFocus(&self) -> Result<BOOL> {
        unsafe { self.mgr.IsThreadFocus() }
    }
    fn GetFunctionProvider(&self, id: *const GUID) -> Result<ITfFunctionProvider> {
        unsafe { self.mgr.GetFunctionProvider(id) }
    }
    fn EnumFunctionProviders(&self) -> Result<IEnumTfFunctionProviders> {
        unsafe { self.mgr.EnumFunctionProviders() }
    }
    fn GetGlobalCompartment(&self) -> Result<ITfCompartmentMgr> {
        unsafe { self.mgr.GetGlobalCompartment() }
    }
}

impl ITfKeystrokeMgr_Impl for ProbeManager_Impl {
    fn AdviseKeyEventSink(
        &self,
        tid: u32,
        keys: Ref<ITfKeyEventSink>,
        foreground: BOOL,
    ) -> Result<()> {
        if tid != self.client || !foreground.as_bool() || self.sink.borrow().is_some() {
            return Err(E_INVALIDARG.into());
        }
        self.sink.replace(Some(keys.ok()?.clone()));
        Ok(())
    }
    fn UnadviseKeyEventSink(&self, tid: u32) -> Result<()> {
        if tid != self.client || self.sink.take().is_none() {
            return Err(E_INVALIDARG.into());
        }
        Ok(())
    }
    fn GetForeground(&self) -> Result<GUID> {
        Err(E_NOTIMPL.into())
    }
    fn TestKeyDown(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn TestKeyUp(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn KeyDown(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn KeyUp(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn GetPreservedKey(&self, _: Ref<ITfContext>, _: *const TF_PRESERVEDKEY) -> Result<GUID> {
        Err(E_NOTIMPL.into())
    }
    fn IsPreservedKey(&self, _: *const GUID, _: *const TF_PRESERVEDKEY) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn PreserveKey(
        &self,
        _: u32,
        _: *const GUID,
        _: *const TF_PRESERVEDKEY,
        _: &PCWSTR,
        _: u32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn UnpreserveKey(&self, _: *const GUID, _: *const TF_PRESERVEDKEY) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn SetPreservedKeyDescription(&self, _: *const GUID, _: &PCWSTR, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetPreservedKeyDescription(&self, _: *const GUID) -> Result<windows::core::BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn SimulatePreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
}

const PROFILE: GUID = GUID::from_u128(0xb80b03cf_5386_45f3_afa4_9343e6751cca);
const LANG: u16 = 0x0804;

enum Input {
    Synthetic(ITfKeyEventSink),
    Installed(ITfKeystrokeMgr),
}

impl Input {
    fn test(&self, context: &ITfContext, key: WPARAM) -> Result<bool> {
        self.test_with_caps(context, key, false)
    }

    fn test_with_caps(&self, context: &ITfContext, key: WPARAM, caps: bool) -> Result<bool> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{SetKeyboardState, VK_CAPITAL};
        // Synthetic keys must have deterministic modifiers. This only sets the
        // probe thread's queue, and sends no system key or toggle events.
        let mut modifiers = [0u8; 256];
        modifiers[VK_CAPITAL.0 as usize] = caps.into();
        unsafe {
            SetKeyboardState(&modifiers)?;
        }
        unsafe {
            Ok(match self {
                Self::Synthetic(sink) => sink.OnTestKeyDown(context, key, LPARAM(1))?,
                Self::Installed(keys) => {
                    if keys.GetForeground()? != CLSID {
                        return Err(E_FAIL.into());
                    }
                    keys.TestKeyDown(key, LPARAM(1))?
                }
            }
            .as_bool())
        }
    }

    fn press(&self, context: &ITfContext, vk: u8) -> Result<bool> {
        let key = WPARAM(vk.into());
        if !self.test(context, key)? {
            return Ok(false);
        }
        let down = LPARAM(1);
        let up = LPARAM(0xc0000001u32 as isize);
        unsafe {
            Ok(match self {
                Self::Synthetic(sink) => {
                    let consumed = sink.OnKeyDown(context, key, down)?;
                    if sink.OnTestKeyUp(context, key, up)?.as_bool() {
                        let _ = sink.OnKeyUp(context, key, up)?;
                    }
                    consumed
                }
                Self::Installed(keys) => {
                    let consumed = keys.KeyDown(key, down)?;
                    if keys.TestKeyUp(key, up)?.as_bool() {
                        let _ = keys.KeyUp(key, up)?;
                    }
                    consumed
                }
            }
            .as_bool())
        }
    }
}

// Only process messages belonging to the probe's STA. The installed path
// requires Windows to instantiate and activate the registered service itself.
fn pump(mgr: &ITfThreadMgr) -> Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, WM_KEYFIRST, WM_KEYLAST,
    };
    let mut msg = MSG::default();
    unsafe {
        for _ in 0..64 {
            let mut received = BOOL::default();
            mgr.cast::<ITfMessagePump>()?.PeekMessageW(
                &mut msg,
                HWND::default(),
                0,
                0,
                PM_REMOVE.0,
                &mut received,
            )?;
            if !received.as_bool() {
                break;
            }
            if !(WM_KEYFIRST..=WM_KEYLAST).contains(&msg.message) {
                DispatchMessageW(&msg);
            }
        }
    }
    Ok(())
}

fn registered_class() -> ProbeResult<()> {
    unsafe {
        let processor: ITfTextInputProcessorEx =
            CoCreateInstance(&CLSID, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(SallosIME): {e}"))?;
        processor.cast::<ITfKeyEventSink>()?;
        processor.cast::<ITfThreadFocusSink>()?;
        processor.cast::<ITfThreadMgrEventSink>()?;
        println!("Registered COM class, processor and focus/key interfaces verified");
        Ok(())
    }
}

fn popup_visible(edit: HWND) -> bool {
    candidate_window(edit).is_some()
}

fn candidate_window(edit: HWND) -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GetClassNameW, GetWindowThreadProcessId, IsWindowVisible,
    };
    unsafe extern "system" fn check(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut name = [0u16; 96];
        let length = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
        let prefix = w!("SallosIME.Candidates.");
        if name[..length].starts_with(unsafe { prefix.as_wide() })
            && unsafe { IsWindowVisible(hwnd) }.as_bool()
        {
            unsafe {
                *(found.0 as *mut HWND) = hwnd;
            }
            return false.into();
        }
        true.into()
    }
    let mut found = HWND::default();
    unsafe {
        let thread = GetWindowThreadProcessId(edit, None);
        if thread != 0 {
            // Only the STA which owns our EDIT. The callback is synchronous.
            let _ = EnumThreadWindows(thread, Some(check), LPARAM(&raw mut found as isize));
        }
    }
    (!found.is_invalid()).then_some(found)
}

fn show_probe(mgr: &ITfThreadMgr, edit: HWND) -> ProbeResult<()> {
    use windows::Win32::UI::{
        Input::KeyboardAndMouse::{GetFocus, SetFocus},
        WindowsAndMessaging::{IsWindow, SW_SHOWNORMAL, SetWindowTextW, ShowWindow},
    };
    let wait = std::env::args_os()
        .nth(2)
        .is_some_and(|v| v == "--wait-focus");
    unsafe {
        SetWindowTextW(edit, w!("SallosIME 输入法验证　点击此框自动试打"))?;
        let _ = ShowWindow(edit, SW_SHOWNORMAL);
        let _ = SetFocus(Some(edit));
        let deadline = std::time::Instant::now()
            + std::time::Duration::from_millis(if wait { 60000 } else { 500 });
        loop {
            pump(mgr)?;
            if !IsWindow(Some(edit)).as_bool() {
                return Err("Probe closed".into());
            }
            if (mgr.IsThreadFocus()?.as_bool() && GetFocus() == edit)
                || std::time::Instant::now() >= deadline
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        SetWindowTextW(edit, w!(""))?;
        println!(
            "EDIT focus: {}, TSF thread focus: {}, TSF active flags: {:#x}",
            GetFocus() == edit,
            mgr.IsThreadFocus()?.as_bool(),
            mgr.cast::<ITfThreadMgrEx>()?.GetActiveFlags()?
        );
    }
    Ok(())
}

fn installed(mgr: &ITfThreadMgr) -> ProbeResult<Input> {
    use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
    unsafe {
        let profiles: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        let mut profile = TF_INPUTPROCESSORPROFILE::default();
        profiles
            .GetProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                LANG,
                &CLSID,
                &PROFILE,
                HKL::default(),
                &mut profile,
            )
            .map_err(|e| format!("GetProfile: {e}"))?;
        if profile.clsid != CLSID
            || profile.guidProfile != PROFILE
            || profile.langid != LANG
            || profile.dwProfileType != TF_PROFILETYPE_INPUTPROCESSOR
        {
            return Err("The installed profile identity did not match SallosIME".into());
        }
        eprintln!(
            "Profile flags: {:#x}, category: {:?}",
            profile.dwFlags, profile.catid
        );
        let mut active = TF_INPUTPROCESSORPROFILE::default();
        let report = |active: &mut TF_INPUTPROCESSORPROFILE| {
            use windows::Win32::System::LibraryLoader::GetModuleHandleW;
            let result = profiles.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, active);
            eprintln!(
                "GetActiveProfile {:?}, SallosIME active: {}, DLL loaded: {}, foreground: {:?}",
                result,
                active.clsid == CLSID && active.guidProfile == PROFILE,
                GetModuleHandleW(w!("sallos_ime_tsf.dll")).is_ok(),
                mgr.cast::<ITfKeystrokeMgr>()
                    .and_then(|k| k.GetForeground())
                    .map(|id| id == CLSID)
            );
        };
        report(&mut active);
        profiles
            .ActivateProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                LANG,
                &CLSID,
                &PROFILE,
                HKL::default(),
                TF_IPPMF_FORPROCESS | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )
            .map_err(|e| format!("ActivateProfile: {e}"))?;
        let keys: ITfKeystrokeMgr = mgr.cast()?;

        let timeout = std::time::Instant::now() + std::time::Duration::from_millis(800);
        loop {
            pump(mgr)?;
            if keys.GetForeground().is_ok_and(|id| id == CLSID) {
                break;
            }
            if std::time::Instant::now() >= timeout {
                report(&mut active);
                eprintln!(
                    "Focus now: {:?}, flags: {:?}",
                    mgr.IsThreadFocus(),
                    mgr.cast::<ITfThreadMgrEx>()?.GetActiveFlags()
                );
                if !mgr.IsThreadFocus()?.as_bool() {
                    return Err("No TSF thread focus. Run probe.exe --installed --wait-focus and click the probe field.".into());
                }
                return Err("GetForeground did not report SallosIME in the probe process".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        profiles.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active)?;
        if active.clsid != CLSID
            || active.guidProfile != PROFILE
            || active.langid != LANG
            || !mgr.IsThreadFocus()?.as_bool()
            || windows::Win32::System::LibraryLoader::GetModuleHandleW(w!("sallos_ime_tsf.dll"))
                .is_err()
        {
            return Err("TSF profile, thread focus or loaded DLL mismatch".into());
        }
        println!(
            "Installed SallosIME profile, DLL, thread and keyboard foreground verified via Windows TSF"
        );
        Ok(Input::Installed(keys))
    }
}

fn settle(mgr: &ITfThreadMgr) -> Result<()> {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(180);
    while std::time::Instant::now() < until {
        pump(mgr)?;
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    pump(mgr)
}

// Two controls on the same STA and the same TSF document. Keep the second
// HWND alive until after both the visual and pending-input checks.
fn control_focus(
    keys: &Input,
    mgr: &ITfThreadMgr,
    doc: &ITfDocumentMgr,
    edit: HWND,
    context: &ITfContext,
) -> ProbeResult<()> {
    use windows::Win32::UI::{
        Input::KeyboardAndMouse::{GetFocus, SetFocus},
        WindowsAndMessaging::{IsWindowVisible, SW_SHOWNOACTIVATE, ShowWindow, WS_BORDER},
    };
    unsafe {
        let other = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("EDIT"),
            w!(""),
            WS_POPUP | WS_BORDER,
            60,
            108,
            400,
            32,
            None,
            None,
            None,
            None,
        )?;
        let result = (|| -> ProbeResult<()> {
            let _ = mgr.AssociateFocus(other, doc);
            if IsWindowVisible(edit).as_bool() {
                let _ = ShowWindow(other, SW_SHOWNOACTIVATE);
            }
            let _ = SetFocus(Some(edit));
            pump(mgr)?;
            if GetFocus() != edit || mgr.GetFocus()?.as_raw() != doc.as_raw() {
                return Err("Initial EDIT and document focus mismatch".into());
            }
            for key in b"NIHAO" {
                if !keys.press(context, *key)? {
                    return Err("Failed to start control focus case".into());
                }
            }
            if !popup_visible(edit) || !keys.test(context, WPARAM(0x20))? {
                return Err("Missing composition before EDIT focus transfer".into());
            }
            let _ = SetFocus(Some(other));
            settle(mgr)?;
            if GetFocus() != other || mgr.GetFocus()?.as_raw() != doc.as_raw() {
                return Err("Expected second EDIT to share the first TSF document".into());
            }
            if popup_visible(edit) {
                return Err("Candidate window survived EDIT focus transfer".into());
            }
            let _ = SetFocus(Some(edit));
            pump(mgr)?;
            if GetFocus() != edit || keys.test(context, WPARAM(0x20))? || !text(other).is_empty() {
                return Err("Previous spelling or text leaked across EDIT focus change".into());
            }
            Ok(())
        })();
        let _ = mgr.AssociateFocus(other, None);
        DestroyWindow(other)?;
        result
    }
}
fn exercise(
    keys: &Input,
    context: &ITfContext,
    edit: HWND,
    mgr: &ITfThreadMgr,
    doc: &ITfDocumentMgr,
    owner: u32,
    isolated: Option<&Endpoint>,
) -> ProbeResult<()> {
    fn verify(edit: HWND, expected: &str, case: &str) -> ProbeResult<()> {
        if text(edit) != expected.encode_utf16().collect::<Vec<_>>() {
            return Err(format!("EDIT value mismatch in {case}").into());
        }
        Ok(())
    }

    let input = |events: &[u8], case: &str| -> ProbeResult<()> {
        for (index, &vk) in events.iter().enumerate() {
            if !keys.press(context, vk)? {
                return Err(
                    format!("Unconsumed synthetic key in {case}, position {}", index + 1).into(),
                );
            }
        }
        Ok(())
    };

    // The TSF confirmation is queued before its ACK. A subsequent Read on
    // the same isolated service must already include exactly those inserts.
    let statistics = |characters: u64, selections: u64, case: &str| -> ProbeResult<()> {
        let Some(ep) = isolated else { return Ok(()) };
        let snapshot = request(ep, Request::Read)?.ok_or("Missing isolated statistics")?;
        let stats = &snapshot.data.profile.stats;
        if !snapshot.warning.is_empty()
            || stats.all.characters != characters
            || stats.all.selections != selections
            || stats.days.values().map(|d| d.characters).sum::<u64>() != characters
        {
            return Err(format!("Isolated statistics mismatch in {case}").into());
        }
        Ok(())
    };

    if let Input::Synthetic(sink) = keys {
        unsafe {
            sink.OnSetFocus(true)?;
        }
    }
    if keys.test_with_caps(context, WPARAM(b'N'.into()), true)? {
        return Err("Caps Lock must leave letters to the host".into());
    }
    for (case, events, expected, selections) in [
        ("spelling stays pending", &b"NIHAO"[..], "", 0),
        ("space", &b" "[..], "你好", 1),
        ("pending before Esc", &b"NI"[..], "你好", 1),
        ("cancel", &b"\x1b"[..], "你好", 1),
        ("candidate number", &b"NIHAO1"[..], "你好你好", 2),
        (
            "sentence",
            &b"WOXIHUANXUEXIZHONGWEN "[..],
            "你好你好我喜欢学习中文",
            3,
        ),
    ] {
        input(events, case)?;
        verify(edit, expected, case)?;
        statistics(expected.chars().count() as u64, selections, case)?;
        if popup_visible(edit) != matches!(case, "spelling stays pending" | "pending before Esc") {
            return Err(format!("Unexpected candidate window visibility in {case}").into());
        }
    }

    // Select the second word in the actual edit. Check both replacement
    // and the resulting insertion point with the next commit.
    unsafe {
        SendMessageW(edit, EM_SETSEL, Some(WPARAM(2)), Some(LPARAM(4)));
    }
    input(b"SHIJIE ", "selection replacement")?;
    verify(edit, "你好世界我喜欢学习中文", "selection replacement")?;
    // Replacing two characters still counts two new ones.
    statistics(13, 4, "selection replacement")?;

    // Prepare the secondary context first. A push or pop can independently
    // cancel composition, so isolate the two focus notifications from them.
    unsafe {
        let second = mgr.CreateDocumentMgr()?;
        let mut next = None;
        let mut cookie = 0;
        second.CreateContext(owner, 0, None, &mut next, &mut cookie)?;
        second.Push(&next.ok_or("No secondary context")?)?;
        pump(mgr)?;
        let changed = (|| -> ProbeResult<()> {
            input(b"NIHAO", "pending before focus loss")?;
            if !keys.test(context, WPARAM(0x20))? {
                return Err("Missing pending spelling before focus switch".into());
            }
            if !popup_visible(edit) {
                return Err("Expected visible candidate window before focus loss".into());
            }
            mgr.SetFocus(&second)?;
            settle(mgr)?;
            if mgr.GetFocus()?.as_raw() != second.as_raw() {
                return Err("Secondary TSF document did not gain focus".into());
            }
            if popup_visible(edit) {
                return Err("Candidate window still visible after focus loss".into());
            }
            mgr.SetFocus(doc)?;
            pump(mgr)?;
            if mgr.GetFocus()?.as_raw() != doc.as_raw() {
                return Err("Primary TSF document did not recover focus".into());
            }
            if keys.test(context, WPARAM(0x20))? {
                return Err("Pending spelling survived document focus loss".into());
            }
            Ok(())
        })();
        second.Pop(TF_POPF_ALL)?;
        changed?;
    }
    verify(edit, "你好世界我喜欢学习中文", "focus cancellation")?;

    control_focus(keys, mgr, doc, edit, context)?;
    verify(edit, "你好世界我喜欢学习中文", "EDIT focus cancellation")?;
    statistics(13, 4, "document and EDIT focus cancellation")?;

    // PageDown is VK_NEXT (0x22). Resolve the expected word from the core's
    // second page so changing dictionary ranks keeps the host test useful.
    let mut dictionary = sallos_ime_core::Composition::default();
    for c in "shi".chars() {
        dictionary.push(c);
    }
    let first = dictionary.candidates().to_vec();
    if !dictionary.next_page() {
        return Err("Missing second page in fixture".into());
    }
    let word = dictionary
        .candidates()
        .get(1)
        .ok_or("Missing second-page fixture")?;
    if first.contains(word) {
        return Err("Fixture pages overlap".into());
    }
    // Dispatch only to the probe's own popup, without moving the system cursor.
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, WM_CANCELMODE, WM_LBUTTONDOWN, WM_LBUTTONUP,
    };
    let mouse = |msg, on_word| -> ProbeResult<()> {
        let popup = candidate_window(edit).ok_or("Missing candidate popup")?;
        let mut area = RECT::default();
        unsafe { GetClientRect(popup, &mut area)? };
        let (x, y) = if on_word {
            (area.bottom / 3, area.bottom * 7 / 10)
        } else {
            (0, 0)
        };
        unsafe {
            SendMessageW(
                popup,
                msg,
                Some(WPARAM(usize::from(msg == WM_LBUTTONDOWN))),
                Some(LPARAM(((y << 16) | x) as isize)),
            );
        }
        Ok(())
    };
    input(b"SHI", "before PageDown")?;
    if isolated.is_some() {
        mouse(WM_LBUTTONDOWN, true)?;
    }
    input(&[0x22], "PageDown")?;
    if isolated.is_some() {
        mouse(WM_LBUTTONUP, true)?;
        mouse(WM_LBUTTONDOWN, false)?;
        mouse(WM_LBUTTONUP, true)?;
        mouse(WM_LBUTTONDOWN, true)?;
        mouse(WM_CANCELMODE, false)?;
        mouse(WM_LBUTTONUP, true)?;
        settle(mgr)?;
        verify(edit, "你好世界我喜欢学习中文", "stale or cancelled click")?;
        statistics(13, 4, "stale or cancelled click")?;
    }
    input(b"2", "second candidate after PageDown")?;
    verify(
        edit,
        &format!("你好世界{word}我喜欢学习中文"),
        "PageDown and number",
    )?;
    input(b"NIHAO", "before candidate click")?;
    mouse(WM_LBUTTONDOWN, true)?;
    mouse(WM_LBUTTONUP, true)?;
    settle(mgr)?;
    verify(
        edit,
        &format!("你好世界{word}你好我喜欢学习中文"),
        "mouse candidate",
    )?;
    if popup_visible(edit) || keys.test(context, WPARAM(0x20))? {
        return Err("Click left a pending composition".into());
    }
    let after_click = 15 + word.chars().count() as u64;
    statistics(after_click, 6, "paged and mouse selections")?;
    if sallos_ime_ipc::isolated_dir().is_some() {
        use sallos_ime_core::session::{Action::*, Session};
        let mut reference = Session::default();
        for c in "hejingxuan".chars() {
            reference.apply(Type(c));
        }
        reference.apply(Singles);
        input(b"HEJINGXUAN\x09", "single-character mode")?;
        for part in ["赫", "竟", "萱"] {
            while !reference.input.candidates().iter().any(|s| s == part) {
                if reference.input.page() + 1 >= reference.input.page_count() {
                    return Err("Synthetic prefix missing".into());
                }
                reference.apply(Next);
                input(&[0x22], "prefix page")?;
            }
            let pos = reference
                .input
                .candidates()
                .iter()
                .position(|s| s == part)
                .unwrap();
            reference.apply(Choose(pos));
            input(&[b'1' + pos as u8], "prefix selection")?;
        }
        input(b"HJX HEJINGXUAN ", "recalled name")?;
        verify(
            edit,
            &format!("你好世界{word}你好赫竟萱赫竟萱赫竟萱我喜欢学习中文"),
            "adaptive initials and full spelling",
        )?;
        println!(
            "Isolated Server: segmented spelling, confirmation, initials and full recall passed"
        );
    }
    if let Some(ep) = isolated {
        // Three individual inserts followed by two full recalls.
        statistics(after_click + 9, 11, "segmented and repeated selections")?;
        input(b"NIHA\x08\x2e\x0d", "backspace, Delete and raw Enter")?;
        verify(
            edit,
            &format!("你好世界{word}你好赫竟萱赫竟萱赫竟萱ni我喜欢学习中文"),
            "backspace, Delete and raw Enter",
        )?;
        statistics(after_click + 9, 11, "raw spelling excluded")?;
        for vk in [0x08, 0x2e, 0x0d] {
            if keys.press(context, vk)? {
                return Err("Editing key consumed after composition ended".into());
            }
        }
        println!("Isolated Server: confirmed TSF statistics passed");

        // Only the disposable service receives preference changes. Compare
        // actual EDIT insertions against the unpersonalised dictionary.
        use sallos_ime_core::session::{Action, Session};
        use sallos_ime_server::profile::Change;
        let mut expected = request(ep, Request::Read)?
            .ok_or("Missing isolated preferences")?
            .data
            .profile
            .preferences;
        let mut reference = Session::default();
        reference.set_page_size(9);
        for c in "ji".chars() {
            reference.apply(Action::Type(c));
        }
        for (count, font, numbers, events, position) in [
            (9, 23, false, &b"JI9"[..], 8),
            (9, 23, false, &b"JI\x69"[..], 8), // VK_NUMPAD9
            (1, 14, true, &b"JI\x221"[..], 1),
        ] {
            let next = sallos_ime_server::profile::Preferences {
                candidate_count: count,
                candidate_font_size: font,
                show_candidate_numbers: numbers,
                private: true,
                ..expected.clone()
            };
            expected = request(
                ep,
                Request::Change(Box::new(Change::Preferences { expected, next })),
            )?
            .ok_or("Missing candidate preferences")?
            .data
            .profile
            .preferences;
            unsafe {
                SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
            input(events, "configured page size")?;
            verify(
                edit,
                &reference.input.candidates()[position],
                "configured page size",
            )?;
            if popup_visible(edit) {
                return Err("Configured candidate remained open after selection".into());
            }
        }
        input(b"JI", "single candidate")?;
        if keys.test(context, WPARAM(b'2'.into()))? {
            return Err("Unavailable candidate number consumed".into());
        }
        println!("Isolated Server: candidate sizes 1/9, hidden numbers and PageDown passed");
    }
    if let Input::Synthetic(sink) = keys {
        unsafe {
            sink.OnSetFocus(false)?;
        }
    }
    Ok(())
}

fn local_service(dll: HMODULE) -> ProbeResult<ITfTextInputProcessor> {
    type FactoryFn =
        unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
    unsafe {
        let export =
            GetProcAddress(dll, s!("DllGetClassObject")).ok_or("Missing DllGetClassObject")?;
        let get_factory =
            std::mem::transmute::<unsafe extern "system" fn() -> isize, FactoryFn>(export);
        let mut raw = ptr::null_mut();
        get_factory(&CLSID, &IClassFactory::IID, &mut raw).ok()?;
        if raw.is_null() {
            return Err("Empty class factory".into());
        }
        let factory = IClassFactory::from_raw(raw);
        Ok(factory.CreateInstance(None)?)
    }
}

fn run(dll: Option<(HMODULE, Endpoint)>) -> ProbeResult<()> {
    unsafe {
        let mgr: ITfThreadMgr = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER)?;
        let mut owner = 0;
        if dll.is_some() {
            mgr.cast::<ITfThreadMgrEx>()?.ActivateEx(
                &mut owner,
                TF_TMAE_NOACTIVATETIP | TF_TMAE_NOACTIVATEKEYBOARDLAYOUT,
            )?;
        } else {
            owner = mgr.Activate()?;
        }
        let edit = CreateWindowExW(
            if dll.is_some() {
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW
            } else {
                windows::Win32::UI::WindowsAndMessaging::WS_EX_APPWINDOW
            },
            w!("EDIT"),
            w!(""),
            WS_POPUP | windows::Win32::UI::WindowsAndMessaging::WS_BORDER,
            60,
            60,
            400,
            32,
            None,
            None,
            None,
            None,
        )?;
        let scenario = (|| -> ProbeResult<()> {
            if dll.is_none() {
                show_probe(&mgr, edit)?;
            }
            let doc = mgr.CreateDocumentMgr()?;
            let store: ITextStoreACP = Store {
                hwnd: edit,
                sink: RefCell::default(),
                locked: Cell::default(),
            }
            .into();
            let mut context = None;
            let mut cookie = 0;
            doc.CreateContext(owner, 0, &store, &mut context, &mut cookie)
                .map_err(|e| format!("CreateContext: {e}"))?;
            let context = context.ok_or("No context")?;
            doc.Push(&context)?;
            let inputs = (|| -> ProbeResult<()> {
                let _ = mgr.AssociateFocus(edit, &doc);
                if dll.is_some() {
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(edit));
                }
                mgr.SetFocus(&doc).map_err(|e| format!("SetFocus: {e}"))?;
                let Some((dll, endpoint)) = dll else {
                    let keys = installed(&mgr)?;
                    return exercise(&keys, &context, edit, &mgr, &doc, owner, None);
                };
                let service = local_service(dll)?;
                let client = mgr.cast::<ITfClientId>()?.GetClientId(&CLSID)?;
                let captured = Subscription::default();
                let keys: ITfKeyEventSink = match service.Activate(&mgr, client) {
                    Ok(()) => {
                        println!("TSF key subscription: native");
                        service.cast()?
                    }
                    Err(err) if err.code() == E_INVALIDARG => {
                        println!(
                            "Native key subscription declined (0x80070057); using probe-local key subscription."
                        );
                        let proxy: ITfThreadMgr = ProbeManager {
                            mgr: mgr.clone(),
                            source: mgr.cast()?,
                            client,
                            sink: captured.clone(),
                        }
                        .into();
                        service
                            .Activate(&proxy, client)
                            .map_err(|e| format!("Activate test manager: {e}"))?;
                        captured
                            .borrow()
                            .clone()
                            .ok_or("Key sink was never advised")?
                    }
                    Err(err) => return Err(format!("Activate service: {err}").into()),
                };
                let result = exercise(
                    &Input::Synthetic(keys),
                    &context,
                    edit,
                    &mgr,
                    &doc,
                    owner,
                    Some(&endpoint),
                );
                service.Deactivate()?;
                if captured.borrow().is_some() {
                    return Err("Key sink subscription still live".into());
                }
                result
            })();
            let _ = mgr.SetFocus(None);
            doc.Pop(TF_POPF_ALL)?;
            inputs
        })();
        if windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(edit)).as_bool() {
            DestroyWindow(edit)?;
        }
        mgr.Deactivate()?;
        scenario
    }
}

fn main() -> ProbeResult<()> {
    let command = std::env::args_os()
        .nth(1)
        .ok_or("Supply --installed or the built sallos_ime_tsf.dll")?;
    if command == "--check-com" {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let check = registered_class();
            CoUninitialize();
            return check;
        }
    }
    let _isolation = if command == "--installed" {
        None
    } else {
        Some(Isolated::local(&command)?)
    };
    let local = if command == "--installed" {
        None
    } else {
        let dll = PathBuf::from(command).canonicalize()?;
        if dll.file_name().and_then(|name| name.to_str()) != Some("sallos_ime_tsf.dll") {
            return Err("Expected sallos_ime_tsf.dll".into());
        }
        let endpoint = Endpoint::new(dll.parent().ok_or("Missing test DLL directory")?)?;
        let library = unsafe {
            LoadLibraryExW(
                &HSTRING::from(dll.as_os_str()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )?
        };
        Some((library, endpoint))
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let library = local.as_ref().map(|(dll, _)| *dll);
        let result = run(local);
        CoUninitialize();
        if let Some(library) = library {
            let export =
                GetProcAddress(library, s!("DllCanUnloadNow")).ok_or("Missing DllCanUnloadNow")?;
            let can_unload = std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn() -> HRESULT,
            >(export);
            if can_unload() == S_OK {
                FreeLibrary(library)?;
                println!("Local test DLL unloaded");
            } else if result.is_ok() {
                return Err("TSF server still has live COM objects after teardown".into());
            }
        }
        result?;
    }
    println!(
        "SallosIME TSF probe passed: real TSF context, EDIT text store, Caps Lock / space / Esc / number / sentence / selection / popup / document + EDIT focus / PageDown / mouse"
    );
    Ok(())
}
