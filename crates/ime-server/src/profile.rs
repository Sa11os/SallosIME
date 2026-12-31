use crate::catalog::{Library, Pack, repository};
use crate::review::{Kind, Revision, memory_key};
use anyhow::{Result, bail, ensure};
use sallos_ime_core::{
    CANDIDATE_FONT_SIZES, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE, MIN_PAGE_SIZE,
    personal::{Habit, Index, MAX_PHRASE, Phrase, han},
    session::Selection,
};
use sallos_ime_ipc::candidate_defaults;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

pub const MAX_WORDS: usize = 16000;
pub const BACKUP_LIMIT: usize = 28 * 1024 * 1024;

fn default_count() -> usize {
    DEFAULT_PAGE_SIZE
}

fn is_default_count(count: &usize) -> bool {
    *count == DEFAULT_PAGE_SIZE
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub per_app: bool,
    pub learning: bool,
    pub statistics: bool,
    #[serde(default)]
    pub trial_learning: bool,
    pub private: bool,
    pub strength: u16,
    #[serde(default = "default_count", skip_serializing_if = "is_default_count")]
    pub candidate_count: usize,
    #[serde(
        default = "candidate_defaults::font_size",
        skip_serializing_if = "candidate_defaults::is_default_font"
    )]
    pub candidate_font_size: u8,
    #[serde(
        default = "candidate_defaults::numbers",
        skip_serializing_if = "candidate_defaults::is_default_numbers"
    )]
    pub show_candidate_numbers: bool,
    pub repository: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            per_app: false,
            learning: true,
            statistics: true,
            trial_learning: false,
            private: false,
            strength: 100,
            candidate_count: DEFAULT_PAGE_SIZE,
            candidate_font_size: candidate_defaults::font_size(),
            show_candidate_numbers: candidate_defaults::numbers(),
            repository: option_env!("SALLOS_IME_DICTIONARIES")
                .filter(|r| repository(r))
                .unwrap_or("Sa11os/SallosIME")
                .into(),
        }
    }
}

impl Preferences {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            repository(&self.repository) && (25..=200).contains(&self.strength),
            "仓库或记忆强度无效"
        );
        ensure!(
            (MIN_PAGE_SIZE..=MAX_PAGE_SIZE).contains(&self.candidate_count)
                && CANDIDATE_FONT_SIZES.contains(&self.candidate_font_size),
            "候选数量或字号无效"
        );
        Ok(())
    }
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Totals {
    pub characters: u64,
    pub selections: u64,
    pub letters: u64,
    pub active_ms: u64,
    pub timed_characters: u64,
}

impl Totals {
    pub fn speed(&self) -> Option<f64> {
        (self.active_ms > 0).then(|| self.timed_characters as f64 * 60000. / self.active_ms as f64)
    }
    pub fn keys_per_char(&self) -> Option<f64> {
        (self.characters > 0).then(|| self.letters as f64 / self.characters as f64)
    }
    fn add(&mut self, commit: &Commit) {
        self.characters = self.characters.saturating_add(commit.characters);
        self.selections = self.selections.saturating_add(1);
        self.letters = self.letters.saturating_add(commit.letters);
        if commit.active_ms > 0 {
            self.active_ms = self.active_ms.saturating_add(commit.active_ms);
            self.timed_characters = self.timed_characters.saturating_add(commit.characters);
        }
    }
}

/// Trial confirmations never enter the system speed, ranking or word history.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TrialTotals {
    pub characters: u64,
    pub selections: u64,
    pub(crate) day: u32,
    pub(crate) daily: u64,
}

impl TrialTotals {
    pub fn on_day(&self, day: u32) -> u64 {
        if self.day == day { self.daily } else { 0 }
    }

    fn add(&mut self, commit: &Commit) {
        self.daily = self.on_day(commit.day).saturating_add(commit.characters);
        self.day = commit.day;
        self.characters = self.characters.saturating_add(commit.characters);
        self.selections = self.selections.saturating_add(1);
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Statistics {
    pub all: Totals,
    pub days: BTreeMap<u32, Totals>,
    pub frequent: HashMap<String, u32>,
    #[serde(default, skip_serializing_if = "TrialTotals::is_empty")]
    pub trial: TrialTotals,
}
impl Statistics {
    fn add(&mut self, commit: &Commit, labels: &mut BTreeMap<String, Kind>) {
        self.all.add(commit);
        self.days.entry(commit.day).or_default().add(commit);
        while self.days.len() > 90 {
            self.days.pop_first();
        }
        if let Some(word) = &commit.selection {
            let text = &word.phrase.text;
            if self.frequent.len() >= MAX_WORDS && !self.frequent.contains_key(text) {
                if let Some(key) = self
                    .frequent
                    .iter()
                    .min_by_key(|(_, n)| **n)
                    .map(|(k, _)| k.clone())
                {
                    self.frequent.remove(&key);
                    labels.remove(&key);
                }
            }
            let n = self.frequent.entry(text.clone()).or_default();
            *n = n.saturating_add(1);
        }
    }
    pub fn top(&self, limit: usize) -> Vec<(&str, u32)> {
        let mut words: Vec<_> = self
            .frequent
            .iter()
            .map(|(s, n)| (s.as_str(), *n))
            .collect();
        words.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        words.truncate(limit);
        words
    }
}

pub fn today() -> u32 {
    let mut now = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut now) };
    u32::from(now.wYear) * 10000 + u32::from(now.wMonth) * 100 + u32::from(now.wDay)
}

pub struct Commit {
    pub day: u32,
    pub characters: u64,
    pub letters: u64,
    pub active_ms: u64,
    pub selection: Option<Selection>,
}

pub struct Learned {
    habit: Habit,
    pub(crate) evicted: Option<Phrase>,
}

impl Learned {
    pub fn apply(self, index: &mut Index) {
        if let Some(old) = self.evicted {
            index.forget(&old);
        }
        index.remember(&self.habit);
    }
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub preferences: Preferences,
    pub serial: u64,
    pub words: Vec<Habit>,
    pub stats: Statistics,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, Kind>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub weights: BTreeMap<String, u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub apps: BTreeMap<String, Vec<(Phrase, u32)>>,
}

impl Profile {
    pub fn app_learning(&self) -> bool {
        self.preferences.per_app && self.preferences.learning && !self.preferences.private
    }

    pub fn app_weights(recent: &[(Phrase, u32)]) -> Arc<HashMap<Phrase, u32>> {
        Arc::new(recent.iter().cloned().collect())
    }

    pub fn remember_app(&mut self, app: &str, phrase: &Phrase) {
        if !self.app_learning() || !valid_app(app) || !phrase.valid() {
            return;
        }
        if self.apps.len() >= 64 && !self.apps.contains_key(app) {
            let key = self
                .apps
                .iter()
                .min_by_key(|(_, v)| v.len())
                .unwrap()
                .0
                .clone();
            self.apps.remove(&key);
        }
        let recent = self.apps.entry(app.to_owned()).or_default();
        // Decay aggregate scores on confirmed selections, without saving a history.
        recent.retain_mut(|(_, score)| {
            *score = *score * 98 / 100;
            *score > 0
        });
        if let Some((_, score)) = recent.iter_mut().find(|(p, _)| p == phrase) {
            *score = (*score + 32).min(75);
        } else {
            recent.push((phrase.clone(), 32));
        }
    }

    fn forget_app_word(&mut self, phrase: &Phrase) {
        self.apps.retain(|_, recent| {
            recent.retain(|(p, _)| p != phrase);
            !recent.is_empty()
        });
    }

    pub fn validate(&self) -> Result<()> {
        self.preferences.validate()?;
        ensure!(
            self.words.len() <= MAX_WORDS
                && self.stats.frequent.len() <= MAX_WORDS
                && self.stats.days.len() <= 90,
            "个人配置超出容量限制"
        );
        let mut seen = HashSet::new();
        ensure!(
            self.words.iter().all(|w| w.phrase.valid()
                && seen.insert(&w.phrase)
                && w.last <= self.serial
                && (w.uses > 0 || w.pinned)),
            "记忆条目无效或重复"
        );
        self.check_labels()?;
        ensure!(
            self.apps.len() <= 64
                && self.apps.iter().all(|(id, recent)| valid_app(id)
                    && (1..=64).contains(&recent.len())
                    && recent
                        .iter()
                        .all(|(p, n)| seen.contains(p) && (1..=75).contains(n))),
            "分软件学习记录无效"
        );
        let trial = &self.stats.trial;
        ensure!(
            trial.is_empty()
                || ((19000101..=99991231).contains(&trial.day)
                    && (1..=trial.characters).contains(&trial.daily)
                    && (1..=trial.characters).contains(&trial.selections)),
            "试打统计无效"
        );
        ensure!(
            self.stats.frequent.iter().all(|(s, n)| *n != 0
                && (1..=MAX_PHRASE).contains(&s.chars().count())
                && s.chars().all(han))
                && self
                    .stats
                    .days
                    .keys()
                    .all(|d| (19000101..=99991231).contains(d)),
            "统计数据无效"
        );
        Ok(())
    }

    // Only the worker owning this profile may mutate it. Never join adjacent
    // applications, controls or independent spelling sessions.
    pub fn record(&mut self, commit: &Commit, trial: bool) -> Option<Learned> {
        let p = &self.preferences;
        if p.private {
            return None;
        }
        if p.statistics && commit.characters > 0 {
            if trial {
                self.stats.trial.add(commit);
            } else {
                self.stats.add(commit, &mut self.labels);
            }
        }
        let s = commit.selection.as_ref()?;
        if !p.learning || (trial && !p.trial_learning) || !s.phrase.valid() {
            return None;
        }
        let mut evicted = None;
        let index = if let Some(i) = self.words.iter().position(|h| h.phrase == s.phrase) {
            i
        } else {
            if self.words.len() >= MAX_WORDS {
                let i = self
                    .words
                    .iter()
                    .enumerate()
                    .filter(|(_, h)| !h.pinned)
                    .min_by_key(|(_, h)| h.last.saturating_add(u64::from(h.uses.min(64)) * 32))?
                    .0;
                let removed = self.words.swap_remove(i).phrase;
                self.labels.remove(&memory_key(&removed));
                self.forget_app_word(&removed);
                evicted = Some(removed);
            }
            self.words.push(Habit {
                phrase: s.phrase.clone(),
                uses: 0,
                last: 0,
                assembled: false,
                pinned: false,
            });
            self.words.len() - 1
        };
        self.serial = self.serial.saturating_add(1);
        let h = &mut self.words[index];
        h.uses = h.uses.saturating_add(1);
        h.assembled |= s.assembled;
        h.last = self.serial;
        Some(Learned {
            habit: h.clone(),
            evicted,
        })
    }
}

fn valid_app(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Data {
    pub profile: Profile,
    pub library: Arc<Library>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Backup {
    pub format: String,
    pub schema: u32,
    pub data: Data,
    pub appearance: String,
    pub automatic: bool,
}
impl Backup {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= BACKUP_LIMIT, "备份超过容量上限");
        let b: Backup =
            serde_json::from_slice(bytes).map_err(|_| anyhow::anyhow!("无法读取个人备份"))?;
        ensure!(
            b.format == "SallosIME"
                && b.schema == 1
                && matches!(&*b.appearance, "light" | "dark" | "system"),
            "备份格式或版本不兼容"
        );
        b.data.validate()?;
        Ok(b)
    }
}

#[derive(Serialize, Deserialize)]
pub enum Change {
    Preferences {
        expected: Preferences,
        next: Preferences,
    },
    Pin(Phrase, bool),
    Edit(Phrase, Phrase),
    Forget(Phrase),
    Classify(Vec<Revision>),
    Tune(Vec<crate::review::Tuning>),
    ResetWeights,
    ClearApps,
    ClearLearned,
    ClearStatistics,
    Install(Pack),
    Enable(String, bool),
    Remove(String),
    ReplaceLibrary(Library),
    Restore(Data),
}

impl Data {
    pub fn validate(&self) -> Result<()> {
        self.profile.validate()?;
        self.library.validate()?;
        self.validate_weights()?;
        ensure!(
            serde_json::to_vec(self)?.len() + 1024 <= BACKUP_LIMIT,
            "配置过大"
        );
        Ok(())
    }

    pub fn index(&self) -> Index {
        let p = &self.profile;
        let mut index = Index::new(p.serial, p.preferences.strength);
        for installed in self.library.packs.iter().filter(|p| p.enabled) {
            for e in &installed.pack.entries {
                let phrase = e.phrase();
                let weight = if p.preferences.private || p.weights.is_empty() {
                    e.weight
                } else {
                    p.weights
                        .get(&memory_key(&phrase))
                        .copied()
                        .unwrap_or(e.weight)
                };
                index.add_pack(phrase, weight)
            }
        }
        if !p.preferences.private {
            for h in &p.words {
                if h.pinned || p.preferences.learning {
                    index.remember(h)
                }
            }
        }
        index
    }

    /// Apply against a staging copy, then validate before swapping the live index.
    pub fn changed(&self, change: Change) -> Result<Self> {
        let mut d = self.clone();
        let p = &mut d.profile;
        match change {
            Change::Preferences { expected, next } => {
                // A second settings window must never silently undo a privacy toggle.
                ensure!(
                    p.preferences == expected,
                    "其他窗口已修改设置，请刷新后重试"
                );
                p.preferences = next;
            }
            Change::Pin(phrase, pinned) => {
                ensure!(phrase.valid(), "请按每个汉字一个音节填写拼音，以空格分开");
                if let Some(h) = p.words.iter_mut().find(|h| h.phrase == phrase) {
                    h.pinned = pinned;
                    if !pinned && h.uses == 0 {
                        p.labels.remove(&memory_key(&phrase));
                        p.forget_app_word(&phrase);
                        p.words.retain(|h| h.phrase != phrase)
                    }
                } else if pinned {
                    p.words.push(Habit {
                        phrase,
                        pinned: true,
                        assembled: false,
                        uses: 0,
                        last: p.serial,
                    });
                } else {
                    bail!("未找到该词")
                }
            }
            Change::Edit(before, after) => {
                ensure!(after.valid(), "请检查词语和注音");
                ensure!(
                    before == after || !p.words.iter().any(|w| w.phrase == after),
                    "已经有相同词条"
                );
                let word = p
                    .words
                    .iter_mut()
                    .find(|w| w.phrase == before)
                    .ok_or_else(|| anyhow::anyhow!("原词条已移除"))?;
                if before != after {
                    p.labels.remove(&memory_key(&before));
                }
                word.phrase = after;
                word.pinned = true;
                if word.phrase != before {
                    p.forget_app_word(&before);
                }
            }
            Change::Forget(phrase) => {
                p.forget_app_word(&phrase);
                p.labels.remove(&memory_key(&phrase));
                p.labels.remove(&phrase.text);
                p.words.retain(|h| h.phrase != phrase);
                p.stats.frequent.remove(&phrase.text);
            }
            Change::Tune(edits) => {
                self.check_tuning(&edits)?;
                for edit in edits {
                    let key = memory_key(&edit.phrase);
                    if edit.after == edit.base {
                        p.weights.remove(&key);
                    } else {
                        p.weights.insert(key, edit.after);
                    }
                }
            }
            Change::ResetWeights => p.weights.clear(),
            Change::Classify(edits) => {
                p.check_review(&edits)?;
                for edit in edits {
                    p.labels.insert(edit.record.key(), edit.after);
                }
            }
            Change::ClearApps => p.apps.clear(),
            Change::ClearLearned => {
                p.apps.clear();
                for h in p.words.iter().filter(|h| !h.pinned) {
                    p.labels.remove(&memory_key(&h.phrase));
                }
                p.words.retain(|h| h.pinned);
                for w in &mut p.words {
                    w.uses = 0;
                    w.last = 0;
                    w.assembled = false
                }
                p.serial = 0;
            }
            Change::ClearStatistics => {
                p.labels.retain(|key, _| key.contains(':'));
                p.stats = Statistics::default();
            }
            Change::Install(pack) => Arc::make_mut(&mut d.library).install(pack)?,
            Change::Enable(id, value) => {
                let item = Arc::make_mut(&mut d.library)
                    .packs
                    .iter_mut()
                    .find(|p| p.pack.meta.id == id)
                    .ok_or_else(|| anyhow::anyhow!("未安装该词库"))?;
                item.enabled = value;
            }
            Change::Remove(id) => Arc::make_mut(&mut d.library)
                .packs
                .retain(|p| p.pack.meta.id != id),
            Change::ReplaceLibrary(library) => d.library = Arc::new(library),
            Change::Restore(data) => {
                data.validate()?;
                return Ok(data);
            }
        }
        if !Arc::ptr_eq(&self.library, &d.library) && !p.weights.is_empty() {
            let keys = crate::review::installed_keys(&d.library);
            p.weights.retain(|key, _| keys.contains(key));
        }
        d.validate()?;
        Ok(d)
    }
}
