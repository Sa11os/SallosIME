//! The trial pad and both previews share candidate typography and numbering.
use super::{
    Desktop, Palette, column,
    panels::{section, switch},
    row,
};
use gpui::{Context, Div, FontWeight, MouseButton, Stateful, div, prelude::*, px, relative, rgb};
use sallos_ime_core::{
    CANDIDATE_FONT_SIZES, DEFAULT_CANDIDATE_FONT_SIZE, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE,
    MIN_PAGE_SIZE, session::Action,
};
use sallos_ime_server::profile::Preferences;

fn option(p: Palette, id: (&'static str, usize), label: String, active: bool) -> Stateful<Div> {
    p.button(id, label).px_2().when(active, |el| {
        el.bg(rgb(p.tint))
            .text_color(rgb(p.accent))
            .font_weight(FontWeight::SEMIBOLD)
    })
}

fn reset_display(prefs: &mut Preferences) {
    prefs.candidate_count = DEFAULT_PAGE_SIZE;
    prefs.candidate_font_size = DEFAULT_CANDIDATE_FONT_SIZE;
    prefs.show_candidate_numbers = true;
}

impl Desktop {
    pub(super) fn candidate_settings(&self, p: Palette, cx: &Context<Self>) -> Div {
        let prefs = &self.manage.data.profile.preferences;
        let count = prefs.candidate_count;
        let font = prefs.candidate_font_size;
        let numbers = prefs.show_candidate_numbers;
        let defaults = count == DEFAULT_PAGE_SIZE && font == DEFAULT_CANDIDATE_FONT_SIZE && numbers;
        let counts = row()
            .gap_1()
            .children((MIN_PAGE_SIZE..=MAX_PAGE_SIZE).map(|n| {
                option(p, ("page-size", n), n.to_string(), count == n)
                    .w(px(31.))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if count != n {
                            app.set_preference(|prefs| prefs.candidate_count = n, cx);
                        }
                    }))
            }));
        let sizes = row().gap_1().children(
            CANDIDATE_FONT_SIZES
                .into_iter()
                .zip(["小", "标准", "大", "特大"])
                .map(|(size, name)| {
                    option(
                        p,
                        ("font-size", size as usize),
                        format!("{name} {size}"),
                        font == size,
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if font != size {
                            app.set_preference(|prefs| prefs.candidate_font_size = size, cx);
                        }
                    }))
                }),
        );
        p.group()
            .px_4()
            .py_3()
            .gap_3()
            .child(
                row().justify_between().child(section("候选显示")).child(
                    p.button("reset-candidates", "恢复默认")
                        .when(defaults, |el| el.opacity(0.45).cursor_default())
                        .when(!defaults, |el| {
                            el.on_click(
                                cx.listener(|app, _, _, cx| app.set_preference(reset_display, cx)),
                            )
                        }),
                ),
            )
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child("每页候选数")
                    .child(counts),
            )
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child("候选字号")
                    .child(sizes),
            )
            .child(
                row()
                    .child("显示序号")
                    .child(p.detail("隐藏后仍可用数字键选词").flex_1())
                    .child(
                        switch(p, "candidate-numbers", numbers).on_click(cx.listener(
                            move |app, _, _, cx| {
                                app.set_preference(
                                    |prefs| prefs.show_candidate_numbers = !numbers,
                                    cx,
                                )
                            },
                        )),
                    ),
            )
            .child(self.candidate_preview(p).bg(rgb(p.inset)))
            .child(p.detail(
                if matches!(
                    self.manage.keyboard_status,
                    crate::hosts::KeyboardStatus::Separate(_)
                ) {
                    "当前为独立试打配置。请在安装版的「输入设置」中调整系统候选窗。"
                } else {
                    "自动保存。下次输入拼音时，系统候选窗和试打区按新设置显示。"
                },
            ))
    }

    pub(super) fn candidate_preview(&self, p: Palette) -> Div {
        // Fixed examples keep previews independent of the personal dictionary.
        const EXAMPLE: [&str; MAX_PAGE_SIZE] =
            ["是", "时", "事", "试", "市", "十", "使", "式", "诗"];
        let count = self.manage.data.profile.preferences.candidate_count;
        column()
            .px_3()
            .py_2()
            .rounded(px(9.))
            .gap_1()
            .child(
                row()
                    .px_1()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(18.))
                            .text_color(rgb(p.accent))
                            .font_family("Segoe UI")
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("shi"),
                    )
                    .child(p.detail(format!("预览 · 每页 {count} 项"))),
            )
            .child(self.candidate_strip(p, &EXAMPLE[..count], 0, None))
    }

    // GPUI retains a button's mouse-down across redraws by element ID. The
    // same slot can hold a different word after a key or a preference change.
    pub(super) fn candidate_button(
        button: Stateful<Div>,
        action: Action,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        button
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |app, _, _, _| {
                    app.candidate_press = Some(action);
                }),
            )
            .on_click(cx.listener(move |app, _, _, cx| {
                app.release_candidate(action);
                cx.notify();
            }))
    }

    pub(super) fn release_candidate(&mut self, action: Action) {
        if self.candidate_press.take() == Some(action) && self.session.pending() {
            self.apply(action);
        }
    }

    pub(super) fn candidate_strip(
        &self,
        p: Palette,
        words: &[impl AsRef<str>],
        selected: usize,
        interactive: Option<&Context<Self>>,
    ) -> Div {
        let prefs = &self.manage.data.profile.preferences;
        let font = f32::from(prefs.candidate_font_size);
        // Reserve room for the editor even with nine long phrases in a small window.
        let width = match words.len() {
            0..=3 => 1.0,
            4..=6 => 0.49,
            _ => 0.32,
        };
        row()
            .gap_1()
            .flex_wrap()
            .children(words.iter().enumerate().map(|(index, word)| {
                let active = index == selected;
                row()
                    .id(("word", index))
                    .gap_1()
                    .max_w(relative(width))
                    .min_w_0()
                    .h(px((font + 16.).max(33.)))
                    .px_2()
                    .rounded(px(7.))
                    .when(active, |el| {
                        el.bg(rgb(p.selected)).text_color(rgb(0xffffff))
                    })
                    .when(prefs.show_candidate_numbers, |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .font_family("Segoe UI")
                                .text_size(px((font - 4.).max(12.)))
                                .text_color(rgb(if active { 0xe6f1ff } else { p.secondary }))
                                .child((index + 1).to_string()),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(font))
                            .min_w_0()
                            .truncate()
                            .child(word.as_ref().to_owned()),
                    )
                    .when_some(interactive, |el, cx| {
                        let button = el
                            .cursor_pointer()
                            .when(!active, |el| el.hover(|el| el.bg(rgb(p.hover))))
                            .active(|el| el.opacity(0.7));
                        Self::candidate_button(button, Action::Choose(index), cx)
                    })
            }))
    }
}

#[test]
fn candidate_reset_preserves_non_display_preferences() {
    let original = Preferences {
        learning: false,
        private: true,
        strength: 160,
        ..Preferences::default()
    };
    let mut custom = Preferences {
        candidate_count: MAX_PAGE_SIZE,
        candidate_font_size: 23,
        show_candidate_numbers: false,
        ..original.clone()
    };
    reset_display(&mut custom);
    assert!(custom == original);
}
