//! Exercise GPUI events in a hidden window using synthetic input and in-memory settings.
use super::{Appearance, Desktop, Page, word_filter::Lists};
use gpui::{
    App, Bounds, Context, Div, EntityInputHandler, Keystroke, Pixels, Timer, Window, px, size,
};
use sallos_ime_core::{personal::Phrase, session::Action};
use sallos_ime_server::{
    profile::{Change, Data},
    review::Record,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

fn sample_records() -> anyhow::Result<Data> {
    let mut data = Data::default();
    for (text, reading, count) in [
        ("赫竟萱", "he jing xuan", 3),
        ("星轨链", "xing gui lian", 5),
        ("和", "he", 8),
        ("的", "de", 12),
        ("星", "xing", 1),
    ] {
        let phrase = Phrase::manual(text, reading).unwrap();
        data = data.changed(Change::Pin(phrase, true))?;
        data.profile.stats.frequent.insert(text.to_owned(), count);
    }
    Ok(data)
}

#[derive(Clone, Default)]
pub(super) struct Layout(Rc<RefCell<Vec<Bounds<Pixels>>>>);

fn keys(window: &mut Window, cx: &mut App, sequence: &str) -> anyhow::Result<()> {
    for key in sequence.split_whitespace() {
        window.draw(cx).clear();
        anyhow::ensure!(
            window.dispatch_keystroke(Keystroke::parse(key)?, cx),
            "按键未处理 {key}"
        );
    }
    Ok(())
}

impl Layout {
    pub(super) fn observe(&self, body: Div) -> Div {
        let bounds = Rc::clone(&self.0);
        body.on_children_prepainted(move |children, _, _| *bounds.borrow_mut() = children)
    }

    fn verify(&self, page: Page, width: f32, height: f32) -> anyhow::Result<()> {
        let children = self.0.borrow();
        anyhow::ensure!(children.len() >= 2, "缺少布局信息 {page:?}");
        let mut bottom = px(0.);
        for child in children.iter() {
            let corner = child.bottom_right();
            anyhow::ensure!(
                child.origin.x >= px(170.)
                    && child.origin.y >= bottom
                    && corner.x <= px(width + 2.)
                    && corner.y <= px(height + 2.)
                    && child.size.width >= px(300.)
                    && child.size.height > px(0.),
                "窗口布局越界 {page:?} · {child:?} · {children:?}"
            );
            bottom = corner.y;
        }
        if page == Page::Updates && crate::update::repository().is_some() {
            anyhow::ensure!(
                children.len() == 5
                    && children[3].size.height >= px(64.)
                    && children[4].size.height >= px(30.),
                "更新说明或操作栏空间不足 {children:?}"
            );
        }
        if page == Page::Typing {
            anyhow::ensure!(children[1].size.height >= px(190.), "试打区域过小");
        }
        Ok(())
    }
}

impl Desktop {
    pub(crate) fn smoke(
        &self,
        window: &mut Window,
        cx: &Context<Self>,
        report: Rc<RefCell<anyhow::Result<()>>>,
    ) {
        cx.spawn_in(window, async move |view, cx| {
            let result: anyhow::Result<()> = async {
                for (sequence, text, pending) in [
                    ("backspace delete enter enter", "\n\n", ""),
                    ("delete backspace n i delete", "", "n"),
                    ("backspace", "", ""),
                    ("n i h a o", "", "nihao"),
                    ("space s h i j i e 1", "你好世界", ""),
                    ("enter n i delete backspace", "你好世界\n", ""),
                    ("delete", "你好世界", ""),
                    ("backspace x escape", "你好世", ""),
                    ("r s enter", "你好世rs", ""),
                    ("s h i pagedown pageup 1", "你好世rs是", ""),
                    ("s r f space", "你好世rs是输入法", ""),
                    ("s h i ctrl-2 escape", "你好世rs是输入法", ""),
                    (
                        "n i h a o s h i j i e space",
                        "你好世rs是输入法你好世界",
                        "",
                    ),
                ] {
                    cx.update(|window, cx| keys(window, cx, sequence))??;
                    view.update(cx, |app, _| {
                        anyhow::ensure!(
                            app.text == text && app.session.input.spelling() == pending,
                            "试打状态异常"
                        );
                        Ok::<_, anyhow::Error>(())
                    })??;
                }

                cx.update(|w, cx| keys(w, cx, "ctrl-6"))??;
                view.update(cx, |app, _| -> anyhow::Result<()> {
                    let p = &app.manage.data.profile;
                    anyhow::ensure!(
                        app.page == Page::Statistics
                            && p.stats.trial.characters == 12
                            && p.stats.trial.selections == 5
                            && p.stats.all.characters == 0
                            && p.words.is_empty(),
                        "试打统计或学习隔离异常"
                    );
                    Ok(())
                })??;
                cx.update(|w, cx| keys(w, cx, "ctrl-4 tab f11"))??;
                view.update_in(cx, |app, w, cx| {
                    app.manage.word.update(cx, |f, cx| {
                        anyhow::ensure!(f.focus.is_focused(w), "全屏快捷键改变了输入焦点");
                        f.replace_text_in_range(None, "甲𠀀乙", w, cx);
                        Ok::<_, anyhow::Error>(())
                    })
                })??;
                cx.update(|w, cx| keys(w, cx, "left backspace delete ctrl-a"))??;
                view.update_in(cx, |app, w, cx| -> anyhow::Result<()> {
                    app.manage.word.update(cx, |f, cx| {
                        anyhow::ensure!(f.text == "甲", "姓名框字符删除异常");
                        f.replace_and_mark_text_in_range(None, "j", None, w, cx);
                        f.replace_and_mark_text_in_range(None, "jia", None, w, cx);
                        anyhow::ensure!(f.marked_text_range(w, cx).is_some(), "缺少组合标记");
                        f.replace_text_in_range(None, "", w, cx);
                        anyhow::ensure!(
                            f.text == "甲" && f.marked_text_range(w, cx).is_none(),
                            "取消输入未还原原选区"
                        );
                        Ok(())
                    })
                })??;
                cx.update(|w, cx| keys(w, cx, "enter j i a backspace home delete end enter"))??;
                view.update_in(cx, |app, w, cx| -> anyhow::Result<()> {
                    let f = app.manage.spelling.read(cx);
                    anyhow::ensure!(
                        f.focus.is_focused(w) && f.text == "i" && !app.manage.notice.is_empty(),
                        "姓名框回车跳转或校验失败"
                    );
                    Ok(())
                })??;
                cx.update(|w, cx| keys(w, cx, "ctrl-a delete ctrl-1"))??;
                println!("GPUI trial counting, editing, IME cancellation and Enter passed");
                cx.update(|w, cx| keys(w, cx, "ctrl-8 tab tab tab"))??;
                view.update_in(cx, |app, w, cx| -> anyhow::Result<()> {
                    app.review.key.update(cx, |f, cx| {
                        anyhow::ensure!(f.focus.is_focused(w), "密钥框未获得焦点");
                        f.replace_text_in_range(None, "synthetic", w, cx);
                        anyhow::ensure!(
                            f.text_for_range(0..9, &mut None, w, cx).as_deref()
                                == Some("*********"),
                            "密钥未遮罩"
                        );
                        f.set(String::new(), cx);
                        Ok(())
                    })
                })??;
                cx.update(|w, cx| keys(w, cx, "ctrl-9 tab ctrl-a"))??;
                view.update_in(cx, |app, w, cx| -> anyhow::Result<()> {
                    let server = &app.sync.server;
                    anyhow::ensure!(server.read(cx).text.is_empty(), "同步地址应默认留空");
                    server.update(cx, |f, cx| {
                        f.replace_text_in_range(None, "https://custom.example", w, cx)
                    });
                    app.sync.restore_session(&Default::default(), cx);
                    anyhow::ensure!(
                        server.read(cx).text == "https://custom.example",
                        "自定义同步地址被覆盖"
                    );
                    app.sync.restore_session(
                        &sallos_ime_server::sync::Status {
                            signed_in: true,
                            server: "https://saved.example".into(),
                            ..Default::default()
                        },
                        cx,
                    );
                    anyhow::ensure!(
                        server.read(cx).text == "https://saved.example",
                        "登录地址恢复失败"
                    );
                    app.sync.clear_server(cx);
                    anyhow::ensure!(app.sync.server.read(cx).text.is_empty(), "清空同步地址失败");
                    Ok(())
                })??;
                cx.update(|w, cx| keys(w, cx, "tab tab"))??;
                view.update_in(cx, |app, w, cx| -> anyhow::Result<()> {
                    app.sync.password.update(cx, |f, cx| {
                        anyhow::ensure!(f.focus.is_focused(w), "同步密码框未获得焦点");
                        f.replace_text_in_range(None, "甲𠀀 ", w, cx);
                        anyhow::ensure!(
                            f.text_for_range(0..4, &mut None, w, cx).as_deref() == Some("****"),
                            "同步密码遮罩范围异常"
                        );
                        Ok(())
                    })
                })??;
                cx.update(|w, cx| keys(w, cx, "enter"))??;
                view.update_in(cx, |app, w, cx| -> anyhow::Result<()> {
                    anyhow::ensure!(
                        app.sync.server.read(cx).focus.is_focused(w)
                            && !app.sync.password.read(cx).text.is_empty(),
                        "地址留空时应聚焦服务器输入框并保留待提交密码"
                    );
                    Ok(())
                })??;
                cx.update(|w, cx| keys(w, cx, "ctrl-1"))??;
                anyhow::ensure!(
                    view.update(cx, |app, cx| app.sync.password.read(cx).text.is_empty())?,
                    "离开账户页时未清空密码"
                );

                view.update(cx, |app, _| {
                    let prefs = &mut app.manage.data.profile.preferences;
                    prefs.candidate_count = 1;
                    prefs.candidate_font_size = 14;
                })?;
                cx.update(|w, cx| keys(w, cx, "s h i pagedown"))??;
                view.update(cx, |app, _| -> anyhow::Result<()> {
                    anyhow::ensure!(
                        app.session.input.candidates().len() == 1
                            && app.session.input.page() == 1
                            && !app.typing_key(&Keystroke::parse("2")?),
                        "单候选翻页或越界选词异常"
                    );
                    let prefs = &mut app.manage.data.profile.preferences;
                    prefs.candidate_count = 9;
                    prefs.candidate_font_size = 23;
                    prefs.show_candidate_numbers = false;
                    Ok(())
                })??;
                cx.update(|w, cx| keys(w, cx, "escape s h i"))??;
                let expected = view.update(cx, |app, _| -> anyhow::Result<_> {
                    let words = app.session.input.candidates();
                    anyhow::ensure!(words.len() == 9, "九候选设置未生效");
                    Ok(format!("{}{}", app.text, words[8]))
                })??;
                cx.update(|w, cx| keys(w, cx, "9"))??;
                anyhow::ensure!(
                    view.update(cx, |app, _| app.text == expected && !app.session.pending())?,
                    "隐藏序号时第九项选词异常"
                );
                cx.update(|w, cx| keys(w, cx, "n i h a o shift-1 shift-/ < s h i > ; : [ ]"))??;
                view.update(cx, |app, _| -> anyhow::Result<()> {
                    anyhow::ensure!(
                        app.text == format!("{expected}你好！？《是》；：【】")
                            && !app.session.pending(),
                        "试打标点选词或连续标点异常"
                    );
                    Ok(())
                })??;
                cx.update(|w, cx| keys(w, cx, "s h i"))??;
                let first = Action::Choose(0);
                view.update(cx, |app, _| app.candidate_press = Some(first))?;
                cx.update(|w, cx| keys(w, cx, "pagedown"))??;
                view.update(cx, |app, _| -> anyhow::Result<()> {
                    app.release_candidate(first);
                    anyhow::ensure!(
                        app.session.pending() && app.session.input.page() == 1,
                        "按下鼠标后翻页再松开误选了新页候选"
                    );
                    let clicked = format!("{}{}", app.text, app.session.input.candidates()[0]);
                    app.candidate_press = Some(first);
                    app.release_candidate(first);
                    anyhow::ensure!(
                        app.text == clicked && !app.session.pending(),
                        "同页选词异常"
                    );
                    Ok(())
                })??;
                println!("GPUI candidate paging, numbers, punctuation and click guards passed");

                cx.update(|w, cx| keys(w, cx, "ctrl-4"))??;
                let mut data = sample_records()?;
                data.profile.preferences.candidate_count = 9;
                data.profile.preferences.candidate_font_size = 23;
                view.update(cx, |app, cx| {
                    let m = &mut app.manage;
                    m.classifying = Some(Record::Memory(data.profile.words[0].phrase.clone()));
                    m.lists = Lists::new(&data.profile);
                    m.data = data;
                    cx.notify();
                })?;
                cx.update(|w, cx| keys(w, cx, "escape"))??;
                anyhow::ensure!(
                    view.update(cx, |app, _| app.page == Page::Memory
                        && app.manage.classifying.is_none())?,
                    "Esc 未收起分类选项"
                );
                for (width, height) in [(1460., 850.), (986., 674.), (886., 586.), (692., 470.)] {
                    cx.update(|window, cx| {
                        window.resize(size(px(width), px(height)));
                        window.draw(cx).clear();
                    })?;
                    // The Windows adapter queues SetWindowPos after the current callback.
                    let mut actual = size(px(0.), px(0.));
                    for _ in 0..30 {
                        Timer::after(Duration::from_millis(12)).await;
                        actual = cx.update(|window, _| window.viewport_size())?;
                        if (actual.width - px(width)).abs() < px(2.)
                            && (actual.height - px(height)).abs() < px(2.)
                        {
                            break;
                        }
                    }
                    anyhow::ensure!(
                        (actual.width - px(width)).abs() < px(2.)
                            && (actual.height - px(height)).abs() < px(2.),
                        "窗口尺寸未生效 {actual:?}"
                    );
                    for expected in [Appearance::Light, Appearance::Dark, Appearance::System] {
                        for (key, page) in [
                            ("ctrl-2", Page::Appearance),
                            ("right", Page::Appearance),
                            ("ctrl-3", Page::Updates),
                            ("ctrl-4", Page::Memory),
                            ("ctrl-5", Page::Dictionaries),
                            ("ctrl-6", Page::Statistics),
                            ("ctrl-7", Page::Settings),
                            ("ctrl-8", Page::Review),
                            ("ctrl-9", Page::Sync),
                            ("escape", Page::Typing),
                        ] {
                            cx.update(|window, cx| -> anyhow::Result<()> {
                                anyhow::ensure!(
                                    window.dispatch_keystroke(Keystroke::parse(key)?, cx),
                                    "页面切换事件未处理"
                                );
                                window.draw(cx).clear();
                                Ok(())
                            })??;
                            view.update(cx, |app, _| {
                                anyhow::ensure!(app.page == page, "页面切换失败");
                                app.layout_probe
                                    .as_ref()
                                    .unwrap()
                                    .verify(page, width, height)
                            })??;
                            if page == Page::Review || page == Page::Sync {
                                let stages = if page == Page::Review { 6 } else { 4 };
                                for stage in 1..=stages {
                                    view.update(cx, |app, cx| {
                                        if page == Page::Sync {
                                            app.sync.smoke_stage(stage % 4);
                                        } else {
                                            app.review.smoke_stage(stage);
                                        }
                                        cx.notify();
                                    })?;
                                    cx.update(|w, cx| w.draw(cx).clear())?;
                                    view.update(cx, |app, _| {
                                        app.layout_probe
                                            .as_ref()
                                            .unwrap()
                                            .verify(page, width, height)
                                    })??;
                                }
                            }
                        }
                        anyhow::ensure!(
                            view.update(cx, |app, _| app.appearance)? == expected,
                            "外观切换失败"
                        );
                        cx.update(|window, cx| -> anyhow::Result<()> {
                            for key in "n i h a o s h i j i e tab right escape".split_whitespace() {
                                anyhow::ensure!(
                                    window.dispatch_keystroke(Keystroke::parse(key)?, cx),
                                    "候选交互异常"
                                );
                                window.draw(cx).clear();
                            }
                            Ok(())
                        })??;
                    }
                    println!("GPUI {width}x{height} layout passed · light / dark / system");
                }
                Ok(())
            }
            .await;
            *report.borrow_mut() = result;
            let _ = cx.update(|_, cx| cx.quit());
        })
        .detach();
    }
}
