#![cfg(all(windows, debug_assertions))]
use anyhow::{Context, Result, bail};
use sallos_ime_ipc::{Action::*, Client, Endpoint};
use sallos_ime_server::{Isolated, Request, profile::Change, request};
use std::{path::Path, thread, time::Duration};

fn stop(ep: &Endpoint) -> Result<()> {
    request(ep, Request::Exit)?;
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(10));
        if ep.connect(Duration::ZERO).is_err() {
            return Ok(());
        }
    }
    bail!("Isolated service did not stop")
}

#[test]
fn candidate_display_settings_reach_new_compositions() -> Result<()> {
    let server = Path::new(env!("CARGO_BIN_EXE_sallos-ime-server"));
    let _isolated = Isolated::local(server.as_os_str())?;
    let ep = Endpoint::new(server.parent().unwrap())?;
    let mut prefs = request(&ep, Request::Read)?
        .context("initial state")?
        .data
        .profile
        .preferences;
    let old = Client::connect(&ep)?;
    let initial = old.step(Type('s'))?;
    assert_eq!(initial.words.len(), 5);
    assert!(initial.show_candidate_numbers);
    assert_eq!(initial.candidate_font_size, 17);

    let mut old = Some(old);
    for (count, size, numbers) in [(9, 23, false), (1, 14, true)] {
        let mut next = prefs.clone();
        next.candidate_count = count;
        next.candidate_font_size = size;
        next.show_candidate_numbers = numbers;
        let change = Change::Preferences {
            expected: prefs,
            next: next.clone(),
        };
        prefs = request(&ep, Request::Change(Box::new(change)))?
            .context("saved state")?
            .data
            .profile
            .preferences;
        assert!(prefs == next);
        if let Some(old) = old.take() {
            // An explicit local change invalidates the old page.
            assert!(old.step(Accept).is_err());
        }
        let client = Client::connect(&ep)?;
        let first = client.step(Type('s'))?;
        assert_eq!(first.words.len(), count);
        assert_eq!(first.candidate_font_size, size);
        assert_eq!(first.show_candidate_numbers, numbers);
        let second = client.step(Next)?;
        assert_eq!(second.page, 1);
        assert_eq!(second.words.len(), count);
        let selected = client.step(Choose(count - 1))?;
        assert!(selected.commit.as_ref() == second.words.last());
        client.confirm()?;
        drop(client);

        // Only the first input starts the service. An admin read here would
        // wait for the index and mask use of defaults on the first page.
        stop(&ep)?;
        let cold = Client::connect(&ep)?;
        let first = cold.step(Type('s'))?;
        assert_eq!(first.words.len(), count);
        assert_eq!(first.candidate_font_size, size);
        assert_eq!(first.show_candidate_numbers, numbers);
        let state = request(&ep, Request::Read)?.context("reloaded state")?;
        assert!(state.warning.is_empty() && state.data.profile.preferences == prefs);
        let second = cold.step(Next)?;
        assert_eq!((second.page, second.words.len()), (1, count));
        assert!(cold.step(Choose(count - 1))?.commit.as_ref() == second.words.last());
        cold.confirm()?;
    }
    Ok(())
}
