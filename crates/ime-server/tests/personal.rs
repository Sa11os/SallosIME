use anyhow::Result;
use sallos_ime_core::{
    personal::{Habit, Phrase},
    session::Selection,
};
use sallos_ime_server::profile::{Change, Commit, Data, MAX_WORDS};

#[test]
fn canonical_image_names_share_the_installed_profile() {
    use sallos_ime_server::storage::same_local_path;
    use std::ffi::OsStr;
    let fixed = OsStr::new(r"C:\Program Files\SallosIME");
    assert!(same_local_path(
        fixed,
        OsStr::new(r"\\?\C:\Program Files\sallosime")
    ));
    assert!(!same_local_path(
        fixed,
        OsStr::new(r"C:\Program Files\SallosIME-dev")
    ));
    assert!(!same_local_path(
        fixed,
        OsStr::new(r"D:\Program Files\SallosIME")
    ));
}

fn commit(day: u32) -> Commit {
    Commit {
        day,
        characters: 3,
        letters: 6,
        active_ms: 1500,
        selection: Some(Selection {
            phrase: Phrase::manual("轨星链", "guixinglian").unwrap(),
            assembled: true,
        }),
    }
}

#[test]
fn privacy_statistics_and_learning_are_independent() -> Result<()> {
    let mut d = Data::default();
    let event = commit(20260701);
    d.profile.preferences.learning = false;
    assert!(d.profile.record(&event, false).is_none());
    assert!(d.profile.words.is_empty());
    assert_eq!(d.profile.stats.all.speed(), Some(120.));
    assert_eq!(d.profile.stats.all.keys_per_char(), Some(2.));
    assert_eq!(d.profile.stats.top(1)[0].1, 1);
    d.profile.preferences.learning = true;
    d.profile.preferences.statistics = false;
    assert!(d.profile.record(&event, false).is_some());
    assert_eq!(d.profile.stats.all.characters, 3);
    let before = d.profile.clone();
    d.profile.preferences.private = true;
    assert!(d.profile.record(&event, false).is_none());
    assert!(d.profile.record(&event, true).is_none());
    d.profile.preferences.private = false;
    assert!(d.profile == before);
    let phrase = event.selection.unwrap().phrase;
    let d = d
        .changed(Change::Pin(phrase.clone(), true))?
        .changed(Change::ClearLearned)?;
    assert_eq!(d.profile.words.len(), 1);
    assert_eq!(d.profile.words[0].uses, 0);
    assert_eq!(d.profile.stats.top(1).len(), 1);
    let clean = d.changed(Change::ClearStatistics)?;
    assert!(clean.profile.stats.top(1).is_empty());
    assert!(clean.profile.stats.all.speed().is_none());
    assert!(clean.profile.words[0].pinned);
    assert!(
        d.changed(Change::Forget(phrase))?
            .profile
            .stats
            .frequent
            .is_empty()
    );
    Ok(())
}

#[test]
fn trial_statistics_are_numeric_only_and_independent_of_learning() -> Result<()> {
    let mut d = Data::default();
    let old = serde_json::to_value(&d)?;
    assert!(old["profile"]["stats"].get("trial").is_none());
    d = serde_json::from_value(old)?;
    let mut event = commit(20260701);
    assert!(d.profile.record(&event, true).is_none());
    assert!(d.profile.words.is_empty());
    d.profile.preferences.learning = false;
    event.day += 1;
    event.selection = None;
    d.profile.record(&event, true);
    let stats = &d.profile.stats;
    assert_eq!(stats.trial.characters, 6);
    assert_eq!(stats.trial.selections, 2);
    assert_eq!(stats.trial.on_day(event.day), 3);
    assert_eq!(stats.trial.on_day(event.day + 1), 0);
    assert!(stats.days.is_empty() && stats.frequent.is_empty());
    assert_eq!(stats.all.characters, 0);
    let before = stats.clone();
    d.profile.preferences.statistics = false;
    d.profile.preferences.learning = true;
    d.profile.preferences.trial_learning = true;
    assert!(d.profile.record(&commit(event.day), true).is_some());
    assert!(d.profile.stats == before);
    d.profile.preferences.statistics = true;
    d.profile.preferences.private = true;
    assert!(d.profile.record(&commit(event.day), true).is_none());
    assert!(d.profile.stats == before);
    assert_eq!(d.profile.words[0].uses, 1);
    d.validate()?;
    assert_eq!(
        d.changed(Change::ClearStatistics)?
            .profile
            .stats
            .trial
            .characters,
        0
    );
    Ok(())
}

#[test]
fn bounded_history_retains_totals_and_ignores_untimed_samples_for_speed() {
    let mut d = Data::default();
    for month in 1..=4 {
        for day in 1..=25 {
            let mut event = commit(20260000 + month * 100 + day);
            if day == 2 {
                event.active_ms = 0;
            }
            d.profile.record(&event, false);
        }
    }
    let stats = d.profile.stats;
    assert_eq!(stats.days.len(), 90);
    assert_eq!(stats.days.first_key_value().unwrap().0, &20260111);
    assert_eq!(stats.all.characters, 300);
    assert_eq!(stats.all.timed_characters, 288);
    assert_eq!(stats.all.speed(), Some(120.));
    assert_eq!(stats.top(1)[0].1, 100);
}

#[test]
fn capacity_protects_pins_and_old_favorites() -> Result<()> {
    let mut d = Data::default();
    d.profile.serial = MAX_WORDS as u64;
    d.profile.words = (0..MAX_WORDS)
        .map(|i| Habit {
            phrase: Phrase {
                text: char::from_u32(0x4e00 + i as u32).unwrap().to_string(),
                pinyin: "gui".into(),
            },
            uses: if i == 1 { 100 } else { 1 },
            last: i as u64,
            assembled: false,
            pinned: i == 0,
        })
        .collect();
    d.profile.validate()?;
    let keep = d.profile.words[..2].to_owned();
    let remove = d.profile.words[2].clone();
    let mut index = d.index();
    let learned = d.profile.record(&commit(20260802), false).unwrap();
    learned.apply(&mut index);
    assert_eq!(d.profile.words.len(), MAX_WORDS);
    assert!(keep.iter().all(|h| d.profile.words.contains(h)));
    assert!(!d.profile.words.contains(&remove));
    d.profile.validate()
}
