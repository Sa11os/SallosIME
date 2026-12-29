use super::{
    Desktop, Page, column, icon, local_dir, row,
    theme::{Appearance, DARK, LIGHT, Palette},
    title,
};
use gpui::{
    Context, Div, FontWeight, WindowAppearance, div, linear_color_stop, linear_gradient,
    prelude::*, px, rgb,
};
use sallos_ime_core::session::{Action, Session};

// Each swatch is drawn in logical units, so it remains crisp at every display scale.
fn swatch(mode: Appearance, compact: bool) -> Div {
    let (left, right, sky, horizon) = match mode {
        Appearance::Light => (LIGHT, LIGHT, 0x77c2ff, 0xbfcaff),
        Appearance::Dark => (DARK, DARK, 0x384c93, 0x342863),
        Appearance::System => (LIGHT, DARK, 0x82caff, 0x44338c),
    };
    let demo = row()
        .gap_0()
        .h(px(if compact { 57. } else { 72. }))
        .w_full()
        .overflow_hidden()
        .rounded(px(7.))
        .shadow_md()
        .child(
            column()
                .w(px(32.))
                .h_full()
                .bg(rgb(left.sidebar))
                .gap_1()
                .p_1()
                .child(
                    row().gap(px(2.)).py_1().justify_center().children(
                        [0xff6058, 0xffbe2f, 0x28c840]
                            .map(|color| div().size(px(4.)).rounded_full().bg(rgb(color))),
                    ),
                )
                .child(div().h(px(8.)).rounded_sm().bg(rgb(left.selected)))
                .child(div().h(px(4.)).mx_1().rounded_sm().bg(rgb(left.line))),
        )
        .child(
            column()
                .h_full()
                .flex_1()
                .bg(rgb(right.surface))
                .p_2()
                .gap_1()
                .child(
                    div()
                        .w(px(26.))
                        .h(px(5.))
                        .rounded_sm()
                        .bg(rgb(right.secondary)),
                )
                .child(div().h(px(4.)).rounded_sm().bg(rgb(right.line)))
                .child(div().mr_2().h(px(4.)).rounded_sm().bg(rgb(right.line)))
                .child(
                    div()
                        .mt_auto()
                        .ml_auto()
                        .w(px(24.))
                        .h(px(8.))
                        .rounded_sm()
                        .bg(rgb(right.selected)),
                ),
        );
    row()
        .px(px(if compact { 13. } else { 19. }))
        .h(px(if compact { 84. } else { 108. }))
        .rounded(px(10.))
        .bg(linear_gradient(
            135.,
            linear_color_stop(rgb(sky), 0.),
            linear_color_stop(rgb(horizon), 1.),
        ))
        .child(demo)
}

impl Desktop {
    pub(super) fn set_appearance(&mut self, value: Appearance, cx: &mut Context<Self>) {
        self.appearance = value;
        self.appearance_error = if self.layout_probe.is_some() {
            None
        } else {
            local_dir()
                .and_then(|dir| value.save(&dir))
                .err()
                .map(|err| format!("外观暂时仅在当前窗口生效。保存失败 · {err}"))
        };
        cx.notify();
    }

    pub(super) fn appearance_panel(
        &self,
        p: Palette,
        compact: bool,
        system: WindowAppearance,
        cx: &Context<Self>,
    ) -> Div {
        let reference = if self.session.pending() && !self.session.input.candidates().is_empty() {
            self.session.clone()
        } else {
            let mut sample = Session::default();
            for ch in "shijie".chars() {
                sample.apply(Action::Type(ch));
            }
            sample
        };
        let choices = row().gap_3().children(Appearance::OPTIONS.map(|mode| {
            let selected = self.appearance == mode;
            column()
                .id(mode.key())
                .flex_1()
                .gap_2()
                .cursor_pointer()
                .active(|el| el.opacity(0.78))
                .child(
                    column()
                        .p(px(3.))
                        .border_2()
                        .rounded(px(15.))
                        .border_color(rgb(if selected { p.selected } else { p.canvas }))
                        .when(!selected, |el| el.hover(|el| el.border_color(rgb(p.line))))
                        .child(swatch(mode, compact)),
                )
                .child(
                    row()
                        .gap_1()
                        .justify_center()
                        .child(
                            row()
                                .justify_center()
                                .size(px(15.))
                                .rounded_full()
                                .when(selected, |el| {
                                    el.bg(rgb(p.selected))
                                        .text_color(rgb(0xffffff))
                                        .child(icon("\u{e73e}", 10.))
                                })
                                .when(!selected, |el| el.border_1().border_color(rgb(p.secondary))),
                        )
                        .child(div().text_size(px(13.)).child(mode.label())),
                )
                .on_click(cx.listener(move |app, _, _, cx| app.set_appearance(mode, cx)))
        }));
        let current = if matches!(
            system,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ) {
            "夜间"
        } else {
            "日间"
        };
        let description = if self.appearance == Appearance::System {
            format!("随 Windows 应用模式切换，当前为{current}。")
        } else {
            "窗口与系统输入法的候选框共用这项设置。".into()
        };
        let preview = p
            .group()
            .px_4()
            .py_3()
            .gap_2()
            .child(
                div()
                    .text_size(px(18.))
                    .text_color(rgb(p.accent))
                    .truncate()
                    .font_family("Segoe UI")
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(reference.input.spelling().to_owned()),
            )
            .child(
                row()
                    .gap_1()
                    .children(reference.input.candidates().iter().enumerate().map(
                        |(index, word)| {
                            let selected = index == reference.selected;
                            row()
                                .px_2()
                                .h(px(32.))
                                .gap_1()
                                .min_w_0()
                                .rounded(px(7.))
                                .when(selected, |el| {
                                    el.bg(rgb(p.selected)).text_color(rgb(0xffffff))
                                })
                                .child(div().text_size(px(12.)).child((index + 1).to_string()))
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .min_w_0()
                                        .truncate()
                                        .child(word.clone()),
                                )
                        },
                    )),
            );
        column().h_full().gap_4().child(title("外观")).child(
            column()
                .id("appearance-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    column()
                        .flex_shrink_0()
                        .gap_3()
                        .child(choices)
                        .child(p.detail(description))
                        .when_some(self.appearance_error.as_ref(), |el, err| {
                            el.child(p.detail(err.clone()))
                        })
                        .child(
                            row()
                                .mt_2()
                                .justify_between()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child("候选预览"))
                                .child(
                                    p.button("back-to-typing", "返回试打")
                                        .text_color(rgb(p.accent))
                                        .on_click(cx.listener(|app, _, _, cx| {
                                            app.navigate(Page::Typing, cx)
                                        })),
                                ),
                        )
                        .child(preview)
                        .child(p.detail(
                            "旧配色仍在显示时，可到「软件更新」查看哪些应用占用了输入组件。",
                        )),
                ),
        )
    }
}
