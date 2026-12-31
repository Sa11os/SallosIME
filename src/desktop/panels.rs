use super::{
    Desktop, Page, Palette, column,
    field::Field,
    icon,
    manage::{FileKind, Job},
    row, title,
    word_filter::{SourceFilter, WordFilter, WordInfo, word_query},
};
use crate::hosts::KeyboardStatus;
use gpui::{
    Context, Div, Entity, FontWeight, Stateful, Window, div, prelude::*, px, relative, rgb,
};
use sallos_ime_server::{
    catalog::Meta,
    profile::{Change, Preferences, today},
    review::{Kind, Record, Revision},
};

const PER_PAGE: usize = 20;

pub(super) fn section(name: &'static str) -> Div {
    div()
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(name)
}

pub(super) fn field(entity: &Entity<Field>, p: Palette) -> Div {
    let editor = entity.clone();
    div()
        .flex_1()
        .min_w_0()
        .h(px(35.))
        .px_3()
        .rounded(px(8.))
        .bg(rgb(p.surface))
        .border_1()
        .border_color(rgb(p.line))
        .cursor_text()
        .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
            editor.update(cx, |field, cx| field.mouse_down(event, window, cx));
        })
        .child(entity.clone())
}

fn setting(p: Palette, label: &'static str, description: &'static str) -> Div {
    column()
        .flex_1()
        .gap_1()
        .child(section(label))
        .child(p.detail(description))
}

pub(super) fn switch(p: Palette, id: &'static str, on: bool) -> Stateful<Div> {
    row()
        .id(id)
        .w(px(43.))
        .h(px(25.))
        .px(px(3.))
        .flex_shrink_0()
        .cursor_pointer()
        .rounded_full()
        .bg(rgb(if on { p.selected } else { p.secondary }))
        .when(on, |s| s.justify_end())
        .active(|s| s.opacity(0.7))
        .child(
            div()
                .size(px(19.))
                .rounded_full()
                .bg(rgb(0xffffff))
                .shadow_sm(),
        )
}

fn metric(p: Palette, label: &'static str, value: String, unit: &'static str) -> Div {
    p.group()
        .flex_1()
        .px_3()
        .py_3()
        .gap_1()
        .child(p.detail(label))
        .child(
            row()
                .gap_1()
                .child(
                    div()
                        .text_size(px(24.))
                        .font_family("Segoe UI")
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.accent))
                        .child(value),
                )
                .child(p.detail(unit)),
        )
}

impl Desktop {
    pub(super) fn panel(
        &self,
        p: Palette,
        name: &'static str,
        body: Div,
        cx: &Context<Self>,
    ) -> Div {
        let m = &self.manage;
        let mut wrap = column().h_full().gap_3().child(
            row()
                .flex_shrink_0()
                .justify_between()
                .child(title(name))
                .child(
                    row()
                        .when(
                            matches!(
                                self.page,
                                Page::Memory | Page::Statistics | Page::Dictionaries
                            ),
                            |r| {
                                r.child(
                                    p.button(
                                        "open-review",
                                        if self.page == Page::Dictionaries {
                                            "AI 调权"
                                        } else {
                                            "AI 整理"
                                        },
                                    )
                                    .on_click(cx.listener(
                                        |app, _, w, cx| {
                                            app.review_from_page(cx);
                                            w.focus(&app.focus);
                                        },
                                    )),
                                )
                            },
                        )
                        .child(p.detail(if m.busy {
                            "处理中"
                        } else if m.refreshing {
                            "刷新中"
                        } else if !m.connected {
                            "未连接"
                        } else if m.data.profile.preferences.private {
                            "隐私模式"
                        } else {
                            "本机服务"
                        }))
                        .child(
                            p.button("reload", "刷新")
                                .on_click(cx.listener(|app, _, _, cx| app.refresh(cx))),
                        ),
                ),
        );
        if matches!(self.page, Page::Statistics | Page::Memory)
            && let KeyboardStatus::Separate(target) = &m.keyboard_status
        {
            wrap = wrap.child(
                row()
                    .flex_shrink_0()
                    .child(p.detail(m.keyboard_status.label()).flex_1())
                    .when(target.is_some(), |r| {
                        let label = if self.page == Page::Memory {
                            "打开安装版记忆"
                        } else {
                            "查看系统统计"
                        };
                        r.child(p.button("installed-profile", label).on_click(
                            cx.listener(|app, _, _, cx| app.job(Job::OpenInstalled(app.page), cx)),
                        ))
                    }),
            );
        }
        if let Some((message, _)) = &m.pending {
            wrap = wrap.child(
                row()
                    .flex_shrink_0()
                    .gap_2()
                    .bg(rgb(p.tint))
                    .p_3()
                    .rounded(px(10.))
                    .child(div().flex_1().child(message.clone()))
                    .child(
                        p.button("reject", "取消")
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.manage.pending = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        p.primary("approve", "确认")
                            .on_click(cx.listener(|app, _, _, cx| {
                                if let Some((_, job)) = app.manage.pending.take() {
                                    app.job(job, cx)
                                }
                            })),
                    ),
            );
        }
        if !m.warning.is_empty() {
            wrap = wrap.child(
                p.detail(m.warning.clone())
                    .text_color(rgb(p.accent))
                    .flex_shrink_0(),
            );
        }
        let mut parts = wrap.child(
            column().flex_1().min_h_0().child(
                div()
                    .id(("manage-scroll", self.page as usize))
                    .track_scroll(&m.scroll)
                    .overflow_y_scroll()
                    .h_full()
                    .w_full()
                    .child(body.w_full().pb_3().pr_1()),
            ),
        );
        if !m.notice.is_empty() && !m.busy {
            parts = parts.child(
                row()
                    .flex_shrink_0()
                    .gap_2()
                    .child(icon("\u{e946}", 14.))
                    .child(p.detail(m.notice.clone()).flex_1().truncate())
                    .child(p.button("hide-notice", "关闭").on_click(cx.listener(
                        |app, _, _, cx| {
                            app.manage.notice.clear();
                            cx.notify();
                        },
                    ))),
            );
        }
        parts
    }

    fn pages(&self, p: Palette, count: usize, cx: &Context<Self>) -> Div {
        let n = count.div_ceil(PER_PAGE).max(1);
        let current = self.manage.page.min(n - 1);
        row()
            .justify_between()
            .child(p.detail(format!("共 {count} 条")))
            .when(n > 1, |r| {
                r.child(
                    row()
                        .child(
                            p.button("previous", "上一页")
                                .when(current == 0, |b| b.opacity(0.4))
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.manage.page = current.saturating_sub(1);
                                    app.manage.classifying = None;
                                    app.manage.scroll.set_offset(gpui::Point::default());
                                    cx.notify();
                                })),
                        )
                        .child(p.detail(format!("{} / {n}", current + 1)))
                        .child(
                            p.button("following", "下一页")
                                .when(current + 1 >= n, |b| b.opacity(0.4))
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.manage.page = (current + 1).min(n - 1);
                                    app.manage.classifying = None;
                                    app.manage.scroll.set_offset(gpui::Point::default());
                                    cx.notify();
                                })),
                        ),
                )
            })
    }

    pub(super) fn word_filters(
        &self,
        p: Palette,
        selected: WordFilter,
        cx: &Context<Self>,
        pick: fn(&mut Desktop, WordFilter),
    ) -> Div {
        row()
            .flex_wrap()
            .gap_1()
            .children(
                WordFilter::OPTIONS
                    .into_iter()
                    .enumerate()
                    .map(|(i, (filter, label))| {
                        p.button(("word-filter", i), label)
                            .px_2()
                            .when(filter == selected, |b| {
                                b.bg(rgb(p.tint))
                                    .text_color(rgb(p.accent))
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .on_click(cx.listener(move |app, _, _, cx| {
                                if filter != selected {
                                    app.manage.classifying = None;
                                    pick(app, filter);
                                    cx.notify();
                                }
                            }))
                    }),
            )
    }

    fn word_label(
        &self,
        p: Palette,
        i: usize,
        record: &Record,
        info: WordInfo,
        cx: &Context<Self>,
    ) -> Div {
        let m = &self.manage;
        if info.single
            || m.data.profile.preferences.private
            || !m.connected
            || !m.warning.is_empty()
        {
            return p.detail(info.caption());
        }
        let record = record.clone();
        let expanded = m.classifying.as_ref() == Some(&record);
        row().child(
            p.button(("word-label", i), info.caption())
                .h(px(25.))
                .gap_1()
                .px_2()
                .text_color(rgb(p.accent))
                .child(icon(if expanded { "\u{e70e}" } else { "\u{e70d}" }, 10.))
                .on_click(cx.listener(move |app, _, w, cx| {
                    if !app.manage.busy && app.manage.pending.is_none() {
                        w.focus(&app.focus);
                        app.manage.classifying = (!expanded).then(|| record.clone());
                        cx.notify();
                    }
                })),
        )
    }

    fn label_choices(
        &self,
        p: Palette,
        record: Record,
        info: WordInfo,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let m = &self.manage;
        if m.classifying.as_ref() != Some(&record) || m.data.profile.preferences.private {
            return None;
        }
        Some(
            row()
                .flex_wrap()
                .py_2()
                .child(p.detail("标记为"))
                .children(Kind::ALL.into_iter().enumerate().map(|(i, kind)| {
                    let record = record.clone();
                    let label = if kind == Kind::Name {
                        "人名"
                    } else {
                        kind.label()
                    };
                    p.button(("set-kind", i), label)
                        .px_2()
                        .when(info.label == Some(kind), |b| {
                            b.bg(rgb(p.tint)).text_color(rgb(p.accent))
                        })
                        .on_click(cx.listener(move |app, _, _, cx| {
                            if info.label == Some(kind) {
                                app.manage.classifying = None;
                                cx.notify();
                            } else {
                                app.job(
                                    Job::Label(Revision {
                                        record: record.clone(),
                                        before: info.label,
                                        after: kind,
                                    }),
                                    cx,
                                );
                            }
                        }))
                }))
                .child(p.button("cancel-kind", "取消").px_2().on_click(cx.listener(
                    |app, _, _, cx| {
                        app.manage.classifying = None;
                        cx.notify();
                    },
                ))),
        )
    }

    pub(super) fn memory_panel(&self, p: Palette, cx: &Context<Self>) -> Div {
        let m = &self.manage;
        let query = word_query(&m.query.read(cx).text);
        let words = m
            .lists
            .memory(&m.data.profile, &query, m.memory_filter, m.source_filter);
        let count = words.clone().count();
        let start = m.page.min(count.saturating_sub(1) / PER_PAGE) * PER_PAGE;
        let list = p
            .group()
            .children(
                words
                    .skip(start)
                    .take(PER_PAGE)
                    .enumerate()
                    .map(|(i, (h, info))| {
                        let word = h.phrase.clone();
                        let record = Record::Memory(word.clone());
                        let del = word.clone();
                        let edit = word.clone();
                        let pinned = h.pinned;
                        let usage = match (pinned, h.assembled, h.uses) {
                            (true, _, 0) => "置顶".into(),
                            (true, _, n) => format!("置顶 · 学习 {n} 次"),
                            (_, true, n) => format!("组词 · 学习 {n} 次"),
                            (_, _, n) => format!("学习 {n} 次"),
                        };
                        column()
                            .px_3()
                            .py_2()
                            .border_b_1()
                            .border_color(rgb(p.line))
                            .child(
                                row()
                                    .child(
                                        column()
                                            .flex_1()
                                            .child(
                                                row()
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .truncate()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .child(word.text.clone()),
                                                    )
                                                    .child(p.detail(usage).flex_shrink_0()),
                                            )
                                            .child(
                                                p.detail(format!(
                                                    "{}  ·  {}",
                                                    word.pinyin,
                                                    word.initials()
                                                ))
                                                .truncate(),
                                            ),
                                    )
                                    .child(self.word_label(p, i, &record, info, cx))
                                    .child(p.button(("edit", i), "编辑").on_click(cx.listener(
                                        move |app, _, w, cx| {
                                            app.edit_word(Some(edit.clone()), w, cx)
                                        },
                                    )))
                                    .child(
                                        p.button(
                                            ("pin", i),
                                            if pinned { "取消置顶" } else { "置顶" },
                                        )
                                        .on_click(
                                            cx.listener(move |app, _, _, cx| {
                                                app.job(
                                                    Job::Change(Change::Pin(word.clone(), !pinned)),
                                                    cx,
                                                );
                                            }),
                                        ),
                                    )
                                    .child(p.button(("forget", i), "忘记").on_click(cx.listener(
                                        move |app, _, _, cx| {
                                            app.confirm(
                                                "移除此词的记忆与高频记录？",
                                                Job::Change(Change::Forget(del.clone())),
                                                cx,
                                            )
                                        },
                                    ))),
                            )
                            .children(self.label_choices(p, record, info, cx))
                    }),
            )
            .when(count == 0, |g| {
                g.child(
                    column()
                        .p_5()
                        .gap_2()
                        .child(section(if m.lists.words.is_empty() {
                            "尚无个人词条"
                        } else {
                            "没有符合条件的词条"
                        }))
                        .child(p.detail(if m.lists.words.is_empty() {
                            "一次输入完整拼音，按 Tab 逐字选择。完成后下次可用首字母找回。"
                        } else {
                            "试试其他关键词或筛选条件。点击多字词旁的类别可以手动标记人名。"
                        }))
                        .when(!m.lists.words.is_empty(), |g| {
                            g.child(row().child(p.button("reset-memory", "清除筛选").on_click(
                                cx.listener(|app, _, _, cx| {
                                    let m = &mut app.manage;
                                    m.memory_filter = WordFilter::All;
                                    m.source_filter = SourceFilter::All;
                                    m.query.update(cx, |f, cx| f.set(String::new(), cx));
                                    cx.notify();
                                }),
                            )))
                        }),
                )
            });
        let body = column()
            .gap_3()
            .child(
                p.group()
                    .p_4()
                    .gap_2()
                    .child(
                        row()
                            .justify_between()
                            .child(section(if m.editing.is_some() {
                                "编辑词条"
                            } else {
                                "添加姓名或常用词"
                            }))
                            .when(m.editing.is_some(), |r| {
                                r.child(p.button("cancel-edit", "取消编辑").on_click(
                                    cx.listener(|app, _, w, cx| app.edit_word(None, w, cx)),
                                ))
                            }),
                    )
                    .child(
                        row()
                            .child(field(&m.word, p))
                            .child(field(&m.spelling, p))
                            .child(
                                p.primary(
                                    "add",
                                    if m.editing.is_some() {
                                        "保存并置顶"
                                    } else {
                                        "添加并置顶"
                                    },
                                )
                                .on_click(cx.listener(|app, _, _, cx| app.add_word(cx))),
                            ),
                    )
                    .child(p.detail(
                        "输入姓名后按 Enter 填写全拼，再按 Enter 保存。特殊读音请用空格分开。",
                    )),
            )
            .child(
                row().child(field(&m.query, p)).children(
                    [
                        (SourceFilter::Assembled, "逐字组词"),
                        (SourceFilter::Pinned, "置顶"),
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (source, label))| {
                        let active = source == m.source_filter;
                        p.button(("memory-source", i), label)
                            .when(active, |b| b.bg(rgb(p.tint)).text_color(rgb(p.accent)))
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.manage.source_filter =
                                    if active { SourceFilter::All } else { source };
                                app.manage.page = 0;
                                app.manage.classifying = None;
                                cx.notify();
                            }))
                    }),
                ),
            )
            .child(self.word_filters(p, m.memory_filter, cx, |app, filter| {
                app.manage.memory_filter = filter;
                app.manage.page = 0;
            }))
            .child(self.pages(p, count, cx))
            .child(list);
        self.panel(p, "姓名与记忆", body, cx)
    }

    fn pack_info(p: Palette, meta: &Meta, count: usize) -> Div {
        column()
            .gap_1()
            .flex_1()
            .child(
                row()
                    .flex_wrap()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(meta.title.clone()),
                    )
                    .child(p.detail(format!("v{}  ·  {} 词", meta.version, count))),
            )
            .child(p.detail(meta.description.clone()))
            .child(
                p.detail(format!("{}  ·  {}", meta.author, meta.license))
                    .text_size(px(12.)),
            )
    }

    pub(super) fn dictionaries_panel(&self, p: Palette, cx: &Context<Self>) -> Div {
        let m = &self.manage;
        let search = m.search.read(cx).text.trim();
        let tabs = row()
            .flex_wrap()
            .children(
                ["已安装", "精选", "GitHub"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| {
                        p.button(("tab", i), t)
                            .when(i == m.tab, |s| {
                                s.bg(rgb(p.tint))
                                    .text_color(rgb(p.accent))
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.manage.tab = i;
                                app.manage.page = 0;
                                cx.notify();
                            }))
                    }),
            )
            .child(div().flex_1())
            .child(p.button("import", "导入词库").on_click(
                cx.listener(|app, _, _, cx| app.import(FileKind::Pack(String::new()), cx)),
            ));
        let mut body = column()
            .gap_3()
            .child(tabs)
            .child(row().child(field(&m.search, p)));
        let mut count = 0;
        let mut list = column().gap_2();
        if m.tab == 0 {
            let installed: Vec<_> = m
                .data
                .library
                .packs
                .iter()
                .filter(|p| p.pack.meta.matches(search))
                .collect();
            count = installed.len();
            let start = m.page.min(count.saturating_sub(1) / PER_PAGE) * PER_PAGE;
            if search.is_empty() {
                body = body.child(
                    p.group().px_4().py_3().child(
                        row()
                            .justify_between()
                            .child(section("内置拼音词库"))
                            .child(p.detail("约 16 万条  ·  始终启用")),
                    ),
                );
            }
            for (i, entry) in installed.into_iter().skip(start).take(PER_PAGE).enumerate() {
                let id = entry.pack.meta.id.clone();
                let save = id.clone();
                let del = id.clone();
                let enabled = entry.enabled;
                list = list.child(
                    p.group()
                        .p_3()
                        .gap_2()
                        .child(
                            row()
                                .child(Self::pack_info(
                                    p,
                                    &entry.pack.meta,
                                    entry.pack.entries.len(),
                                ))
                                .child(
                                    p.button(("state", i), if enabled { "停用" } else { "启用" })
                                        .text_color(rgb(p.accent))
                                        .on_click(cx.listener(move |app, _, _, cx| {
                                            app.job(
                                                Job::Change(Change::Enable(id.clone(), !enabled)),
                                                cx,
                                            )
                                        })),
                                ),
                        )
                        .child(
                            row()
                                .child(
                                    p.detail(if enabled { "使用中" } else { "已停用" })
                                        .text_color(rgb(if enabled {
                                            p.accent
                                        } else {
                                            p.secondary
                                        })),
                                )
                                .child(div().flex_1())
                                .child(p.button(("save-pack", i), "导出").on_click(cx.listener(
                                    move |app, _, w, cx| {
                                        app.export(FileKind::Pack(save.clone()), w, cx)
                                    },
                                )))
                                .child(p.button(("remove-pack", i), "移除").on_click(cx.listener(
                                    move |app, _, _, cx| {
                                        app.confirm(
                                            "从本机移除该词库？已学习的个人词仍保留。",
                                            Job::Change(Change::Remove(del.clone())),
                                            cx,
                                        )
                                    },
                                ))),
                        ),
                );
            }
            if count == 0 && search.is_empty() {
                list = list.child(
                    p.group()
                        .p_4()
                        .gap_2()
                        .child(section("添加领域词库"))
                        .child(
                            p.detail("在精选中添加随附词库，或从 GitHub 下载。导入后可逐个启用。"),
                        )
                        .child(row().child(p.primary("samples", "浏览精选").on_click(
                            cx.listener(|app, _, _, cx| {
                                app.manage.tab = 1;
                                cx.notify();
                            }),
                        ))),
                );
            }
        } else {
            if m.tab == 2 {
                let current = &m.data.profile.preferences.repository;
                body = body.child(
                    p.group()
                        .p_3()
                        .gap_2()
                        .child(
                            row()
                                .child(field(&m.repo, p))
                                .child(p.button("repo", "保存源").on_click(cx.listener(
                                    |app, _, _, cx| {
                                        let repo = app.manage.repo.read(cx).text.trim().to_string();
                                        app.set_preference(move |p| p.repository = repo, cx);
                                    },
                                )))
                                .child(p.primary("fetch", "获取目录").on_click(cx.listener(
                                    |app, _, _, cx| {
                                        let repo = app.manage.repo.read(cx).text.trim().to_string();
                                        app.job(Job::Catalog(repo), cx);
                                    },
                                ))),
                        )
                        .child(p.detail(format!(
                            "默认源 {current}。搜索仅在本机进行，下载后校验完整性。"
                        ))),
                );
            }
            let mut add = |i: usize, meta: &Meta, n: usize, remote: bool| {
                let old = m
                    .data
                    .library
                    .packs
                    .iter()
                    .find(|p| p.pack.meta.id == meta.id);
                let installed = old.is_some_and(|p| {
                    semver::Version::parse(&p.pack.meta.version).ok()
                        >= semver::Version::parse(&meta.version).ok()
                });
                let label = if installed {
                    "已安装"
                } else if old.is_some() {
                    "更新"
                } else if remote {
                    "下载"
                } else {
                    "添加"
                };
                list = std::mem::replace(&mut list, column()).child(
                    p.group().p_4().child(
                        row().child(Self::pack_info(p, meta, n)).child(
                            p.button(("add-pack", i), label)
                                .when(installed, |s| s.opacity(0.55))
                                .when(!installed, |s| s.bg(rgb(p.tint)).text_color(rgb(p.accent)))
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    if installed {
                                        return;
                                    }
                                    if remote {
                                        if let Some(remote) = &app.manage.online
                                            && let Some(entry) = remote.catalog.dictionaries.get(i)
                                        {
                                            app.job(
                                                Job::Download(remote.repo.clone(), entry.clone()),
                                                cx,
                                            );
                                        }
                                    } else {
                                        let pack = app.manage.samples[i].clone();
                                        app.job(Job::Change(Change::Install(pack)), cx)
                                    }
                                })),
                        ),
                    ),
                );
            };
            if m.tab == 1 {
                for (i, pack) in m
                    .samples
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.meta.matches(search))
                {
                    add(i, &pack.meta, pack.entries.len(), false);
                    count += 1;
                }
            } else if let Some(remote) = &m.online {
                let repo = &remote.repo;
                let query = search.to_lowercase();
                let terms: Vec<_> = query.split_whitespace().collect();
                body = body.child(p.detail(format!("当前目录  ·  {repo}")));
                let matches: Vec<_> = remote
                    .catalog
                    .dictionaries
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| terms.iter().all(|t| remote.keys[*i].contains(*t)))
                    .collect();
                count = matches.len();
                let start = m.page.min(count.saturating_sub(1) / PER_PAGE) * PER_PAGE;
                for (i, item) in matches.into_iter().skip(start).take(PER_PAGE) {
                    add(i, &item.meta, item.count, true)
                }
            }
        }
        if count == 0 && !search.is_empty() {
            list = list.child(p.detail("没有匹配的词库"));
        }
        if count > 0 {
            body = body.child(self.pages(p, count, cx));
        }
        self.panel(p, "词库管理", body.child(list), cx)
    }

    pub(super) fn statistics_panel(&self, p: Palette, cx: &Context<Self>) -> Div {
        let profile = &self.manage.data.profile;
        let stats = &profile.stats;
        let total = &stats.all;
        let filter = self.manage.frequent_filter;
        let mut words = self.manage.lists.top(filter).peekable();
        let peak = words.peek().map_or(1, |row| row.count).max(1) as f32;
        let day = today();
        let mut body = column().gap_3();
        if !profile.preferences.statistics || profile.preferences.private {
            body = body.child(p.detail("统计已暂停，以下为此前的本机记录。"));
        }
        let trial = &stats.trial;
        let trial_card = p
            .group()
            .px_4()
            .py_3()
            .gap_1()
            .child(
                row().justify_between().child(section("拼音试打")).child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.accent))
                        .child(format!("今日 {} 字", trial.on_day(day))),
                ),
            )
            .child(p.detail(format!(
                "累计 {} 字，确认 {} 次。只统计确认的汉字，单独计数。",
                trial.characters, trial.selections
            )));
        if matches!(self.manage.keyboard_status, KeyboardStatus::Separate(_))
            && total.characters == 0
        {
            return self.panel(p, "输入统计", body.child(trial_card), cx);
        }
        if let KeyboardStatus::Local(status) = self.manage.keyboard_status {
            body = body.child(p.detail(status));
        }
        body = body
            .child(
                row()
                    .child(metric(
                        p,
                        "今日系统输入",
                        stats.days.get(&day).map_or(0, |d| d.characters).to_string(),
                        "字",
                    ))
                    .child(metric(
                        p,
                        "平均速度",
                        total.speed().map_or("—".into(), |v| format!("{v:.0}")),
                        "字/分",
                    ))
                    .child(metric(
                        p,
                        "平均用键",
                        total
                            .keys_per_char()
                            .map_or("—".into(), |v| format!("{v:.2}")),
                        "键/字",
                    )),
            )
            .child(p.detail(format!(
                "系统累计 {} 字，确认 {} 次。字速不计超过 5 秒的停顿。",
                total.characters, total.selections
            )))
            .child(trial_card);
        if !stats.days.is_empty() {
            let max = stats
                .days
                .values()
                .rev()
                .take(7)
                .map(|t| t.characters)
                .max()
                .unwrap_or(1)
                .max(1) as f32;
            let columns = row().items_end().children(
                stats
                    .days
                    .iter()
                    .rev()
                    .take(7)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(|(d, t)| {
                        column()
                            .flex_1()
                            .items_center()
                            .gap_1()
                            .child(p.detail(t.characters.to_string()))
                            .child(
                                div()
                                    .h(px((t.characters as f32 / max * 56.).max(3.)))
                                    .w(px(23.))
                                    .rounded(px(5.))
                                    .bg(rgb(p.selected)),
                            )
                            .child(p.detail(format!("{:02}/{:02}", d / 100 % 100, d % 100)))
                    }),
            );
            body = body.child(
                p.group()
                    .p_4()
                    .gap_2()
                    .child(section("最近 7 个输入日"))
                    .child(columns),
            );
        }
        body = body.child(
            p.group()
                .p_4()
                .gap_3()
                .child(
                    row()
                        .justify_between()
                        .child(section("高频词"))
                        .child(p.detail("按确认次数显示前 30 条")),
                )
                .child(self.word_filters(p, filter, cx, |app, filter| {
                    app.manage.frequent_filter = filter;
                }))
                .when(words.peek().is_none(), |g| {
                    g.child(p.detail(if self.manage.lists.frequent.is_empty() {
                        "确认候选后，这里会显示常用词和选用次数。"
                    } else {
                        "当前分类没有记录，选择「全部」查看其他高频词。"
                    }))
                })
                .children(words.enumerate().map(|(i, entry)| {
                    let n = entry.count;
                    let record = Record::Frequent(entry.text.clone());
                    column()
                        .child(
                            row()
                                .child(p.detail(format!("{:02}", i + 1)).w(px(22.)))
                                .child(div().w(px(142.)).truncate().child(entry.text.clone()))
                                .child(self.word_label(p, i, &record, entry.info, cx).w(px(86.)))
                                .child(
                                    div()
                                        .flex_1()
                                        .rounded_full()
                                        .bg(rgb(p.inset))
                                        .h(px(7.))
                                        .child(
                                            div()
                                                .h_full()
                                                .rounded_full()
                                                .bg(rgb(p.selected))
                                                .w(relative(n as f32 / peak)),
                                        ),
                                )
                                .child(p.detail(format!("{n} 次")).w(px(66.)).text_right()),
                        )
                        .children(self.label_choices(p, record, entry.info, cx))
                })),
        );
        self.panel(p, "输入统计", body, cx)
    }

    pub(super) fn set_preference(
        &mut self,
        update: impl FnOnce(&mut Preferences),
        cx: &mut Context<Self>,
    ) {
        let expected = self.manage.data.profile.preferences.clone();
        let mut next = expected.clone();
        update(&mut next);
        self.job(Job::Change(Change::Preferences { expected, next }), cx);
    }

    pub(super) fn settings_panel(&self, p: Palette, cx: &Context<Self>) -> Div {
        let prefs = &self.manage.data.profile.preferences;
        let controls = p
            .group()
            .children(
                [
                    (
                        "private",
                        "隐私模式",
                        "暂停学习、统计和个人词候选。",
                        prefs.private,
                    ),
                    (
                        "learning",
                        "自动学习",
                        "使用已确认的选词，逐渐调整候选顺序。",
                        prefs.learning,
                    ),
                    (
                        "per-app",
                        "按软件学习",
                        "需开启自动学习。按程序名在本机分别调权，隐私模式暂停。",
                        prefs.per_app,
                    ),
                    (
                        "stats",
                        "输入统计",
                        "记录字数、活跃时长和确认词频。",
                        prefs.statistics,
                    ),
                ]
                .into_iter()
                .map(|(id, label, detail, on)| {
                    row()
                        .px_4()
                        .py_3()
                        .border_b_1()
                        .border_color(rgb(p.line))
                        .child(setting(p, label, detail))
                        .child(
                            switch(p, id, on).on_click(cx.listener(move |app, _, _, cx| {
                                app.set_preference(
                                    |s| match id {
                                        "private" => s.private = !on,
                                        "learning" => s.learning = !on,
                                        "per-app" => s.per_app = !on,
                                        _ => s.statistics = !on,
                                    },
                                    cx,
                                );
                            })),
                        )
                }),
            )
            .when(!self.manage.data.profile.apps.is_empty(), |g| {
                g.child(
                    row()
                        .px_4()
                        .py_2()
                        .child(
                            p.detail(format!(
                                "已学习 {} 个软件的选词偏好",
                                self.manage.data.profile.apps.len()
                            ))
                            .flex_1(),
                        )
                        .child(p.button("clear-apps", "清空软件偏好").on_click(cx.listener(
                            |app, _, _, cx| {
                                app.confirm(
                                    "清空所有软件的单独权重？保留通用记忆。",
                                    Job::Change(Change::ClearApps),
                                    cx,
                                )
                            },
                        ))),
                )
            })
            .child(
                row()
                    .px_4()
                    .py_3()
                    .flex_wrap()
                    .child(setting(p, "记忆强度", "控制词频和最近使用的影响。"))
                    .child(
                        row().gap_1().children(
                            [(60, "轻度"), (100, "标准"), (160, "较强")]
                                .into_iter()
                                .map(|(v, label)| {
                                    p.button(label, label)
                                        .when(prefs.strength == v, |b| {
                                            b.bg(rgb(p.tint)).text_color(rgb(p.accent))
                                        })
                                        .on_click(cx.listener(move |app, _, _, cx| {
                                            app.set_preference(|s| s.strength = v, cx)
                                        }))
                                }),
                        ),
                    ),
            );
        let backup = p
            .group()
            .p_4()
            .gap_3()
            .child(section("本机备份与恢复"))
            .child(p.detail(
                "完整备份包含个人词、统计、词库、外观和自动更新偏好。导出文件为明文，请妥善保管。",
            ))
            .child(
                row()
                    .flex_wrap()
                    .child(p.primary("save-user", "导出全部").on_click(
                        cx.listener(|app, _, w, cx| app.export(FileKind::Personal, w, cx)),
                    ))
                    .child(
                        p.button("open-user", "从备份还原").on_click(
                            cx.listener(|app, _, _, cx| app.import(FileKind::Personal, cx)),
                        ),
                    )
                    .child(
                        p.button("recover", "还原前副本")
                            .on_click(cx.listener(|app, _, _, cx| app.job(Job::Previous, cx))),
                    )
                    .child(
                        p.button("recover-sync", "同步前副本")
                            .on_click(cx.listener(|app, _, _, cx| app.job(Job::BeforeSync, cx))),
                    ),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(p.button("save-library", "仅导出词库").on_click(
                        cx.listener(|app, _, w, cx| app.export(FileKind::Library, w, cx)),
                    ))
                    .child(
                        p.button("load-library", "还原词库集合").on_click(
                            cx.listener(|app, _, _, cx| app.import(FileKind::Library, cx)),
                        ),
                    ),
            );
        let reset = p
            .group()
            .p_4()
            .gap_2()
            .child(section("清理数据"))
            .child(p.detail("清除学习保留手动置顶。清空统计不会改变候选排序。"))
            .child(
                row()
                    .child(p.button("clear-words", "清除学习").on_click(cx.listener(
                        |app, _, _, cx| {
                            app.confirm(
                                "清除自动学习的词语与使用权重？",
                                Job::Change(Change::ClearLearned),
                                cx,
                            );
                        },
                    )))
                    .child(p.button("clear-stats", "清空统计").on_click(cx.listener(
                        |app, _, _, cx| {
                            app.confirm(
                                "清空高频词、系统输入和试打统计？",
                                Job::Change(Change::ClearStatistics),
                                cx,
                            )
                        },
                    ))),
            );
        self.panel(
            p,
            "输入设置",
            column()
                .gap_3()
                .child(
                    row()
                        .gap_2()
                        .child(icon("\u{e765}", 16.))
                        .child(p.detail(self.manage.keyboard_status.label()).flex_1()),
                )
                .child(self.candidate_settings(p, cx))
                .child(controls)
                .child(backup)
                .child(reset),
            cx,
        )
    }

    pub(super) fn tab_field(&self, w: &mut Window, cx: &Context<Self>) {
        let m = &self.manage;
        let fields: &[&Entity<Field>] = match self.page {
            Page::Memory => &[&m.word, &m.spelling, &m.query],
            Page::Review if self.review.editing => {
                &[&self.review.url, &self.review.model, &self.review.key]
            }
            Page::Review => &[&self.review.query],
            Page::Dictionaries if m.tab == 2 => &[&m.search, &m.repo],
            Page::Dictionaries => &[&m.search],
            _ => return,
        };
        let i = fields
            .iter()
            .position(|f| f.read(cx).focus.is_focused(w))
            .map_or(0, |i| (i + 1) % fields.len());
        w.focus(&fields[i].read(cx).focus);
    }
}
