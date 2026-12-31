//! Opt-in synchronization for the tray process. Admin IPC only queues commands.
//! Network traffic, KDF, validation, index construction and merging stay off
//! composition threads. All changes return through the sole profile writer.
mod document;
mod merge;
mod transport;

use crate::{Reply, Request, storage, worker::Local};
use anyhow::{Context, Result, bail, ensure};
pub(crate) use document::Document;
pub use document::ai_endpoint;
use sallos_ime_ipc::{self as ipc, Endpoint};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, SyncSender},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use transport::Account;

#[derive(Serialize, Deserialize)]
pub enum Command {
    Status,
    Login {
        server: String,
        username: String,
        password: String,
        register: bool,
    },
    Now,
    UseLocal,
    UseRemote,
    Logout,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Status {
    pub server: String,
    pub username: String,
    pub busy: bool,
    pub signed_in: bool,
    pub conflict: bool,
    pub message: String,
    pub revision: u64,
    pub last_success: u64,
    pub generation: u64,
}

pub fn control(command: Command) -> Result<Status> {
    control_at(&Endpoint::local()?, command)
}

pub fn control_at(endpoint: &Endpoint, command: Command) -> Result<Status> {
    let bytes = serde_json::to_vec(&Request::Sync(command))?;
    let reply = ipc::control(endpoint, &bytes).context("请确认桌面和本机输入服务来自同一版本")?;
    match serde_json::from_slice(&reply).context("同步服务响应无效")? {
        Reply::Sync(status) => Ok(status),
        Reply::Error(message) => bail!("{message}"),
        _ => bail!("同步服务响应无效"),
    }
}

type Shared = Arc<Mutex<Status>>;
pub(crate) struct Controller {
    status: Shared,
    tx: SyncSender<Command>,
}

impl Controller {
    pub(crate) fn start(local: Local) -> Self {
        let (tx, rx) = mpsc::sync_channel(1);
        let status = Shared::default();
        let shared = status.clone();
        // An absent state file means no polling, no client and no network.
        let _ = std::thread::Builder::new()
            .name("account-sync".into())
            .spawn(move || {
                let mut engine = Engine {
                    local,
                    link: None,
                    conflict: None,
                };
                match load() {
                    Ok(Some(link)) => engine.link = Some(link),
                    Ok(None) => {}
                    Err(_) => {
                        shared.lock().unwrap().message = "本机登录资料读取失败，请重新登录".into()
                    }
                }
                let mut delay = Duration::ZERO;
                loop {
                    let auto = engine.link.is_some() && engine.conflict.is_none();
                    let command = if auto {
                        match rx.recv_timeout(delay) {
                            Ok(cmd) => cmd,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                let mut state = shared.lock().unwrap();
                                if state.busy {
                                    continue;
                                }
                                state.busy = true;
                                Command::Now
                            }
                            Err(_) => break,
                        }
                    } else if let Ok(cmd) = rx.recv() {
                        cmd
                    } else {
                        break;
                    };
                    let result = engine.execute(command);
                    engine.finish(result, &shared);
                    delay = Duration::from_secs(60);
                }
            });
        Self { status, tx }
    }

    pub(crate) fn submit(&self, cmd: Command) -> Result<Status> {
        let mut status = self.status.lock().unwrap();
        if !matches!(cmd, Command::Status) {
            ensure!(!status.busy, "同步正在进行，请稍后再试");
            self.tx
                .try_send(cmd)
                .map_err(|_| anyhow::anyhow!("后台同步服务暂不可用"))?;
            status.busy = true;
            status.message.clear();
        }
        Ok(status.clone())
    }

    pub(crate) fn generation(&self) -> u64 {
        self.status.lock().unwrap().generation
    }
    pub(crate) fn applied(&self) {
        let mut status = self.status.lock().unwrap();
        status.generation = status.generation.wrapping_add(1);
    }
}

// Persist an intent *before* touching either replica. After an interrupted PUT
// the same snapshot can be acknowledged, never counted again as a new delta.
#[derive(Serialize, Deserialize)]
enum Point {
    New,
    Confirmed(u64, Document),
    Sending(u64, Document),
    Applying,
}
#[derive(Serialize, Deserialize)]
struct Link {
    account: Account,
    point: Point,
}

fn state_path() -> Result<PathBuf> {
    Ok(storage::directory()?.join("sync-state.dat"))
}
fn load() -> Result<Option<Link>> {
    let p = state_path()?;
    if !p.try_exists()? {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&storage::load_private(&p)?)?))
}

fn erase() -> Result<()> {
    let path = state_path()?;
    if path.try_exists()? {
        fs::remove_file(path)?
    }
    Ok(())
}

impl Link {
    fn save(&self) -> Result<()> {
        storage::save_private(&state_path()?, &serde_json::to_vec(self)?)
            .context("保存本机同步状态失败")
    }
    fn replace(&mut self, point: Point) -> Result<Point> {
        let old = std::mem::replace(&mut self.point, point);
        if let Err(e) = self.save() {
            self.point = old;
            return Err(e);
        }
        Ok(old)
    }
}

struct Engine {
    local: Local,
    link: Option<Link>,
    conflict: Option<(u64, Document)>,
}

impl Engine {
    fn finish(&mut self, result: Result<&'static str>, shared: &Shared) {
        let expired = result.as_ref().is_err_and(|e| e.is::<transport::Expired>());
        if expired {
            self.link = None;
            self.conflict = None;
            let _ = erase();
        }
        let mut status = shared.lock().unwrap();
        if let Some(link) = &self.link {
            status.signed_in = true;
            status.username.clone_from(&link.account.username);
            status.server.clone_from(&link.account.server);
            status.revision = match &link.point {
                Point::Confirmed(rev, _) | Point::Sending(rev, _) => *rev,
                _ => 0,
            };
            status.conflict = self.conflict.is_some();
            if let Some((rev, _)) = &self.conflict {
                status.revision = *rev;
            }
            if result.is_ok() {
                status.last_success = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
            }
        } else {
            status.signed_in = false;
            status.last_success = 0;
            status.revision = 0;
            status.conflict = false;
        }
        status.busy = false;
        status.message = match result {
            Ok(msg) => msg.into(),
            Err(err) => err.to_string(),
        };
    }

    fn execute(&mut self, cmd: Command) -> Result<&'static str> {
        if matches!(cmd, Command::Logout) {
            erase().context("清除本机登录资料失败，请重试")?;
            self.conflict = None;
            let account = self.link.take().context("当前已退出")?.account;
            return Ok(if account.sign_out().is_ok() {
                "已退出登录，保留本机数据"
            } else {
                "本机已退出，服务器会话撤销失败，将在到期后失效"
            });
        }
        let mut local = self.local.capture()?;
        if let Command::Login {
            ref server,
            ref username,
            ref password,
            register,
        } = cmd
        {
            ensure!(self.link.is_none(), "请先退出当前账户");
            let account = transport::login(server, username, password, register)?;
            let link = Link {
                account,
                point: Point::New,
            };
            if let Err(err) = link.save() {
                let _ = link.account.sign_out();
                return Err(err);
            }
            self.link = Some(link);
            self.local.check()?;
        }
        let link = self.link.as_mut().context("请先登录")?;
        let account = link.account.clone();
        let remote = account.remote()?;
        let revision = remote.revision()?;
        let mut push = revision == 0;
        if let Some((expected, at_conflict)) = &self.conflict {
            ensure!(
                matches!(cmd, Command::UseLocal | Command::UseRemote),
                "请确认需要保留的版本"
            );
            if revision != *expected || *at_conflict != local {
                self.conflict = Some((revision, local));
                bail!("确认期间数据又有变化，请重新核对并选择");
            }
            push = matches!(cmd, Command::UseLocal);
            ensure!(push || revision > 0, "服务器当前为空，请保留本机数据");
        } else {
            ensure!(
                !matches!(cmd, Command::UseLocal | Command::UseRemote),
                "冲突状态已变化，请刷新"
            );
            match &link.point {
                Point::Confirmed(rev, base) if *rev == revision => {
                    if &local == base {
                        return Ok("两端资料已一致");
                    }
                    push = true;
                }
                Point::Confirmed(rev, _) if revision < *rev => {
                    self.conflict = Some((revision, local));
                    bail!("服务器版本已回退，自动同步已暂停");
                }
                Point::Sending(rev, _) if *rev == revision => push = true,
                _ => {}
            }
        }
        let mut applied = false;
        if !push {
            self.local.check()?;
            let downloaded = remote.download(revision)?;
            let resolved = match &link.point {
                _ if matches!(cmd, Command::UseRemote) => Some(downloaded.clone()),
                Point::Confirmed(_, base) if &local == base => Some(downloaded.clone()),
                Point::Confirmed(_, base) => local.merge(base, &downloaded).ok(),
                Point::New if local == Document::default() => Some(downloaded.clone()),
                Point::Sending(_, pending) if pending == &downloaded => Some(local.clone()),
                _ if local == downloaded => Some(local.clone()),
                _ => None,
            };
            let Some(next) = resolved else {
                self.conflict = Some((revision, local));
                bail!("两端资料存在冲突，请选择保留的版本")
            };
            if next != local {
                let previous = link.replace(Point::Applying)?;
                if let Err(err) = self.local.apply(local, next.clone()) {
                    link.replace(previous)?;
                    return Err(err);
                }
                applied = true;
                local = next;
            }
            push = local != downloaded;
            link.replace(Point::Confirmed(revision, downloaded))?;
            self.conflict = None;
        }
        if push {
            self.local.check()?;
            let previous = link.replace(Point::Sending(revision, local.clone()))?;
            if !remote.upload(revision, &local)? {
                link.replace(previous)?;
                bail!("服务器资料刚刚更新，稍后重新同步")
            }
            link.replace(Point::Confirmed(revision + 1, local))?;
            self.conflict = None;
            return Ok(if applied {
                "已合并并同步两端更改"
            } else {
                "已上传本机资料"
            });
        }
        self.conflict = None;
        Ok(if applied {
            "已应用服务器资料"
        } else {
            "两端资料已一致"
        })
    }
}
