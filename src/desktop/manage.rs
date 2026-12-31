//! Serial desktop worker: trial confirmations precede the next refresh/export.
//! No JSON parsing, large index builds, disk or HTTP work in GPUI paint.
use super::{
    Appearance, Desktop, Page,
    field::Field,
    local_dir, software,
    word_filter::{Lists, SourceFilter, WordFilter},
};
use crate::{dictionaries, hosts::KeyboardStatus};
use anyhow::{Context as _, Result, ensure};
use futures_channel::oneshot;
use gpui::{Context, Entity, PathPromptOptions, PromptLevel, Window, prelude::*};
use sallos_ime_core::{
    personal::{Index, Phrase},
    session::Selection,
};
use sallos_ime_server::{
    Request, Snapshot,
    catalog::{Catalog, LIBRARY_LIMIT, Library, Listing, PACK_LIMIT, Pack},
    desktop,
    profile::{BACKUP_LIMIT, Backup, Change, Commit, Data, today},
    request,
    review::{Record, Revision},
    storage::{self, atomic, limited},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
};

#[derive(Clone)]
pub(super) enum FileKind {
    Personal,
    Library,
    Pack(String),
}
impl FileKind {
    fn name(&self) -> String {
        match self {
            Self::Personal => "SallosIME-personal.json".into(),
            Self::Library => "SallosIME-library.json".into(),
            Self::Pack(id) => format!("{id}.json"),
        }
    }
}

pub(super) enum Job {
    Refresh,
    OpenInstalled(Page),
    Change(Change),
    Label(Revision),
    Catalog(String),
    Download(String, Listing),
    Import(FileKind, PathBuf),
    Save(FileKind, PathBuf),
    Restore(Backup),
    Previous,
    BeforeSync,
}

struct Prepared {
    snapshot: Snapshot,
    index: Index,
    lists: Lists,
    settings: Option<(Appearance, bool)>,
    synced_settings: Option<(Appearance, bool)>,
    keyboard_status: KeyboardStatus,
}

pub(super) struct Online {
    pub repo: String,
    pub catalog: Catalog,
    pub keys: Vec<String>,
}

enum Outcome {
    Synced(Box<Prepared>),
    Catalog(Online),
    Preview(String, Box<Job>),
    Saved,
    Opened,
}

fn snapshot(data: Data) -> Result<Backup> {
    Ok(Backup {
        format: "SallosIME".into(),
        schema: 1,
        data,
        appearance: Appearance::load(&local_dir()?).key().into(),
        automatic: software::load_preference(),
    })
}

fn apply_desktop(b: &Backup) -> Result<Appearance> {
    let mode = match b.appearance.as_str() {
        "dark" => Appearance::Dark,
        "light" => Appearance::Light,
        _ => Appearance::System,
    };
    mode.save(&local_dir()?)?;
    software::save_preference(b.automatic)?;
    Ok(mode)
}

fn restore(mut b: Backup) -> Result<Outcome> {
    let old = desktop(Request::Read)?;
    let before = snapshot(old.data)?;
    if old.warning.is_empty() {
        storage::save_private(
            &storage::directory()?.join("before-restore.dat"),
            &serde_json::to_vec(&before)?,
        )?;
    }
    let result = (|| -> Result<_> {
        let mode = apply_desktop(&b)?;
        let data = std::mem::take(&mut b.data);
        let latest = desktop(Request::Change(Box::new(Change::Restore(data))))?;
        Ok(Outcome::synced(latest, Some((mode, b.automatic))))
    })();
    if result.is_err() {
        apply_desktop(&before).context("请从还原前副本恢复桌面偏好")?;
    }
    result
}

fn export(kind: FileKind, path: &Path) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json")),
        "请选择 .json 文件名"
    );
    let state = desktop(Request::Read)?;
    ensure!(
        state.warning.is_empty(),
        "保存异常，已暂停导出，请先核对本机配置"
    );
    let bytes = match kind {
        FileKind::Personal => serde_json::to_vec(&snapshot(state.data)?)?,
        FileKind::Library => serde_json::to_vec(&state.data.library)?,
        FileKind::Pack(id) => {
            let entry = state
                .data
                .library
                .packs
                .iter()
                .find(|p| p.pack.meta.id == id)
                .context("词库已被移除")?;
            serde_json::to_vec(&entry.pack)?
        }
    };
    atomic(path, &bytes)
}

fn preview(b: Backup) -> Outcome {
    Outcome::Preview(
        format!(
            "替换当前配置？备份含 {} 个个人词和 {} 套词库。",
            b.data.profile.words.len(),
            b.data.library.packs.len()
        ),
        Box::new(Job::Restore(b)),
    )
}
impl Outcome {
    fn synced(snapshot: Snapshot, restored: Option<(Appearance, bool)>) -> Self {
        let index = snapshot.data.index();
        let lists = Lists::new(&snapshot.data.profile);
        Self::Synced(Box::new(Prepared {
            synced_settings: (snapshot.sync_generation != 0).then(|| {
                (
                    local_dir()
                        .map(|dir| Appearance::load(&dir))
                        .unwrap_or_default(),
                    software::load_preference(),
                )
            }),
            snapshot,
            index,
            lists,
            settings: restored,
            keyboard_status: crate::hosts::keyboard_status(),
        }))
    }
}

fn run(job: Job) -> Result<Outcome> {
    Ok(match job {
        Job::Refresh => Outcome::synced(desktop(Request::Read)?, None),
        Job::OpenInstalled(page) => {
            let KeyboardStatus::Separate(Some(exe)) = crate::hosts::keyboard_status() else {
                anyhow::bail!("系统键盘来源已变更，请刷新后重试");
            };
            std::process::Command::new(&exe)
                .current_dir(exe.parent().context("找不到安装目录")?)
                .arg(if page == Page::Memory {
                    "--memory"
                } else {
                    "--statistics"
                })
                .spawn()
                .context("无法打开安装版，请检查安装目录")?;
            Outcome::Opened
        }
        Job::Change(c) => Outcome::synced(desktop(Request::Change(Box::new(c)))?, None),
        // Keep manual labelling separate from the completion of an AI batch.
        Job::Label(edit) => return run(Job::Change(Change::Classify(vec![edit]))),
        Job::Catalog(repo) => {
            let catalog = dictionaries::catalog(&repo)?;
            let keys = catalog
                .dictionaries
                .iter()
                .map(|e| e.meta.search_text())
                .collect();
            Outcome::Catalog(Online {
                repo,
                catalog,
                keys,
            })
        }
        Job::Download(repo, item) => {
            let pack = dictionaries::pack(&repo, &item)?;
            return run(Job::Change(Change::Install(pack)));
        }
        Job::Save(kind, path) => {
            export(kind, &path)?;
            Outcome::Saved
        }
        Job::Import(kind, path) => match kind {
            FileKind::Personal => preview(Backup::parse(&limited(&path, BACKUP_LIMIT)?)?),
            FileKind::Library => {
                let library: Library = serde_json::from_slice(&limited(&path, LIBRARY_LIMIT)?)
                    .context("无法读取词库备份")?;
                library.validate()?;
                Outcome::Preview(
                    format!(
                        "用备份中的 {} 套词库和启用状态替换当前词库？",
                        library.packs.len()
                    ),
                    Box::new(Job::Change(Change::ReplaceLibrary(library))),
                )
            }
            FileKind::Pack(_) => {
                let pack = Pack::parse(&limited(&path, PACK_LIMIT)?)?;
                Outcome::Preview(
                    format!(
                        "导入「{}」v{}，共 {} 词？同 ID 将仅接受新版。",
                        pack.meta.title,
                        pack.meta.version,
                        pack.entries.len()
                    ),
                    Box::new(Job::Change(Change::Install(pack))),
                )
            }
        },
        Job::Previous => preview(Backup::parse(
            &storage::load_private(&storage::directory()?.join("before-restore.dat"))
                .context("尚无可用的还原前副本")?,
        )?),
        Job::BeforeSync => preview(Backup::parse(
            &storage::load_private(&storage::directory()?.join("before-sync.dat"))
                .context("尚无可用的同步前副本")?,
        )?),
        Job::Restore(b) => return restore(b),
    })
}

type Task = Box<dyn FnOnce() + Send>;
pub(super) struct Manage {
    pub data: Data,
    pub index: Index,
    pub query: Entity<Field>,
    pub search: Entity<Field>,
    pub word: Entity<Field>,
    pub spelling: Entity<Field>,
    pub repo: Entity<Field>,
    pub tab: usize,
    pub page: usize,
    pub scroll: gpui::ScrollHandle,
    pub memory_filter: WordFilter,
    pub frequent_filter: WordFilter,
    pub source_filter: SourceFilter,
    pub classifying: Option<Record>,
    pub editing: Option<Phrase>,
    pub online: Option<Online>,
    pub lists: Lists,
    pub samples: Vec<Pack>,
    pub notice: String,
    pub warning: String,
    pub pending: Option<(String, Job)>,
    pub busy: bool,
    pub refreshing: bool,
    refresh_pending: bool,
    job_id: u64,
    sync_generation: u64,
    trial_failed: Arc<AtomicBool>,
    pub connected: bool,
    pub keyboard_status: KeyboardStatus,
    tasks: SyncSender<Task>,
}
impl Manage {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Desktop>, smoke: bool) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Task>(128);
        if !smoke {
            std::thread::spawn(move || {
                while let Ok(task) = rx.recv() {
                    task();
                }
            });
        }
        let query = cx.new(|cx| Field::new("搜索汉字、全拼或首字母", window, cx));
        let search = cx.new(|cx| Field::new("搜索词库、作者或标签", window, cx));
        for entity in [&query, &search] {
            cx.observe(entity, |app, _, cx| {
                app.manage.page = 0;
                app.manage.classifying = None;
                cx.notify();
            })
            .detach();
        }
        let data = Data::default();
        Self {
            repo: cx.new(|cx| {
                let mut field = Field::new("GitHub 用户名/仓库名", window, cx);
                field.set(data.profile.preferences.repository.clone(), cx);
                field
            }),
            word: cx.new(|cx| Field::new("姓名或词语", window, cx)),
            spelling: cx.new(|cx| Field::new("全拼，如 liming", window, cx)),
            index: data.index(),
            data,
            query,
            search,
            tab: 0,
            page: 0,
            scroll: gpui::ScrollHandle::new(),
            memory_filter: WordFilter::All,
            frequent_filter: WordFilter::All,
            source_filter: SourceFilter::All,
            classifying: None,
            editing: None,
            online: None,
            lists: Lists::default(),
            samples: dictionaries::SAMPLES
                .iter()
                .filter_map(|raw| Pack::parse(raw).ok())
                .collect(),
            warning: String::new(),
            notice: String::new(),
            pending: None,
            busy: false,
            refreshing: false,
            refresh_pending: false,
            job_id: 0,
            sync_generation: 0,
            trial_failed: Arc::default(),
            connected: smoke,
            keyboard_status: KeyboardStatus::Local(if smoke {
                "临时验收配置，不改变正在使用的系统键盘。"
            } else {
                "等待输入服务连接。"
            }),
            tasks: tx,
        }
    }
}

impl Desktop {
    pub(super) fn confirm(&mut self, message: impl Into<String>, job: Job, cx: &mut Context<Self>) {
        if self.manage.busy {
            return;
        }
        self.manage.pending = Some((message.into(), job));
        self.manage.classifying = None;
        cx.notify()
    }

    pub(super) fn job(&mut self, job: Job, cx: &mut Context<Self>) {
        if self.manage.busy || self.layout_probe.is_some() {
            return;
        }
        let added = matches!(&job, Job::Change(Change::Pin(_, true) | Change::Edit(..)));
        let reviewed = matches!(&job, Job::Change(Change::Classify(_) | Change::Tune(_)));
        let fresh = matches!(job, Job::Refresh);
        let installed = matches!(job, Job::Change(Change::Install(_)) | Job::Download(..));
        let (tx, rx) = oneshot::channel();
        if self
            .manage
            .tasks
            .try_send(Box::new(move || {
                let _ = tx.send(run(job));
            }))
            .is_err()
        {
            self.manage.notice = "服务繁忙，请稍后再试".into();
            cx.notify();
            return;
        }
        // A read should not swallow Enter or a click. The worker serializes
        // writes behind it, and a later job supersedes the older snapshot.
        self.manage.job_id = self.manage.job_id.wrapping_add(1);
        let job_id = self.manage.job_id;
        self.manage.busy = !fresh;
        self.manage.refreshing = fresh;
        if !fresh {
            self.manage.pending = None;
            self.manage.notice.clear();
        }
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = rx
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("后台任务已停止")));
            let _ = view.update(cx, |app, cx| {
                if app.manage.job_id != job_id {
                    let _ = app.manage.tasks.try_send(Box::new(move || drop(result)));
                    return;
                }
                app.manage.busy = false;
                app.manage.refreshing = false;
                match result {
                    Err(err) => {
                        if fresh {
                            app.manage.connected = false;
                            app.manage.classifying = None;
                            app.manage.warning = "未连接输入服务，仍可使用内置词库试打。".into();
                        }
                        app.manage.notice = err.to_string();
                    }
                    Ok(Outcome::Saved) => app.manage.notice = "已导出到所选位置".into(),
                    Ok(Outcome::Opened) => {}
                    Ok(Outcome::Preview(msg, job)) => app.manage.pending = Some((msg, *job)),
                    Ok(Outcome::Catalog(online)) => {
                        app.manage.notice =
                            format!("已获取 {} 套词库", online.catalog.dictionaries.len());
                        app.manage.online = Some(online);
                        app.manage.page = 0;
                    }
                    Ok(Outcome::Synced(prepared)) => {
                        let Prepared {
                            snapshot,
                            index,
                            lists,
                            settings,
                            synced_settings,
                            keyboard_status,
                        } = *prepared;
                        let m = &mut app.manage;
                        let pulled = m.sync_generation != snapshot.sync_generation;
                        m.sync_generation = snapshot.sync_generation;
                        if fresh && !m.connected {
                            m.notice.clear();
                            // A first trial keystroke can precede the startup
                            // snapshot. Re-page it without losing its selection.
                            app.candidate_press = None;
                            app.session
                                .set_page_size(snapshot.data.profile.preferences.candidate_count);
                        }
                        m.keyboard_status = keyboard_status;
                        let previous = &m.data.profile.preferences.repository;
                        let repo = &snapshot.data.profile.preferences.repository;
                        if previous != repo || settings.is_some() || !m.connected {
                            m.repo.update(cx, |f, cx| f.set(repo.clone(), cx));
                            m.online = None;
                        }
                        let previous = (
                            std::mem::replace(&mut m.data, snapshot.data),
                            std::mem::replace(&mut m.index, index),
                            std::mem::replace(&mut m.lists, lists),
                        );
                        // Large packs can own hundreds of thousands of heap allocations.
                        let _ = m.tasks.try_send(Box::new(move || drop(previous)));
                        m.warning = snapshot.warning;
                        m.connected = true;
                        app.review.synced(&m.data, reviewed, !fresh || pulled);
                        if added || settings.is_some() {
                            m.editing = None;
                            for e in [&m.word, &m.spelling] {
                                e.update(cx, |f, cx| f.set(String::new(), cx));
                            }
                        }
                        if installed || added {
                            m.scroll.set_offset(gpui::Point::default());
                        }
                        if installed {
                            m.tab = 0;
                            m.page = 0;
                            m.search.update(cx, |f, cx| f.set(String::new(), cx));
                        }
                        if !fresh
                            || pulled
                            || !m.warning.is_empty()
                            || m.data.profile.preferences.private
                        {
                            m.classifying = None;
                        }
                        if !fresh {
                            app.candidate_press = None;
                            app.session = Default::default();
                            m.notice = if installed {
                                "已导入，新词库请手动启用".into()
                            } else {
                                "已保存".into()
                            };
                        }
                        if let Some((mode, automatic)) = settings {
                            app.appearance = mode;
                            app.imported_updates(automatic, cx);
                            app.manage.notice = "已还原全部配置".into();
                        } else if pulled && let Some((mode, automatic)) = synced_settings {
                            app.appearance = mode;
                            app.imported_updates(automatic, cx);
                            app.reload_synced_ai(cx);
                        }
                        if matches!(app.page, Page::Statistics | Page::Memory)
                            && app.manage.trial_failed.swap(false, Ordering::Relaxed)
                        {
                            app.manage.notice =
                                "部分试打记录未保存，请检查输入服务是否为同一版本。".into();
                        }
                    }
                }
                if std::mem::take(&mut app.manage.refresh_pending) {
                    app.refresh(cx);
                }
                cx.notify()
            });
        })
        .detach();
    }

    pub(crate) fn start_profile(&mut self, page: &str, cx: &mut Context<Self>) {
        self.page = match page {
            "--memory" => Page::Memory,
            "--settings" => Page::Settings,
            "--statistics" => Page::Statistics,
            "--dictionaries" => Page::Dictionaries,
            _ => Page::Typing,
        };
        self.refresh(cx);
    }

    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.manage.pending.is_some() {
            return;
        }
        if self.manage.busy || self.manage.refreshing {
            self.manage.refresh_pending = true;
        } else {
            self.job(Job::Refresh, cx);
        }
    }

    pub(super) fn record_trial(&mut self, characters: usize, selection: Option<Selection>) {
        let m = &mut self.manage;
        let p = &m.data.profile.preferences;
        if p.private || !m.connected || !m.warning.is_empty() {
            return;
        }
        let characters = if p.statistics { characters as u64 } else { 0 };
        let selection = selection.filter(|_| p.trial_learning && p.learning);
        if characters == 0 && selection.is_none() {
            return;
        }
        let c = Commit {
            characters,
            letters: 0,
            active_ms: 0,
            day: today(),
            selection,
        };
        if let Some(change) = m.data.profile.record(&c, true) {
            change.apply(&mut m.index);
        }
        if self.layout_probe.is_none() {
            let req = Request::TrialCommit {
                characters,
                learn: c.selection.map(|s| (s.phrase, s.assembled)),
            };
            let failed = m.trial_failed.clone();
            if m.tasks
                .try_send(Box::new(move || {
                    let sent = sallos_ime_ipc::Endpoint::local()
                        .ok()
                        .is_some_and(|ep| request(&ep, req).is_ok());
                    if !sent {
                        failed.store(true, Ordering::Relaxed);
                    }
                }))
                .is_err()
            {
                m.trial_failed.store(true, Ordering::Relaxed);
            }
        }
    }

    pub(super) fn edit_word(
        &mut self,
        phrase: Option<Phrase>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = &mut self.manage;
        m.word.update(cx, |f, cx| {
            f.set(
                phrase.as_ref().map(|p| p.text.clone()).unwrap_or_default(),
                cx,
            )
        });
        m.spelling.update(cx, |f, cx| {
            f.set(
                phrase
                    .as_ref()
                    .map(|p| p.pinyin.clone())
                    .unwrap_or_default(),
                cx,
            )
        });
        m.editing = phrase;
        m.scroll.set_offset(gpui::Point::default());
        w.focus(&m.word.read(cx).focus);
        cx.notify();
    }

    pub(super) fn add_word(&mut self, cx: &mut Context<Self>) {
        let m = &self.manage;
        let Some(phrase) = Phrase::manual(&m.word.read(cx).text, &m.spelling.read(cx).text) else {
            self.manage.notice = "请输入 1–12 个汉字和对应拼音，特殊读音用空格分开".into();
            cx.notify();
            return;
        };
        let change = if let Some(before) = &m.editing {
            Change::Edit(before.clone(), phrase)
        } else {
            Change::Pin(phrase, true)
        };
        self.job(Job::Change(change), cx);
    }

    pub(super) fn import(&mut self, kind: FileKind, cx: &mut Context<Self>) {
        if self.manage.busy || self.layout_probe.is_some() {
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 JSON 文件".into()),
        });
        cx.spawn(async move |view, cx| {
            let chosen = rx.await;
            let _ = view.update(cx, |app, cx| match chosen {
                Ok(Ok(Some(mut paths))) => {
                    if let Some(path) = paths.pop() {
                        app.job(Job::Import(kind, path), cx);
                    }
                }
                Ok(Ok(None)) => {}
                _ => {
                    app.manage.notice = "无法打开文件选择器".into();
                    cx.notify();
                }
            });
        })
        .detach()
    }

    pub(super) fn export(&mut self, kind: FileKind, w: &mut Window, cx: &mut Context<Self>) {
        if self.manage.busy || self.layout_probe.is_some() {
            return;
        }
        if matches!(kind, FileKind::Personal) {
            let answer=w.prompt(PromptLevel::Warning,"导出个人配置？",Some("备份是可跨电脑读取的明文 JSON，包含个人词汇、词频、统计、词库及偏好。请保存在可信位置。"),&["取消","继续导出"],cx);
            cx.spawn(async move |view, cx| {
                if answer.await == Ok(1) {
                    let _ = view.update(cx, |app, cx| app.save_dialog(kind, cx));
                }
            })
            .detach();
        } else {
            self.save_dialog(kind, cx)
        }
    }

    fn save_dialog(&mut self, kind: FileKind, cx: &mut Context<Self>) {
        let start = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_default();
        let rx = cx.prompt_for_new_path(&start, Some(&kind.name()));
        cx.spawn(async move |view, cx| {
            let chosen = rx.await;
            let _ = view.update(cx, |app, cx| match chosen {
                Ok(Ok(Some(path))) => app.job(Job::Save(kind, path), cx),
                Ok(Ok(None)) => {}
                _ => {
                    app.manage.notice = "无法打开保存对话框".into();
                    cx.notify();
                }
            });
        })
        .detach()
    }
}

/// Verify the same file and IPC operations as the buttons without any user data,
/// system installation, network, clipboard or picker.
#[cfg(debug_assertions)]
pub(crate) fn check_backup() -> Result<()> {
    use sallos_ime_ipc::{Action, Client, Endpoint};
    let _isolation = sallos_ime_server::Isolated::local(std::env::current_exe()?.as_os_str())?;
    let ep = Endpoint::local()?;
    let root = local_dir()?;
    let change = |c| desktop(Request::Change(Box::new(c)));
    let _ = desktop(Request::Read)?;
    Appearance::Dark.save(&root)?;
    software::save_preference(false)?;
    let phrase = Phrase::manual("轨星链", "guixinglian").context("人工注音")?;
    let updated = Phrase::manual("轨星联", "guixinglian").context("编辑注音")?;
    change(Change::Pin(phrase.clone(), true))?;
    change(Change::Edit(phrase, updated.clone()))?;
    let sample = Pack::parse(dictionaries::SAMPLES[0])?;
    let id = sample.meta.id.clone();
    change(Change::Install(sample.clone()))?;
    change(Change::Enable(id.clone(), true))?;
    let input = Client::connect(&ep)?;
    for c in updated.initials().chars() {
        input.step(Action::Type(c))?;
    }
    ensure!(
        input.step(Action::Accept)?.commit.as_deref() == Some(&updated.text),
        "简拼回读失败"
    );
    input.confirm()?;
    request(
        &ep,
        Request::TrialCommit {
            characters: 2,
            learn: None,
        },
    )?;
    let initial = desktop(Request::Read)?.data.profile;
    ensure!(
        initial.stats.trial.characters == 2
            && initial.stats.all.characters == 3
            && initial.words[0].uses == 1,
        "关闭试打学习仍应独立统计字数"
    );
    let expected = initial.preferences;
    let mut prefs = expected.clone();
    prefs.strength = 160;
    prefs.trial_learning = true;
    change(Change::Preferences {
        expected,
        next: prefs,
    })?;
    request(
        &ep,
        Request::TrialCommit {
            characters: 3,
            learn: Some((updated.clone(), false)),
        },
    )?;
    let original = desktop(Request::Read)?.data;
    let Outcome::Synced(view) = run(Job::Refresh)? else {
        anyhow::bail!("无法获取管理页快照");
    };
    ensure!(
        view.lists.words.len() == 1
            && view.lists.words[0].search.contains(&updated.initials())
            && view.lists.frequent.len() == 1
            && view.lists.frequent[0].text == updated.text
            && view.lists.frequent[0].count == 1,
        "个人词或高频词搜索索引不一致"
    );
    ensure!(
        original.profile.stats.all.characters == 3
            && original.profile.stats.trial.characters == 5
            && original.profile.stats.trial.selections == 2
            && original.profile.words[0].uses == 2,
        "试打与系统统计未分开"
    );
    let full = root.join("全部.json");
    let library = root.join("词库.json");
    let single = root.join("单包.json");
    export(FileKind::Personal, &full)?;
    export(FileKind::Library, &library)?;
    export(FileKind::Pack(id.clone()), &single)?;
    ensure!(
        Pack::parse(&limited(&single, PACK_LIMIT)?)? == sample,
        "单包回读不一致"
    );
    change(Change::Remove(id.clone()))?;
    let Outcome::Preview(_, job) = run(Job::Import(FileKind::Library, library))? else {
        anyhow::bail!("词库恢复缺少预览")
    };
    run(*job)?;
    ensure!(
        desktop(Request::Read)?.data.library == original.library,
        "词库备份未保留启用状态"
    );
    change(Change::Remove(id))?;
    change(Change::ClearStatistics)?;
    change(Change::Forget(updated))?;
    Appearance::Light.save(&root)?;
    software::save_preference(true)?;
    let clean = desktop(Request::Read)?.data;
    ensure!(clean.profile.stats.trial.characters == 0, "未清空试打统计");
    let Outcome::Preview(_, job) = run(Job::Import(FileKind::Personal, full))? else {
        anyhow::bail!("个人恢复缺少预览")
    };
    ensure!(desktop(Request::Read)?.data == clean, "确认之前改变了数据");
    run(*job)?;
    ensure!(
        desktop(Request::Read)?.data == original
            && Appearance::load(&root) == Appearance::Dark
            && !software::load_preference(),
        "完整备份回读不一致"
    );
    let Outcome::Preview(_, job) = run(Job::Previous)? else {
        anyhow::bail!("还原前副本不可读")
    };
    run(*job)?;
    ensure!(
        desktop(Request::Read)?.data == clean
            && Appearance::load(&root) == Appearance::Light
            && software::load_preference(),
        "还原前副本不一致"
    );
    ensure!(Backup::parse(b"{}").is_err(), "非法备份被接受");
    println!(
        "Isolated desktop check passed: manual edit / initials / trial / statistics / dictionary / full backup / undo"
    );
    Ok(())
}
