mod software;

use gpui::{
    Context, Div, ElementId, FocusHandle, FontWeight, KeyDownEvent, Keystroke, ScrollHandle,
    Stateful, Window, div, prelude::*, px, rgb,
};
use sallos_ime_core::Composition;
use software::Updates;
use std::{cell::RefCell, rc::Rc};

const INK: u32 = 0x203531;
const SUBTLE: u32 = 0x637671;
const TEAL: u32 = 0x116c58;
const MINT: u32 = 0xe3f2ec;
const LINE: u32 = 0xdbe5e0;
const PAPER: u32 = 0xffffff;

pub(crate) struct Desktop {
    focus: FocusHandle,
    composition: Composition,
    text: String,
    scroll: ScrollHandle,
    show_updates: bool,
    updates: Updates,
}

fn row() -> Div {
    div().flex().items_center().gap_2()
}

fn panel() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .bg(rgb(PAPER))
        .border_1()
        .border_color(rgb(LINE))
        .rounded_xl()
        .overflow_hidden()
}

fn button(id: impl Into<ElementId>, label: impl Into<gpui::SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .px_3()
        .py_1()
        .rounded_md()
        .text_size(px(14.))
        .text_color(rgb(TEAL))
        .bg(rgb(MINT))
        .hover(|el| el.bg(rgb(0xcbe9dc)).text_color(rgb(0x0d5847)))
        .child(label.into())
}

impl Desktop {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        Self {
            focus,
            composition: Composition::default(),
            text: String::new(),
            scroll: ScrollHandle::new(),
            show_updates: false,
            updates: Updates::default(),
        }
    }

    fn choose(&mut self, index: usize) {
        if let Some(word) = self.composition.select(index) {
            self.text.push_str(word);
            self.scroll.scroll_to_bottom();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let modifiers = key.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
            return;
        }
        if self.show_updates {
            if key.key != "escape" {
                return;
            }
            self.show_updates = false;
        } else {
            match key.key.as_str() {
                "escape" => self.composition.clear(),
                "backspace" => {
                    if !self.composition.backspace() {
                        self.text.pop();
                        self.scroll.scroll_to_bottom();
                    }
                }
                "enter" => {
                    self.text.push_str(&self.composition.take_raw());
                    self.scroll.scroll_to_bottom();
                }
                "space" if self.composition.spelling().is_empty() => {
                    self.text.push(' ');
                    self.scroll.scroll_to_bottom();
                }
                "space" => self.choose(0),
                letter if letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphabetic() => {
                    self.composition.push(letter.as_bytes()[0] as char);
                }
                digit if !modifiers.shift && matches!(digit.as_bytes(), [b'1'..=b'9']) => {
                    self.choose((digit.as_bytes()[0] - b'1') as usize);
                }
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn candidate_bar(&self, cx: &Context<Self>) -> Div {
        let bar = row()
            .px_5()
            .h(px(62.))
            .flex_shrink_0()
            .bg(rgb(0xf7faf8))
            .border_t_1()
            .border_color(rgb(LINE));
        if self.composition.spelling().is_empty() {
            return bar.child("试试").children(
                ["nihao", "shijie", "zhongwen", "sallos"]
                    .into_iter()
                    .map(|sample| {
                        button(sample, sample).on_click(cx.listener(move |this, _, _, cx| {
                            this.composition.clear();
                            for letter in sample.chars() {
                                this.composition.push(letter);
                            }
                            cx.notify();
                        }))
                    }),
            );
        }
        let words = self.composition.candidates();
        if words.is_empty() {
            return bar.child("示例词表暂无匹配，按 Enter 输入原文");
        }
        bar.children(words.iter().enumerate().map(|(index, word)| {
            button(("word", index), format!("{}  {word}", index + 1))
                .text_size(px(17.))
                .when(index == 0, |el| el.bg(rgb(TEAL)).text_color(rgb(PAPER)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.choose(index);
                    cx.notify();
                }))
        }))
    }

    fn typing_panel(&self, cx: &Context<Self>) -> Div {
        let placeholder = self.text.is_empty();
        let preview = if !placeholder {
            self.text.clone()
        } else if self.composition.spelling().is_empty() {
            "输入 nihao，再按空格".into()
        } else {
            "选词后，文字将显示在这里".into()
        };
        let spelling = self.composition.spelling();
        panel()
            .child(
                row()
                    .px_5()
                    .pt_4()
                    .justify_between()
                    .child("拼音试打")
                    .child(button("clear", "清空").bg(rgb(PAPER)).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.composition.clear();
                            this.text.clear();
                            cx.notify();
                        },
                    ))),
            )
            .child(
                div()
                    .id("text")
                    .flex_1()
                    .min_h_0()
                    .mx_5()
                    .my_2()
                    .track_scroll(&self.scroll)
                    .overflow_y_scroll()
                    .text_color(rgb(if placeholder { 0x889991 } else { INK }))
                    .text_size(px(24.))
                    .line_height(px(36.))
                    .child(preview),
            )
            .child(
                row()
                    .px_5()
                    .pb_3()
                    .child(div().w(px(2.)).h(px(18.)).bg(rgb(TEAL)))
                    .child(
                        div()
                            .text_size(px(17.))
                            .text_color(rgb(if spelling.is_empty() { SUBTLE } else { TEAL }))
                            .child(if spelling.is_empty() {
                                "等待输入".to_string()
                            } else {
                                spelling.to_string()
                            }),
                    ),
            )
            .child(self.candidate_bar(cx))
    }

    pub(crate) fn smoke(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
        report: Rc<RefCell<anyhow::Result<()>>>,
    ) {
        cx.spawn_in(window, async move |view, cx| {
            let result = (|| -> anyhow::Result<()> {
                for (keys, text, pending) in [
                    ("n i h a o", "", "nihao"),
                    ("space s h i j i e 3", "你好视界", ""),
                    ("backspace x escape", "你好视", ""),
                    ("r s enter", "你好视rs", ""),
                ] {
                    cx.update(|window, cx| -> anyhow::Result<()> {
                        window.draw(cx).clear();
                        for key in keys.split_whitespace() {
                            anyhow::ensure!(
                                window.dispatch_keystroke(Keystroke::parse(key)?, cx),
                                "按键未处理 {key}"
                            );
                        }
                        Ok(())
                    })??;
                    view.update(cx, |app, _| {
                        anyhow::ensure!(
                            app.text == text && app.composition.spelling() == pending,
                            "试打状态异常"
                        );
                        Ok::<_, anyhow::Error>(())
                    })??;
                }
                view.update(cx, |app, cx| {
                    app.show_updates = true;
                    cx.notify();
                })?;
                cx.update(|window, cx| {
                    window.draw(cx).clear();
                    window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                    window.draw(cx).clear();
                })?;
                anyhow::ensure!(
                    !view.update(cx, |app, _| app.show_updates)?,
                    "更新页返回失败"
                );
                Ok(())
            })();
            *report.borrow_mut() = result;
            let _ = cx.update(|_, cx| cx.quit());
        })
        .detach();
    }
}

impl Render for Desktop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toggle = if self.show_updates {
            "返回试打".to_string()
        } else if let Some(release) = &self.updates.release {
            format!("发现新版  v{}", release.version)
        } else {
            format!("软件更新   v{}", env!("CARGO_PKG_VERSION"))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .p_6()
            .gap_4()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .font_family("Microsoft YaHei UI")
            .text_size(px(14.))
            .text_color(rgb(SUBTLE))
            .bg(rgb(0xf2f6f3))
            .child(
                row()
                    .justify_between()
                    .child(
                        row()
                            .gap_3()
                            .child(
                                row()
                                    .size(px(36.))
                                    .justify_center()
                                    .rounded_lg()
                                    .bg(rgb(TEAL))
                                    .text_color(rgb(PAPER))
                                    .text_size(px(20.))
                                    .child("拼"),
                            )
                            .child(
                                div()
                                    .text_size(px(21.))
                                    .text_color(rgb(INK))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(if self.show_updates {
                                        "软件更新"
                                    } else {
                                        "Sallos的输入法"
                                    }),
                            ),
                    )
                    .child(
                        button("toggle", toggle).on_click(cx.listener(|this, _, _, cx| {
                            this.show_updates = !this.show_updates;
                            cx.notify();
                        })),
                    ),
            )
            .child(if self.show_updates {
                self.update_panel(cx)
            } else {
                self.typing_panel(cx)
            })
            .child(div().text_size(px(13.)).child(if self.show_updates {
                "检查更新仅访问 GitHub，试打内容保留在本机内存中。"
            } else {
                "空格  首选      数字  选词      Enter  原文      Esc  取消      Backspace  退格"
            }))
    }
}
