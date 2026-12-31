use super::{Desktop, Page, Palette, app_icon, column, local_dir, row, title};
use crate::update::{self, DownloadProgress, Installer, Release};
use anyhow::Result;
use gpui::{Context, Div, Task, Timer, div, prelude::*, px, rgb};
use std::{
    fs,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

const DAILY: Duration = Duration::from_secs(24 * 3600);
const RETRY: Duration = Duration::from_secs(3600);

pub(super) fn load_preference() -> bool {
    local_dir().is_ok_and(|dir| match fs::read_to_string(dir.join("auto-update")) {
        Ok(value) => value.trim() == "on",
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    })
}

pub(super) fn save_preference(enabled: bool) -> Result<()> {
    let root = local_dir()?;
    fs::create_dir_all(&root)?;
    let _preferences = sallos_ime_server::storage::lock_preferences(&root)?;
    sallos_ime_server::storage::atomic(
        &root.join("auto-update"),
        if enabled { b"on" } else { b"off" },
    )?;
    Ok(())
}

enum Operation {
    Check,
    Download {
        progress: Arc<DownloadProgress>,
        _redraw: Task<()>,
    },
    Launch,
}

#[derive(Default)]
pub(super) struct Updates {
    automatic: bool,
    timer: Option<Task<()>>,
    busy: Option<Operation>,
    pub(super) release: Option<Release>,
    installer: Option<Installer>,
    status: String,
    inspecting: bool,
    hosts: Option<String>,
}

impl Desktop {
    pub(crate) fn start_updates(&mut self, cx: &mut Context<Self>) {
        if update::repository().is_none() {
            return;
        }
        self.updates.automatic = load_preference();
        if self.updates.automatic {
            self.check(cx);
        }
    }

    pub(super) fn imported_updates(&mut self, enabled: bool, cx: &Context<Self>) {
        self.updates.automatic = enabled;
        self.updates.timer = None;
        if update::repository().is_some() {
            self.schedule(DAILY, cx);
        }
    }

    fn schedule(&mut self, delay: Duration, cx: &Context<Self>) {
        self.updates.timer = self.updates.automatic.then(|| {
            cx.spawn(async move |view, cx| {
                Timer::after(delay).await;
                let _ = view.update(cx, |app, cx| app.check(cx));
            })
        });
    }

    fn toggle_automatic(&mut self, cx: &mut Context<Self>) {
        let enabled = !self.updates.automatic;
        match save_preference(enabled) {
            Ok(()) => {
                self.updates.automatic = enabled;
                self.updates.timer = None;
                if enabled && self.updates.busy.is_none() {
                    self.check(cx);
                } else if enabled {
                    self.schedule(DAILY, cx);
                }
            }
            Err(err) => self.updates.status = format!("保存设置失败 · {err}"),
        }
        cx.notify();
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        if sallos_ime_ipc::isolated_dir().is_some() {
            return;
        }
        if self.updates.busy.is_some() {
            self.schedule(RETRY, cx);
            return;
        }
        self.updates.timer = None;
        self.updates.busy = Some(Operation::Check);
        self.updates.status = "正在检查 GitHub 正式版…".into();
        cx.notify();
        let task = cx.background_executor().spawn(async { update::check() });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |app, cx| {
                let delay = if result.is_ok() { DAILY } else { RETRY };
                let update = &mut app.updates;
                update.busy = None;
                // Keep a known good installer if a refresh fails or reports the same version.
                match result {
                    Ok(found) => {
                        if update.release.as_ref().map(|r| &r.version)
                            != found.as_ref().map(|r| &r.version)
                        {
                            update.installer = None;
                        }
                        update.status = match &found {
                            Some(version) => format!("发现新版本 v{}", version.version),
                            None => "已是最新正式版".into(),
                        };
                        update.release = found;
                    }
                    Err(err) => update.status = format!("检查失败 · {err}"),
                }
                app.schedule(delay, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn download(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.updates.release.clone() else {
            return;
        };
        let progress = Arc::new(DownloadProgress::default());
        // Dropping the operation also stops the progress timer.
        let redraw = cx.spawn(async move |view, cx| {
            loop {
                Timer::after(Duration::from_millis(250)).await;
                if view
                    .update(cx, |app, cx| {
                        if app.page == Page::Updates {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        self.updates.busy = Some(Operation::Download {
            progress: progress.clone(),
            _redraw: redraw,
        });
        self.updates.status = format!("正在下载并校验 v{}…", release.version);
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { release.download(&local_dir()?.join("Updates"), &progress) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |app, cx| {
                app.updates.busy = None;
                match result {
                    Ok(file) => {
                        app.updates.installer = Some(file);
                        app.updates.status = "安装包已通过 SHA-256 校验".into();
                    }
                    Err(err) => app.updates.status = err.to_string(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.updates.installer.take() else {
            return;
        };
        self.updates.busy = Some(Operation::Launch);
        self.updates.status = "正在复核安装包…".into();
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            file.launch()?;
            // "Install and exit" includes this application's own tray process.
            // Never force-close any host or launch a server merely to stop it.
            if let Ok(ep) = sallos_ime_ipc::Endpoint::local()
                && ep.connect(Duration::ZERO).is_ok()
            {
                sallos_ime_server::request(&ep, sallos_ime_server::Request::Exit)?;
            }
            Ok::<_, anyhow::Error>(())
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |app, cx| match result {
                Ok(()) => cx.quit(),
                Err(err) => {
                    app.updates.busy = None;
                    app.updates.status = err.to_string();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn inspect_hosts(&mut self, cx: &mut Context<Self>) {
        if self.updates.inspecting {
            return;
        }
        self.updates.inspecting = true;
        self.updates.hosts = Some("正在检查输入组件占用…".into());
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async { crate::hosts::report() });
        cx.spawn(async move |view, cx| {
            let report = task
                .await
                .unwrap_or_else(|err| format!("占用检查失败 · {err}"));
            let _ = view.update(cx, |app, cx| {
                app.updates.hosts = Some(report);
                app.updates.inspecting = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn update_panel(&self, p: Palette, cx: &Context<Self>) -> Div {
        let state = &self.updates;
        let header = row()
            .h(px(60.))
            .flex_shrink_0()
            .gap_4()
            .child(app_icon(56.))
            .child(
                column()
                    .flex_1()
                    .whitespace_nowrap()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Sallos的输入法"),
                    )
                    .child(p.detail(format!("SallosIME  ·  v{}", env!("CARGO_PKG_VERSION")))),
            );
        let header = header.child(
            p.button("holders", "查看占用")
                .on_click(cx.listener(|app, _, _, cx| app.inspect_hosts(cx))),
        );
        let content = column()
            .h_full()
            .gap_5()
            .child(title("软件更新"))
            .child(header);
        let Some(repo) = update::repository() else {
            return content.child(
                column()
                    .id("offline-details")
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_3()
                    .when_some(state.hosts.as_ref(), |el, msg| {
                        el.child(p.detail(msg.clone()))
                    })
                    .child(p.group().p_4().gap_1().child("本地构建").child(
                        p.detail("当前版本未配置更新仓库。正式版会从 GitHub Releases 获取更新。"),
                    )),
            );
        };
        let switch = row()
            .id("automatic")
            .flex_shrink_0()
            .w(px(40.))
            .h(px(24.))
            .p(px(2.))
            .rounded_full()
            .cursor_pointer()
            .active(|el| el.opacity(0.7))
            .bg(rgb(if state.automatic {
                p.selected
            } else {
                p.secondary
            }))
            .when(state.automatic, |el| el.justify_end())
            .child(
                div()
                    .size(px(20.))
                    .rounded_full()
                    .bg(rgb(0xffffff))
                    .shadow_sm(),
            )
            .on_click(cx.listener(|app, _, _, cx| app.toggle_automatic(cx)));
        let preference = p
            .group()
            .h(px(86.))
            .px_4()
            .justify_center()
            .flex_shrink_0()
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .child(
                        column()
                            .flex_1()
                            .whitespace_nowrap()
                            .gap_1()
                            .child("自动检查更新")
                            .child(p.detail("启动时和每隔 24 小时检查，下载和安装由你确认。")),
                    )
                    .child(switch),
            );
        let mut actions = row().h(px(32.)).justify_end().flex_shrink_0();
        let mut status = state.status.clone();
        match &state.busy {
            None => {
                actions = actions.child(
                    p.button("check", "检查更新")
                        .on_click(cx.listener(|this, _, _, cx| this.check(cx))),
                );
                if state.installer.is_some() {
                    actions = actions.child(
                        p.primary("launch", "安装并退出服务")
                            .on_click(cx.listener(|this, _, _, cx| this.install(cx))),
                    );
                } else if state.release.is_some() {
                    actions = actions.child(
                        p.primary("download", "下载安装包")
                            .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
                    );
                }
            }
            Some(Operation::Download { progress, .. }) => {
                if progress.cancel.load(Ordering::Relaxed) {
                    status = "正在取消下载…".into();
                } else {
                    let received = progress.received.load(Ordering::Relaxed);
                    let total = progress.total.load(Ordering::Relaxed);
                    if let Some(pct) = (received * 100).checked_div(total) {
                        status.push_str(&format!("  {pct}%"));
                    } else if received > 0 {
                        status.push_str(&format!("  {:.1} MiB", received as f64 / 1048576.));
                    }
                    let progress = Arc::clone(progress);
                    actions = actions.child(p.button("cancel", "取消下载").on_click(cx.listener(
                        move |_, _, _, cx| {
                            progress.cancel.store(true, Ordering::Relaxed);
                            cx.notify();
                        },
                    )));
                }
            }
            _ => {}
        }

        let mut details = column()
            .id("notes")
            .when_some(state.hosts.as_ref(), |el, msg| {
                el.child(div().flex_shrink_0().mb_2().child(p.detail(msg.clone())))
            })
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                column()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("releases")
                            .cursor_pointer()
                            .child(format!("GitHub 发布页  ·  {repo}"))
                            .text_color(rgb(p.accent))
                            .hover(|item| item.underline())
                            .on_click(move |_, _, cx| {
                                cx.open_url(&format!("https://github.com/{repo}/releases"))
                            }),
                    )
                    .child(p.detail(status)),
            );
        if let Some(release) = &state.release {
            let url = release.page_url();
            details = details.child(
                column()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("release")
                            .cursor_pointer()
                            .text_color(rgb(p.accent))
                            .child(format!("查看 v{} 发布说明", release.version))
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    )
                    .child(release.notes.clone()),
            );
        }
        content.child(preference).child(details).child(actions)
    }
}
