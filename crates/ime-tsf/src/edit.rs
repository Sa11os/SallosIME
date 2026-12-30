//! TSF locks, input-scope checks and committed text. Pending pinyin stays in
//! the candidate window so cancellation never rewrites the application's text.
use crate::{Lifetime, service::Runtime};
use sallos_ime_ipc::Action;
use std::{
    mem::ManuallyDrop,
    rc::{Rc, Weak},
};
use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, E_FAIL, RECT},
        System::Com::CoTaskMemFree,
        UI::{
            Input::KeyboardAndMouse::GetFocus,
            TextServices::*,
            WindowsAndMessaging::{ES_PASSWORD, GWL_STYLE, GetClassNameW, GetWindowLongW},
        },
    },
    core::{BOOL, GUID, IUnknown, Interface, Result, implement},
};

fn compartment(context: &ITfContext, key: &GUID) -> bool {
    unsafe {
        context
            .cast::<ITfCompartmentMgr>()
            .and_then(|mgr| mgr.GetCompartment(key))
            .and_then(|c| c.GetValue())
            .and_then(|v| i32::try_from(&v))
            .is_ok_and(|value| value != 0)
    }
}

fn password_control() -> bool {
    unsafe {
        let hwnd = GetFocus();
        if hwnd.is_invalid() || (GetWindowLongW(hwnd, GWL_STYLE) & ES_PASSWORD) == 0 {
            return false;
        }
        let mut class = [0u16; 128];
        let len = GetClassNameW(hwnd, &mut class);
        let name = String::from_utf16_lossy(&class[..len as usize]).to_ascii_lowercase();
        name == "edit" || name.starts_with("richedit")
    }
}

pub(crate) fn blocked(context: &ITfContext) -> bool {
    password_control()
        || compartment(context, &GUID_COMPARTMENT_KEYBOARD_DISABLED)
        || compartment(context, &GUID_COMPARTMENT_EMPTYCONTEXT)
        || unsafe { context.GetStatus() }.is_ok_and(|s| s.dwDynamicFlags & TF_SD_READONLY != 0)
}

fn private_scope(scope: InputScope) -> bool {
    matches!(
        scope,
        IS_PASSWORD
            | IS_PRIVATE
            | IS_NUMERIC_PASSWORD
            | IS_NUMERIC_PIN
            | IS_ALPHANUMERIC_PIN
            | IS_ALPHANUMERIC_PIN_SET
    )
}

fn protected(context: &ITfContext, cookie: u32, range: &ITfRange) -> bool {
    unsafe {
        // Input scope is an optional app property, carried as VT_UNKNOWN.
        let Ok(input) = context
            .GetAppProperty(&GUID_PROP_INPUTSCOPE)
            .and_then(|prop| prop.GetValue(cookie, range))
            .and_then(|v| IUnknown::try_from(&v))
            .and_then(|u| u.cast::<ITfInputScope>())
        else {
            return false;
        };
        let mut list = std::ptr::null_mut();
        let mut count = 0;
        if input.GetInputScopes(&mut list, &mut count).is_err() {
            return true;
        }
        if list.is_null() {
            return count > 0;
        }
        let private = count > 1024
            || std::slice::from_raw_parts(list, count as usize)
                .iter()
                .copied()
                .any(private_scope);
        CoTaskMemFree(Some(list.cast()));
        private
    }
}

fn selection(context: &ITfContext, cookie: u32) -> Result<ITfRange> {
    let mut out = [TF_SELECTION::default()];
    let mut count = 0;
    unsafe {
        context.GetSelection(cookie, TF_DEFAULT_SELECTION, &mut out, &mut count)?;
    }
    let [item] = out;
    let range = ManuallyDrop::into_inner(item.range);
    range.filter(|_| count == 1).ok_or_else(|| E_FAIL.into())
}

fn caret(context: &ITfContext, cookie: u32, range: &ITfRange) -> Option<RECT> {
    let mut rect = RECT::default();
    let mut clipped = BOOL::default();
    unsafe {
        context
            .GetActiveView()
            .ok()?
            .GetTextExt(cookie, range, &mut rect, &mut clipped)
            .ok()?;
    }
    (rect.bottom > rect.top && !clipped.as_bool()).then_some(rect)
}

fn insert(context: &ITfContext, cookie: u32, text: &str) -> Result<()> {
    let insert: ITfInsertAtSelection = context.cast()?;
    let utf16: Vec<_> = text.encode_utf16().collect();
    unsafe {
        let range =
            insert.InsertTextAtSelection(cookie, INSERT_TEXT_AT_SELECTION_FLAGS(0), &utf16)?;
        // Insertion is already committed. A host that manages its cursor itself
        // can decline SetSelection without causing the keystroke to run twice.
        if range.Collapse(cookie, TF_ANCHOR_END).is_ok() {
            let mut selection = TF_SELECTION {
                range: ManuallyDrop::new(Some(range)),
                style: TF_SELECTIONSTYLE {
                    ase: TF_AE_NONE,
                    fInterimChar: false.into(),
                },
            };
            let _ = context.SetSelection(cookie, std::slice::from_ref(&selection));
            ManuallyDrop::drop(&mut selection.range);
        }
    }
    Ok(())
}

#[implement(ITfEditSession, Agile = false)]
struct Edit {
    runtime: Weak<Runtime>,
    context: ITfContext,
    generation: u64,
    action: Action,
    _lifetime: Lifetime,
}

impl ITfEditSession_Impl for Edit_Impl {
    fn DoEditSession(&self, cookie: u32) -> Result<()> {
        let Some(runtime) = self.runtime.upgrade() else {
            return Ok(());
        };
        if self.generation != runtime.generation.get() {
            return Ok(());
        }
        if !runtime.focused(&self.context) {
            if self.generation == runtime.generation.get() {
                runtime.cancel();
            }
            return Err(E_FAIL.into());
        }
        let range = selection(&self.context, cookie)?;
        if protected(&self.context, cookie, &range) || blocked(&self.context) {
            runtime.cancel();
            return Err(E_ACCESSDENIED.into());
        }
        let mut next = runtime
            .step(self.action)
            .inspect_err(|_| runtime.cancel())?;
        let text = next.commit.take();
        if self.generation != runtime.generation.get() {
            return Ok(());
        }
        let committed = text.as_deref().filter(|s| !s.is_empty());
        // The app property and selection calls above may pump messages.
        if !runtime.focused(&self.context) {
            if self.generation == runtime.generation.get() {
                runtime.cancel();
            }
            return Err(E_FAIL.into());
        }
        if let Some(text) = committed {
            insert(&self.context, cookie, text).inspect_err(|_| runtime.cancel())?;
            // A confirmed insert can never be replayed into the application,
            // including when the server exits between preparing and confirming.
            if self.generation != runtime.generation.get() {
                return Ok(());
            }
            if !runtime.confirm() {
                runtime.cancel();
                return Ok(());
            }
        }
        if self.generation != runtime.generation.get() {
            return Ok(());
        }
        let at = if next.pending() {
            if committed.is_some() {
                selection(&self.context, cookie)
                    .ok()
                    .and_then(|r| caret(&self.context, cookie, &r))
            } else {
                caret(&self.context, cookie, &range)
            }
        } else {
            None
        };
        if self.generation != runtime.generation.get() {
            return Ok(());
        }
        if let Err(error) = runtime.display(&self.context, at, next) {
            runtime.cancel();
            if committed.is_none() {
                return Err(error);
            }
        }
        Ok(())
    }
}

pub(crate) fn request(
    runtime: &Rc<Runtime>,
    context: &ITfContext,
    action: Action,
    from_window: bool,
) -> Result<()> {
    let edit: ITfEditSession = Edit {
        runtime: Rc::downgrade(runtime),
        context: context.clone(),
        generation: runtime.generation.get(),
        action,
        _lifetime: Lifetime::default(),
    }
    .into();
    let mode = match action {
        Action::Raw | Action::Choose(_) | Action::Accept | Action::Punctuation(_) => {
            TF_ES_READWRITE
        }
        _ => TF_ES_READ,
    };
    // Key callbacks may take a synchronous lock. A mouse action can also be
    // deferred by the text store, so it is bound to one composition generation.
    let flags = mode
        | if from_window {
            TF_ES_ASYNCDONTCARE
        } else {
            TF_ES_SYNC
        };
    runtime.writing.set(true);
    let result = unsafe { context.RequestEditSession(runtime.client, &edit, flags) };
    runtime.writing.set(false);
    result?.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_controls_pass_through() {
        for scope in [
            IS_PASSWORD,
            IS_PRIVATE,
            IS_NUMERIC_PIN,
            IS_NUMERIC_PASSWORD,
            IS_ALPHANUMERIC_PIN,
        ] {
            assert!(private_scope(scope));
        }
        assert!(!private_scope(IS_DEFAULT));
    }
}
