use super::{Desktop, Palette, column, icon, row, title};
use gpui::{Context, Div, FontWeight, Keystroke, StyledText, div, prelude::*, px, rgb};
use sallos_ime_core::{personal::han, session::Action};

impl Desktop {
    pub(super) fn apply(&mut self, action: Action) {
        self.candidate_press = None;
        if !self.session.pending() {
            self.session
                .set_page_size(self.manage.data.profile.preferences.candidate_count);
        }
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
        if let [symbol] = key.key.as_bytes()
            && let Some(action) = Action::punctuation_for(char::from(*symbol), modifiers.shift)
        {
            self.apply(action);
            return true;
        }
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
            "'" => self.apply(Action::Type('\'')),
            letter if letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphabetic() => {
                self.apply(Action::Type(letter.as_bytes()[0] as char))
            }
            digit if !modifiers.shift && matches!(digit.as_bytes(), [b'1'..=b'9']) => {
                let index = (digit.as_bytes()[0] - b'1') as usize;
                if index >= self.session.input.candidates().len() {
                    return false;
                }
                self.apply(Action::Choose(index))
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
        let page_button = |id: &'static str, icon: &'static str, action, enabled| {
            let button = p.button(id, icon).text_size(px(21.)).w(px(30.));
            if enabled {
                Self::candidate_button(button, action, cx)
            } else {
                button.opacity(0.35).cursor_default()
            }
        };
        let pages = row()
            .gap_1()
            .flex_shrink_0()
            .child(page_button("prev", "‹", Action::Prev, input.page() > 0))
            .child(p.detail(format!("{} / {count}", input.page() + 1)).mx_1())
            .child(page_button(
                "next",
                "›",
                Action::Next,
                input.page() + 1 < count,
            ));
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
                            .flex()
                            .justify_end()
                            .overflow_hidden()
                            .px_1()
                            .font_family("Segoe UI")
                            .text_size(px(19.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.accent))
                            .child(div().flex_shrink_0().whitespace_nowrap().child(
                                if input.singles() {
                                    format!("{display} · 逐字")
                                } else {
                                    display
                                },
                            )),
                    )
                    .when(count > 1, |el| el.child(pages)),
            )
            .when(words.is_empty(), |el| {
                el.child(p.detail("暂无匹配，按 Enter 输入原文"))
            })
            .child(self.candidate_strip(p, words, self.session.selected, Some(cx)))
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
                                        if pending && self.session.input.candidates().is_empty() {
                                            "按 Enter 输入原文"
                                        } else if pending {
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

        let capacity = if pending {
            self.session.input.page_size()
        } else {
            self.manage.data.profile.preferences.candidate_count
        };
        let numbers = if capacity == 1 {
            "1".into()
        } else {
            format!("1 – {capacity}")
        };
        let shortcuts = [
            [
                ("空格", "确认"),
                (numbers.as_str(), "选词"),
                ("← →", "移动"),
            ],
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
                                        .child(key.to_owned()),
                                )
                                .child(p.detail(label))
                        }))
                    })),
            )
    }
}
