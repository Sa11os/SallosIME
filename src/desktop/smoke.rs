//! Exercise GPUI events in a hidden window using synthetic input and in-memory settings.
use super::{Appearance, Desktop, Page};
use gpui::{Bounds, Context, Div, Keystroke, Pixels, Timer, Window, px, size};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[derive(Clone, Default)]
pub(super) struct Layout(Rc<RefCell<Vec<Bounds<Pixels>>>>);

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
                for (keys, text, pending) in [
                    ("n i h a o", "", "nihao"),
                    ("space s h i j i e 1", "你好世界", ""),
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
                            app.text == text && app.session.input.spelling() == pending,
                            "试打状态异常"
                        );
                        Ok::<_, anyhow::Error>(())
                    })??;
                }

                for (width, height) in [(986., 674.), (886., 586.), (692., 470.)] {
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
