use anyhow::Result;
use sallos_ime_core::{
    personal::{Habit, Phrase},
    session::{Action, Session},
};
use sallos_ime_server::{
    catalog::{Entry, Meta, Pack, digest},
    profile::{Change, Data, Profile},
    review::{Kind, Record, Revision, memory_key},
};

fn synthetic() -> Vec<Phrase> {
    ["星归链", "星轨链"]
        .map(|w| Phrase::manual(w, "xing gui lian").unwrap())
        .to_vec()
}

#[test]
fn review_classification_is_atomic_independent_and_follows_record_lifetime() -> Result<()> {
    let phrase = synthetic().remove(0);
    let mut d = Data::default().changed(Change::Pin(phrase.clone(), true))?;
    d.profile.stats.frequent.insert(phrase.text.clone(), 4);
    let memory = Revision {
        record: Record::Memory(phrase.clone()),
        before: None,
        after: Kind::Name,
    };
    let frequent = Revision {
        record: Record::Frequent(phrase.text.clone()),
        before: None,
        after: Kind::Phrase,
    };
    assert!(
        d.changed(Change::Classify(vec![memory.clone(), memory.clone()]))
            .is_err()
    );
    let m = d.changed(Change::Classify(vec![memory.clone()]))?;
    assert!(
        m.changed(Change::Classify(vec![frequent.clone(), memory.clone()]))
            .is_err()
    );
    assert!(m.profile.labels.len() == 1 && m.profile.labels[&memory_key(&phrase)] == Kind::Name);
    let both = m.changed(Change::Classify(vec![frequent.clone()]))?;
    assert!(
        both.profile.stats == d.profile.stats
            && both.profile.words == d.profile.words
            && both.profile.labels.len() == 2
    );
    let back: Data = serde_json::from_slice(&serde_json::to_vec(&both)?)?;
    back.validate()?;
    assert!(back == both);
    assert!(both.changed(Change::ClearStatistics)?.profile.labels == m.profile.labels);
    assert!(
        both.changed(Change::Forget(phrase))?
            .profile
            .labels
            .is_empty()
    );
    d.profile.preferences.private = true;
    assert!(d.changed(Change::Classify(vec![memory])).is_err());
    Ok(())
}

fn top(data: &Data, app: Option<&str>) -> String {
    let mut session = Session::default();
    let ix = data.index();
    session.input.set_context(
        app.and_then(|k| data.profile.apps.get(k))
            .map(|v| Profile::app_weights(v)),
    );
    for c in "xingguilian".chars() {
        session.apply_with(Action::Type(c), &ix);
    }
    session.input.candidates()[0].clone()
}

#[test]
fn review_weight_changes_affect_candidates_without_rewriting_packs() -> Result<()> {
    let phrases = synthetic();
    let pack = Pack {
        schema: 1,
        meta: Meta {
            id: "probe".into(),
            title: "测试".into(),
            version: "1.0.0".into(),
            author: "test".into(),
            license: "MIT".into(),
            source: "original".into(),
            description: "test".into(),
            tags: vec![],
        },
        entries: phrases
            .iter()
            .zip([910, 850])
            .map(|(p, weight)| Entry {
                text: p.text.clone(),
                pinyin: p.pinyin.clone(),
                weight,
            })
            .collect(),
    };
    let d = Data::default()
        .changed(Change::Install(pack))?
        .changed(Change::Enable("probe".into(), true))?;
    let mut item = d
        .tuning()
        .into_iter()
        .find(|e| e.phrase == phrases[1])
        .unwrap();
    item.after = 990;
    assert_eq!(top(&d, None), phrases[0].text);
    let mut next = d.changed(Change::Tune(vec![item.clone()]))?;
    assert!(d.library == next.library);
    assert_eq!(top(&next, None), phrases[1].text);
    assert!(next.changed(Change::Tune(vec![item.clone()])).is_err());
    assert!(
        d.changed(Change::Pin(phrases[1].clone(), true))?
            .changed(Change::Tune(vec![item.clone()]))
            .is_err()
    );
    item.after = 600;
    assert!(d.changed(Change::Tune(vec![item])).is_err());
    assert!(next.changed(Change::ResetWeights)? == d);
    assert!(
        next.changed(Change::Remove("probe".into()))?
            .profile
            .weights
            .is_empty()
    );
    next.profile.preferences.private = true;
    assert_eq!(top(&next, None), phrases[0].text);
    Ok(())
}

#[test]
fn review_same_spelling_adapts_by_app_and_respects_pin_and_cleanup() -> Result<()> {
    let mut d = Data::default();
    let words = synthetic();
    d.profile.words = words
        .iter()
        .map(|p| Habit {
            phrase: p.clone(),
            uses: 5,
            last: 0,
            assembled: true,
            pinned: false,
        })
        .collect();
    let a = digest(b"synthetic-one.exe");
    let b = digest(b"synthetic-two.exe");
    d.profile.remember_app(&a, &words[0]);
    assert!(d.profile.apps.is_empty());
    d.profile.preferences.per_app = true;
    for _ in 0..3 {
        d.profile.remember_app(&a, &words[0]);
        d.profile.remember_app(&b, &words[1]);
    }
    d.validate()?;
    assert_eq!(top(&d, Some(&a)), words[0].text);
    assert_eq!(top(&d, Some(&b)), words[1].text);
    let pinned = d.changed(Change::Pin(words[1].clone(), true))?;
    assert_eq!(top(&pinned, Some(&a)), words[1].text);
    let clean = d.changed(Change::Forget(words[0].clone()))?;
    assert!(clean.profile.apps.len() == 1 && clean.profile.apps.contains_key(&b));
    assert!(d.changed(Change::ClearLearned)?.profile.apps.is_empty());
    assert!(d.changed(Change::ClearApps)?.profile.apps.is_empty());
    let original = d.profile.apps.clone();
    d.profile.preferences.private = true;
    d.profile.remember_app(&a, &words[1]);
    assert!(d.profile.apps == original);
    d.profile.preferences.private = false;
    for _ in 0..40 {
        d.profile.remember_app(&a, &words[1]);
    }
    assert_eq!(top(&d, Some(&a)), words[1].text);
    Ok(())
}
