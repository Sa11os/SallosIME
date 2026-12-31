mod appearance;
mod candidates;
mod field;
mod manage;
#[cfg(debug_assertions)]
pub(crate) use manage::check_backup;
mod components;
mod panels;
mod review;
mod smoke;
mod software;
mod sync;
mod theme;
mod typing;
mod word_filter;

use components::{app_icon, column, icon, row, title};
use gpui::{
    Context, Div, FocusHandle, FontWeight, KeyDownEvent, ScrollHandle, Window, div, prelude::*, px,
    rgb,
};
use sallos_ime_core::session::{Action, Session};
use software::Updates;
use theme::{Appearance, Palette, local_dir};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Typing,
    Memory,
    Dictionaries,
    Statistics,
    Review,
    Sync,
    Settings,
    Appearance,
    Updates,
}

fn fullscreen_shortcut(key: &gpui::Keystroke, fullscreen: bool, editing: bool) -> bool {
    !key.modifiers.modified()
        && (key.key == "f11" || (key.key == "escape" && fullscreen && !editing))
}

pub(crate) struct Desktop {
    focus: FocusHandle,
    session: Session,
    candidate_press: Option<Action>,
    manage: manage::Manage,
    review: review::Review,
    sync: sync::Account,
    text: String,
    scroll: ScrollHandle,
    page: Page,
    appearance: Appearance,
    appearance_error: Option<String>,
    layout_probe: Option<smoke::Layout>,
    updates: Updates,
}

impl Desktop {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>, smoke_mode: bool) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        cx.observe_window_activation(window, |app, window, cx| {
            if !window.is_window_active() && app.session.pending() {
                app.candidate_press = None;
                app.session = Session::default();
                cx.notify();
            } else if window.is_window_active() {
                app.refresh(cx);
            }
        })
        .detach();
        cx.observe_window_appearance(window, |app, _, cx| {
            if app.appearance == Appearance::System {
                cx.notify();
            }
        })
        .detach();
        let appearance = if smoke_mode {
            Appearance::System
        } else {
            local_dir()
                .map(|dir| Appearance::load(&dir))
                .unwrap_or_default()
        };
        Self {
            focus,
            session: Session::default(),
            candidate_press: None,
            manage: manage::Manage::new(window, cx, smoke_mode),
            review: review::Review::new(window, cx),
            sync: sync::Account::new(window, cx),
            text: String::new(),
            scroll: ScrollHandle::new(),
            page: Page::Typing,
            appearance,
            appearance_error: None,
            layout_probe: smoke_mode.then(smoke::Layout::default),
            updates: Updates::default(),
        }
    }

    fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page == Page::Typing && page != Page::Typing {
            self.candidate_press = None;
            self.session = Session::default();
        }
        if self.page == Page::Sync && page != Page::Sync {
            self.sync.close(cx);
        }
        self.manage.page = 0;
        self.manage.scroll.set_offset(gpui::Point::default());
        self.manage.pending = None;
        self.manage.classifying = None;
        self.manage.notice.clear();
        self.page = page;
        if page == Page::Review {
            self.open_review(cx);
        }
        if page == Page::Sync {
            self.open_sync(cx);
        }
        self.refresh(cx);
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let modifiers = key.modifiers;
        if modifiers.alt || modifiers.platform || modifiers.function {
            return;
        }
        if event.is_held && matches!(key.key.as_str(), "f11" | "escape") {
            return;
        }
        if modifiers.control {
            match key.key.as_str() {
                "1" => self.navigate(Page::Typing, cx),
                "2" => self.navigate(Page::Appearance, cx),
                "3" => self.navigate(Page::Updates, cx),
                "4" => self.navigate(Page::Memory, cx),
                "5" => self.navigate(Page::Dictionaries, cx),
                "6" => self.navigate(Page::Statistics, cx),
                "7" => self.navigate(Page::Settings, cx),
                "8" => self.navigate(Page::Review, cx),
                "9" => self.navigate(Page::Sync, cx),
                _ => return,
            }
            w.focus(&self.focus);
        } else if key.key == "escape"
            && (self.manage.classifying.take().is_some()
                || (self.page == Page::Sync && self.sync.cancel_confirmation()))
        {
            // Dismiss transient controls before leaving fullscreen or navigating.
        } else if fullscreen_shortcut(
            key,
            w.is_fullscreen(),
            self.session.pending() || self.manage.pending.is_some() || !self.focus.is_focused(w),
        ) {
            w.toggle_fullscreen();
        } else if self.page != Page::Typing {
            match key.key.as_str() {
                "escape" => {
                    if self.manage.pending.take().is_none() && self.focus.is_focused(w) {
                        self.navigate(Page::Typing, cx);
                    }
                    w.focus(&self.focus);
                }
                "home" | "end" | "pageup" | "pagedown"
                    if self.focus.is_focused(w)
                        && matches!(
                            self.page,
                            Page::Memory
                                | Page::Dictionaries
                                | Page::Statistics
                                | Page::Settings
                                | Page::Review
                                | Page::Sync
                        ) =>
                {
                    let scroll = &self.manage.scroll;
                    let mut offset = scroll.offset();
                    match key.key.as_str() {
                        "end" => scroll.scroll_to_bottom(),
                        "home" => scroll.set_offset(gpui::Point::default()),
                        k => {
                            let delta = scroll.bounds().size.height * 0.8;
                            offset.y = if k == "pageup" {
                                (offset.y + delta).min(px(0.))
                            } else {
                                offset.y - delta
                            };
                            scroll.set_offset(offset);
                        }
                    }
                }
                "tab" if matches!(self.page, Page::Memory | Page::Dictionaries | Page::Review) => {
                    self.tab_field(w, cx)
                }
                "tab" | "enter" if self.page == Page::Sync && !event.is_held => {
                    self.sync_key(key.key == "enter", modifiers.shift, w, cx);
                }
                "enter"
                    if self.page == Page::Memory
                        && self.manage.word.read(cx).focus.is_focused(w)
                        && !self.manage.word.read(cx).text.trim().is_empty()
                        && self.manage.spelling.read(cx).text.trim().is_empty() =>
                {
                    w.focus(&self.manage.spelling.read(cx).focus);
                }
                "enter"
                    if self.page == Page::Memory
                        && (self.manage.word.read(cx).focus.is_focused(w)
                            || self.manage.spelling.read(cx).focus.is_focused(w)) =>
                {
                    if !event.is_held {
                        self.add_word(cx);
                    }
                }
                "left" | "right" if self.page == Page::Appearance => {
                    let modes = Appearance::OPTIONS;
                    let pos = modes.iter().position(|m| *m == self.appearance).unwrap();
                    let delta = if key.key == "left" {
                        modes.len() - 1
                    } else {
                        1
                    };
                    self.set_appearance(modes[(pos + delta) % modes.len()], cx);
                }
                _ => return,
            }
        } else if !self.typing_key(key) {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn sidebar(&self, p: Palette, compact: bool, fullscreen: bool, cx: &Context<Self>) -> Div {
        let entries = [
            (Page::Typing, "拼音试打", "\u{e765}", 0x147af3),
            (Page::Memory, "姓名与记忆", "\u{e77b}", 0x5969dc),
            (Page::Dictionaries, "词库管理", "\u{e8f1}", 0x168a79),
            (Page::Statistics, "输入统计", "\u{e9d9}", 0xc77721),
            (Page::Review, "AI 整理", "\u{e945}", 0x7062cd),
            (Page::Sync, "账户同步", "\u{e895}", 0x00869e),
            (Page::Settings, "输入设置", "\u{e713}", 0x62758e),
            (Page::Appearance, "外观", "\u{e790}", 0x8458e4),
            (Page::Updates, "软件更新", "\u{e896}", 0x697788),
        ];
        column()
            .w(px(if compact { 170. } else { 198. }))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(p.sidebar))
            .border_r_1()
            .border_color(rgb(p.line))
            .px_3()
            .pt(px(if compact { 14. } else { 20. }))
            .pb(px(if compact { 12. } else { 16. }))
            .gap(px(if compact { 2. } else { 3. }))
            .child(
                row()
                    .gap_2()
                    .px_1()
                    .mb(px(if compact { 8. } else { 14. }))
                    .child(app_icon(if compact { 31. } else { 38. }))
                    .child(
                        column()
                            .child(
                                div()
                                    .text_size(px(if compact { 13. } else { 15. }))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Sallos的输入法"),
                            )
                            .child(
                                p.detail("SallosIME")
                                    .font_family("Segoe UI")
                                    .text_size(px(12.)),
                            ),
                    ),
            )
            .children(entries.into_iter().enumerate().map(
                |(index, (page, label, glyph, color))| {
                    let current = self.page == page;
                    row()
                        .id(("nav", index))
                        .h(px(if compact { 32. } else { 40. }))
                        .px_2()
                        .rounded(px(9.))
                        .cursor_pointer()
                        .active(|el| el.opacity(0.72))
                        .when(current, |el| {
                            el.bg(rgb(p.tint))
                                .text_color(rgb(p.accent))
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(!current, |el| el.hover(|style| style.bg(rgb(p.hover))))
                        .child(
                            row()
                                .justify_center()
                                .size(px(24.))
                                .rounded(px(6.))
                                .bg(rgb(color))
                                .text_color(rgb(0xffffff))
                                .child(icon(glyph, 15.)),
                        )
                        .child(label)
                        .when(
                            page == Page::Updates && self.updates.release.is_some(),
                            |el| {
                                el.child(
                                    div()
                                        .ml_auto()
                                        .size(px(8.))
                                        .rounded_full()
                                        .bg(rgb(0xff453a)),
                                )
                            },
                        )
                        .on_click(cx.listener(move |app, _, w, cx| {
                            w.focus(&app.focus);
                            app.navigate(page, cx)
                        }))
                },
            ))
            .child(div().flex_1())
            .child(
                row()
                    .id("toggle-fullscreen")
                    .h(px(if compact { 28. } else { 34. }))
                    .px_2()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .hover(|el| el.bg(rgb(p.hover)))
                    .active(|el| el.opacity(0.72))
                    .child(icon(if fullscreen { "\u{e73f}" } else { "\u{e740}" }, 15.))
                    .child(if fullscreen { "退出全屏" } else { "全屏" })
                    .child(
                        div()
                            .ml_auto()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(rgb(p.line))
                            .px_1()
                            .text_size(px(11.))
                            .text_color(rgb(p.secondary))
                            .child("F11"),
                    )
                    .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(|_, w, _| w.toggle_fullscreen()),
            )
            .child(
                column()
                    .px_2()
                    .gap_1()
                    .text_color(rgb(p.secondary))
                    .child(row().text_size(px(12.)).child(icon("\u{e72e}", 12.)).child(
                        if self.manage.data.profile.preferences.private {
                            "隐私模式"
                        } else if self.manage.connected {
                            "本地服务已连接"
                        } else {
                            "内置词库试打"
                        },
                    ))
                    .child(
                        div()
                            .id("version")
                            .text_size(px(12.))
                            .cursor_pointer()
                            .hover(|el| el.text_color(rgb(p.accent)))
                            .child(format!("SallosIME  v{}", env!("CARGO_PKG_VERSION")))
                            .on_click(cx.listener(|app, _, w, cx| {
                                w.focus(&app.focus);
                                app.navigate(Page::Updates, cx)
                            })),
                    ),
            )
    }
}

impl Render for Desktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.appearance.palette(window.appearance());
        let size = window.viewport_size();
        let compact = size.width < px(800.) || size.height < px(570.);
        let max_width = match self.page {
            Page::Typing | Page::Memory | Page::Dictionaries | Page::Statistics | Page::Review => {
                1280.
            }
            _ => 900.,
        };
        let body = match self.page {
            Page::Typing => self.typing_panel(p, compact, cx),
            Page::Memory => self.memory_panel(p, cx),
            Page::Settings => self.settings_panel(p, cx),
            Page::Statistics => self.statistics_panel(p, cx),
            Page::Review => self.review_panel(p, cx),
            Page::Sync => self.sync_panel(p, cx),
            Page::Dictionaries => self.dictionaries_panel(p, cx),
            Page::Appearance => self.appearance_panel(p, compact, window.appearance(), cx),
            Page::Updates => self.update_panel(p, cx),
        };
        let body = if let Some(probe) = &self.layout_probe {
            probe.observe(body)
        } else {
            body
        };
        div()
            .size_full()
            .flex()
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .font_family("Microsoft YaHei UI")
            .text_size(px(14.))
            .text_color(rgb(p.ink))
            .bg(rgb(p.canvas))
            .child(self.sidebar(p, compact, window.is_fullscreen(), cx))
            .child(
                column()
                    .flex_1()
                    .min_h_0()
                    .h_full()
                    .items_center()
                    .p(px(if compact { 20. } else { 30. }))
                    .child(body.w_full().max_w(px(max_width))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_shortcuts_respect_editing_and_modifiers() {
        let toggle = |key: &str, fullscreen, editing| {
            fullscreen_shortcut(&gpui::Keystroke::parse(key).unwrap(), fullscreen, editing)
        };
        assert!(toggle("f11", false, true));
        assert!(toggle("f11", true, true));
        assert!(!toggle("shift-f11", false, false));
        assert!(!toggle("ctrl-f11", true, false));
        assert!(toggle("escape", true, false));
        assert!(!toggle("escape", true, true));
        assert!(!toggle("escape", false, false));
    }
}
