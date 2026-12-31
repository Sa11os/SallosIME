//! The tray service owns the session and all network work. This page only
//! submits commands over local IPC and observes progress while it is visible.
use super::{
    Desktop, Page, Palette, column,
    field::Field,
    panels::{field, section},
    row, title,
};
use gpui::{Context, Div, Entity, Task, Timer, Window, div, prelude::*, px, rgb};
use sallos_ime_server::sync::{Command, Status, control};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEFAULT_SERVER: &str = "https://ime.sa11os.cn";

pub(super) struct Account {
    pub(super) server: Entity<Field>,
    username: Entity<Field>,
    pub(super) password: Entity<Field>,
    status: Status,
    error: String,
    submitting: bool,
    request_id: u64,
    poll: Option<Task<()>>,
    confirm: Option<Source>,
}

#[derive(Clone, Copy)]
enum Source {
    Local,
    Server,
}

impl Account {
    pub fn new(w: &mut Window, cx: &mut Context<Desktop>) -> Self {
        Self {
            server: cx.new(|cx| {
                let mut field = Field::new("填写同步服务器地址", w, cx);
                field.set(DEFAULT_SERVER.into(), cx);
                field
            }),
            username: cx.new(|cx| Field::new("3–64 位英文字母、数字或 . _ -", w, cx)),
            password: cx.new(|cx| Field::account_password(w, cx)),
            status: Status::default(),
            error: String::new(),
            submitting: false,
            request_id: 0,
            poll: None,
            confirm: None,
        }
    }

    fn busy(&self) -> bool {
        self.submitting || self.status.busy
    }

    pub(super) fn reset_server(&mut self, cx: &mut Context<Desktop>) {
        if self.busy() || self.status.signed_in {
            return;
        }
        self.password.update(cx, |f, cx| f.set(String::new(), cx));
        self.server
            .update(cx, |f, cx| f.set(DEFAULT_SERVER.into(), cx));
    }

    // Restore a live session's address for the next login. Signed-out status
    // polls must never replace an address the user is editing.
    pub(super) fn restore_session(&self, status: &Status, cx: &mut Context<Desktop>) {
        if status.signed_in
            && (!self.status.signed_in
                || self.status.server != status.server
                || self.status.username != status.username)
        {
            self.password.update(cx, |f, cx| f.set(String::new(), cx));
            self.server
                .update(cx, |f, cx| f.set(status.server.clone(), cx));
            self.username
                .update(cx, |f, cx| f.set(status.username.clone(), cx));
        }
    }

    pub fn cancel_confirmation(&mut self) -> bool {
        self.confirm.take().is_some()
    }

    pub fn close(&mut self, cx: &mut Context<Desktop>) {
        self.poll = None;
        self.confirm = None;
        self.password.update(cx, |f, cx| f.set(String::new(), cx));
    }

    pub(super) fn smoke_stage(&mut self, stage: usize) {
        self.status = Status {
            signed_in: stage > 0,
            conflict: stage > 1,
            username: "sample".into(),
            server: "https://sync.example.com".into(),
            ..Status::default()
        };
        self.confirm = (stage == 3).then_some(Source::Server);
    }
}

fn last_sync(timestamp: u64) -> String {
    if timestamp == 0 {
        return "尚未完成首次同步".into();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let seconds = now.as_secs().saturating_sub(timestamp);
    match seconds {
        0..60 => "刚刚同步".into(),
        60..3600 => format!("上次同步于 {} 分钟前", seconds / 60),
        3600..86400 => format!("上次同步于 {} 小时前", seconds / 3600),
        _ => format!("上次同步于 {} 天前", seconds / 86400),
    }
}

impl Desktop {
    pub(super) fn open_sync(&mut self, cx: &mut Context<Self>) {
        self.sync_command(Command::Status, cx);
    }

    fn sync_command(&mut self, command: Command, cx: &mut Context<Self>) {
        let polling = matches!(command, Command::Status);
        let s = &mut self.sync;
        if self.layout_probe.is_some() || s.submitting || (!polling && s.status.busy) {
            return;
        }
        s.poll = None;
        s.request_id = s.request_id.wrapping_add(1);
        let id = s.request_id;
        if !polling {
            s.confirm = None;
            s.submitting = true;
            s.error.clear();
            cx.notify();
        }
        let task = cx
            .background_executor()
            .spawn(async move { control(command) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |app, cx| {
                let s = &mut app.sync;
                // A user action can overtake an earlier status poll.
                if id != s.request_id {
                    return;
                }
                s.submitting = false;
                let mut refresh = false;
                match result {
                    Ok(status) => {
                        let old = &s.status;
                        refresh = old.generation != status.generation
                            || (!status.busy && (old.busy || !polling));
                        if !status.conflict
                            || status.busy
                            || old.revision != status.revision
                            || old.username != status.username
                            || old.server != status.server
                        {
                            s.confirm = None;
                        }
                        s.restore_session(&status, cx);
                        s.error.clear();
                        s.status = status;
                    }
                    Err(err) => {
                        s.confirm = None;
                        s.error = err.to_string();
                    }
                }
                if app.page == Page::Sync {
                    let delay = Duration::from_millis(if s.busy() && s.error.is_empty() {
                        500
                    } else {
                        3000
                    });
                    s.poll = Some(cx.spawn(async move |view, cx| {
                        Timer::after(delay).await;
                        let _ = view.update(cx, |app, cx| app.open_sync(cx));
                    }));
                }
                if refresh {
                    app.refresh(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn sync_key(
        &mut self,
        enter: bool,
        reverse: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = &self.sync;
        if s.status.signed_in || s.busy() {
            return;
        }
        let fields = [&s.server, &s.username, &s.password];
        let current = fields.iter().position(|f| f.read(cx).focus.is_focused(w));
        if enter && current == Some(2) {
            self.login(false, w, cx);
            return;
        }
        let next = if reverse && !enter {
            current.map_or(2, |i| (i + 2) % 3)
        } else {
            current.map_or(0, |i| (i + 1) % 3)
        };
        w.focus(&fields[next].read(cx).focus);
    }

    fn login(&mut self, register: bool, w: &mut Window, cx: &mut Context<Self>) {
        let s = &self.sync;
        if s.busy() || s.status.signed_in {
            return;
        }
        w.focus(&self.focus);
        let password = s.password.update(cx, |f, cx| {
            let value = std::mem::take(&mut f.text);
            f.set(String::new(), cx);
            value
        });
        let command = Command::Login {
            server: s.server.read(cx).text.trim().into(),
            username: s.username.read(cx).text.trim().into(),
            password,
            register,
        };
        self.sync_command(command, cx);
    }

    fn login_form(&self, p: Palette, cx: &Context<Self>) -> Div {
        let s = &self.sync;
        p.group()
            .p_4()
            .gap_3()
            .child(
                row()
                    .justify_between()
                    .child(section("连接同步服务器"))
                    .child(
                        p.button("sync-reset-server", "恢复默认地址")
                            .on_click(cx.listener(|app, _, w, cx| {
                                app.sync.reset_server(cx);
                                w.focus(&app.sync.server.read(cx).focus);
                            })),
                    ),
            )
            .child(p.detail("可改用自建 HTTPS 地址。本机部署可填 http://127.0.0.1:8787。"))
            .children(
                [
                    ("服务器", &s.server),
                    ("用户名", &s.username),
                    ("密码", &s.password),
                ]
                .into_iter()
                .map(|(label, editor)| {
                    row()
                        .child(p.detail(label).w(px(56.)))
                        .child(field(editor, p))
                }),
            )
            .child(p.detail("请切换至英文键盘或粘贴密码。密码用于加密同步数据，遗失后将无法解密。"))
            .child(
                row()
                    .flex_wrap()
                    .child(
                        p.primary("sync-login", "登录并同步")
                            .on_click(cx.listener(|app, _, w, cx| app.login(false, w, cx))),
                    )
                    .child(
                        p.button("sync-register", "注册并同步")
                            .on_click(cx.listener(|app, _, w, cx| app.login(true, w, cx))),
                    )
                    .child(p.detail("默认服务器仅限已有账户登录")),
            )
    }

    fn sync_conflict(&self, p: Palette, cx: &Context<Self>) -> Div {
        let card = column().gap_2().p_3().rounded(px(8.)).bg(rgb(p.tint));
        if let Some(source) = self.sync.confirm {
            return card
                .child(match source {
                    Source::Local => "用本机数据覆盖服务器？其他设备将收到此版本。",
                    Source::Server => "用服务器数据覆盖本机？本机尚未同步的修改将被替换。",
                })
                .child(
                    row()
                        .child(p.button("sync-cancel", "取消").on_click(cx.listener(
                            |app, _, _, cx| {
                                app.sync.confirm = None;
                                cx.notify();
                            },
                        )))
                        .child(p.primary("sync-confirm", "确认覆盖").on_click(cx.listener(
                            |app, _, _, cx| {
                                if let Some(source) = app.sync.confirm.take() {
                                    app.sync_command(
                                        match source {
                                            Source::Local => Command::UseLocal,
                                            Source::Server => Command::UseRemote,
                                        },
                                        cx,
                                    );
                                }
                            },
                        ))),
                );
        }
        card.child(section("选择要保留的数据"))
            .child(p.detail("自动同步已暂停。可先在「输入设置」导出本机备份。"))
            .child(
                row().flex_wrap().children(
                    [
                        ("sync-local", "保留本机数据", Source::Local),
                        ("sync-remote", "保留服务器数据", Source::Server),
                    ]
                    .into_iter()
                    .map(|(id, label, source)| {
                        p.button(id, label)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.sync.confirm = Some(source);
                                cx.notify();
                            }))
                    }),
                ),
            )
    }

    fn account_card(&self, p: Palette, cx: &Context<Self>) -> Div {
        let s = &self.sync;
        let status = &s.status;
        p.group()
            .p_4()
            .gap_3()
            .child(
                row()
                    .child(section("当前账户"))
                    .child(div().flex_1().truncate().child(status.username.clone())),
            )
            .child(p.detail(status.server.clone()).truncate())
            .child(p.detail(format!(
                "{}  ·  修订版 {}",
                last_sync(status.last_success),
                status.revision
            )))
            .when(status.conflict && !s.busy(), |card| {
                card.child(self.sync_conflict(p, cx))
            })
            .when(!s.busy(), |card| {
                card.child(
                    row()
                        .flex_wrap()
                        .when(
                            !status.conflict && !self.manage.data.profile.preferences.private,
                            |r| {
                                r.child(p.primary("sync-now", "立即同步").on_click(cx.listener(
                                    |app, _, _, cx| {
                                        app.sync_command(Command::Now, cx);
                                    },
                                )))
                            },
                        )
                        .child(p.button("sync-logout", "退出登录").on_click(cx.listener(
                            |app, _, _, cx| {
                                app.sync_command(Command::Logout, cx);
                            },
                        )))
                        .child(p.detail("退出后保留本机数据")),
                )
            })
    }

    pub(super) fn sync_panel(&self, p: Palette, cx: &Context<Self>) -> Div {
        let s = &self.sync;
        let label = if s.busy() {
            "正在处理…"
        } else if self.manage.data.profile.preferences.private {
            "隐私模式 · 已暂停"
        } else if !s.status.signed_in {
            "未登录"
        } else if s.status.conflict {
            "等待确认"
        } else {
            "已登录"
        };
        let message = if !s.error.is_empty() {
            &s.error
        } else {
            &s.status.message
        };
        let scope = p.group().p_4().gap_2().child(section("同步范围"))
            .child(p.detail("登录后，托盘输入服务每分钟自动同步。关闭管理窗口后继续运行，开启隐私模式时暂停。"))
            .child(p.detail("同步词库、记忆、分类、权重、输入统计、各项偏好，以及 AI 服务地址和模型。API 密钥和登录会话仅在本机使用。"));
        let body = column()
            .gap_3()
            .pr_1()
            .pb_3()
            .when(!message.is_empty(), |card| {
                card.child(p.detail(message.clone()).text_color(rgb(p.accent)))
            })
            .when(s.status.signed_in, |card| {
                card.child(self.account_card(p, cx))
            })
            .when(!s.status.signed_in && !s.busy(), |card| {
                card.child(self.login_form(p, cx))
            })
            .child(scope);
        column()
            .h_full()
            .gap_3()
            .child(
                row()
                    .flex_shrink_0()
                    .justify_between()
                    .child(title("账户同步"))
                    .child(p.detail(label)),
            )
            .child(
                column().flex_1().min_h_0().child(
                    div()
                        .id("sync-scroll")
                        .track_scroll(&self.manage.scroll)
                        .overflow_y_scroll()
                        .h_full()
                        .w_full()
                        .child(body.w_full()),
                ),
            )
    }
}
