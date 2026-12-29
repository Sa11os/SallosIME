use super::{Desktop, INK, TEAL, button, panel, row};
use crate::update::{self, DownloadProgress, Installer, Release};
use anyhow::{Context as _, Result};
use gpui::{Context, Div, Task, Timer, div, prelude::*, px, rgb};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

const DAILY: Duration = Duration::from_secs(24 * 3600);
const RETRY: Duration = Duration::from_secs(3600);

fn local_dir() -> Result<PathBuf> {
    let path = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .context("请检查 LOCALAPPDATA 路径")?;
    Ok(path.join("SallosIME"))
}

fn save_preference(enabled: bool) -> Result<()> {
    let root = local_dir()?;
    fs::create_dir_all(&root)?;
    fs::write(root.join("auto-update"), if enabled { "on" } else { "off" })?;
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
}

impl Desktop {
    pub(crate) fn start_updates(&mut self, cx: &mut Context<Self>) {
        if update::repository().is_none() {
            return;
        }
        self.updates.automatic =
            local_dir().is_ok_and(|dir| match fs::read_to_string(dir.join("auto-update")) {
                Ok(value) => value.trim() == "on",
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            });
        if self.updates.automatic {
            self.check(cx);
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
                        if app.show_updates {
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
        let task = cx.background_executor().spawn(async move { file.launch() });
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

    pub(super) fn update_panel(&self, cx: &Context<Self>) -> Div {
        let state = &self.updates;
        let heading = format!("SallosIME   v{}", env!("CARGO_PKG_VERSION"));
        let card = panel()
            .p_5()
            .gap_3()
            .child(div().text_color(rgb(INK)).text_size(px(18.)).child(heading));
        let Some(repo) = update::repository() else {
            return card
                .child("当前为本地构建，尚未配置更新仓库。")
                .child("正式构建会从对应的 GitHub Releases 检查新版本。");
        };
        let automatic = if state.automatic {
            "自动检查 · 开"
        } else {
            "自动检查 · 关"
        };
        let mut actions = row().child(
            button("automatic", automatic)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_automatic(cx))),
        );
        let mut status = state.status.clone();
        match &state.busy {
            None => {
                actions = actions.child(
                    button("check", "检查更新")
                        .on_click(cx.listener(|this, _, _, cx| this.check(cx))),
                );
                if state.installer.is_some() {
                    actions = actions.child(
                        button("launch", "安装并退出")
                            .on_click(cx.listener(|this, _, _, cx| this.install(cx))),
                    );
                } else if state.release.is_some() {
                    actions = actions.child(
                        button("download", "下载安装包")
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
                    actions = actions.child(button("cancel", "取消下载").on_click(cx.listener(
                        move |_, _, _, cx| {
                            progress.cancel.store(true, Ordering::Relaxed);
                            cx.notify();
                        },
                    )));
                }
            }
            _ => {}
        }
        let mut details = div()
            .id("notes")
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .id("releases")
                    .cursor_pointer()
                    .child(format!("GitHub 发布页  /  {repo}"))
                    .hover(|item| item.text_color(rgb(TEAL)))
                    .on_click(move |_, _, cx| {
                        cx.open_url(&format!("https://github.com/{repo}/releases"))
                    }),
            )
            .child(div().text_color(rgb(TEAL)).child(status));
        if let Some(release) = &state.release {
            let url = release.page_url();
            details = details
                .child(
                    div()
                        .id("release")
                        .cursor_pointer()
                        .text_color(rgb(TEAL))
                        .child(format!("查看 v{} 发布页", release.version))
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
                .child(release.notes.clone());
        }
        card.child(details).child(actions)
    }
}
