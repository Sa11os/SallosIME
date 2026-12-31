//! Local x64 transport. This crate deliberately cannot access a lexicon, the
//! profile or the network. One connected pipe owns exactly one composition.
#![cfg(windows)]

mod pipe;
pub use pipe::{Channel, Endpoint, isolated_dir};
pub use sallos_ime_wire::{
    Action, CANDIDATE_FONT_SIZES, DEFAULT_CANDIDATE_FONT_SIZE, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE,
    MIN_PAGE_SIZE,
};
use serde::{Deserialize, Serialize};
use std::{io, time::Duration};

pub const INPUT_LIMIT: usize = 8192;
pub const ADMIN_LIMIT: usize = 32 * 1024 * 1024;
pub const ADMIN_TIMEOUT: Duration = Duration::from_secs(20);
const KEY_TIMEOUT: Duration = Duration::from_millis(80);
pub const INPUT: u8 = 1;
pub const CONFIRM: u8 = 2;
pub const ADMIN: u8 = 3;
pub const CONFIRMED: u8 = 4;

// Omit the original display defaults on the wire and in saved profiles. A
// reply from an older service has neither of these fields.
pub mod candidate_defaults {
    use super::DEFAULT_CANDIDATE_FONT_SIZE;

    pub fn font_size() -> u8 {
        DEFAULT_CANDIDATE_FONT_SIZE
    }

    pub fn is_default_font(size: &u8) -> bool {
        *size == DEFAULT_CANDIDATE_FONT_SIZE
    }

    pub fn numbers() -> bool {
        true
    }

    pub fn is_default_numbers(show: &bool) -> bool {
        *show
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub spelling: String,
    pub words: Vec<String>,
    pub page: usize,
    pub pages: usize,
    pub selected: usize,
    pub singles: bool,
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
    pub commit: Option<String>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            spelling: String::new(),
            words: Vec::new(),
            page: 0,
            pages: 0,
            selected: 0,
            singles: false,
            candidate_font_size: candidate_defaults::font_size(),
            show_candidate_numbers: candidate_defaults::numbers(),
            commit: None,
        }
    }
}

impl View {
    pub fn pending(&self) -> bool {
        !self.spelling.is_empty()
    }

    fn valid(&self) -> bool {
        self.spelling.len() <= 96
            && self
                .spelling
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'\'')
            && self.words.len() <= MAX_PAGE_SIZE
            && CANDIDATE_FONT_SIZES.contains(&self.candidate_font_size)
            && self.words.iter().all(|w| !w.is_empty() && w.len() <= 512)
            && self.selected < self.words.len().max(1)
            && self.pages <= 1_000_000
            && self.page < self.pages.max(1)
            && self.commit.as_ref().is_none_or(|s| s.len() <= 512)
    }
}

pub fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

pub struct Client(Channel);

impl Client {
    pub fn connect(endpoint: &Endpoint) -> io::Result<Self> {
        Ok(Self(endpoint.connect(Duration::from_millis(240))?))
    }

    pub fn step(&self, action: Action) -> io::Result<View> {
        let bytes = serde_json::to_vec(&action).map_err(|_| invalid())?;
        self.0.send(INPUT, &bytes, KEY_TIMEOUT)?;
        let (kind, reply) = self.0.receive(INPUT_LIMIT, KEY_TIMEOUT)?;
        let view: View = serde_json::from_slice(&reply).map_err(|_| invalid())?;
        if kind != INPUT || !view.valid() {
            return Err(invalid());
        }
        Ok(view)
    }

    /// A failed insertion, focus change or disconnect deliberately sends no ACK.
    pub fn confirm(&self) -> io::Result<()> {
        self.0.send(CONFIRM, &[], KEY_TIMEOUT)?;
        if self.0.receive(0, KEY_TIMEOUT)?.0 != CONFIRMED {
            return Err(invalid());
        }
        Ok(())
    }
}

pub fn control(endpoint: &Endpoint, body: &[u8]) -> io::Result<Vec<u8>> {
    let channel = endpoint.connect(Duration::from_secs(3))?;
    channel.send(ADMIN, body, ADMIN_TIMEOUT)?;
    let (kind, reply) = channel.receive(ADMIN_LIMIT, ADMIN_TIMEOUT)?;
    if kind != ADMIN {
        return Err(invalid());
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_display_accepts_old_replies_and_checks_bounds() {
        let legacy = serde_json::json!({
            "spelling":"", "words":[], "page":0, "pages":0, "selected":0,
            "singles":false, "commit":null
        });
        let mut view: View = serde_json::from_value(legacy.clone()).unwrap();
        assert!(view.valid() && view.show_candidate_numbers);
        assert_eq!(view.candidate_font_size, 17);
        assert_eq!(serde_json::to_value(View::default()).unwrap(), legacy);
        view.words = vec!["甲".to_owned(); 9];
        view.selected = 8;
        view.candidate_font_size = 23;
        view.show_candidate_numbers = false;
        assert!(view.valid());
        view.words.push("乙".into());
        assert!(!view.valid());
        view.words.pop();
        view.candidate_font_size = 255;
        assert!(!view.valid());
    }
}
