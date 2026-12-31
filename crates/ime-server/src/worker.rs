//! Composition workers share an in-memory index. Only the owner thread sees
//! profile files. The UI cannot submit a path for the Server to read or write.
use crate::{
    Reply, Request, Snapshot,
    profile::{Change, Commit, Data, Preferences, Profile, today},
    storage::{self, Store, directory},
    sync::{Controller, Document},
};
use anyhow::{Context, Result, ensure};
use sallos_ime_core::{
    personal::{Index, Phrase, han},
    session::{Selection, Session},
};
use sallos_ime_ipc::{self as ipc, Action, Channel, Endpoint, View};
use std::{
    collections::HashMap,
    io::{self, ErrorKind},
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

struct Live {
    index: Index,
    epoch: u64,
    apps: Option<HashMap<String, Arc<HashMap<Phrase, u32>>>>,
    candidate_count: usize,
    candidate_font_size: u8,
    show_candidate_numbers: bool,
}

impl Live {
    fn initial(prefs: &Preferences) -> Self {
        Self {
            index: Index::default(),
            epoch: 0,
            apps: None,
            candidate_count: prefs.candidate_count,
            candidate_font_size: prefs.candidate_font_size,
            show_candidate_numbers: prefs.show_candidate_numbers,
        }
    }

    fn new(index: Index, epoch: u64, profile: &Profile) -> Self {
        let apps = profile.app_learning().then(|| {
            profile
                .apps
                .iter()
                .map(|(k, v)| (k.clone(), Profile::app_weights(v)))
                .collect()
        });
        Self {
            index,
            epoch,
            apps,
            ..Self::initial(&profile.preferences)
        }
    }
}
type Shared = Arc<RwLock<Live>>;
enum Work {
    Capture(SyncSender<Result<Data>>),
    Check(SyncSender<Result<()>>),
    Apply(Box<(Document, Document, Index)>, SyncSender<Result<()>>),
    Record(u64, Commit, Option<String>),
    Manage(Request, SyncSender<Reply>),
    Finish,
}

/// Internal channel only. No public IPC client can invoke an unchecked apply.
pub(crate) struct Local(SyncSender<Work>);
impl Local {
    fn run<T>(&self, job: impl FnOnce(SyncSender<Result<T>>) -> Work) -> Result<T> {
        let (send, recv) = mpsc::sync_channel(1);
        self.0
            .try_send(job(send))
            .map_err(|_| anyhow::anyhow!("本机服务繁忙，请稍后重试"))?;
        recv.recv().context("输入服务已退出")?
    }
    pub(crate) fn check(&self) -> Result<()> {
        self.run(Work::Check)
    }
    pub(crate) fn capture(&self) -> Result<Document> {
        Document::read(self.run(Work::Capture)?).context("请检查本机外观、更新或 AI 配置")
    }
    pub(crate) fn apply(&self, old: Document, next: Document) -> Result<()> {
        let index = next.backup.data.index();
        self.run(move |reply| Work::Apply(Box::new((old, next, index)), reply))
    }
}

struct Owner {
    sync: Controller,
    live: Shared,
    store: Store,
    data: Data,
    epoch: u64,
    unreadable: bool,
    dirty: bool,
    failed: bool,
}

impl Owner {
    fn can_sync(&self) -> Result<()> {
        ensure!(
            !self.unreadable && !self.failed,
            "本机数据读写异常，已暂停同步"
        );
        ensure!(!self.data.profile.preferences.private, "隐私模式下暂停同步");
        Ok(())
    }

    fn apply_sync(&mut self, old: Document, next: Document, index: Index) -> Result<()> {
        self.can_sync()?;
        let _preferences = storage::lock_preferences(&storage::preferences_directory()?)?;
        ensure!(
            Document::read(self.data.clone())? == old,
            "本机资料刚刚更新，稍后重新同步"
        );
        let data = &next.backup.data;
        let changed = data != &self.data;
        old.install(&next, || {
            if changed {
                self.store.save(data, data.library != self.data.library)?;
            }
            Ok(())
        })
        .context("应用同步资料失败，请检查本机数据目录")?;
        if changed {
            self.data = next.backup.data;
            self.dirty = false;
            // A background refresh must leave an in-flight composition's
            // candidate page and insertion acknowledgement valid. Only an
            // explicit local settings change advances the composition epoch.
            self.publish_index(index);
        }
        self.sync.applied();
        Ok(())
    }

    fn publish_index(&mut self, index: Index) {
        let next = Live::new(index, self.epoch, &self.data.profile);
        let old = std::mem::replace(&mut *self.live.write().unwrap(), next);
        drop(old);
    }

    fn record(&mut self, event: Commit, trial: bool, app: Option<String>) {
        let preferences = &self.data.profile.preferences;
        if self.unreadable || preferences.private {
            return;
        }
        if preferences.statistics && event.characters > 0 {
            self.dirty = true
        }
        if let Some(change) = self.data.profile.record(&event, trial) {
            let profile = &mut self.data.profile;
            let update = app.and_then(|id| {
                profile.remember_app(&id, &event.selection.as_ref()?.phrase);
                Some((id.clone(), Profile::app_weights(profile.apps.get(&id)?)))
            });
            let mut live = self.live.write().unwrap();
            if let Some(apps) = &mut live.apps {
                if let Some(old) = &change.evicted {
                    for weights in apps.values_mut() {
                        if weights.contains_key(old) {
                            Arc::make_mut(weights).remove(old);
                        }
                    }
                }
                if let Some((id, scores)) = update {
                    apps.retain(|k, _| profile.apps.contains_key(k));
                    apps.insert(id, scores);
                }
            }
            change.apply(&mut live.index);
            self.dirty = true;
        }
    }

    fn flush(&mut self) {
        if self.dirty {
            self.failed = self.store.save(&self.data, false).is_err();
            self.dirty = self.failed;
        }
    }

    fn manage(&mut self, req: Request, stop: &AtomicBool) -> Result<Reply> {
        match req {
            Request::Sync(command) => return Ok(Reply::Sync(self.sync.submit(command)?)),
            Request::Read => self.flush(),
            Request::Exit => {
                self.flush();
                ensure!(!self.failed, "保存失败，服务暂未退出");
                stop.store(true, Ordering::Release);
                return Ok(Reply::Done);
            }
            Request::Trial(phrase, assembled) => {
                return self.manage(
                    Request::TrialCommit {
                        characters: 0,
                        learn: Some((phrase, assembled)),
                    },
                    stop,
                );
            }
            Request::TrialCommit { characters, learn } => {
                ensure!(
                    !self.unreadable
                        && characters <= 96
                        && learn.as_ref().is_none_or(|(phrase, _)| phrase.valid()),
                    "试打记录无效或配置不可用"
                );
                self.record(
                    Commit {
                        day: today(),
                        characters,
                        letters: 0,
                        active_ms: 0,
                        selection: learn.map(|(phrase, assembled)| Selection { phrase, assembled }),
                    },
                    true,
                    None,
                );
                return Ok(Reply::Done);
            }
            Request::Change(change) => {
                ensure!(
                    !self.unreadable || matches!(*change, Change::Restore(_)),
                    "请从完整个人备份恢复，原始文件已保留"
                );
                let rebuild = !matches!(*change, Change::Classify(_));
                let next = self.data.changed(*change)?;
                let index = rebuild.then(|| next.index());
                if self.unreadable {
                    self.store.preserve_unreadable()?;
                }
                let packs_changed = !Arc::ptr_eq(&next.library, &self.data.library);
                self.store.save(&next, packs_changed)?;
                self.data = next;
                self.unreadable = false;
                self.dirty = false;
                self.failed = false;
                if let Some(index) = index {
                    self.epoch = self.epoch.wrapping_add(1);
                    self.publish_index(index);
                }
            }
        }
        let warning = if self.unreadable {
            "无法打开本机配置。已保留原文件，暂停学习和统计，请从备份恢复。"
        } else if self.failed {
            "配置写入失败，正在重试。请检查磁盘空间和权限。"
        } else {
            ""
        };
        Ok(Reply::State(Box::new(Snapshot {
            data: self.data.clone(),
            warning: warning.into(),
            sync_generation: self.sync.generation(),
        })))
    }

    fn run(mut self, rx: Receiver<Work>, stop: Arc<AtomicBool>) {
        let mut previous = Instant::now();
        loop {
            let job = rx.recv_timeout(Duration::from_millis(800));
            match job {
                Ok(Work::Capture(reply)) => {
                    self.flush();
                    let _ = reply.send(self.can_sync().map(|_| self.data.clone()));
                }
                Ok(Work::Check(reply)) => {
                    let _ = reply.send(self.can_sync());
                }
                Ok(Work::Apply(values, reply)) => {
                    let (old, next, index) = *values;
                    let _ = reply.send(self.apply_sync(old, next, index));
                }
                Ok(Work::Record(epoch, event, app)) => {
                    if epoch == self.epoch {
                        self.record(event, false, app)
                    }
                }
                Ok(Work::Manage(req, reply)) => {
                    let result = self
                        .manage(req, &stop)
                        .unwrap_or_else(|err| Reply::Error(err.to_string()));
                    let _ = reply.send(result);
                }
                Ok(Work::Finish) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if previous.elapsed() >= Duration::from_millis(800) {
                self.flush();
                previous = Instant::now();
            }
        }
        self.flush();
    }
}

const IDLE: Duration = Duration::from_secs(180);
const SHORT: Duration = Duration::from_secs(3);

fn valid(action: Action) -> bool {
    match action {
        Action::Type(c) => c.is_ascii_lowercase() || c == '\'',
        Action::Choose(n) => n < ipc::MAX_PAGE_SIZE,
        Action::Punctuation(c) => Action::supported_punctuation(c),
        _ => true,
    }
}

fn client(channel: Channel, ep: &Endpoint, live: &Shared, tx: SyncSender<Work>) -> io::Result<()> {
    let mut header = channel.header(SHORT)?;
    if header.0 == ipc::ADMIN {
        ep.authorize_admin(&channel)?;
        let body = channel.body(header.1, ipc::ADMIN_LIMIT, ipc::ADMIN_TIMEOUT)?;
        let req: Request = serde_json::from_slice(&body).map_err(|_| ipc::invalid())?;
        let (send, recv) = mpsc::sync_channel(1);
        tx.try_send(Work::Manage(req, send))
            .map_err(|_| ipc::invalid())?;
        let reply = recv
            .recv_timeout(ipc::ADMIN_TIMEOUT)
            .map_err(|_| ipc::invalid())?;
        let bytes = serde_json::to_vec(&reply).map_err(|_| ipc::invalid())?;
        return channel.send(ipc::ADMIN, &bytes, ipc::ADMIN_TIMEOUT);
    }
    let mut session = Session::default();
    let mut previous = None;
    let mut active_ms = 0u64;
    let mut letters = 0;
    // Pin pagination and display to this composition. A background sync can
    // publish new preferences while the host is choosing from a visible page.
    let (epoch, contextual, candidate_font_size, show_candidate_numbers) = {
        let state = live.read().unwrap();
        session.set_page_size(state.candidate_count);
        (
            state.epoch,
            state.apps.is_some(),
            state.candidate_font_size,
            state.show_candidate_numbers,
        )
    };
    let app = if contextual {
        channel
            .client_name()
            .map(|name| crate::catalog::digest(name.as_bytes()))
    } else {
        None
    };
    if let Some(id) = &app {
        session.input.set_context(
            live.read()
                .unwrap()
                .apps
                .as_ref()
                .and_then(|m| m.get(id))
                .cloned(),
        );
    }
    loop {
        if header.0 != ipc::INPUT {
            return Err(ipc::invalid());
        }
        let body = channel.body(header.1, 64, SHORT)?;
        let action: Action = serde_json::from_slice(&body).map_err(|_| ipc::invalid())?;
        if !valid(action) {
            return Err(ipc::invalid());
        }
        let now = Instant::now();
        if let Some(last) = previous.replace(now) {
            let delta = now.duration_since(last);
            if delta <= Duration::from_secs(5) {
                active_ms += delta.as_millis() as u64
            }
        }
        if matches!(action,Action::Type(c) if c.is_ascii_alphabetic()) {
            letters += 1
        }
        let commit = {
            let state = live.read().unwrap();
            if epoch != state.epoch {
                return Err(ipc::invalid());
            }
            session
                .apply_with(action, &state.index)
                .filter(|s| !s.is_empty())
        };
        let input = &session.input;
        let view = View {
            spelling: input.spelling().into(),
            words: input.candidates().into(),
            page: input.page(),
            pages: input.page_count(),
            selected: session.selected,
            singles: input.singles(),
            candidate_font_size,
            show_candidate_numbers,
            commit,
        };
        let bytes = serde_json::to_vec(&view).map_err(|_| ipc::invalid())?;
        if bytes.len() > ipc::INPUT_LIMIT {
            return Err(ipc::invalid());
        }
        channel.send(ipc::INPUT, &bytes, SHORT)?;
        if let Some(text) = &view.commit {
            if channel.receive(0, SHORT)?.0 != ipc::CONFIRM {
                return Err(ipc::invalid());
            }
            let characters = text.chars().filter(|c| han(*c)).count() as u64;
            if characters > 0 {
                let record = Commit {
                    day: today(),
                    characters,
                    active_ms,
                    letters,
                    selection: session.take_selection(),
                };
                // Never block the host on a slow disk or an administrative import.
                let _ = tx.try_send(Work::Record(epoch, record, app.clone()));
            }
            active_ms = 0;
            letters = 0;
            channel.send(ipc::CONFIRMED, &[], SHORT)?;
        }
        if !view.pending() {
            return Ok(());
        }
        header = channel.header(IDLE)?;
    }
}

pub fn serve(stop: Arc<AtomicBool>, ready: impl FnOnce()) -> Result<()> {
    let ep = Endpoint::local()?;
    ensure!(
        !ep.elevated() || ipc::isolated_dir().is_some(),
        "请使用普通用户启动"
    );
    let mut store = Store::open(directory()?)?;
    // Clients snapshot display settings at the first key. Publish these before
    // opening the pipe, without putting pack loading on the cold connection path.
    let manifest = store.read_manifest();
    let initial = match &manifest {
        Ok(Some(m)) => Live::initial(m.preferences()),
        _ => Live::initial(&Preferences::default()),
    };
    let live = Arc::new(RwLock::new(initial));
    let mut pipe = ep.listen(true)?;
    ready();
    let (tx, rx) = mpsc::sync_channel(512);
    let shared = live.clone();
    let local = Local(tx.clone());
    let exit = stop.clone();
    let owner = thread::spawn(move || {
        let loaded = manifest.and_then(|m| store.finish_load(m));
        let unreadable = loaded.is_err();
        let data = loaded.unwrap_or_default();
        let state = Owner {
            sync: Controller::start(local),
            live: shared,
            data,
            store,
            unreadable,
            dirty: false,
            failed: false,
            epoch: 0,
        };
        let index = state.data.index();
        *state.live.write().unwrap() = Live::new(index, 0, &state.data.profile);
        state.run(rx, exit)
    });
    let count = Arc::new(AtomicUsize::new(0));
    let result = (|| -> Result<()> {
        while !stop.load(Ordering::Acquire) {
            match pipe.accept(&stop) {
                Err(err) if err.kind() == ErrorKind::TimedOut && stop.load(Ordering::Acquire) => {
                    break;
                }
                Err(e) if e.raw_os_error() == Some(232) => {
                    pipe = ep.listen(false)?;
                    continue;
                }
                Err(e) => return Err(e.into()),
                Ok(()) => {}
            }
            let connected = std::mem::replace(&mut pipe, ep.listen(false)?);
            if count.load(Ordering::Relaxed) >= 64 {
                continue;
            }
            count.fetch_add(1, Ordering::Relaxed);
            let (lease, live, tx, ep) = (count.clone(), live.clone(), tx.clone(), ep.clone());
            if thread::Builder::new()
                .name("composition".into())
                .spawn(move || {
                    let _ = client(connected, &ep, &live, tx);
                    lease.fetch_sub(1, Ordering::Relaxed);
                })
                .is_err()
            {
                count.fetch_sub(1, Ordering::Relaxed);
            }
        }
        Ok(())
    })();
    drop(pipe);
    let _ = tx.send(Work::Finish);
    let _ = owner.join();
    result
}
