use crate::{
    profile::{Backup, Data},
    storage::{self, atomic, limited, load_private, save_private},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// AI credentials stay out of both this schema and the synchronization protocol.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Document {
    pub backup: Backup,
    ai: Option<[String; 2]>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            backup: Backup {
                format: "SallosIME".into(),
                schema: 1,
                data: Data::default(),
                appearance: "system".into(),
                automatic: true,
            },
            ai: None,
        }
    }
}

// Shared with desktop validation. The endpoint must also be rechecked before
// reusing a machine-local secret with a remotely selected model.
pub fn ai_endpoint(raw: &str) -> Result<reqwest::Url> {
    let invalid = "请填写 HTTPS 接口地址，本机可用 HTTP，请移除账号、参数和片段";
    ensure!(
        raw.len() <= 256 && !raw.contains(char::is_whitespace) && !raw.contains('\\'),
        "{invalid}"
    );
    let mut url = reqwest::Url::parse(raw).ok().context(invalid)?;
    ensure!(
        url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && (url.scheme() == "https"
                || (url.scheme() == "http"
                    && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")))),
        "{invalid}"
    );
    let path = url.path().trim_end_matches('/');
    let path = if path.is_empty() {
        "/v1/chat/completions".into()
    } else if path.ends_with("/chat/completions") {
        path.to_owned()
    } else {
        format!("{path}/chat/completions")
    };
    url.set_path(&path);
    Ok(url)
}

fn ai_file(root: &Path) -> Result<Option<[String; 3]>> {
    let p = root.join("ai-service.dat");
    if !p.try_exists()? {
        return Ok(None);
    }
    let data = load_private(&p)?;
    Ok(Some(serde_json::from_slice(&data)?))
}

fn preference(root: &Path, name: &str, default: &str) -> Result<String> {
    let path = root.join(name);
    if !path.try_exists()? {
        return Ok(default.into());
    }
    Ok(String::from_utf8(limited(&path, 32)?)?)
}

impl Document {
    pub(super) fn validate(&self) -> Result<()> {
        let b = &self.backup;
        ensure!(
            b.format == "SallosIME"
                && b.schema == 1
                && matches!(b.appearance.as_str(), "system" | "light" | "dark")
                && !b.data.profile.preferences.private,
            "同步配置无效"
        );
        self.validate_ai()?;
        b.data.validate()
    }

    fn validate_ai(&self) -> Result<()> {
        if let Some([url, model]) = &self.ai {
            ai_endpoint(url)?;
            ensure!(
                !model.trim().is_empty()
                    && model.chars().count() <= 256
                    && !model.contains(char::is_control),
                "AI 配置无效"
            );
        }
        Ok(())
    }

    pub(crate) fn read(data: Data) -> Result<Self> {
        let root = storage::directory()?;
        let prefs = storage::preferences_directory()?;
        let mut result = Self::default();
        let b = &mut result.backup;
        b.data = data;
        b.appearance = preference(&prefs, "appearance", "system")?;
        ensure!(
            matches!(b.appearance.as_str(), "system" | "light" | "dark"),
            "请重新保存外观偏好"
        );
        let auto = preference(&prefs, "auto-update", "on")?;
        ensure!(matches!(auto.trim(), "on" | "off"), "请重新保存更新偏好");
        b.automatic = auto.trim() == "on";
        result.ai = ai_file(&root)?.map(|[url, model, _]| [url, model]);
        result.validate_ai()?;
        Ok(result)
    }

    pub(super) fn merge(&self, base: &Self, remote: &Self) -> Result<Self> {
        let ai = if self.ai == base.ai {
            remote.ai.clone()
        } else {
            ensure!(remote.ai == base.ai || self.ai == remote.ai, "AI 配置冲突");
            self.ai.clone()
        };
        Ok(Self {
            backup: super::merge::merge(&base.backup, &self.backup, &remote.backup)?,
            ai,
        })
    }

    /// Run on the single local writer, after the compare-and-swap check.
    /// Recover the desktop files on failure, including the previous local key.
    pub(crate) fn install(&self, next: &Self, commit: impl FnOnce() -> Result<()>) -> Result<()> {
        let root = storage::directory()?;
        let prefs = storage::preferences_directory()?;
        let ai_path = root.join("ai-service.dat");
        let old_ai = ai_file(&root)?;
        let updated_ai = if let Some([url, model]) = &next.ai {
            let mut key = String::new();
            if let Some([old_url, _, old_key]) = &old_ai
                && ai_endpoint(old_url)? == ai_endpoint(url)?
            {
                key.clone_from(old_key);
            }
            Some([url.clone(), model.clone(), key])
        } else {
            None
        };
        save_private(
            &root.join("before-sync.dat"),
            &serde_json::to_vec(&self.backup)?,
        )?;
        let write = |doc: &Self, ai: &Option<[String; 3]>| -> Result<()> {
            if self.backup.appearance != next.backup.appearance {
                atomic(&prefs.join("appearance"), doc.backup.appearance.as_bytes())?;
            }
            if self.backup.automatic != next.backup.automatic {
                atomic(
                    &prefs.join("auto-update"),
                    if doc.backup.automatic { b"on" } else { b"off" },
                )?;
            }
            if self.ai != next.ai {
                if let Some(ai) = ai {
                    save_private(&ai_path, &serde_json::to_vec(ai)?)?;
                } else if ai_path.try_exists()? {
                    fs::remove_file(&ai_path)?;
                }
            }
            Ok(())
        };
        if self.ai != next.ai
            && let Some(old) = &old_ai
        {
            save_private(&root.join("before-sync-ai.dat"), &serde_json::to_vec(old)?)?;
        }
        if let Err(error) = write(next, &updated_ai).and_then(|_| commit()) {
            write(self, &old_ai).context("请检查本机外观和服务设置")?;
            return Err(error);
        }
        Ok(())
    }
}
