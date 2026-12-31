use super::{
    Desktop, Page, Palette, column,
    field::Field,
    manage::Job,
    panels::{field, section},
    row,
    word_filter::{WordFilter, word_query},
};
use crate::ai::{self, Config, Item, Suggestion};
use anyhow::{Context as _, Result, ensure};
use gpui::{Context, Div, Entity, Window, div, prelude::*, px, rgb};
use sallos_ime_server::{
    Request, desktop,
    profile::{Change, Data},
    review::{BATCH, Kind, Record, Revision, Tuning},
};
use std::collections::{HashMap, HashSet};

#[derive(PartialEq, Eq, Clone, Copy)]
enum Source {
    Memory,
    Frequent,
    Packs,
}

pub(super) struct Review {
    pub url: Entity<Field>,
    pub model: Entity<Field>,
    pub key: Entity<Field>,
    pub query: Entity<Field>,
    pub editing: bool,
    loaded: bool,
    reload_pending: bool,
    config: Option<Config>,
    busy: bool,
    message: String,
    source: Source,
    page: usize,
    filter: WordFilter,
    only_new: bool,
    selected: HashSet<String>,
    preview: Vec<Item>,
    results: Vec<Suggestion>,
    applied: bool,
    weights: Option<WeightList>,
    generation: u64,
}

struct WeightList {
    entries: Vec<(Tuning, String)>,
    visible: Vec<usize>,
}

impl WeightList {
    fn new(items: Vec<Tuning>) -> Self {
        let visible = (0..items.len()).collect();
        let entries = items
            .into_iter()
            .map(|e| {
                let key = format!(
                    "{}\0{}\0{}",
                    e.phrase.text,
                    e.phrase.pinyin.replace(' ', ""),
                    e.phrase.initials()
                );
                (e, key)
            })
            .collect();
        Self { entries, visible }
    }
    fn filter(&mut self, query: &str) {
        let query = query.trim().to_lowercase().replace(' ', "");
        self.visible.clear();
        self.visible.extend(
            self.entries.iter().enumerate().filter_map(|(i, (_, key))| {
                (query.is_empty() || key.contains(&query)).then_some(i)
            }),
        );
    }
}

enum Work {
    Load,
    Save(Config),
    Test(Config),
    Weights,
    Ask(Config, Vec<Item>),
}
enum Done {
    Loaded(Option<Config>),
    Saved(Config),
    Tested,
    Weights(WeightList),
    Results(Vec<Suggestion>),
}

impl Work {
    fn run(self) -> Result<Done> {
        Ok(match self {
            Self::Load => Done::Loaded(Config::load().context("读取 AI 配置失败，请重新配置")?),
            Self::Save(c) => {
                c.save().context("未能加密保存 AI 配置")?;
                Done::Saved(c)
            }
            Self::Test(c) => {
                c.test()?;
                Done::Tested
            }
            Self::Ask(c, items) => Done::Results(c.review(items)?),
            Self::Weights => {
                let state = desktop(Request::Read).context("无法读取已启用的词库")?;
                ensure!(
                    state.warning.is_empty() && !state.data.profile.preferences.private,
                    "当前配置不可用于调权"
                );
                let mut weights = state.data.tuning();
                // Show homophones together, prioritising groups with local usage.
                let mut priority = HashMap::new();
                for w in &weights {
                    let n = priority.entry(w.phrase.pinyin.clone()).or_insert(0u64);
                    *n += u64::from(w.uses);
                }
                weights.sort_by(|a, b| {
                    priority[&b.phrase.pinyin]
                        .cmp(&priority[&a.phrase.pinyin])
                        .then_with(|| a.phrase.pinyin.cmp(&b.phrase.pinyin))
                        .then_with(|| b.before.cmp(&a.before))
                        .then_with(|| a.phrase.text.cmp(&b.phrase.text))
                });
                Done::Weights(WeightList::new(weights))
            }
        })
    }
}

impl Review {
    pub fn new(w: &mut Window, cx: &mut Context<Desktop>) -> Self {
        let query = cx.new(|cx| Field::new("搜索汉字或拼音", w, cx));
        cx.observe(&query, |app, query, cx| {
            if app.review.source == Source::Packs
                && let Some(weights) = &mut app.review.weights
            {
                weights.filter(&query.read(cx).text);
            }
            app.review.restart_selection();
            cx.notify();
        })
        .detach();
        Self {
            url: cx.new(|cx| {
                let mut f = Field::new("https://api.openai.com/v1", w, cx);
                f.set(ai::DEFAULT_URL.into(), cx);
                f
            }),
            model: cx.new(|cx| Field::new("服务商提供的模型名", w, cx)),
            key: cx.new(|cx| Field::password(w, cx)),
            query,
            editing: true,
            loaded: false,
            reload_pending: false,
            config: None,
            busy: false,
            message: String::new(),
            source: Source::Memory,
            page: 0,
            filter: WordFilter::default(),
            only_new: false,
            selected: HashSet::new(),
            preview: Vec::new(),
            results: Vec::new(),
            applied: false,
            weights: None,
            generation: 0,
        }
    }
    fn reset(&mut self) {
        self.restart_selection();
        self.preview.clear();
        self.results.clear();
        self.message.clear();
        self.applied = false;
    }
    pub fn synced(&mut self, data: &Data, reviewed: bool, changed: bool) {
        if !changed && !data.profile.preferences.private {
            return;
        }
        self.generation += 1;
        if reviewed {
            self.applied = true;
            self.selected.clear();
            self.message = format!(
                "已保存 {} 项更改，其余记录保持原样",
                self.results.iter().filter(|s| s.accept).count()
            );
        } else {
            self.reset();
            self.weights = None;
        }
    }
    fn fields(&mut self, cx: &mut Context<Desktop>) {
        if let Some(c) = &self.config {
            self.url.update(cx, |f, cx| f.set(c.url.clone(), cx));
            self.model.update(cx, |f, cx| f.set(c.model.clone(), cx));
        }
        self.key.update(cx, |f, cx| f.set(String::new(), cx));
    }
    fn save(&self, cx: &Context<Desktop>) -> Result<Config> {
        Config::new(
            &self.url.read(cx).text,
            &self.model.read(cx).text,
            &self.key.read(cx).text,
            self.config.as_ref(),
        )
    }
    fn restart_selection(&mut self) {
        self.page = 0;
        self.selected.clear();
    }
    fn pick(&mut self, source: Source, filter: WordFilter, cx: &mut Context<Desktop>) {
        self.reset();
        self.source = source;
        self.filter = filter;
        self.only_new = false;
        self.query.update(cx, |f, cx| f.set(String::new(), cx));
    }
}

impl Desktop {
    pub(super) fn reload_synced_ai(&mut self, cx: &mut Context<Self>) {
        self.review.loaded = false;
        self.review.config = None;
        self.review.reload_pending = self.review.busy;
        if self.page == Page::Review {
            self.open_review(cx);
        }
    }

    pub(super) fn open_review(&mut self, cx: &mut Context<Self>) {
        if !self.review.loaded && !self.review.busy && self.layout_probe.is_none() {
            self.ai_work(Work::Load, cx);
        }
    }
    pub(super) fn review_from_page(&mut self, cx: &mut Context<Self>) {
        if !self.review.busy && self.review.results.is_empty() && self.review.preview.is_empty() {
            let (source, filter) = match self.page {
                Page::Statistics => (Source::Frequent, self.manage.frequent_filter),
                Page::Dictionaries => (Source::Packs, WordFilter::default()),
                _ => (Source::Memory, self.manage.memory_filter),
            };
            self.review.pick(source, filter, cx);
        }
        self.navigate(Page::Review, cx);
    }

    fn ai_work(&mut self, work: Work, cx: &mut Context<Self>) {
        let r = &mut self.review;
        if r.busy || self.layout_probe.is_some() {
            return;
        }
        let sensitive = matches!(work, Work::Ask(..) | Work::Weights);
        if sensitive
            && (!self.manage.connected
                || self.manage.data.profile.preferences.private
                || self.manage.busy)
        {
            return;
        }
        let generation = r.generation;
        r.busy = true;
        r.message = match &work {
            Work::Load => "正在读取本机配置…",
            Work::Save(_) => "正在加密保存…",
            Work::Test(_) => "正在测试连接…",
            Work::Weights => "正在整理本机词库…",
            Work::Ask(..) => "正在审查，返回后请逐项确认…",
        }
        .into();
        self.manage.notice.clear();
        cx.notify();
        let task = cx.background_executor().spawn(async move { work.run() });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |app, cx| {
                let r = &mut app.review;
                r.busy = false;
                if std::mem::take(&mut r.reload_pending) {
                    app.reload_synced_ai(cx);
                    cx.notify();
                    return;
                }
                r.loaded = true;
                r.message.clear();
                if sensitive
                    && (generation != r.generation || app.manage.data.profile.preferences.private)
                {
                    r.message = "本机设置已变化，已丢弃本次结果".into();
                    cx.notify();
                    return;
                }
                match result {
                    Err(e) => r.message = e.to_string(),
                    Ok(Done::Loaded(config)) => {
                        r.config = config;
                        r.editing = r.config.is_none();
                        r.fields(cx);
                    }
                    Ok(Done::Saved(c)) => {
                        r.config = Some(c);
                        r.editing = false;
                        r.fields(cx);
                        r.message = "服务配置已加密保存到本机".into();
                    }
                    Ok(Done::Tested) => r.message = "连接成功，模型已回复测试消息".into(),
                    Ok(Done::Weights(mut weights)) => {
                        weights.filter(&r.query.read(cx).text);
                        r.weights = Some(weights);
                        r.restart_selection();
                    }
                    Ok(Done::Results(results)) => {
                        r.results = results;
                        r.preview.clear();
                        r.applied = false;
                    }
                }
                if app.page == Page::Review {
                    app.manage.scroll.set_offset(Default::default());
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn service_form(&self, p: Palette, cx: &Context<Self>) -> Div {
        let r = &self.review;
        let saved = r.config.is_some();
        let has_key = r.config.as_ref().is_some_and(Config::has_key);
        p.group()
            .p_4()
            .gap_3()
            .child(section("OpenAI 兼容服务"))
            .child(p.detail(
                "支持 Chat Completions。填写 API 基础地址或完整接口，只有本机服务可使用 HTTP。",
            ))
            .children(
                [("服务 URL", &r.url), ("模型名", &r.model), ("密钥", &r.key)]
                    .into_iter()
                    .map(|(name, editor)| {
                        row()
                            .child(p.detail(name).w(px(72.)))
                            .child(field(editor, p))
                    }),
            )
            .child(p.detail(if has_key {
                "密钥已加密保存，留空沿用。切换地址时需重新输入或清除密钥。"
            } else {
                "密钥可选，仅保存在本机，不随个人备份导出。"
            }))
            .child(
                row()
                    .flex_wrap()
                    .child(p.primary("save-ai", "保存配置").on_click(cx.listener(
                        |app, _, w, cx| {
                            w.focus(&app.focus);
                            match app.review.save(cx) {
                                Ok(c) => app.ai_work(Work::Save(c), cx),
                                Err(e) => {
                                    app.review.message = e.to_string();
                                    cx.notify();
                                }
                            }
                        },
                    )))
                    .when(saved, |b| {
                        b.child(p.button("cancel-config", "取消").on_click(cx.listener(
                            |app, _, w, cx| {
                                w.focus(&app.focus);
                                app.review.fields(cx);
                                app.review.editing = false;
                                app.review.message.clear();
                                cx.notify();
                            },
                        )))
                    })
                    .when(has_key, |b| {
                        b.child(p.button("clear-key", "清除已存密钥").on_click(cx.listener(
                            |app, _, w, cx| {
                                w.focus(&app.focus);
                                if let Some(mut c) = app.review.config.clone() {
                                    c.clear_key();
                                    app.ai_work(Work::Save(c), cx);
                                }
                            },
                        )))
                    }),
            )
            .child(p.detail("保存不会联网。连接测试只发送测试消息，整理记录需另行确认。"))
    }

    pub(super) fn review_panel(&self, p: Palette, cx: &Context<Self>) -> Div {
        let r = &self.review;
        let mut body = column().gap_3();
        if !r.message.is_empty() {
            body = body.child(p.detail(r.message.clone()).text_color(rgb(p.accent)));
        }
        if !r.busy {
            if let Some(config) = &r.config
                && !r.editing
            {
                let ready =
                    r.preview.is_empty() && r.results.is_empty() && self.manage.pending.is_none();
                body = body.child(
                    p.group()
                        .p_3()
                        .gap_1()
                        .child(
                            row()
                                .child(div().flex_1().truncate().child(config.model.clone()))
                                .when(ready, |b| {
                                    b.child(p.button("config-ai", "服务设置").on_click(
                                        cx.listener(|app, _, _, cx| {
                                            app.review.editing = true;
                                            app.review.message.clear();
                                            cx.notify();
                                        }),
                                    ))
                                    .when(
                                        !self.manage.data.profile.preferences.private,
                                        |b| {
                                            b.child(p.button("test-ai", "测试连接").on_click(
                                                cx.listener(|app, _, _, cx| {
                                                    if let Some(c) = app.review.config.clone() {
                                                        app.ai_work(Work::Test(c), cx);
                                                    }
                                                }),
                                            ))
                                        },
                                    )
                                }),
                        )
                        .child(
                            p.detail(
                                config
                                    .target()
                                    .as_bytes()
                                    .chunks(48)
                                    .map(|chunk| String::from_utf8_lossy(chunk))
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            ),
                        ),
                );
                if self.manage.data.profile.preferences.private {
                    body = body.child(p.detail("隐私模式已开启，暂停发送和整理。"));
                } else if !self.manage.connected || !self.manage.warning.is_empty() {
                    body = body.child(p.detail("请先恢复本机服务连接并刷新。"));
                } else if !r.results.is_empty() {
                    body = body.child(self.ai_results(p, cx));
                } else if !r.preview.is_empty() {
                    body = body.child(self.send_preview(p, cx));
                } else {
                    body = body.child(self.ai_selection(p, cx));
                }
            } else {
                body = body.child(self.service_form(p, cx));
            }
        }
        self.panel(p, "AI 整理", body, cx)
    }
}
impl Desktop {
    // Filter first and clone at most one page. Selection is scoped to this page.
    fn review_rows(&self, cx: &Context<Self>) -> (usize, Vec<(Item, &'static str)>) {
        let r = &self.review;
        let m = &self.manage;
        let profile = &m.data.profile;
        let query = word_query(&r.query.read(cx).text);
        let matches = |info| r.filter.matches(info) && (!r.only_new || info.label.is_none());
        let mut rows = Vec::new();
        let mut count = 0;
        let mut push = |create: &dyn Fn() -> (Item, &'static str)| {
            if count / BATCH == r.page {
                rows.push(create());
            }
            count += 1;
        };
        match r.source {
            Source::Memory => {
                for entry in &m.lists.words {
                    if !matches(entry.info) || !entry.search.contains(&query) {
                        continue;
                    }
                    let Some(h) = profile.words.get(entry.index) else {
                        continue;
                    };
                    push(&|| {
                        (
                            Item::Label(Revision {
                                record: Record::Memory(h.phrase.clone()),
                                before: entry.info.label,
                                after: Kind::Other,
                            }),
                            if h.pinned {
                                "置顶"
                            } else if h.assembled {
                                "逐字组词"
                            } else {
                                "自动学习"
                            },
                        )
                    });
                }
            }
            Source::Frequent => {
                for entry in &m.lists.frequent {
                    if !matches(entry.info) || !entry.text.contains(&query) {
                        continue;
                    }
                    push(&|| {
                        (
                            Item::Label(Revision {
                                record: Record::Frequent(entry.text.clone()),
                                before: entry.info.label,
                                after: Kind::Other,
                            }),
                            "高频词",
                        )
                    });
                }
            }
            Source::Packs => {
                if let Some(list) = &r.weights {
                    count = list.visible.len();
                    for i in list.visible.iter().skip(r.page * BATCH).take(BATCH) {
                        let e = &list.entries[*i].0;
                        rows.push((
                            Item::Weight(e.clone()),
                            if e.base == e.before {
                                "词库"
                            } else {
                                "个人"
                            },
                        ));
                    }
                }
            }
        }
        (count, rows)
    }
    fn ai_selection(&self, p: Palette, cx: &Context<Self>) -> Div {
        let r = &self.review;
        let packs = r.source == Source::Packs;
        let mut body = column().gap_3().child(
            row().flex_wrap().children(
                [
                    (Source::Memory, "姓名与记忆"),
                    (Source::Frequent, "高频词"),
                    (Source::Packs, "词库调权"),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (source, title))| {
                    p.button(("review-source", i), title)
                        .when(r.source == source, |b| {
                            b.bg(rgb(p.tint)).text_color(rgb(p.accent))
                        })
                        .on_click(cx.listener(move |app, _, w, cx| {
                            w.focus(&app.focus);
                            app.review.pick(source, WordFilter::default(), cx);
                            if source == Source::Packs {
                                app.ai_work(Work::Weights, cx);
                            }
                            cx.notify();
                        }))
                }),
            ),
        );
        if packs {
            body = body
                .child(p.detail(
                    "仅调已启用词库中的非置顶词。按学习次数优先展示同音组，建议每次最多增减 150。",
                ))
                .child(
                    row()
                        .flex_wrap()
                        .child(
                            p.button("load-weights", "更新词条和次数").on_click(
                                cx.listener(|app, _, _, cx| app.ai_work(Work::Weights, cx)),
                            ),
                        )
                        .when(!self.manage.data.profile.weights.is_empty(), |b| {
                            b.child(p.button("reset-weights", "恢复全部原始权重").on_click(
                                cx.listener(|app, _, _, cx| {
                                    app.confirm(
                                        "清除所有个人调权？保留原词库、置顶和学习记录。",
                                        Job::Change(Change::ResetWeights),
                                        cx,
                                    )
                                }),
                            ))
                        }),
                );
            if r.weights.is_none() {
                return body;
            }
        } else {
            body = body
                .child(
                    p.detail("先在本机筛选。AI 可标记姓名、词组、其他和疑似误记，保留原词和统计。"),
                )
                .child(self.word_filters(p, r.filter, cx, |app, filter| {
                    app.review.filter = filter;
                    app.review.restart_selection();
                }));
        }
        let (count, rows) = self.review_rows(cx);
        let all = rows.iter().all(|(e, _)| r.selected.contains(&e.key()));
        let keys: HashSet<_> = rows.iter().map(|(e, _)| e.key()).collect();
        let chosen: Vec<_> = rows
            .iter()
            .filter(|(e, _)| r.selected.contains(&e.key()))
            .map(|(e, _)| e.clone())
            .collect();
        let pages = count.div_ceil(BATCH).max(1);
        body = body.child(
            row()
                .child(field(&r.query, p))
                .when(!packs, |b| {
                    b.child(
                        p.button(
                            "unclassified",
                            if r.only_new {
                                "包含已分类"
                            } else {
                                "只看未分类"
                            },
                        )
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.review.only_new = !app.review.only_new;
                            app.review.restart_selection();
                            cx.notify();
                        })),
                    )
                })
                .child(p.detail(format!("共 {count} 条"))),
        );
        if count == 0 {
            return body.child(p.detail(if packs {
                "没有匹配的词条，请检查搜索条件和词库启用状态。"
            } else {
                "没有匹配的记录。"
            }));
        }
        body = body.child(
            row()
                .flex_wrap()
                .child(
                    p.button("all-ai", if all { "取消全选" } else { "全选本页" })
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.review.selected = if all { HashSet::new() } else { keys.clone() };
                            cx.notify();
                        })),
                )
                .child(p.detail(format!("已选 {} 条", chosen.len())))
                .when(!chosen.is_empty(), |b| {
                    b.child(p.primary("preview-ai", "预览发送").on_click(cx.listener(
                        move |app, _, w, cx| {
                            w.focus(&app.focus);
                            app.review.preview = chosen.clone();
                            app.review.message.clear();
                            app.manage.scroll.set_offset(Default::default());
                            cx.notify();
                        },
                    )))
                })
                .child(div().flex_1())
                .when(r.page > 0, |b| {
                    b.child(
                        p.button("prev-ai", "上一页")
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.review.page = app.review.page.saturating_sub(1);
                                app.review.selected.clear();
                                cx.notify();
                            })),
                    )
                })
                .child(p.detail(format!("{}/{}", r.page + 1, pages)))
                .when(r.page + 1 < pages, |b| {
                    b.child(
                        p.button("next-ai", "下一页")
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.review.page += 1;
                                app.review.selected.clear();
                                cx.notify();
                            })),
                    )
                }),
        );
        body.child(
            p.group()
                .children(rows.into_iter().enumerate().map(|(i, (e, origin))| {
                    let key = e.key();
                    let picked = r.selected.contains(&key);
                    row()
                        .px_3()
                        .py_2()
                        .border_b_1()
                        .border_color(rgb(p.line))
                        .when(picked, |b| b.bg(rgb(p.tint)))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .child(e.summary())
                                .child(p.detail(format!("{}   ·   {}", origin, e.before()))),
                        )
                        .child(
                            p.button(("pick-ai", i), if picked { "已选中" } else { "选择" })
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    let set = &mut app.review.selected;
                                    if !set.remove(&key) {
                                        set.insert(key.clone());
                                    }
                                    cx.notify();
                                })),
                        )
                })),
        )
    }

    fn send_preview(&self, p: Palette, cx: &Context<Self>) -> Div {
        let r = &self.review;
        column()
            .gap_3()
            .child(section("核对即将发送的内容"))
            .child(p.detail(format!(
                "仅向上方服务发送以下 {} 条记录和编号。服务商可能保留请求，请确认你信任该服务。",
                r.preview.len()
            )))
            .child(
                row()
                    .child(p.primary("send-ai", "确认发送").on_click(cx.listener(
                        |app, _, _, cx| {
                            if let Some(c) = app.review.config.clone() {
                                app.ai_work(Work::Ask(c, app.review.preview.clone()), cx);
                            }
                        },
                    )))
                    .child(p.button("cancel-send", "返回选择").on_click(cx.listener(
                        |app, _, _, cx| {
                            app.review.preview.clear();
                            app.review.message.clear();
                            cx.notify();
                        },
                    ))),
            )
            .child(
                p.group()
                    .p_3()
                    .gap_2()
                    .children(r.preview.iter().enumerate().map(|(i, e)| {
                        let suffix = if matches!(e, Item::Weight(_)) {
                            format!("  ·  {}", e.before())
                        } else {
                            String::new()
                        };
                        div().child(format!("{}. {}{}", i + 1, e.summary(), suffix))
                    })),
            )
    }

    fn ai_results(&self, p: Palette, cx: &Context<Self>) -> Div {
        let r = &self.review;
        let selected: Vec<_> = r
            .results
            .iter()
            .filter(|s| s.accept && s.item.changed())
            .map(|s| s.item.clone())
            .collect();
        let count = selected.len();
        let locked = self.manage.busy || self.manage.pending.is_some();
        let all = r.results.iter().all(|s| s.accept || !s.item.changed());
        let mut view = column()
            .gap_3()
            .child(section(if r.applied {
                "本次处理结果"
            } else {
                "对比建议并选择要保存的更改"
            }))
            .child(p.detail(if r.source == Source::Packs {
                "同音顺序仅比较本批词库词的权重。置顶、内置词和学习偏好仍会影响实际排序。"
            } else {
                "左侧为原分类，右侧为建议。未采纳的条目保持原样。"
            }))
            .child(
                row()
                    .flex_wrap()
                    .when(!locked && !r.applied, |b| {
                        b.child(
                            p.button("accept-all", if all { "取消全选" } else { "全选变更" })
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    for s in &mut app.review.results {
                                        s.accept = !all && s.item.changed();
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(p.detail(format!("已选 {count} 项")))
                        .when(count > 0, |b| {
                            b.child(p.primary("apply-ai", "保存所选").on_click(cx.listener(
                                move |app, _, _, cx| {
                                    if let Ok(change) = ai::change(&selected) {
                                        app.confirm(
                                            format!(
                                                "确认保存这 {count} 项更改？未选记录不会改动。"
                                            ),
                                            Job::Change(change),
                                            cx,
                                        );
                                    }
                                },
                            )))
                        })
                    })
                    .when(!locked, |b| {
                        b.child(
                            p.button("exit-review", if r.applied { "完成" } else { "放弃本批" })
                                .on_click(cx.listener(|app, _, _, cx| {
                                    let reload =
                                        app.review.applied && app.review.source == Source::Packs;
                                    app.review.reset();
                                    if reload {
                                        app.ai_work(Work::Weights, cx);
                                    }
                                    cx.notify();
                                })),
                        )
                    }),
            );
        if r.source == Source::Packs {
            for line in weight_order(&r.results) {
                view = view.child(p.detail(line));
            }
        }
        view.child(
            p.group()
                .children(r.results.iter().enumerate().map(|(i, s)| {
                    let status = if !s.item.changed() {
                        "无变化"
                    } else if r.applied {
                        if s.accept { "已保存" } else { "已跳过" }
                    } else if s.accept {
                        "已采纳"
                    } else {
                        "采纳"
                    };
                    row()
                        .px_3()
                        .py_3()
                        .border_b_1()
                        .border_color(rgb(p.line))
                        .when(s.accept, |b| b.bg(rgb(p.tint)))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(s.item.summary())
                                .child(div().text_color(rgb(p.accent)).child(format!(
                                    "{}  →  {}",
                                    s.item.before(),
                                    s.item.after()
                                )))
                                .child(p.detail(format!("AI 理由  {}", s.reason))),
                        )
                        .when(!locked && !r.applied && s.item.changed(), |b| {
                            b.child(p.button(("accept", i), status).on_click(cx.listener(
                                move |app, _, _, cx| {
                                    if let Some(item) = app.review.results.get_mut(i) {
                                        item.accept = !item.accept;
                                    }
                                    cx.notify();
                                },
                            )))
                        })
                        .when(locked || r.applied || !s.item.changed(), |b| {
                            b.child(p.detail(status))
                        })
                })),
        )
    }
}

fn weight_order(results: &[Suggestion]) -> Vec<String> {
    let mut groups = std::collections::BTreeMap::new();
    for s in results {
        if let Item::Weight(e) = &s.item {
            groups
                .entry(&e.phrase.pinyin)
                .or_insert_with(Vec::new)
                .push((e, s.accept));
        }
    }
    groups
        .into_iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(code, mut group)| {
            let mut order = |apply: bool| {
                group.sort_by_key(|(e, accept)| {
                    std::cmp::Reverse(if apply && *accept { e.after } else { e.before })
                });
                group
                    .iter()
                    .map(|(e, _)| e.phrase.text.as_str())
                    .collect::<Vec<_>>()
                    .join("、")
            };
            format!("{code}   {}  →  {}（按已选项）", order(false), order(true))
        })
        .collect()
}
impl Review {
    pub(super) fn smoke_stage(&mut self, stage: usize) {
        self.reset();
        self.editing = stage == 4;
        self.config = Config::new("https://example.invalid/v1", "mock", "", None).ok();
        if matches!(stage, 5 | 6) {
            (self.source, self.filter) = if stage == 5 {
                (Source::Memory, WordFilter::Names)
            } else {
                (Source::Frequent, WordFilter::Particles)
            };
            return;
        }
        self.source = Source::Packs;
        let items: Vec<_> = ["星归链", "星轨链"]
            .into_iter()
            .zip([700, 600])
            .map(|(text, w)| Tuning {
                phrase: sallos_ime_core::personal::Phrase::manual(text, "xing gui lian").unwrap(),
                base: w,
                before: w,
                after: 1300 - w,
                uses: 1,
            })
            .collect();
        self.weights = Some(WeightList::new(items.clone()));
        match stage {
            2 => self.preview = items.into_iter().map(Item::Weight).collect(),
            3 => {
                self.results = items
                    .into_iter()
                    .map(|e| Suggestion {
                        item: Item::Weight(e),
                        reason: "合成示例".into(),
                        accept: true,
                    })
                    .collect()
            }
            _ => (),
        }
    }
}

#[test]
fn weight_filter_and_preview_only_use_selected_changes() {
    let items: Vec<_> = ["星归链", "星轨链"]
        .into_iter()
        .zip([700, 600])
        .map(|(text, w)| Tuning {
            phrase: sallos_ime_core::personal::Phrase::manual(text, "xing gui lian").unwrap(),
            base: w,
            before: w,
            after: if w == 600 { 740 } else { w },
            uses: 1,
        })
        .collect();
    let mut list = WeightList::new(items.clone());
    list.filter("星轨");
    assert_eq!(list.visible, vec![1]);
    list.filter("xgl");
    assert_eq!(list.visible.len(), 2);
    let mut results: Vec<_> = items
        .into_iter()
        .map(|e| Suggestion {
            item: Item::Weight(e),
            reason: "测试".into(),
            accept: false,
        })
        .collect();
    assert!(weight_order(&results)[0].contains("→  星归链、星轨链"));
    results[1].accept = true;
    assert!(weight_order(&results)[0].contains("→  星轨链、星归链"));
}
