//! Run against a disposable loopback backend with registration enabled:
//! cargo test --locked -p sallos-ime-server --test sync_service -- --ignored
#![cfg(all(windows, debug_assertions))]

use anyhow::{Context, Result, ensure};
use ring::rand::{SecureRandom, SystemRandom};
use sallos_ime_ipc::{Action, Client, Endpoint, isolated_dir};
use sallos_ime_server::{
    Request, Snapshot,
    catalog::{Pack, digest},
    profile::{Change, Preferences},
    request, storage,
    sync::{Command, Status, control_at},
};
use std::{
    env, fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

struct Device {
    root: tempfile::TempDir,
    ep: Endpoint,
}

// This integration-test executable has one test. The endpoint hashes the
// probe directory at construction, and child processes inherit it at launch.
fn select(root: &Path) {
    unsafe { env::set_var("SALLOS_IME_PROBE", root.file_name().unwrap()) }
    assert!(isolated_dir().as_deref() == Some(root));
}

impl Device {
    fn new() -> Result<Self> {
        let root = tempfile::Builder::new()
            .prefix("SallosIME-probe-")
            .tempdir()?;
        select(root.path());
        let ep = Endpoint::new(
            Path::new(env!("CARGO_BIN_EXE_sallos-ime-server"))
                .parent()
                .unwrap(),
        )?;
        Ok(Self { root, ep })
    }

    fn state(&self, req: Request) -> Result<Snapshot> {
        select(self.root.path());
        let state = request(&self.ep, req)?.context("missing profile")?;
        ensure!(state.warning.is_empty(), "profile warning");
        Ok(state)
    }

    fn change(&self, change: Change) -> Result<Snapshot> {
        self.state(Request::Change(Box::new(change)))
    }

    fn preferences(&self, edit: impl FnOnce(&mut Preferences)) -> Result<()> {
        let expected = self.state(Request::Read)?.data.profile.preferences;
        let mut next = expected.clone();
        edit(&mut next);
        self.change(Change::Preferences { expected, next })?;
        Ok(())
    }

    fn trial(&self) -> Result<()> {
        select(self.root.path());
        request(
            &self.ep,
            Request::TrialCommit {
                characters: 2,
                learn: None,
            },
        )?;
        Ok(())
    }

    fn strength(&self) -> Result<u16> {
        Ok(self.state(Request::Read)?.data.profile.preferences.strength)
    }

    fn run(&self, cmd: Command) -> Result<Status> {
        select(self.root.path());
        let mut status = control_at(&self.ep, cmd)?;
        let start = Instant::now();
        while status.busy {
            ensure!(start.elapsed() < Duration::from_secs(45), "sync timed out");
            thread::sleep(Duration::from_millis(50));
            status = control_at(&self.ep, Command::Status)?;
        }
        Ok(status)
    }

    fn synced(&self, cmd: Command) -> Result<u64> {
        let s = self.run(cmd)?;
        ensure!(
            s.signed_in && !s.conflict && s.last_success > 0 && s.revision > 0,
            "expected a successful synchronization"
        );
        Ok(s.revision)
    }

    fn check_ai(&self, key: &str) -> Result<()> {
        let raw = storage::load_private(&self.root.path().join("ai-service.dat"))?;
        let [url, model, secret]: [String; 3] = serde_json::from_slice(&raw)?;
        ensure!(
            url == AI_URL && model == MODEL && secret == key,
            "AI settings mismatch"
        );
        Ok(())
    }
}

impl Device {
    fn stop(&self) {
        select(self.root.path());
        if self.ep.connect(Duration::ZERO).is_ok() {
            let _ = request(&self.ep, Request::Exit);
            for _ in 0..200 {
                thread::sleep(Duration::from_millis(10));
                if self.ep.connect(Duration::ZERO).is_err() {
                    break;
                }
            }
        }
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        self.stop();
    }
}

const AI_URL: &str = "https://synthetic.invalid/v1";
const MODEL: &str = "synthetic-model";

#[test]
#[ignore = "requires a disposable SALLOS_TEST_SYNC_URL with registration enabled"]
fn sync_service_two_devices() -> Result<()> {
    let server = env::var("SALLOS_TEST_SYNC_URL")?;
    let port = server
        .strip_prefix("http://127.0.0.1:")
        .context("loopback URL required")?;
    ensure!(
        port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>()? > 0,
        "explicit loopback port required"
    );
    let mut random = [0; 48];
    SystemRandom::new()
        .fill(&mut random)
        .ok()
        .context("random fixture")?;
    let login = |register| Command::Login {
        server: server.clone(),
        username: format!("probe-{}", &digest(&random[..16])[..24]),
        password: digest(&random[16..32]),
        register,
    };
    let key = digest(&random[32..]);
    let a = Device::new()?;
    let b = Device::new()?;
    let root = a.root.path();
    fs::write(root.join("appearance"), "dark")?;
    fs::write(root.join("auto-update"), "off")?;
    storage::save_private(
        &root.join("ai-service.dat"),
        &serde_json::to_vec(&[AI_URL, MODEL, &key])?,
    )?;
    let pack = Pack::parse(
        r#"{
        "schema":1,
        "meta":{"id":"synthetic","title":"Test","version":"1.0.0","license":"CC0",
        "author":"test","source":"original","description":"synthetic","tags":[]},
        "entries":[{"text":"轨星链","pinyin":"gui xing lian","weight":500}]
    }"#
        .as_bytes(),
    )?;
    a.change(Change::Install(pack))?;
    let state = a.change(Change::Enable("synthetic".into(), true))?;
    let mut edit = state
        .data
        .tuning()
        .pop()
        .context("missing synthetic entry")?;
    edit.after = 600;
    let initial = a.change(Change::Tune(vec![edit]))?.data;
    ensure!(
        b.state(Request::Read)?.data == Default::default(),
        "profiles overlap"
    );

    // Login initiates the first exchange on both machines without a manual sync.
    let first = a
        .synced(login(true))
        .context("registration and initial upload")?;
    ensure!(
        first == 1 && b.synced(login(false))? == first,
        "initial download"
    );
    ensure!(
        b.state(Request::Read)?.data == initial && initial.profile.weights.len() == 1,
        "dictionary or weight mismatch"
    );
    ensure!(
        fs::read(b.root.path().join("appearance"))? == b"dark",
        "appearance mismatch"
    );
    ensure!(
        fs::read(b.root.path().join("auto-update"))? == b"off",
        "update setting mismatch"
    );
    a.check_ai(&key)?;
    b.check_ai("")?;

    // Edit both machines before either one uploads. Sequential calls make the
    // shared base and the winner of the first conditional PUT deterministic.
    a.preferences(|p| p.strength = 125)?;
    b.preferences(|p| p.per_app = true)?;
    a.trial()?;
    b.trial()?;
    let second = a.synced(Command::Now)?;
    let merged = b.synced(Command::Now)?;
    ensure!(second > first && merged > second && a.synced(Command::Now)? == merged);
    let common = a.state(Request::Read)?.data;
    ensure!(common.profile.preferences.strength == 125 && common.profile.preferences.per_app);
    ensure!(
        common.profile.stats.trial.characters == 4 && common.profile.stats.trial.selections == 2,
        "trial increments did not converge"
    );
    ensure!(
        common == b.state(Request::Read)?.data,
        "independent edits did not converge"
    );
    a.check_ai(&key)?;
    b.check_ai("")?;

    a.preferences(|p| p.strength = 150)?;
    b.preferences(|p| p.strength = 175)?;
    let remote = a.synced(Command::Now)?;
    ensure!(
        remote > merged && b.run(Command::Now)?.conflict,
        "missing same-field conflict"
    );
    ensure!(b.strength()? == 175);
    // The page already displayed in a host must survive a background refresh.
    let composition = Client::connect(&b.ep)?;
    let pending = composition.step(Action::Type('a'))?;
    ensure!(pending.pending());
    ensure!(b.synced(Command::UseRemote)? == remote);
    ensure!(!composition.step(Action::Cancel)?.pending());
    drop(composition);
    ensure!(b.strength()? == 150);

    b.preferences(|p| {
        p.private = true;
        p.strength = 80;
    })?;
    let paused = b.run(Command::Now)?;
    ensure!(paused.signed_in && paused.revision == remote && paused.message.contains("隐私"));
    ensure!(
        a.synced(Command::Now)? == remote && a.strength()? == 150,
        "private profile was uploaded"
    );
    b.preferences(|p| p.private = false)?;
    let resumed = b.synced(Command::Now)?;
    ensure!(resumed > remote && a.synced(Command::Now)? == resumed);
    ensure!(a.strength()? == 80);
    // No login, Now command or desktop after restart. The tray reads its DPAPI
    // state and pulls on startup, then again at the next scheduled interval.
    a.stop();
    b.preferences(|p| p.strength = 95)?;
    let changed = b.synced(Command::Now)?;
    let start = Instant::now();
    while a.strength()? != 95 {
        ensure!(
            start.elapsed() < Duration::from_secs(10),
            "startup sync timed out"
        );
        thread::sleep(Duration::from_millis(100));
    }
    ensure!(a.run(Command::Status)?.revision == changed);
    b.preferences(|p| p.strength = 80)?;
    ensure!(b.synced(Command::Now)? > changed);
    if env::var_os("SALLOS_TEST_SYNC_WAIT").is_some() {
        thread::sleep(Duration::from_secs(60));
        while a.strength()? != 80 {
            ensure!(
                start.elapsed() < Duration::from_secs(80),
                "periodic sync timed out"
            );
            thread::sleep(Duration::from_millis(250));
        }
    } else {
        a.synced(Command::Now)?;
    }
    // A decision made against an old revision must never overwrite the
    // changes committed by another client while the prompt was open.
    a.preferences(|p| p.strength = 110)?;
    b.preferences(|p| p.strength = 120)?;
    a.synced(Command::Now)?;
    ensure!(b.run(Command::Now)?.conflict);
    a.preferences(|p| p.strength = 130)?;
    let latest = a.synced(Command::Now)?;
    ensure!(b.run(Command::UseLocal)?.conflict && a.synced(Command::Now)? == latest);
    ensure!(b.synced(Command::UseLocal)? > latest);
    a.synced(Command::Now)?;
    for device in [&a, &b] {
        ensure!(!device.run(Command::Logout)?.signed_in);
        ensure!(!device.run(Command::Status)?.signed_in);
        ensure!(!device.root.path().join("sync-state.dat").try_exists()?);
        ensure!(device.strength()? == 120);
    }
    Ok(())
}
