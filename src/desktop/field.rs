//! Single-line GPUI editor. Platform ranges are in UTF-16, internal offsets
//! are always UTF-8 character boundaries. Clipboard access requires Ctrl+V/C/X.
use gpui::{
    Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, FocusHandle,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ShapedLine, TextRun,
    UTF16Selection, Window, canvas, div, fill, point, prelude::*, px, rgba, size,
};
use std::ops::Range;

pub(super) struct Field {
    pub text: String,
    pub focus: FocusHandle,
    hint: &'static str,
    anchor: usize,
    caret: usize,
    mark: Option<Preedit>,
    layout: Option<(Pixels, ShapedLine)>,
    drag: bool,
    kind: FieldKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldKind {
    Plain,
    ApiKey,
    Password,
}

// Only the unconfirmed composition is temporary. If it replaced a selection,
// cancellation must put the selected characters back.
struct Preedit {
    range: Range<usize>,
    replaced: String,
    reversed: bool,
}

fn bytes(s: &str, units: usize) -> usize {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        n += c.len_utf16();
        if n > units {
            return i;
        }
    }
    s.len()
}

impl Field {
    pub fn new(hint: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        cx.on_blur(&focus, window, |field, _, cx| {
            field.drag = false;
            // On Windows GPUI skips keydown dispatch while a mark is present.
            if field.cancel_preedit() {
                cx.notify();
            }
        })
        .detach();
        Self {
            text: String::new(),
            hint,
            focus,
            anchor: 0,
            caret: 0,
            mark: None,
            layout: None,
            drag: false,
            kind: FieldKind::Plain,
        }
    }
    pub fn password(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            kind: FieldKind::ApiKey,
            ..Self::new("API Key，留空沿用已保存的密钥", window, cx)
        }
    }
    pub fn account_password(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            kind: FieldKind::Password,
            ..Self::new("12–256 字节，建议使用独立的长密码", window, cx)
        }
    }
    pub fn set(&mut self, value: String, cx: &mut Context<Self>) {
        self.text = value;
        self.caret = self.text.len();
        self.anchor = self.caret;
        self.mark = None;
        self.drag = false;
        self.layout = None;
        cx.notify();
    }
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    fn utf16(&self, r: Range<usize>) -> Range<usize> {
        self.text[..r.start].encode_utf16().count()..self.text[..r.end].encode_utf16().count()
    }
    fn range(&self, r: Range<usize>) -> Range<usize> {
        let start = bytes(&self.text, r.start);
        start..bytes(&self.text, r.end).max(start)
    }
    fn replacement_range(&self, requested: Option<Range<usize>>) -> Range<usize> {
        requested
            .map(|r| self.range(r))
            .or_else(|| self.mark.as_ref().map(|m| m.range.clone()))
            .unwrap_or_else(|| self.selection())
    }
    fn cancel_preedit(&mut self) -> bool {
        let Some(mark) = self.mark.take() else {
            return false;
        };
        self.anchor = mark.range.start;
        self.caret = self.anchor + mark.replaced.len();
        if mark.reversed {
            std::mem::swap(&mut self.anchor, &mut self.caret);
        }
        self.text.replace_range(mark.range, &mark.replaced);
        self.layout = None;
        true
    }
    fn replace(&mut self, requested: Option<Range<usize>>, text: &str) {
        let r = self.replacement_range(requested);
        self.mark = None;
        self.insert(r, text);
    }
    fn insert(&mut self, r: Range<usize>, text: &str) -> Range<usize> {
        let available = (if self.kind == FieldKind::Plain {
            256usize
        } else {
            2048usize
        })
        .saturating_sub(self.text.chars().count() - self.text[r.clone()].chars().count());
        let insert: String = text
            .chars()
            .filter(|c| !c.is_control() && (self.kind != FieldKind::ApiKey || c.is_ascii_graphic()))
            .take(available)
            .collect();
        self.text.replace_range(r.clone(), &insert);
        self.caret = r.start + insert.len();
        self.anchor = self.caret;
        self.layout = None;
        r.start..self.caret
    }
    // A masked line has one ASCII glyph per UTF-16 code unit. Keep hit testing,
    // selections and marked text on valid UTF-8 boundaries for Unicode passwords.
    fn display_range(&self, r: Range<usize>) -> Range<usize> {
        if self.kind == FieldKind::Plain {
            r
        } else {
            self.utf16(r)
        }
    }
    fn hit(&self, x: Pixels) -> usize {
        self.layout
            .as_ref()
            .map(|(left, line)| {
                let i = line.closest_index_for_x(x - *left);
                if self.kind == FieldKind::Plain {
                    self.text.floor_char_boundary(i.min(self.text.len()))
                } else {
                    bytes(&self.text, i)
                }
            })
            .unwrap_or(self.text.len())
    }
    pub(super) fn mouse_down(
        &mut self,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus);
        window.prevent_default();
        self.drag = true;
        self.caret = self.hit(e.position.x);
        if !e.modifiers.shift {
            self.anchor = self.caret;
        }
        if e.click_count >= 2 {
            self.anchor = 0;
            self.caret = self.text.len();
        }
        cx.notify();
    }
    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let key = k.key.as_str();
        let r = self.selection();
        if k.modifiers.alt || k.modifiers.platform {
            return;
        }
        if k.modifiers.control {
            match key {
                "a" => {
                    self.anchor = 0;
                    self.caret = self.text.len();
                }
                "v" => {
                    if let Some(raw) = cx.read_from_clipboard().and_then(|i| i.text()) {
                        self.replace(None, &raw);
                    }
                }
                "x" | "c" if self.kind == FieldKind::Plain && !r.is_empty() => {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.text[r].into()));
                    if key == "x" {
                        self.replace(None, "");
                    }
                }
                _ => return,
            }
        } else {
            let prev = self.text[..self.caret]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i);
            let next = self.caret
                + self.text[self.caret..]
                    .chars()
                    .next()
                    .map_or(0, char::len_utf8);
            match key {
                "backspace" | "delete" => {
                    if r.is_empty() {
                        self.anchor = if key == "delete" { next } else { prev };
                    }
                    self.replace(None, "");
                }
                "left" | "right" | "home" | "end" => {
                    self.caret = match key {
                        "home" => 0,
                        "end" => self.text.len(),
                        "left" if !r.is_empty() && !k.modifiers.shift => r.start,
                        "right" if !r.is_empty() && !k.modifiers.shift => r.end,
                        "left" => prev,
                        _ => next,
                    };
                    if !k.modifiers.shift {
                        self.anchor = self.caret
                    }
                    self.mark = None;
                }
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = self.range(r);
        *actual = Some(self.utf16(r.clone()));
        Some(if self.kind != FieldKind::Plain {
            "*".repeat(self.text[r].encode_utf16().count())
        } else {
            self.text[r].into()
        })
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.utf16(self.selection()),
            reversed: self.anchor > self.caret,
        })
    }
    fn marked_text_range(
        &self,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        // The last frame's input handler can remain installed until the next draw.
        if !self.focus.is_focused(window) {
            return None;
        }
        self.mark.as_ref().map(|m| self.utf16(m.range.clone()))
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.mark = None;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.focus.is_focused(window) {
            return;
        }
        // Windows can report an empty IME result even after focus has moved.
        // Without an explicit range it only cancels an existing composition.
        if r.is_none() && s.is_empty() {
            self.cancel_preedit();
        } else {
            self.replace(r, s);
        }
        cx.notify();
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        selection: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.focus.is_focused(window) {
            return;
        }
        let range = self.replacement_range(r);
        let mut mark = self
            .mark
            .take()
            .filter(|m| m.range == range)
            .unwrap_or_else(|| Preedit {
                range: range.clone(),
                replaced: self.text[range.clone()].to_owned(),
                reversed: self.anchor > self.caret,
            });
        let new = self.insert(range, s);
        mark.range = new.clone();
        self.mark = Some(mark);
        if new.is_empty() {
            self.cancel_preedit();
        } else if let Some(sel) = selection {
            let part = &self.text[new.clone()];
            self.anchor = new.start + bytes(part, sel.start);
            self.caret = new.start + bytes(part, sel.end);
        }
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        b: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (left, line) = self.layout.as_ref()?;
        let r = self.display_range(self.range(r));
        Some(Bounds::from_corners(
            point(*left + line.x_for_index(r.start), b.top()),
            point(*left + line.x_for_index(r.end), b.bottom()),
        ))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.text[..self.hit(p.x)].encode_utf16().count())
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let handle = cx.entity();
        let active = self.focus.is_focused(window);
        let focus = self.focus.clone();
        let text = if self.kind != FieldKind::Plain {
            "*".repeat(self.text.encode_utf16().count())
        } else {
            self.text.clone()
        };
        let display = if text.is_empty() {
            self.hint.into()
        } else {
            text.clone()
        };
        let range = self.display_range(self.selection());
        let caret = if self.caret >= self.anchor {
            range.end
        } else {
            range.start
        };
        let mark = self
            .mark
            .as_ref()
            .map(|m| self.display_range(m.range.clone()));
        div()
            .size_full()
            .overflow_hidden()
            .cursor_text()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|me, _, _, _| me.drag = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|me, _, _, _| me.drag = false),
            )
            .on_mouse_move(cx.listener(|me, e: &MouseMoveEvent, _, cx| {
                if me.drag && e.pressed_button == Some(MouseButton::Left) {
                    me.caret = me.hit(e.position.x);
                    cx.notify();
                } else {
                    me.drag = false
                }
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, cx| {
                        let style = w.text_style();
                        let color = if text.is_empty() {
                            rgba(0x828999ff).into()
                        } else {
                            style.color
                        };
                        let run = TextRun {
                            len: display.len(),
                            font: style.font(),
                            color,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let line =
                            w.text_system()
                                .shape_line(display.into(), px(14.), &[run], None);
                        let offset = (line.x_for_index(caret) - b.size.width + px(3.)).max(px(0.));
                        let x = b.left() - offset;
                        let y = b.top() + (b.size.height - px(22.)) / 2.;
                        if active {
                            w.handle_input(&focus, ElementInputHandler::new(b, handle.clone()), cx);
                            if !range.is_empty() {
                                w.paint_quad(fill(
                                    Bounds::from_corners(
                                        point(x + line.x_for_index(range.start), y),
                                        point(x + line.x_for_index(range.end), y + px(22.)),
                                    ),
                                    rgba(0x2288ff55),
                                ));
                            }
                            if let Some(r) = mark {
                                w.paint_quad(fill(
                                    Bounds::from_corners(
                                        point(x + line.x_for_index(r.start), y + px(21.)),
                                        point(x + line.x_for_index(r.end), y + px(22.)),
                                    ),
                                    rgba(0x238affff),
                                ));
                            }
                            if range.is_empty() {
                                w.paint_quad(fill(
                                    Bounds::new(
                                        point(x + line.x_for_index(caret), y + px(1.)),
                                        size(px(1.5), px(20.)),
                                    ),
                                    rgba(0x238affff),
                                ));
                            }
                        }
                        let _ = line.paint(point(x, y), px(22.), w, cx);
                        handle.update(cx, |field, _| field.layout = Some((x, line)));
                    },
                )
                .size_full(),
            )
    }
}

#[test]
fn utf16_ranges_never_split_a_surrogate_pair() {
    let text = "词𠀀a";
    assert_eq!(
        [0, 1, 2, 3, 4, 5].map(|n| bytes(text, n)),
        [0, 3, 3, 7, 8, 8]
    );
}
