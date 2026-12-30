//! Local x64 transport. This crate deliberately cannot access a lexicon, the
//! profile or the network. One connected pipe owns exactly one composition.
#![cfg(windows)]

mod pipe;
pub use pipe::{Channel, Endpoint, isolated_dir};
pub use sallos_ime_wire::Action;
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

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub spelling: String,
    pub words: Vec<String>,
    pub page: usize,
    pub pages: usize,
    pub selected: usize,
    pub singles: bool,
    pub commit: Option<String>,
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
            && self.words.len() <= 5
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
