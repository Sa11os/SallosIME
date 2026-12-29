mod appearance;
mod components;
mod smoke;
mod software;
mod theme;
mod typing;

use components::{app_icon, column, icon, row, title};
use gpui::{
    Context, Div, FocusHandle, FontWeight, KeyDownEvent, ScrollHandle, Window, div, prelude::*, px,
    rgb,
};
use sallos_ime_core::session::Session;
use software::Updates;
use theme::{Appearance, Palette, local_dir};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Typing,
    Appearance,
    Updates,
}

pub(crate) struct Desktop {
    focus: FocusHandle,
    session: Session,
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
                app.session = Session::default();
                cx.notify();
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
            self.session = Session::default();
        }
        self.page = page;
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let modifiers = key.modifiers;
        if modifiers.alt || modifiers.platform || modifiers.function {
            return;
        }
        if modifiers.control {
            match key.key.as_str() {
                "1" => self.navigate(Page::Typing, cx),
                "2" => self.navigate(Page::Appearance, cx),
                "3" => self.navigate(Page::Updates, cx),
                _ => return,
            }
        } else if self.page != Page::Typing {
            match key.key.as_str() {
                "escape" => self.navigate(Page::Typing, cx),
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

    fn sidebar(&self, p: Palette, compact: bool, cx: &Context<Self>) -> Div {
        let entries = [
            (Page::Typing, "拼音试打", "\u{e765}", 0x147af3),
            (Page::Appearance, "外观", "\u{e790}", 0x8458e4),
            (Page::Updates, "软件更新", "\u{e895}", 0x697788),
        ];
        column()
            .w(px(if compact { 170. } else { 198. }))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(p.sidebar))
            .border_r_1()
            .border_color(rgb(p.line))
            .px_3()
            .pt_6()
            .pb_4()
            .gap_1()
            .child(
                row()
                    .gap_2()
                    .px_1()
                    .mb_5()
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
                        .h(px(40.))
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
                        .on_click(cx.listener(move |app, _, _, cx| app.navigate(page, cx)))
                },
            ))
            .child(div().flex_1())
            .child(
                column()
                    .px_2()
                    .gap_1()
                    .text_color(rgb(p.secondary))
                    .child(
                        row()
                            .text_size(px(12.))
                            .child(icon("\u{e72e}", 12.))
                            .child("本地拼音词库"),
                    )
                    .child(
                        div()
                            .id("version")
                            .text_size(px(12.))
                            .cursor_pointer()
                            .hover(|el| el.text_color(rgb(p.accent)))
                            .child(format!("SallosIME  v{}", env!("CARGO_PKG_VERSION")))
                            .on_click(cx.listener(|app, _, _, cx| app.navigate(Page::Updates, cx))),
                    ),
            )
    }
}

impl Render for Desktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.appearance.palette(window.appearance());
        let size = window.viewport_size();
        let compact = size.width < px(800.) || size.height < px(535.);
        let body = match self.page {
            Page::Typing => self.typing_panel(p, compact, cx),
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
            .child(self.sidebar(p, compact, cx))
            .child(
                column()
                    .flex_1()
                    .min_h_0()
                    .h_full()
                    .items_center()
                    .p(px(if compact { 20. } else { 30. }))
                    .child(body.w_full().max_w(px(900.))),
            )
    }
}
