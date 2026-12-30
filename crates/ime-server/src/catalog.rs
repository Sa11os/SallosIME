//! The same allowlist is used for installed, restored and online dictionaries.
use anyhow::{Result, ensure};
use sallos_ime_core::personal::Phrase;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub const PACK_LIMIT: usize = 4 * 1024 * 1024;
pub const LIBRARY_LIMIT: usize = 16 * 1024 * 1024;
pub const CATALOG_LIMIT: usize = 2 * 1024 * 1024;
pub const MAX_PACKS: usize = 512;
pub const MAX_ENTRIES: usize = 20000;

pub fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

pub fn repository(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    (1..=39).contains(&owner.len())
        && owner
            .split('-')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        && (1..=100).contains(&name.len())
        && !matches!(name, "." | "..")
        && !name.to_ascii_lowercase().ends_with(".git")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn visible(s: &str, max: usize) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= max
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub id: String,
    pub title: String,
    pub version: String,
    pub author: String,
    pub license: String,
    pub source: String,
    pub description: String,
    pub tags: Vec<String>,
}

impl Meta {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=48).contains(&self.id.len())
                && self.id.split('-').all(|p| !p.is_empty()
                    && p.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())),
            "词库 ID 无效"
        );
        ensure!(
            visible(&self.title, 40)
                && visible(&self.author, 60)
                && visible(&self.license, 80)
                && visible(&self.description, 180)
                && visible(&self.source, 400)
                && (self.source == "original" || self.source.starts_with("https://"))
                && self.tags.len() <= 12
                && self.tags.iter().all(|t| visible(t, 24)),
            "词库来源、许可或说明不完整"
        );
        ensure!(
            self.version.len() <= 32
                && Version::parse(&self.version)
                    .is_ok_and(|v| v.pre.is_empty() && v.build.is_empty()),
            "请使用正式词库版本号"
        );
        Ok(())
    }

    pub fn search_text(&self) -> String {
        format!(
            "{} {} {} {} {}",
            self.id,
            self.title,
            self.author,
            self.description,
            self.tags.join(" ")
        )
        .to_lowercase()
    }

    pub fn matches(&self, query: &str) -> bool {
        if query.trim().is_empty() {
            return true;
        }
        let s = self.search_text();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|q| s.contains(q))
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub text: String,
    pub pinyin: String,
    pub weight: u16,
}
impl Entry {
    pub fn phrase(&self) -> Phrase {
        Phrase {
            text: self.text.clone(),
            pinyin: self.pinyin.clone(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub schema: u32,
    pub meta: Meta,
    pub entries: Vec<Entry>,
}
impl Pack {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= PACK_LIMIT, "单个词库不能超过 4 MiB");
        let pack: Pack =
            serde_json::from_slice(bytes).map_err(|_| anyhow::anyhow!("词库格式不正确"))?;
        pack.validate()?;
        Ok(pack)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.schema == 1 && (1..=MAX_ENTRIES).contains(&self.entries.len()),
            "词库版本不兼容或词数超限"
        );
        self.meta.validate()?;
        let mut seen = HashSet::new();
        for (i, entry) in self.entries.iter().enumerate() {
            ensure!(
                (1..=1000).contains(&entry.weight)
                    && entry.phrase().valid()
                    && seen.insert((&entry.pinyin, &entry.text)),
                "第 {} 条词语、注音或权重不正确，或有重复",
                i + 1
            );
        }
        ensure!(serde_json::to_vec(self)?.len() <= PACK_LIMIT, "词库过大");
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    pub meta: Meta,
    pub count: usize,
    pub sha256: String,
}
impl Listing {
    pub fn verify(&self, bytes: &[u8]) -> Result<Pack> {
        ensure!(
            bytes.len() <= PACK_LIMIT && digest(bytes) == self.sha256,
            "词库校验失败，请重新获取目录"
        );
        let pack = Pack::parse(bytes)?;
        ensure!(
            pack.meta == self.meta && pack.entries.len() == self.count,
            "词库与目录信息不一致"
        );
        Ok(pack)
    }
    pub fn path(&self) -> String {
        format!("packs/{}-{}.json", self.meta.id, self.meta.version)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema: u32,
    pub dictionaries: Vec<Listing>,
}
impl Catalog {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= CATALOG_LIMIT, "在线目录超过大小限制");
        let c: Catalog =
            serde_json::from_slice(bytes).map_err(|_| anyhow::anyhow!("无法读取词库目录"))?;
        ensure!(
            c.schema == 1 && c.dictionaries.len() <= 4096,
            "目录格式或数量不支持"
        );
        let mut ids = HashSet::new();
        for item in &c.dictionaries {
            item.meta.validate()?;
            ensure!(
                ids.insert(&item.meta.id)
                    && (1..=MAX_ENTRIES).contains(&item.count)
                    && item.sha256.len() == 64
                    && item
                        .sha256
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "目录 ID 重复、词数或校验值有误"
            );
        }
        Ok(c)
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    pub enabled: bool,
    pub pack: Pack,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Library {
    pub schema: u32,
    pub packs: Vec<Installed>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            schema: 1,
            packs: vec![],
        }
    }
}
impl Library {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.schema == 1
                && self.packs.len() <= MAX_PACKS
                && self
                    .packs
                    .iter()
                    .map(|p| p.pack.entries.len())
                    .sum::<usize>()
                    <= 120000,
            "词库备份版本不兼容或总词数超限"
        );
        ensure!(
            serde_json::to_vec(self)?.len() <= LIBRARY_LIMIT,
            "词库集合超过 16 MiB"
        );
        let mut ids = HashSet::new();
        for p in &self.packs {
            ensure!(ids.insert(&p.pack.meta.id), "重复词库 ID");
            p.pack.validate()?;
        }
        Ok(())
    }

    pub fn install(&mut self, pack: Pack) -> Result<()> {
        pack.validate()?;
        if let Some(old) = self
            .packs
            .iter_mut()
            .find(|p| p.pack.meta.id == pack.meta.id)
        {
            ensure!(
                Version::parse(&pack.meta.version)? > Version::parse(&old.pack.meta.version)?,
                "相同或更旧的版本，已保留原词库"
            );
            old.pack = pack;
        } else {
            self.packs.push(Installed {
                enabled: false,
                pack,
            });
        }
        self.validate()
    }
}
