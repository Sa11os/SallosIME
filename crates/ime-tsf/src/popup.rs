//! A transient native candidate window. The host retains keyboard focus and its
//! existing DPI-awareness mode. No renderer or extra message loop is started.
use crate::theme::{Palette, Tone};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::{null, null_mut},
    rc::{Rc, Weak},
};
use windows::{
    Win32::Foundation::RECT as Caret,
    core::{Error, Result},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::*,
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Select(usize),
    Next,
    Prev,
    CheckFocus,
}

#[derive(Default)]
pub(crate) struct Popup(Rc<Window>);

const FOCUS_TIMER: usize = 1;

#[derive(Default)]
struct Window {
    hwnd: Cell<HWND>,
    class: Cell<u16>,
    frame: RefCell<Option<Rc<Frame>>>,
}

// Window messages always run on the creating thread. A weak table avoids
// passing Rust pointers through the host's writable GWLP_USERDATA field.
thread_local! {
    static WINDOWS: RefCell<BTreeMap<HWND, Weak<Window>>> = const { RefCell::new(BTreeMap::new()) };
}

impl Popup {
    fn window(&self) -> Result<HWND> {
        let hwnd = self.0.hwnd.get();
        if !hwnd.is_null() {
            return Ok(hwnd);
        }
        let module = crate::module().0;
        // A private class per service instance allows independent cleanup on
        // multiple UI threads, including when the DLL is unloaded and reloaded.
        if self.0.class.get() == 0 {
            let name: Vec<u16> = format!("SallosIME.Candidates.{:p}\0", Rc::as_ptr(&self.0))
                .encode_utf16()
                .collect();
            let class = WNDCLASSW {
                style: CS_DROPSHADOW,
                hInstance: module,
                lpszClassName: name.as_ptr(),
                lpfnWndProc: Some(window_proc),
                hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
                ..Default::default()
            };
            let atom = unsafe { RegisterClassW(&class) };
            if atom == 0 {
                return Err(Error::from_thread());
            }
            self.0.class.set(atom);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                self.0.class.get() as usize as *const u16,
                w!("SallosIME"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(Error::from_thread());
        }
        self.0.hwnd.set(hwnd);
        WINDOWS.with_borrow_mut(|map| map.insert(hwnd, Rc::downgrade(&self.0)));
        Ok(hwnd)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &self,
        caret: Option<Caret>,
        spelling: &str,
        candidates: &[String],
        page: usize,
        pages: usize,
        selected: usize,
        callback: Box<dyn Fn(Action)>,
    ) -> Result<()> {
        let caret = caret.map_or_else(fallback_caret, |r| RECT {
            left: r.left,
            right: r.right,
            top: r.top,
            bottom: r.bottom,
        });
        let monitor = unsafe { MonitorFromRect(&caret, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            let err = Error::from_thread();
            self.hide();
            return Err(err);
        }
        let (mut dpi, mut y_dpi) = (96, 96);
        if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y_dpi) } < 0 {
            dpi = 96;
        }
        let hwnd = self.window()?;
        let mut frame = Frame::new(dpi.clamp(96, 768) as i32, callback);
        frame.palette = self
            .0
            .frame
            .borrow()
            .as_ref()
            .map(|f| f.palette)
            .unwrap_or_else(Palette::current);
        frame.layout(info.rcWork, spelling, candidates, page, pages, selected);
        let size = frame.size;
        let (x, y) = place(caret, info.rcWork, size, frame.px(5));
        let first = self.0.frame.borrow().is_none();
        let resize = self.0.frame.borrow().as_ref().is_none_or(|prev| {
            prev.dpi != frame.dpi || size.cx != prev.size.cx || size.cy != prev.size.cy
        });
        // The timer exists only while composing. Hosts can switch native
        // windows without sending a TSF document-focus notification.
        if first && unsafe { SetTimer(hwnd, FOCUS_TIMER, 45, None) } == 0 {
            return Err(Error::from_thread());
        }
        if resize {
            let diameter = frame.px(22);
            unsafe {
                let region = CreateRoundRectRgn(0, 0, size.cx + 1, size.cy + 1, diameter, diameter);
                if !region.is_null() && SetWindowRgn(hwnd, region, 0) == 0 {
                    DeleteObject(region);
                }
            }
        }
        self.0.frame.replace(Some(Rc::new(frame)));
        if unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                size.cx,
                size.cy,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        } == 0
        {
            let err = Error::from_thread();
            self.hide();
            return Err(err);
        }
        unsafe {
            InvalidateRect(hwnd, null(), 0);
            UpdateWindow(hwnd);
        }
        Ok(())
    }

    pub fn hide(&self) {
        self.0.frame.take();
        let hwnd = self.0.hwnd.get();
        if !hwnd.is_null() {
            unsafe {
                KillTimer(hwnd, FOCUS_TIMER);
                ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        self.0.frame.take();
        let hwnd = self.0.hwnd.take();
        if !hwnd.is_null() {
            unsafe {
                KillTimer(hwnd, FOCUS_TIMER);
                DestroyWindow(hwnd);
            }
        }
        let atom = self.0.class.take();
        if atom != 0 {
            unsafe {
                UnregisterClassW(atom as usize as *const u16, crate::module().0);
            }
        }
    }
}

fn fallback_caret() -> RECT {
    let mut gui = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let mut pt = POINT::default();
    if unsafe { GetGUIThreadInfo(0, &mut gui) } != 0 && !gui.hwndCaret.is_null() {
        pt.x = gui.rcCaret.left;
        pt.y = gui.rcCaret.top;
        if unsafe { ClientToScreen(gui.hwndCaret, &mut pt) } != 0 {
            let height = gui.rcCaret.bottom.saturating_sub(gui.rcCaret.top).max(1);
            return rect(pt.x, pt.y, 1, height);
        }
    }
    unsafe {
        GetCursorPos(&mut pt);
    }
    rect(pt.x, pt.y, 1, 16)
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x.saturating_add(width),
        bottom: y.saturating_add(height),
    }
}

fn place(caret: RECT, work: RECT, size: SIZE, gap: i32) -> (i32, i32) {
    let below = caret.bottom.saturating_add(gap);
    let above = caret.top.saturating_sub(gap).saturating_sub(size.cy);
    let max_x = (work.right - size.cx).max(work.left);
    let max_y = (work.bottom - size.cy).max(work.top);
    let y = if below > max_y { above } else { below };
    (caret.left.clamp(work.left, max_x), y.clamp(work.top, max_y))
}

struct Label {
    bounds: RECT,
    text: Vec<u16>,
    tone: Tone,
    action: Option<Action>,
}

struct Frame {
    dpi: i32,
    palette: Palette,
    font: HFONT,
    size: SIZE,
    labels: Vec<Label>,
    callback: Box<dyn Fn(Action)>,
}

impl Drop for Frame {
    fn drop(&mut self) {
        if !self.font.is_null() {
            unsafe {
                DeleteObject(self.font);
            }
        }
    }
}

impl Frame {
    fn new(dpi: i32, callback: Box<dyn Fn(Action)>) -> Self {
        let font = unsafe {
            CreateFontW(
                -(17 * dpi / 96),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                CLEARTYPE_QUALITY.into(),
                0,
                w!("Microsoft YaHei UI"),
            )
        };
        Self {
            dpi,
            palette: crate::theme::LIGHT,
            font,
            size: SIZE::default(),
            labels: Vec::new(),
            callback,
        }
    }

    fn px(&self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }

    fn label(&mut self, bounds: RECT, text: &str, tone: Tone, action: Option<Action>) {
        self.labels.push(Label {
            bounds,
            text: text.encode_utf16().collect(),
            tone,
            action,
        });
    }

    fn layout(
        &mut self,
        work: RECT,
        spelling: &str,
        candidates: &[String],
        page: usize,
        pages: usize,
        selected: usize,
    ) {
        let pad = self.px(7);
        let line = self.px(33);
        let limit = (work.right - work.left - 2 * pad).max(1);
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        let old = unsafe { SelectObject(dc, self.font) };
        let width = |text: &str| {
            let text: Vec<u16> = text.encode_utf16().collect();
            let mut size = SIZE::default();
            if unsafe { GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size) }
                == 0
            {
                size.cx = self.px(17) * text.len() as i32;
            }
            size.cx
        };
        let page_text = format!("{}/{}", page.saturating_add(1), pages.max(1));
        let page_width = width(&page_text) + self.px(10);
        let nav = 2 * line + page_width;
        let header = (width(spelling) + nav + self.px(28)).max(self.px(220));
        let words: Vec<_> = candidates
            .iter()
            .take(5)
            .enumerate()
            .map(|(i, word)| {
                let text = format!("{}  {word}", i + 1);
                let w = (width(&text) + self.px(20)).min(limit);
                (text, w)
            })
            .collect();
        unsafe {
            SelectObject(dc, old);
            DeleteDC(dc);
        }

        let mut x = pad;
        let mut y = pad + line + self.px(7);
        let mut content = header.min(limit);
        // Wrap whole candidates instead of splitting a word at the monitor edge.
        for (i, (text, w)) in words.iter().enumerate() {
            if x > pad && x + w > limit + pad {
                x = pad;
                y += line + self.px(2);
            }
            let color = if selected == i {
                Tone::Selected
            } else {
                Tone::Text
            };
            self.label(rect(x, y, *w, line), text, color, Some(Action::Select(i)));
            content = content.max(x + w - pad);
            x += w + self.px(3);
        }
        if words.is_empty() {
            self.label(
                rect(pad, y, content, line),
                "暂无候选",
                Tone::Secondary,
                None,
            );
        }
        let left = pad + content - nav;
        self.label(
            rect(pad * 2, pad, (left - pad * 2).max(0), line),
            spelling,
            Tone::Spelling,
            None,
        );
        for (x, icon, action) in [
            (left, "‹", (page > 0).then_some(Action::Prev)),
            (
                left + line + page_width,
                "›",
                (page.saturating_add(1) < pages).then_some(Action::Next),
            ),
        ] {
            self.label(
                rect(x, pad, line, line),
                icon,
                if action.is_some() {
                    Tone::Accent
                } else {
                    Tone::Disabled
                },
                action,
            );
        }
        self.label(
            rect(left + line, pad, page_width, line),
            &page_text,
            Tone::Secondary,
            None,
        );
        self.size = SIZE {
            cx: (content + 2 * pad).min(work.right - work.left),
            cy: (y + line + pad).min(work.bottom - work.top),
        };
    }

    fn hit(&self, x: i32, y: i32) -> Option<Action> {
        self.labels.iter().find_map(|label| {
            let r = label.bounds;
            label
                .action
                .filter(|_| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y))
        })
    }

    fn paint(&self, screen: HDC) {
        // Present a whole frame in one blit when the user types rapidly.
        unsafe {
            let buffer = CreateCompatibleDC(screen);
            if buffer.is_null() {
                self.draw(screen);
                return;
            }
            let bitmap = CreateCompatibleBitmap(screen, self.size.cx, self.size.cy);
            if bitmap.is_null() {
                DeleteDC(buffer);
                self.draw(screen);
                return;
            }
            let old = SelectObject(buffer, bitmap);
            self.draw(buffer);
            if BitBlt(
                screen,
                0,
                0,
                self.size.cx,
                self.size.cy,
                buffer,
                0,
                0,
                SRCCOPY,
            ) == 0
            {
                self.draw(screen);
            }
            SelectObject(buffer, old);
            DeleteObject(bitmap);
            DeleteDC(buffer);
        }
    }

    fn draw(&self, dc: HDC) {
        let bounds = rect(0, 0, self.size.cx, self.size.cy);
        let color = |rgb: u32| rgb.swap_bytes() >> 8; // COLORREF is 0x00BBGGRR.
        unsafe {
            let saved = SaveDC(dc);
            let brush = GetStockObject(DC_BRUSH);
            SelectObject(dc, brush);
            SelectObject(dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(dc, color(self.palette.surface));
            FillRect(dc, &bounds, brush);
            SetDCBrushColor(dc, color(self.palette.separator));
            let divider = rect(
                self.px(12),
                self.px(43),
                self.size.cx - self.px(24),
                self.px(1),
            );
            FillRect(dc, &divider, brush);
            SetBkMode(dc, TRANSPARENT as i32);
            SelectObject(dc, self.font);
            for label in &self.labels {
                let mut bounds = label.bounds;
                if label.tone == Tone::Selected {
                    SetDCBrushColor(dc, color(self.palette.selection));
                    let diameter = self.px(14);
                    RoundRect(
                        dc,
                        bounds.left,
                        bounds.top,
                        bounds.right,
                        bounds.bottom,
                        diameter,
                        diameter,
                    );
                }
                let align = if label.tone == Tone::Spelling {
                    DT_LEFT
                } else {
                    DT_CENTER
                };
                SetTextColor(dc, color(self.palette.color(label.tone)));
                DrawTextW(
                    dc,
                    label.text.as_ptr(),
                    label.text.len() as i32,
                    &mut bounds,
                    DT_NOPREFIX | DT_END_ELLIPSIS | DT_SINGLELINE | DT_VCENTER | align,
                );
            }
            RestoreDC(dc, saved);
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // A callback can synchronously replace the frame, hide the popup, or
    // deactivate the service. Release all table/RefCell borrows before dispatch.
    let result = catch_unwind(AssertUnwindSafe(|| {
        if msg == WM_MOUSEACTIVATE {
            return Some(MA_NOACTIVATE as LRESULT);
        }
        if msg == WM_ERASEBKGND {
            return Some(1);
        }
        if msg == WM_NCDESTROY {
            if let Some(window) = WINDOWS.with_borrow_mut(|map| map.remove(&hwnd))?.upgrade() {
                window.hwnd.set(null_mut());
                window.frame.take();
            }
            return None;
        }
        if !matches!(msg, WM_PAINT | WM_LBUTTONUP | WM_TIMER) {
            return None;
        }
        let window = WINDOWS.with_borrow(|map| map.get(&hwnd)?.upgrade())?;
        let frame = window.frame.borrow().clone()?;
        if msg == WM_TIMER {
            if wp == FOCUS_TIMER {
                (frame.callback)(Action::CheckFocus);
            }
        } else if msg == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(hwnd, &mut ps) };
            if !dc.is_null() {
                frame.paint(dc);
            }
            unsafe {
                EndPaint(hwnd, &ps);
            }
        } else {
            let x = lp as i16 as i32;
            let y = (lp >> 16) as i16 as i32;
            if let Some(action) = frame.hit(x, y) {
                (frame.callback)(action);
            }
        }
        Some(0)
    }));
    match result {
        Ok(Some(value)) => value,
        Ok(None) => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_stays_on_the_caret_monitor_and_flips_above_the_taskbar() {
        let work = rect(-1600, -120, 1600, 1000);
        let size = SIZE { cx: 300, cy: 80 };
        assert_eq!(place(rect(-20, 820, 1, 18), work, size, 5), (-300, 735));
        assert_eq!(place(rect(-1700, 0, 1, 18), work, size, 5), (-1600, 23));
        assert_eq!(place(rect(-800, -200, 1, 18), work, size, 5), (-800, -120));
    }

    #[test]
    fn both_palettes_paint_the_selected_button_and_surface() {
        for dark in [false, true] {
            let mut frame = Frame::new(96, Box::new(|_| {}));
            frame.palette = Palette::resolve("system", || dark);
            frame.layout(
                rect(0, 0, 800, 600),
                "ni",
                &["你".into(), "拟".into()],
                0,
                2,
                0,
            );
            unsafe {
                let screen = GetDC(null_mut());
                let buffer = CreateCompatibleDC(screen);
                let bitmap = CreateCompatibleBitmap(screen, frame.size.cx, frame.size.cy);
                let old = SelectObject(buffer, bitmap);
                frame.paint(buffer);
                let button = frame.labels[0].bounds;
                let fill = GetPixel(buffer, button.left + 4, (button.top + button.bottom) / 2);
                let surface = GetPixel(buffer, frame.size.cx / 2, 2);
                SelectObject(buffer, old);
                DeleteObject(bitmap);
                DeleteDC(buffer);
                ReleaseDC(null_mut(), screen);
                assert_eq!(fill, frame.palette.selection.swap_bytes() >> 8);
                assert_eq!(surface, frame.palette.surface.swap_bytes() >> 8);
            }
        }
    }

    #[test]
    fn buttons_follow_the_painted_layout_at_two_dpi_scales() {
        for dpi in [96, 192] {
            let mut frame = Frame::new(dpi, Box::new(|_| {}));
            let words = ["你", "呢", "拟", "泥", "逆"].map(String::from);
            frame.layout(rect(0, 0, 480, 680), "ni", &words, 0, 2, 1);
            let actions: Vec<_> = frame
                .labels
                .iter()
                .filter_map(|l| {
                    let r = l.bounds;
                    assert!(r.left >= 0 && r.right <= frame.size.cx && r.bottom <= frame.size.cy);
                    frame.hit((r.left + r.right) / 2, (r.top + r.bottom) / 2)
                })
                .collect();
            assert_eq!(
                actions,
                [
                    Action::Select(0),
                    Action::Select(1),
                    Action::Select(2),
                    Action::Select(3),
                    Action::Select(4),
                    Action::Next
                ]
            );
            assert_eq!(frame.hit(0, 0), None);
        }
    }
}
