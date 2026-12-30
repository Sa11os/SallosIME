//! The text service lives in the application's STA and receives input only via TSF.
use crate::{
    Lifetime, edit, keys,
    popup::{self, Popup},
};
use sallos_ime_ipc::{Action, Client, Endpoint, View};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND, LPARAM, RECT, WPARAM},
        UI::{
            Input::KeyboardAndMouse::GetFocus, TextServices::*,
            WindowsAndMessaging::GetForegroundWindow,
        },
    },
    core::{BOOL, GUID, IUnknown, IUnknownImpl, Interface, Ref, Result, implement},
};

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfThreadMgrEventSink,
    ITfThreadFocusSink,
    Agile = false
)]
#[derive(Default)]
pub(crate) struct Service {
    binding: RefCell<Option<Binding>>,
    _lifetime: Lifetime,
}

struct Subscription {
    source: ITfSource,
    cookie: u32,
}

impl Subscription {
    fn new(source: ITfSource, iid: &GUID, sink: &IUnknown) -> Result<Self> {
        let cookie = unsafe {
            source.AdviseSink(iid, sink).map_err(|e| {
                windows::core::Error::new(e.code(), format!("TSF AdviseSink {iid:?}"))
            })?
        };
        Ok(Self { source, cookie })
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        unsafe {
            let _ = self.source.UnadviseSink(self.cookie);
        }
    }
}

struct Binding {
    keys: ITfKeystrokeMgr,
    runtime: Rc<Runtime>,
    _documents: Subscription,
    _focus: Subscription,
}

impl Drop for Binding {
    fn drop(&mut self) {
        self.runtime.cancel();
        unsafe {
            let _ = self.keys.UnadviseKeyEventSink(self.runtime.client);
        }
    }
}

impl Service_Impl {
    fn runtime(&self) -> Option<Rc<Runtime>> {
        self.binding.borrow().as_ref().map(|b| b.runtime.clone())
    }

    fn reset(&self) {
        if let Some(active) = self.runtime() {
            active.cancel();
        }
    }

    fn bind(&self, manager: Ref<ITfThreadMgr>, client: u32, flags: u32) -> Result<()> {
        self.Deactivate()?;
        // Never display a private popup on a secure or UI-less desktop.
        if flags & (TF_TMAE_SECUREMODE | TF_TMAE_UIELEMENTENABLEDONLY) != 0 {
            return Ok(());
        }
        let manager = manager.ok()?;
        let source: ITfSource = manager.cast()?;
        let keys: ITfKeystrokeMgr = manager.cast()?;
        let sink: ITfKeyEventSink = self.to_interface();
        let documents_sink: ITfThreadMgrEventSink = self.to_interface();
        let focus_sink: ITfThreadFocusSink = self.to_interface();
        let documents = Subscription::new(
            source.clone(),
            &ITfThreadMgrEventSink::IID,
            (&documents_sink).into(),
        )?;
        let focus = Subscription::new(source, &ITfThreadFocusSink::IID, (&focus_sink).into())?;
        let runtime = Rc::new(Runtime {
            client,
            manager: manager.clone(),
            channel: RefCell::default(),
            pending: Cell::new(false),
            retry_after: Cell::new(None),
            popup: Popup::default(),
            target: RefCell::default(),
            generation: Cell::new(0),
            writing: Cell::new(false),
        });
        unsafe {
            keys.AdviseKeyEventSink(client, &sink, true)
                .map_err(|e| windows::core::Error::new(e.code(), "TSF AdviseKeyEventSink"))?;
        }
        self.binding.replace(Some(Binding {
            keys,
            runtime,
            _documents: documents,
            _focus: focus,
        }));
        Ok(())
    }

    fn route(&self, context: Ref<ITfContext>, key: WPARAM, test: bool) -> bool {
        let Some(runtime) = self.runtime() else {
            return false;
        };
        let Some(context) = context.as_ref() else {
            runtime.cancel();
            return false;
        };
        if runtime.writing.get() {
            return false;
        }
        let pending = runtime.pending.get();
        if pending && !runtime.focused(context) {
            runtime.cancel();
        }
        let pending = runtime.pending.get();
        let Some(action) = keys::action(key.0, pending) else {
            // Selection and application shortcuts belong to the host.
            if pending && !matches!(key.0, 0x10 | 0xa0 | 0xa1) {
                runtime.cancel();
            }
            return false;
        };
        if edit::blocked(context) || !runtime.current_document(context) {
            runtime.cancel();
            return false;
        }
        if test {
            return true;
        }
        if edit::request(&runtime, context, action, false).is_err() {
            runtime.cancel();
            return false;
        }
        true
    }
}

impl ITfTextInputProcessor_Impl for Service_Impl {
    fn Activate(&self, manager: Ref<ITfThreadMgr>, client: u32) -> Result<()> {
        self.bind(manager, client, 0)
    }
    fn Deactivate(&self) -> Result<()> {
        let binding = self.binding.take();
        drop(binding);
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for Service_Impl {
    fn ActivateEx(&self, manager: Ref<ITfThreadMgr>, client: u32, flags: u32) -> Result<()> {
        self.bind(manager, client, flags)
    }
}

impl ITfKeyEventSink_Impl for Service_Impl {
    fn OnSetFocus(&self, foreground: BOOL) -> Result<()> {
        if !foreground.as_bool() {
            self.reset();
        }
        Ok(())
    }
    fn OnTestKeyDown(&self, context: Ref<ITfContext>, key: WPARAM, _: LPARAM) -> Result<BOOL> {
        Ok(self.route(context, key, true).into())
    }
    fn OnKeyDown(&self, context: Ref<ITfContext>, key: WPARAM, _: LPARAM) -> Result<BOOL> {
        Ok(self.route(context, key, false).into())
    }
    fn OnTestKeyUp(&self, _: Ref<ITfContext>, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Ok(false.into())
    }
    fn OnKeyUp(&self, _: Ref<ITfContext>, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Ok(false.into())
    }
    fn OnPreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> {
        Ok(false.into())
    }
}

impl ITfThreadFocusSink_Impl for Service_Impl {
    fn OnSetThreadFocus(&self) -> Result<()> {
        self.reset();
        Ok(())
    }
    fn OnKillThreadFocus(&self) -> Result<()> {
        self.reset();
        Ok(())
    }
}

impl ITfThreadMgrEventSink_Impl for Service_Impl {
    fn OnInitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnSetFocus(&self, _: Ref<ITfDocumentMgr>, _: Ref<ITfDocumentMgr>) -> Result<()> {
        self.reset();
        Ok(())
    }
    fn OnPushContext(&self, _: Ref<ITfContext>) -> Result<()> {
        self.reset();
        Ok(())
    }
    fn OnPopContext(&self, _: Ref<ITfContext>) -> Result<()> {
        self.reset();
        Ok(())
    }
}

struct Target {
    window: HWND,
    foreground: HWND,
    had_thread_focus: bool,
    context: ITfContext,
    _watch: Option<Subscription>,
}

pub(crate) struct Runtime {
    pub client: u32,
    manager: ITfThreadMgr,
    channel: RefCell<Option<Client>>,
    pending: Cell<bool>,
    retry_after: Cell<Option<std::time::Instant>>,
    popup: Popup,
    target: RefCell<Option<Target>>,
    pub generation: Cell<u64>,
    pub writing: Cell<bool>,
}

impl Runtime {
    pub fn step(&self, action: Action) -> Result<View> {
        let mut slot = self.channel.borrow_mut();
        if slot.is_none() {
            if self
                .retry_after
                .get()
                .is_some_and(|until| until > std::time::Instant::now())
            {
                return Err(E_FAIL.into());
            }
            let mut path = vec![0; 32768];
            let len = unsafe {
                windows::Win32::System::LibraryLoader::GetModuleFileNameW(
                    Some(crate::module()),
                    &mut path,
                )
            } as usize;
            if len == 0 || len >= path.len() {
                return Err(E_FAIL.into());
            }
            use std::os::windows::ffi::OsStringExt;
            let dll = std::path::PathBuf::from(std::ffi::OsString::from_wide(&path[..len]));
            let dir = dll.parent().ok_or(E_FAIL)?;
            *slot = Some(
                Endpoint::new(dir)
                    .and_then(|ep| Client::connect(&ep))
                    .map_err(|_| {
                        self.retry_after.set(Some(
                            std::time::Instant::now() + std::time::Duration::from_secs(2),
                        ));
                        E_FAIL
                    })?,
            );
            self.retry_after.set(None);
        }
        slot.as_ref()
            .ok_or(E_FAIL)?
            .step(action)
            .map_err(|_| E_FAIL.into())
    }

    pub fn confirm(&self) -> bool {
        self.channel
            .borrow()
            .as_ref()
            .is_some_and(|client| client.confirm().is_ok())
    }

    fn same_target(&self, context: &ITfContext) -> bool {
        self.target
            .borrow()
            .as_ref()
            .is_some_and(|t| t.context.as_raw() == context.as_raw())
    }

    // A host can reuse a document across multiple native controls. Never hold
    // a RefCell borrow over a call into TSF, which can dispatch notifications.
    pub fn focused(&self, context: &ITfContext) -> bool {
        let generation = self.generation.get();
        let snapshot = self.target.borrow().as_ref().map(|t| {
            (
                t.context.as_raw(),
                t.window,
                t.foreground,
                t.had_thread_focus,
            )
        });
        if let Some((identity, window, foreground, had_focus)) = snapshot
            && (identity != context.as_raw()
                || window != unsafe { GetFocus() }
                || (!window.is_invalid() && foreground != unsafe { GetForegroundWindow() })
                || (had_focus
                    && !unsafe { self.manager.IsThreadFocus() }.is_ok_and(|f| f.as_bool())))
        {
            return false;
        }
        self.current_document(context) && self.generation.get() == generation
    }

    fn current_document(&self, context: &ITfContext) -> bool {
        unsafe { self.manager.GetFocus().and_then(|mgr| mgr.GetTop()) }
            .is_ok_and(|top| top.as_raw() == context.as_raw())
    }

    pub fn cancel(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.pending.set(false);
        self.channel.take();
        let old = self.target.take();
        self.popup.hide();
        drop(old);
    }

    pub fn display(
        self: &Rc<Self>,
        context: &ITfContext,
        caret: Option<RECT>,
        state: View,
    ) -> Result<()> {
        if !state.pending() {
            self.cancel();
            return Ok(());
        }
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        if !self.same_target(context) {
            let watcher: ITfTextEditSink = Watcher {
                runtime: Rc::downgrade(self),
                _lifetime: Lifetime::default(),
            }
            .into();
            let watch = context
                .cast()
                .and_then(|source| {
                    Subscription::new(source, &ITfTextEditSink::IID, (&watcher).into())
                })
                .ok();
            let had_thread_focus =
                unsafe { self.manager.IsThreadFocus() }.is_ok_and(|f| f.as_bool());
            if self.generation.get() != generation {
                return Err(E_FAIL.into());
            }
            self.target.replace(Some(Target {
                context: context.clone(),
                _watch: watch,
                had_thread_focus,
                window: unsafe { GetFocus() },
                foreground: unsafe { GetForegroundWindow() },
            }));
        }
        let weak = Rc::downgrade(self);
        let click = Box::new(move |event| {
            let Some(runtime) = weak.upgrade() else {
                return;
            };
            if runtime.generation.get() != generation || runtime.writing.get() {
                return;
            }
            let target = runtime.target.borrow().as_ref().map(|t| t.context.clone());
            let Some(context) = target else { return };
            if !runtime.focused(&context) {
                if runtime.generation.get() == generation {
                    runtime.cancel();
                }
                return;
            }
            let action = match event {
                popup::Action::CheckFocus => return,
                popup::Action::Select(n) => Action::Choose(n),
                popup::Action::Next => Action::Next,
                popup::Action::Prev => Action::Prev,
            };
            if edit::request(&runtime, &context, action, true).is_err() {
                runtime.cancel();
            }
        });
        let label = if state.singles {
            format!("{} · 逐字", state.spelling)
        } else {
            state.spelling
        };
        self.popup.show(
            caret,
            &label,
            &state.words,
            state.page,
            state.pages,
            state.selected,
            click,
        )?;
        if self.generation.get() != generation {
            self.popup.hide();
            return Err(E_FAIL.into());
        }
        self.pending.set(true);
        Ok(())
    }
}

// A click or selection change in the same document also ends pending input.
#[implement(ITfTextEditSink, Agile = false)]
struct Watcher {
    runtime: std::rc::Weak<Runtime>,
    _lifetime: Lifetime,
}

impl ITfTextEditSink_Impl for Watcher_Impl {
    fn OnEndEdit(
        &self,
        context: Ref<ITfContext>,
        _: u32,
        record: Ref<ITfEditRecord>,
    ) -> Result<()> {
        if let (Some(runtime), Some(context), Some(record)) =
            (self.runtime.upgrade(), context.as_ref(), record.as_ref())
            && !runtime.writing.get()
            && runtime.same_target(context)
            && unsafe { record.GetSelectionStatus() }.is_ok_and(|changed| changed.as_bool())
        {
            runtime.cancel();
        }
        Ok(())
    }
}
