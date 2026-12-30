use super::{Desktop, Palette, column, icon, row, title};
use gpui::{Context, Div, FontWeight, Keystroke, StyledText, div, prelude::*, px, rgb};
use sallos_ime_core::{personal::han, session::Action};

impl Desktop {
    fn apply(&mut self, action: Action) {
        if let Some(text) = self.session.apply_with(action, &self.manage.index) {
            self.text.push_str(&text);
            let selection = self.session.take_selection();
            let characters = text.chars().filter(|&c| han(c)).count();
            if characters > 0 {
                self.record_trial(characters, selection);
            }
            self.scroll.scroll_to_bottom();
        }
    }

    pub(super) fn typing_key(&mut self, key: &Keystroke) -> bool {
        let modifiers = key.modifiers;
        match key.key.as_str() {
            "tab" if self.session.pending() => self.apply(Action::Singles),
            "escape" => self.apply(Action::Cancel),
            "backspace" | "delete" if self.session.pending() => self.apply(Action::Erase),
            // The trial pad edits at the end only. Never erase committed text
            // and the last letter of a composition in the same keystroke.
            "backspace" | "delete" => {
                self.text.pop();
                self.scroll.scroll_to_bottom();
            }
            "enter" if self.session.pending() => self.apply(Action::Raw),
            "space" if self.session.pending() => self.apply(Action::Accept),
            "enter" | "space" => {
                self.text.push(if key.key == "enter" { '\n' } else { ' ' });
                self.scroll.scroll_to_bottom();
            }
            "pageup" | "-" => self.apply(Action::Prev),
            "pagedown" | "=" => self.apply(Action::Next),
            "left" | "up" => self.apply(Action::Back),
            "right" | "down" => self.apply(Action::Forward),
            "," => self.apply(Action::Punctuation('，')),
            "." => self.apply(Action::Punctuation('。')),
            "'" => self.apply(Action::Type('\'')),
            letter if letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphabetic() => {
                self.apply(Action::Type(letter.as_bytes()[0] as char))
            }
            digit if !modifiers.shift && matches!(digit.as_bytes(), [b'1'..=b'5']) => {
                self.apply(Action::Choose((digit.as_bytes()[0] - b'1') as usize))
            }
            _ => return false,
        }
        true
    }

    fn example(&mut self, sample: &str) {
        self.apply(Action::Cancel);
        for letter in sample.chars() {
            self.apply(Action::Type(letter));
        }
    }

    fn samples(&self, p: Palette, cx: &Context<Self>) -> Div {
        column()
            .gap_2()
            .px_5()
            .py_4()
            .flex_shrink_0()
            .child(p.detail("点选示例试试全拼、简拼和分隔符，按 Tab 切换逐字选择"))
            .child(
                row().flex_wrap().children(
                    ["nihaoshijie", "zhongwen", "srf", "xi'an"]
                        .into_iter()
                        .map(|sample| {
                            p.button(sample, sample)
                                .font_family("Segoe UI")
                                .text_size(px(15.))
                                .text_color(rgb(p.accent))
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.example(sample);
                                    cx.notify();
                                }))
                        }),
                ),
            )
    }

    fn candidates(&self, p: Palette, compact: bool, cx: &Context<Self>) -> Div {
        let input = &self.session.input;
        let words = input.candidates();
        let count = input.page_count();
        let code = input.spelling();
        let max = if compact { 23 } else { 34 };
        let display = if code.len() > max {
            format!("…{}", &code[code.len() - max..])
        } else {
            code.into()
        };
        let pages = row()
            .gap_1()
            .flex_shrink_0()
            .child(
                p.button("prev", "‹")
                    .text_size(px(21.))
                    .w(px(30.))
                    .when(input.page() == 0, |el| el.opacity(0.35))
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.apply(Action::Prev);
                        cx.notify();
                    })),
            )
            .child(p.detail(format!("{} / {count}", input.page() + 1)).mx_1())
            .child(
                p.button("next", "›")
                    .text_size(px(21.))
                    .w(px(30.))
                    .when(input.page() + 1 == count, |el| el.opacity(0.35))
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.apply(Action::Next);
                        cx.notify();
                    })),
            );
        column()
            .gap_2()
            .px_4()
            .py_3()
            .flex_shrink_0()
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .px_1()
                            .font_family("Segoe UI")
                            .text_size(px(19.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.accent))
                            .child(if input.singles() {
                                format!("{display} · 逐字")
                            } else {
                                display
                            }),
                    )
                    .when(count > 1, |el| el.child(pages)),
            )
            .when(words.is_empty(), |el| {
                el.child(p.detail("暂无匹配，按 Enter 输入原文"))
            })
            .child(
                row()
                    .gap_1()
                    .flex_wrap()
                    .children(words.iter().enumerate().map(|(index, word)| {
                        let selected = self.session.selected == index;
                        row()
                            .id(("word", index))
                            .gap_1()
                            .max_w_full()
                            .min_w_0()
                            .h(px(33.))
                            .px_2()
                            .rounded(px(7.))
                            .cursor_pointer()
                            .when(selected, |el| {
                                el.bg(rgb(p.selected)).text_color(rgb(0xffffff))
                            })
                            .when(!selected, |el| el.hover(|el| el.bg(rgb(p.hover))))
                            .active(|el| el.opacity(0.7))
                            .child(
                                div()
                                    .font_family("Segoe UI")
                                    .text_size(px(13.))
                                    .text_color(rgb(if selected { 0xe6f1ff } else { p.secondary }))
                                    .child((index + 1).to_string()),
                            )
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .min_w_0()
                                    .truncate()
                                    .child(word.clone()),
                            )
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.apply(Action::Choose(index));
                                cx.notify();
                            }))
                    })),
            )
    }

    pub(super) fn typing_panel(&self, p: Palette, compact: bool, cx: &Context<Self>) -> Div {
        let pending = self.session.pending();
        let empty = self.text.is_empty();
        let count = self.text.chars().filter(|c| !c.is_whitespace()).count();
        let toolbar = row()
            .justify_between()
            .flex_shrink_0()
            .child(title("拼音试打"))
            .child(
                row()
                    .gap_2()
                    .when(
                        self.manage.connected
                            && self.manage.data.profile.preferences.learning
                            && !self.manage.data.profile.preferences.private,
                        |r| {
                            r.child(
                                p.button(
                                    "trial-learning",
                                    if self.manage.data.profile.preferences.trial_learning {
                                        "试打学习已开"
                                    } else {
                                        "试打不学习"
                                    },
                                )
                                .when(self.manage.data.profile.preferences.trial_learning, |b| {
                                    b.text_color(rgb(p.accent)).bg(rgb(p.tint))
                                })
                                .on_click(cx.listener(
                                    |app, _, _, cx| {
                                        app.set_preference(
                                            |p| p.trial_learning = !p.trial_learning,
                                            cx,
                                        );
                                    },
                                )),
                            )
                        },
                    )
                    .child(p.detail(format!("{count} 字")))
                    .child(
                        row()
                            .id("clear")
                            .gap_1()
                            .px_2()
                            .h(px(30.))
                            .rounded_md()
                            .text_size(px(13.))
                            .text_color(rgb(p.accent))
                            .cursor_pointer()
                            .hover(|el| el.bg(rgb(p.hover)))
                            .active(|el| el.opacity(0.6))
                            .when(empty && !pending, |el| el.opacity(0.5))
                            .child(icon("\u{e74d}", 14.))
                            .child("清空")
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.apply(Action::Cancel);
                                app.text.clear();
                                cx.notify();
                            })),
                    ),
            );
        let editor = p
            .group()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("text")
                    .flex_1()
                    .min_h_0()
                    .mx_5()
                    .my_4()
                    .track_scroll(&self.scroll)
                    .overflow_y_scroll()
                    .text_size(px(23.))
                    .line_height(px(36.))
                    .when(empty, |el| {
                        el.child(
                            row()
                                .h(px(36.))
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(2.))
                                        .h(px(24.))
                                        .rounded_full()
                                        .bg(rgb(p.selected)),
                                )
                                .child(
                                    div().text_size(px(19.)).text_color(rgb(p.secondary)).child(
                                        if pending {
                                            "按空格确认选词"
                                        } else {
                                            "直接输入拼音"
                                        },
                                    ),
                                ),
                        )
                    })
                    .when(!empty, |el| {
                        // Give a trailing empty line a visible caret. It is
                        // display-only, never part of a commit or the count.
                        let start = self.text.len();
                        let display = format!("{}▏", self.text);
                        let end = display.len();
                        el.child(StyledText::new(display).with_highlights([(
                            start..end,
                            gpui::HighlightStyle::color(rgb(p.selected).into()),
                        )]))
                    }),
            )
            .child(div().mx_5().h(px(1.)).flex_shrink_0().bg(rgb(p.line)))
            .child(if pending {
                self.candidates(p, compact, cx)
            } else {
                self.samples(p, cx)
            });

        let shortcuts = [
            [("空格", "确认"), ("1 – 5", "选词"), ("← →", "移动")],
            [("−  =", "翻页"), ("Enter", "原文 / 换行"), ("Esc", "取消")],
        ];
        column()
            .h_full()
            .gap(px(if compact { 14. } else { 20. }))
            .child(toolbar)
            .child(editor)
            .child(
                column()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        row()
                            .child(icon("\u{e765}", 17.))
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("快捷键")),
                    )
                    .children(shortcuts.map(|keys| {
                        row().children(keys.map(|(key, label)| {
                            row()
                                .flex_1()
                                .gap_2()
                                .child(
                                    row()
                                        .justify_center()
                                        .w(px(52.))
                                        .h(px(24.))
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(rgb(p.line))
                                        .bg(rgb(p.surface))
                                        .text_size(px(12.))
                                        .child(key),
                                )
                                .child(p.detail(label))
                        }))
                    })),
            )
    }
}
