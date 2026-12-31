pub mod catalog;
pub mod profile;
pub mod review;
pub mod storage;
pub mod sync;
mod worker;

use anyhow::{Context, Result, bail};
use profile::{Change, Data};
use sallos_ime_core::personal::Phrase;
use sallos_ime_ipc::{self as ipc, Endpoint};
use serde::{Deserialize, Serialize};
pub use worker::serve;

#[derive(Serialize, Deserialize)]
pub enum Request {
    Sync(sync::Command),
    Read,
    Change(Box<Change>),
    // Older desktop clients only send a completed learning selection.
    Trial(Phrase, bool),
    TrialCommit {
        characters: u64,
        learn: Option<(Phrase, bool)>,
    },
    Exit,
}

#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    pub data: Data,
    pub warning: String,
    #[serde(default)]
    pub sync_generation: u64,
}
#[derive(Serialize, Deserialize)]
enum Reply {
    Sync(sync::Status),
    State(Box<Snapshot>),
    Done,
    Error(String),
}

pub fn request(endpoint: &Endpoint, req: Request) -> Result<Option<Snapshot>> {
    let result = ipc::control(endpoint, &serde_json::to_vec(&req)?)
        .context("无法连接输入服务，请检查同目录的 Server 或退出另一版本的托盘服务")?;
    match serde_json::from_slice(&result).context("输入服务响应无效")? {
        Reply::Sync(_) => bail!("请使用同步控制接口"),
        Reply::State(s) => Ok(Some(*s)),
        Reply::Done => Ok(None),
        Reply::Error(message) => bail!("{message}"),
    }
}

pub fn desktop(req: Request) -> Result<Snapshot> {
    request(&Endpoint::local()?, req)?.context("服务没有返回配置")
}

/// Ephemeral, per-process development profile. RAII removes only the generated test folder.
pub struct Isolated {
    endpoint: sallos_ime_ipc::Endpoint,
    _folder: tempfile::TempDir,
}
impl Isolated {
    pub fn local(command: &std::ffi::OsStr) -> anyhow::Result<Self> {
        let folder = tempfile::Builder::new()
            .prefix("SallosIME-probe-")
            .tempdir()?;
        unsafe { std::env::set_var("SALLOS_IME_PROBE", folder.path().file_name().unwrap()) }
        if sallos_ime_ipc::isolated_dir().as_deref() != Some(folder.path()) {
            anyhow::bail!("Use a debug build for the isolated probe")
        }
        let file = std::path::PathBuf::from(command).canonicalize()?;
        let dir = file.parent().context("No application directory")?;
        if !dir.join("sallos-ime-server.exe").is_file() {
            anyhow::bail!("Build the sibling sallos-ime-server binary first")
        }
        Ok(Self {
            endpoint: sallos_ime_ipc::Endpoint::new(dir)?,
            _folder: folder,
        })
    }
}
impl Drop for Isolated {
    fn drop(&mut self) {
        use std::time::Duration;
        if self.endpoint.connect(Duration::ZERO).is_ok() {
            let _ = crate::request(&self.endpoint, crate::Request::Exit);
            for _ in 0..80 {
                std::thread::sleep(Duration::from_millis(10));
                if self.endpoint.connect(Duration::ZERO).is_err() {
                    break;
                }
            }
        }
    }
}
