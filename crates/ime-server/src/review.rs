//! Classification is metadata only. No AI address, credentials or model output
//! is accepted by the input service.
use crate::profile::Profile;
use crate::{
    catalog::Library,
    profile::{Data, MAX_WORDS},
};
use anyhow::{Result, ensure};
use sallos_ime_core::personal::Phrase;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::HashSet;

pub const BATCH: usize = 20;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    Name,
    Phrase,
    Other,
    Noise,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Name, Self::Phrase, Self::Other, Self::Noise];
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "姓名",
            Self::Phrase => "词组",
            Self::Other => "其他",
            Self::Noise => "疑似误记",
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Record {
    Memory(Phrase),
    Frequent(String),
}

impl Record {
    pub fn text(&self) -> &str {
        match self {
            Self::Memory(p) => &p.text,
            Self::Frequent(text) => text,
        }
    }

    pub fn pinyin(&self) -> Option<&str> {
        match self {
            Self::Memory(p) => Some(&p.pinyin),
            Self::Frequent(_) => None,
        }
    }

    // Only memory keys contain a separator. Valid words contain Han characters only.
    pub fn key(&self) -> String {
        match self {
            Self::Memory(p) => memory_key(p),
            Self::Frequent(text) => text.clone(),
        }
    }
}

pub fn memory_key(p: &Phrase) -> String {
    format!("{}:{}", p.text, p.pinyin)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Revision {
    pub record: Record,
    pub before: Option<Kind>,
    pub after: Kind,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tuning {
    pub phrase: Phrase,
    pub uses: u32,
    pub base: u16,
    pub before: u16,
    pub after: u16,
}

pub(crate) fn installed_keys(library: &Library) -> HashSet<String> {
    library
        .packs
        .iter()
        .flat_map(|p| &p.pack.entries)
        .map(|e| memory_key(&e.phrase()))
        .collect()
}

impl Data {
    pub(crate) fn validate_weights(&self) -> Result<()> {
        let prefs = &self.profile.weights;
        if !prefs.is_empty() {
            ensure!(
                prefs.len() <= MAX_WORDS && prefs.values().all(|w| (1..=1000).contains(w)),
                "个人权重无效或超过上限"
            );
            let keys = installed_keys(&self.library);
            ensure!(
                prefs.keys().all(|key| keys.contains(key)),
                "个人权重对应的词条不存在"
            );
        }
        Ok(())
    }

    // Merge duplicates just like Index. Keep the downloaded pack untouched.
    pub fn tuning(&self) -> Vec<Tuning> {
        let p = &self.profile;
        if p.preferences.private {
            return Vec::new();
        }
        let habits: HashMap<_, _> = p.words.iter().map(|h| (&h.phrase, h)).collect();
        let mut weights = HashMap::<Phrase, u16>::new();
        for entry in self
            .library
            .packs
            .iter()
            .filter(|pack| pack.enabled)
            .flat_map(|pack| &pack.pack.entries)
        {
            let weight = weights.entry(entry.phrase()).or_default();
            *weight = (*weight).max(entry.weight);
        }
        let mut items = Vec::with_capacity(weights.len());
        for (phrase, base) in weights {
            let habit = habits.get(&phrase);
            if habit.is_some_and(|h| h.pinned) {
                continue;
            }
            let uses = habit.map_or(0, |h| h.uses);
            let before = p.weights.get(&memory_key(&phrase)).copied().unwrap_or(base);
            items.push(Tuning {
                phrase,
                base,
                uses,
                before,
                after: before,
            });
        }
        items
    }

    pub fn check_tuning(&self, edits: &[Tuning]) -> Result<()> {
        ensure!(!self.profile.preferences.private, "隐私模式下暂停调权");
        ensure!((1..=BATCH).contains(&edits.len()), "请选择本批要调整的词");
        let mut pending = HashMap::new();
        for e in edits {
            ensure!(
                (1..=1000).contains(&e.after)
                    && e.before.abs_diff(e.after) <= 150
                    && pending.insert(&e.phrase, e).is_none(),
                "权重超出范围或词条重复"
            );
        }
        // Only validate the requested terms. Avoid cloning all installed words
        // on the service owner thread during a small batch update.
        let p = &self.profile;
        let mut bases: HashMap<_, u16> = edits
            .iter()
            .map(|e| ((&e.phrase.text, &e.phrase.pinyin), 0))
            .collect();
        for entry in self
            .library
            .packs
            .iter()
            .filter(|p| p.enabled)
            .flat_map(|p| &p.pack.entries)
        {
            if let Some(weight) = bases.get_mut(&(&entry.text, &entry.pinyin)) {
                *weight = (*weight).max(entry.weight);
            }
        }
        for (phrase, e) in pending {
            let base = bases[&(&phrase.text, &phrase.pinyin)];
            let before = p.weights.get(&memory_key(phrase)).copied().unwrap_or(base);
            let habit = p.words.iter().find(|h| &h.phrase == phrase);
            ensure!(
                base > 0 && !habit.is_some_and(|h| h.pinned),
                "词条已置顶、停用或移除，请重新整理"
            );
            ensure!(
                (before, base, habit.map_or(0, |h| h.uses)) == (e.before, e.base, e.uses),
                "词库、权重或使用次数已变化，请重新整理"
            );
        }
        Ok(())
    }
}

impl Profile {
    pub fn check_review(&self, edits: &[Revision]) -> Result<()> {
        ensure!(!self.preferences.private, "隐私模式已开启，暂停 AI 整理");
        ensure!((1..=BATCH).contains(&edits.len()), "请选择本批要整理的记录");
        let mut seen = HashSet::new();
        for edit in edits {
            let key = edit.record.key();
            let exists = match &edit.record {
                Record::Memory(p) => self.words.iter().any(|h| h.phrase == *p),
                Record::Frequent(text) => self.stats.frequent.contains_key(text),
            };
            ensure!(
                exists && self.labels.get(&key).copied() == edit.before && seen.insert(key),
                "记录或分类已变更，请刷新后重新审查"
            );
        }
        Ok(())
    }

    pub(crate) fn check_labels(&self) -> Result<()> {
        if self.labels.is_empty() {
            return Ok(());
        }
        let keys: HashSet<_> = self.words.iter().map(|h| memory_key(&h.phrase)).collect();
        ensure!(
            self.labels
                .keys()
                .all(|k| keys.contains(k) || self.stats.frequent.contains_key(k)),
            "分类对应的记录不存在"
        );
        Ok(())
    }
}
