//! Three-way merge for independent edits since a confirmed common snapshot.
//! Counters represent separate activity even if both deltas happen to match.
use crate::{
    catalog::{Installed, Library},
    profile::{Backup, Data, Preferences, Profile, Statistics, Totals, TrialTotals},
};
use anyhow::{Context, Result, ensure};
use sallos_ime_core::personal::Habit;
use std::{collections::HashMap, hash::Hash, sync::Arc};

const CONFLICT: &str = "两端修改了同一项，需选择保留的版本";

fn pick<T: Eq>(base: T, local: T, remote: T) -> Result<T> {
    if local == base {
        return Ok(remote);
    }
    ensure!(remote == base || local == remote, CONFLICT);
    Ok(local)
}

// Keep server order and append new local keys in order. Never let the hash
// seed turn a no-op sync into another change to a pack or history vector.
type Row<'a, K, V> = (&'a K, [Option<&'a V>; 3]);

fn rows<'a, K: Hash + Eq + 'a, V: 'a>(
    sources: [impl IntoIterator<Item = (&'a K, &'a V)>; 3],
) -> Result<Vec<Row<'a, K, V>>> {
    let mut index = HashMap::new();
    let mut result = Vec::new();
    for (i, source) in sources.into_iter().enumerate().rev() {
        for (k, v) in source {
            let pos = *index.entry(k).or_insert_with(|| {
                result.push((k, [None; 3]));
                result.len() - 1
            });
            ensure!(result[pos].1[i].replace(v).is_none(), CONFLICT);
        }
    }
    Ok(result)
}

fn map<'a, K: Hash + Eq + Clone + 'a, V: Eq + Clone + 'a, M: FromIterator<(K, V)>>(
    sources: [impl IntoIterator<Item = (&'a K, &'a V)>; 3],
    combine: impl Fn(Option<&V>, &V, &V) -> Result<V>,
) -> Result<M> {
    let mut items = Vec::new();
    for (k, [b, l, r]) in rows(sources)? {
        // An absent item means a deletion if it existed in the common base.
        // A concurrent edit to that same item needs an explicit decision.
        let value = match (l, r) {
            (Some(x), Some(y)) => Some(combine(b, x, y)?),
            _ => pick(b, l, r)?.cloned(),
        };
        if let Some(v) = value {
            items.push((k.clone(), v));
        }
    }
    Ok(items.into_iter().collect())
}

fn setting<T: Clone + Eq>(b: Option<&T>, l: &T, r: &T) -> Result<T> {
    Ok(pick(b, Some(l), Some(r))?.context(CONFLICT)?.clone())
}

fn count(b: u64, l: u64, r: u64) -> Result<u64> {
    ensure!(l >= b && r >= b, CONFLICT);
    l.checked_add(r - b).context(CONFLICT)
}

fn uses(b: Option<&u32>, l: &u32, r: &u32) -> Result<u32> {
    let old = b.copied().unwrap_or_default();
    count(old.into(), (*l).into(), (*r).into())?
        .try_into()
        .context(CONFLICT)
}

fn totals(b: Option<&Totals>, l: &Totals, r: &Totals) -> Result<Totals> {
    let zero = Totals::default();
    let b = b.unwrap_or(&zero);
    Ok(Totals {
        characters: count(b.characters, l.characters, r.characters)?,
        selections: count(b.selections, l.selections, r.selections)?,
        letters: count(b.letters, l.letters, r.letters)?,
        active_ms: count(b.active_ms, l.active_ms, r.active_ms)?,
        timed_characters: count(b.timed_characters, l.timed_characters, r.timed_characters)?,
    })
}

fn statistics(b: &Statistics, l: &Statistics, r: &Statistics) -> Result<Statistics> {
    // An uncontested clear can reset all counters to zero. A reset concurrent
    // with fresh activity cannot be inferred from the final totals alone.
    if l == b || r == b || (l == r && *l == Statistics::default()) {
        return pick(b, l, r).cloned();
    }
    let trial = {
        let (b, l, r) = (&b.trial, &l.trial, &r.trial);
        let day = l.day.max(r.day);
        TrialTotals {
            characters: count(b.characters, l.characters, r.characters)?,
            selections: count(b.selections, l.selections, r.selections)?,
            day,
            daily: count(b.on_day(day), l.on_day(day), r.on_day(day))?,
        }
    };
    Ok(Statistics {
        all: totals(Some(&b.all), &l.all, &r.all)?,
        days: map([&b.days, &l.days, &r.days], totals)?,
        frequent: map([&b.frequent, &l.frequent, &r.frequent], uses)?,
        trial,
    })
}

fn history(b: &Profile, l: &Profile, r: &Profile) -> Result<(u64, Vec<Habit>)> {
    fn state(p: &Profile) -> (u64, &Vec<Habit>) {
        (p.serial, &p.words)
    }
    if state(l) == state(b) || state(r) == state(b) || (l.serial == 0 && state(l) == state(r)) {
        let (serial, words) = pick(state(b), state(l), state(r))?;
        return Ok((serial, words.clone()));
    }
    let serial = count(b.serial, l.serial, r.serial)?;
    // New events have a relative age on each device, not a shared clock.
    // Leave old events in the common timeline and rebase recent ones.
    let last = |word: &Habit, end: u64| -> Result<u64> {
        ensure!(word.last <= end, CONFLICT);
        if word.last > b.serial {
            Ok(serial - (end - word.last))
        } else {
            Ok(word.last)
        }
    };
    let mut words = Vec::new();
    let sources = [b, l, r].map(|p| p.words.iter().map(|h| (&h.phrase, h)));
    for (phrase, [old, a, z]) in rows(sources)? {
        match (a, z) {
            (Some(x), Some(y)) => {
                let uses = uses(old.map(|h| &h.uses), &x.uses, &y.uses)?;
                words.push(Habit {
                    phrase: phrase.clone(),
                    uses,
                    last: last(x, l.serial)?.max(last(y, r.serial)?),
                    assembled: pick(old.is_some_and(|h| h.assembled), x.assembled, y.assembled)?,
                    pinned: pick(old.is_some_and(|h| h.pinned), x.pinned, y.pinned)?,
                });
            }
            _ => {
                if let Some(h) = pick(old, a, z)? {
                    let end = if a.is_some() { l.serial } else { r.serial };
                    words.push(Habit {
                        last: last(h, end)?,
                        ..h.clone()
                    });
                }
            }
        }
    }
    Ok((serial, words))
}

fn library(b: &Arc<Library>, l: &Arc<Library>, r: &Arc<Library>) -> Result<Arc<Library>> {
    if b == l || b == r || l == r {
        return pick(b, l, r).cloned();
    }
    let mut packs = Vec::new();
    let sources = [b, l, r].map(|p| p.packs.iter().map(|i| (&i.pack.meta.id, i)));
    for (_, [old, local, remote]) in rows(sources)? {
        if let (Some(b), Some(l), Some(r)) = (old, local, remote) {
            packs.push(Installed {
                enabled: pick(b.enabled, l.enabled, r.enabled)?,
                pack: pick(&b.pack, &l.pack, &r.pack)?.clone(),
            });
        } else if let Some(item) = pick(old, local, remote)? {
            packs.push(item.clone());
        }
    }
    Ok(Arc::new(Library {
        schema: b.schema,
        packs,
    }))
}

pub(super) fn merge(base: &Backup, local: &Backup, remote: &Backup) -> Result<Backup> {
    let [b, l, r] = [base, local, remote].map(|s| &s.data.profile);
    let (serial, words) = history(b, l, r)?;
    let preferences = {
        let [b, l, r] = [b, l, r].map(|p| &p.preferences);
        Preferences {
            learning: pick(b.learning, l.learning, r.learning)?,
            statistics: pick(b.statistics, l.statistics, r.statistics)?,
            per_app: pick(b.per_app, l.per_app, r.per_app)?,
            trial_learning: pick(b.trial_learning, l.trial_learning, r.trial_learning)?,
            private: pick(b.private, l.private, r.private)?,
            strength: pick(b.strength, l.strength, r.strength)?,
            candidate_count: pick(b.candidate_count, l.candidate_count, r.candidate_count)?,
            candidate_font_size: pick(
                b.candidate_font_size,
                l.candidate_font_size,
                r.candidate_font_size,
            )?,
            show_candidate_numbers: pick(
                b.show_candidate_numbers,
                l.show_candidate_numbers,
                r.show_candidate_numbers,
            )?,
            repository: pick(&b.repository, &l.repository, &r.repository)?.clone(),
        }
    };
    let profile = Profile {
        preferences,
        serial,
        words,
        stats: statistics(&b.stats, &l.stats, &r.stats)?,
        labels: map([&b.labels, &l.labels, &r.labels], setting)?,
        weights: map([&b.weights, &l.weights, &r.weights], setting)?,
        // Per-application scores include decay. Treat them as values, not
        // cumulative usage counters, and reconcile each phrase separately.
        apps: map([&b.apps, &l.apps, &r.apps], |old, local, remote| {
            let empty = Vec::new();
            map(
                [old.unwrap_or(&empty), local, remote]
                    .map(|items| items.iter().map(|(k, v)| (k, v))),
                setting,
            )
        })?,
    };
    let data = Data {
        profile,
        library: library(
            &base.data.library,
            &local.data.library,
            &remote.data.library,
        )?,
    };
    // Reject cross-table orphans, capacity overflows and unsupported values
    // before either side can apply a partially reconciled profile.
    data.validate().context(CONFLICT)?;
    Ok(Backup {
        format: base.format.clone(),
        schema: base.schema,
        data,
        appearance: pick(&base.appearance, &local.appearance, &remote.appearance)?.clone(),
        automatic: pick(base.automatic, local.automatic, remote.automatic)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        catalog::{Entry, Meta, Pack},
        profile::{Change, Commit},
        review::{Kind, memory_key},
    };
    use sallos_ime_core::{personal::Phrase, session::Selection};

    fn empty() -> Backup {
        Backup {
            format: "SallosIME".into(),
            schema: 1,
            data: Data::default(),
            appearance: "system".into(),
            automatic: true,
        }
    }

    #[test]
    fn candidate_display_merges_independent_preferences_and_detects_conflicts() -> Result<()> {
        let base = empty();
        let mut local = base.clone();
        let mut remote = base.clone();
        local.data.profile.preferences.candidate_count = 9;
        remote.data.profile.preferences.candidate_font_size = 20;
        remote.data.profile.preferences.show_candidate_numbers = false;
        let combined = merge(&base, &local, &remote)?.data.profile.preferences;
        assert_eq!(combined.candidate_count, 9);
        assert_eq!(combined.candidate_font_size, 20);
        assert!(!combined.show_candidate_numbers);
        remote.data.profile.preferences.candidate_count = 3;
        assert!(merge(&base, &local, &remote).is_err());
        Ok(())
    }

    #[test]
    fn candidate_display_legacy_backups_and_validation() -> Result<()> {
        let old = serde_json::to_value(empty())?;
        let fields = &old["data"]["profile"]["preferences"];
        for field in [
            "candidate_count",
            "candidate_font_size",
            "show_candidate_numbers",
        ] {
            assert!(fields.get(field).is_none());
        }
        let mut backup = Backup::parse(&serde_json::to_vec(&old)?)?;
        let prefs = &mut backup.data.profile.preferences;
        assert_eq!(prefs.candidate_count, 5);
        assert_eq!(prefs.candidate_font_size, 17);
        assert!(prefs.show_candidate_numbers);
        prefs.candidate_count = 1;
        prefs.candidate_font_size = 14;
        prefs.show_candidate_numbers = false;
        assert!(Backup::parse(&serde_json::to_vec(&backup)?)?.data == backup.data);
        for (count, size) in [(0, 17), (10, 17), (5, 18)] {
            backup.data.profile.preferences.candidate_count = count;
            backup.data.profile.preferences.candidate_font_size = size;
            assert!(Backup::parse(&serde_json::to_vec(&backup)?).is_err());
        }
        Ok(())
    }

    fn sample(id: usize) -> Phrase {
        Phrase::manual(
            ["轨星", "轨云", "轨月"][id],
            ["gui xing", "gui yun", "gui yue"][id],
        )
        .unwrap()
    }

    fn record(s: &mut Backup, id: usize, day: u32, trial: bool) {
        s.data.profile.record(
            &Commit {
                day,
                characters: 2,
                letters: 3,
                active_ms: 500,
                selection: Some(Selection {
                    phrase: sample(id),
                    assembled: false,
                }),
            },
            trial,
        );
    }

    #[test]
    fn concurrent_activity_counts_each_delta_and_rebases_last_use() -> Result<()> {
        let mut b = empty();
        let day = 20261201;
        record(&mut b, 0, day, false);
        record(&mut b, 0, day, true);
        let mut l = b.clone();
        let mut r = b.clone();
        for snapshot in [&mut l, &mut r] {
            record(snapshot, 0, day, false);
            record(snapshot, 0, day, true);
        }
        let same = merge(&b, &l, &r)?.data.profile;
        assert_eq!(same.stats.all.selections, 3);
        assert_eq!(same.stats.trial.on_day(day), 6);
        assert_eq!(same.words[0].uses, 3);
        record(&mut l, 1, day, false);
        record(&mut r, 2, day + 1, false);
        record(&mut r, 2, day + 1, true);
        let app = "a".repeat(64);
        l.data
            .profile
            .apps
            .insert(app.clone(), vec![(sample(1), 32)]);
        r.data
            .profile
            .apps
            .insert(app.clone(), vec![(sample(2), 32)]);
        let merged = merge(&b, &l, &r)?.data.profile;
        assert_eq!(merged.serial, 5);
        assert_eq!(merged.words.len(), 3);
        assert_eq!(merged.words[0].last, 4);
        assert!(merged.words[1..].iter().all(|word| word.last == 5));
        assert_eq!(merged.stats.all.characters, 10);
        assert_eq!(merged.stats.days[&day].selections, 4);
        assert_eq!(merged.stats.frequent[&sample(0).text], 3);
        assert_eq!(merged.stats.trial.characters, 8);
        assert_eq!(merged.stats.trial.on_day(day + 1), 2);
        assert_eq!(merged.apps[&app].len(), 2);
        Ok(())
    }

    #[test]
    fn field_changes_pack_upgrade_and_weight_can_coexist() -> Result<()> {
        let mut b = empty();
        let p = sample(0);
        let key = memory_key(&p);
        let pack = Pack {
            schema: 1,
            meta: Meta {
                id: "synthetic".into(),
                title: "example".into(),
                version: "1.0.0".into(),
                author: "test".into(),
                license: "CC0".into(),
                source: "original".into(),
                description: "synthetic".into(),
                tags: vec![],
            },
            entries: vec![Entry {
                text: p.text.clone(),
                pinyin: p.pinyin.clone(),
                weight: 100,
            }],
        };
        b.data = b
            .data
            .changed(Change::Install(pack.clone()))?
            .changed(Change::Pin(p, true))?;
        let mut l = b.clone();
        let mut r = b.clone();
        l.appearance = "dark".into();
        l.data = l.data.changed(Change::Enable("synthetic".into(), true))?;
        l.data.profile.preferences.per_app = true;
        l.data.profile.weights.insert(key.clone(), 120);
        r.automatic = false;
        r.data.profile.preferences.strength = 75;
        r.data.profile.labels.insert(key.clone(), Kind::Other);
        let mut upgrade = pack;
        upgrade.meta.version = "2.0.0".into();
        r.data = r.data.changed(Change::Install(upgrade))?;
        let merged = merge(&b, &l, &r)?;
        let first = &merged.data.library.packs[0];
        assert!(first.enabled && first.pack.meta.version == "2.0.0");
        assert!(merged.appearance == "dark" && !merged.automatic);
        let p = &merged.data.profile;
        assert!(p.preferences.per_app && p.preferences.strength == 75);
        assert!(p.labels[&key] == Kind::Other && p.weights[&key] == 120);
        r.data.profile.weights.insert(key, 140);
        assert!(merge(&b, &l, &r).is_err());
        Ok(())
    }

    #[test]
    fn clear_and_delete_propagate_without_resurrecting_or_silently_losing_edits() -> Result<()> {
        let mut b = empty();
        record(&mut b, 0, 20261201, false);
        for action in [
            Change::Forget(sample(0)),
            Change::ClearLearned,
            Change::ClearStatistics,
        ] {
            let mut l = b.clone();
            l.data = l.data.changed(action)?;
            let mut r = b.clone();
            r.automatic = false;
            assert!(merge(&b, &l, &r)?.data == l.data);
            record(&mut r, 0, 20261202, false);
            assert!(merge(&b, &l, &r).is_err());
        }
        assert!(count(u64::MAX - 1, u64::MAX, u64::MAX).is_err());
        Ok(())
    }
}
