#![cfg(all(windows, debug_assertions))]
use anyhow::{Context, Result};
use sallos_ime_ipc::{Action::*, Channel, Client, Endpoint, View};
use sallos_ime_server::{Request, Snapshot, catalog::Pack, profile::Change, request};
use std::{fs, path::Path, thread, time::Duration};

fn read(ep: &Endpoint) -> Result<Snapshot> {
    request(ep, Request::Read)?.context("server state")
}
fn change(ep: &Endpoint, c: Change) -> Result<Snapshot> {
    request(ep, Request::Change(Box::new(c)))?.context("changed state")
}
fn compose(ep: &Endpoint, code: &str) -> Result<(Client, View)> {
    let c = Client::connect(ep)?;
    let mut state = View::default();
    for ch in code.chars() {
        state = c.step(Type(ch))?;
    }
    Ok((c, state))
}
fn stop(ep: &Endpoint) -> Result<()> {
    request(ep, Request::Exit)?;
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(10));
        if ep.connect(Duration::ZERO).is_err() {
            return Ok(());
        }
    }
    anyhow::bail!("service did not exit")
}

struct Cleanup(Endpoint);
impl Drop for Cleanup {
    fn drop(&mut self) {
        if self.0.connect(Duration::ZERO).is_ok() {
            let _ = stop(&self.0);
        }
    }
}

#[test]
fn isolated_service_end_to_end() -> Result<()> {
    let tmp = tempfile::Builder::new()
        .prefix("SallosIME-probe-")
        .tempdir()?;
    unsafe { std::env::set_var("SALLOS_IME_PROBE", tmp.path().file_name().unwrap()) };
    assert_eq!(sallos_ime_ipc::isolated_dir().as_deref(), Some(tmp.path()));
    let ep = Endpoint::new(
        Path::new(env!("CARGO_BIN_EXE_sallos-ime-server"))
            .parent()
            .unwrap(),
    )?;
    let _cleanup = Cleanup(ep.clone());
    let before = read(&ep)?;
    assert!(before.warning.is_empty());
    assert_eq!(before.data.profile.serial, 0);
    let defaults = before.data.profile.preferences;
    assert!(!defaults.per_app);
    let mut per_app = defaults.clone();
    per_app.per_app = true;
    change(
        &ep,
        Change::Preferences {
            expected: defaults,
            next: per_app,
        },
    )?;
    let (a, _) = compose(&ep, "nihao")?;
    let (b, _) = compose(&ep, "shijie")?;
    assert_eq!(a.step(Accept)?.commit.as_deref(), Some("你好"));
    assert_eq!(b.step(Accept)?.commit.as_deref(), Some("世界"));
    drop((a, b)); // insert failed or transferred focus
    assert_eq!(read(&ep)?.data.profile.serial, 0);
    assert!(read(&ep)?.data.profile.apps.is_empty());
    // A stopped engine invalidates the old composition. A new channel starts
    // from an empty buffer, so retry cannot append a stale prefix.
    let (interrupted, _) = compose(&ep, "ni")?;
    stop(&ep)?;
    assert!(interrupted.step(Accept).is_err());
    drop(interrupted);
    let (a, _) = compose(&ep, "hejingxuan")?;
    let mut view = a.step(Singles)?;
    for part in ["赫", "竟", "萱"] {
        while !view.words.iter().any(|w| w == part) {
            assert!(view.page + 1 < view.pages);
            view = a.step(Next)?;
        }
        let pos = view.words.iter().position(|w| w == part).unwrap();
        view = a.step(Choose(pos))?;
        assert_eq!(view.commit.as_deref(), Some(part));
        a.confirm()?;
    }
    assert!(!view.pending());
    drop(a);
    let after = read(&ep)?;
    assert!(after.warning.is_empty(), "{}", after.warning);
    assert_eq!(after.data.profile.words.len(), 1);
    assert_eq!(after.data.profile.stats.all.characters, 3);
    assert_eq!(after.data.profile.stats.all.letters, 10);
    assert_eq!(after.data.profile.stats.top(1), [("赫竟萱", 1)]);
    let process = std::env::current_exe()?;
    let id = sallos_ime_server::catalog::digest(
        process
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_lowercase()
            .as_bytes(),
    );
    assert_eq!(after.data.profile.apps.len(), 1);
    assert_eq!(
        after.data.profile.apps[&id][0].0,
        after.data.profile.words[0].phrase
    );
    // Include the warm pipe open, client verification and worker dispatch in
    // the first key of each composition. Print aggregate times only.
    let mut timings = Vec::new();
    let mut first = Vec::new();
    for _ in 0..40 {
        let start = std::time::Instant::now();
        let client = Client::connect(&ep)?;
        client.step(Type('h'))?;
        first.push(start.elapsed().as_micros());
        for c in "ejingxuan".chars() {
            let key = std::time::Instant::now();
            client.step(Type(c))?;
            timings.push(key.elapsed().as_micros());
        }
        client.step(Cancel)?;
    }
    for (label, mut t) in [("first", first), ("following", timings)] {
        t.sort_unstable();
        println!(
            "IPC {label} / {} samples: p50={}us p95={}us max={}us",
            t.len(),
            t[t.len() / 2],
            t[t.len() * 95 / 100],
            t.last().unwrap()
        );
    }
    assert!(read(&ep)?.data == after.data);
    stop(&ep)?;
    let file = fs::read(tmp.path().join("personal.dat"))?;
    assert!(!file.windows(9).any(|s| s == "赫竟萱".as_bytes()));
    assert!(!file.windows(4).any(|s| s == b"jing"));
    assert!(read(&ep)?.warning.is_empty());
    for code in ["hjx", "hejingxuan", "hjingx"] {
        let (c, v) = compose(&ep, code)?;
        assert_eq!(v.words[0], "赫竟萱");
        assert_eq!(c.step(Accept)?.commit.as_deref(), Some("赫竟萱"));
        c.confirm()?;
    }
    let initial = read(&ep)?.data.profile.preferences;
    let scores = read(&ep)?.data.profile.apps;
    let mut prefs = initial.clone();
    prefs.private = true;
    change(
        &ep,
        Change::Preferences {
            expected: initial.clone(),
            next: prefs.clone(),
        },
    )?;
    // A stale writer from another settings window cannot undo private mode.
    assert!(
        change(
            &ep,
            Change::Preferences {
                expected: initial.clone(),
                next: initial.clone()
            }
        )
        .is_err()
    );
    let (c, v) = compose(&ep, "hjx")?;
    assert!(!v.words.iter().any(|w| w == "赫竟萱"));
    c.step(Accept)?;
    c.confirm()?;
    let snapshot = read(&ep)?;
    assert_eq!(snapshot.data.profile.words[0].uses, 4);
    assert_eq!(snapshot.data.profile.stats.all.characters, 12);
    assert_eq!(snapshot.data.profile.apps, scores);
    change(
        &ep,
        Change::Preferences {
            expected: prefs,
            next: initial,
        },
    )?;
    let pack=Pack::parse(br#"{"schema":1,"meta":{"id":"test","title":"Test","version":"1.0.0","license":"CC0","author":"test","source":"original","description":"synthetic","tags":[]},"entries":[{"text":"\u8f68\u661f\u94fe","pinyin":"gui xing lian","weight":1000}]}"#)?;
    change(&ep, Change::Install(pack.clone()))?;
    assert!(change(&ep, Change::Install(pack)).is_err());
    assert!(
        !compose(&ep, "guixinglian")?
            .1
            .words
            .iter()
            .any(|s| s == "轨星链")
    );
    change(&ep, Change::Enable("test".into(), true))?;
    assert_eq!(compose(&ep, "guixinglian")?.1.words[0], "轨星链");
    change(&ep, Change::Enable("test".into(), false))?;
    assert!(
        !compose(&ep, "guixinglian")?
            .1
            .words
            .iter()
            .any(|s| s == "轨星链")
    );
    let ch: Channel = ep.connect(Duration::ZERO)?;
    ch.send(sallos_ime_ipc::INPUT, &[0; 512], Duration::from_millis(100))?;
    drop(ch);
    let saved = read(&ep)?.data;
    stop(&ep)?;
    fs::write(tmp.path().join("personal.dat"), b"invalid")?;
    assert!(!read(&ep)?.warning.is_empty());
    assert!(change(&ep, Change::ClearLearned).is_err());
    assert_eq!(fs::read(tmp.path().join("personal.dat"))?, b"invalid");
    change(&ep, Change::Restore(saved.clone()))?;
    stop(&ep)?;
    assert!(read(&ep)?.data == saved);
    stop(&ep)?;
    Ok(())
}
