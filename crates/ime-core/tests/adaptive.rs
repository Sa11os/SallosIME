//! Generated combinations only, never recorded input.
use sallos_ime_core::{
    personal::{Habit, Index, Phrase},
    session::{Action::*, Session},
};

fn compose(s: &str, index: &Index) -> Session {
    let mut session = Session::default();
    for c in s.chars() {
        session.apply_with(Type(c), index);
    }
    session
}
fn select(s: &mut Session, text: &str, index: &Index) {
    loop {
        if let Some(n) = s.input.candidates().iter().position(|w| w == text) {
            assert_eq!(s.apply_with(Choose(n), index).as_deref(), Some(text));
            return;
        }
        assert!(
            s.input.page() + 1 < s.input.page_count(),
            "missing synthetic prefix"
        );
        s.apply_with(Next, index);
    }
}

#[test]
fn assembled_names_survive_exact_short_mixed_and_explicit_cuts() {
    let mut index = Index::new(0, 100);
    for (i, (text, parts, short, mixed)) in [
        ("贺璟", "he jing", "hj", "hjing"),
        ("赫竟萱", "he jing xuan", "hjx", "he j xuan"),
        ("欧阳净轩", "ou yang jing xuan", "oyjx", "o yang j xuan"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut s = compose(&parts.replace(' ', ""), &index);
        if i != 1 {
            s.apply_with(Singles, &index);
        }
        for c in text.chars() {
            select(&mut s, &c.to_string(), &index);
            if s.pending() {
                assert!(s.take_selection().is_none());
            }
        }
        let selected = s.take_selection().unwrap();
        assert!(selected.assembled);
        assert_eq!(selected.phrase.pinyin, parts);
        assert_eq!(selected.phrase.text, text);
        index.remember(&Habit {
            phrase: selected.phrase,
            uses: 1,
            last: i as u64 + 1,
            pinned: false,
            assembled: true,
        });
        for code in [
            parts.replace(' ', ""),
            parts.replace(' ', "'"),
            short.into(),
            mixed.replace(' ', ""),
        ] {
            let mut again = compose(&code, &index);
            assert_eq!(again.apply_with(Accept, &index).as_deref(), Some(text));
            assert_eq!(again.take_selection().unwrap().phrase.pinyin, parts);
        }
    }
    assert!(
        !compose("hej'ingxuan", &index)
            .input
            .candidates()
            .iter()
            .any(|s| s == "赫竟萱")
    );
}

#[test]
fn cancel_edit_raw_and_sentence_never_learn_a_false_join() {
    let index = Index::default();
    for action in [Erase, Cancel, Raw, Type('a')] {
        let mut s = compose("hejingxuan", &index);
        s.apply(Singles);
        select(&mut s, "贺", &index);
        s.apply(action);
        s.apply(Accept);
        assert!(s.take_selection().is_none_or(|p| !p.assembled));
    }
    let mut s = compose("nihaoshijie", &index);
    s.apply(Accept);
    assert!(s.take_selection().is_none());
}

#[test]
fn frequency_and_manual_priority_override_common_rank_gradually() {
    let mut index = Index::new(0, 100);
    let mut h = Habit {
        phrase: Phrase {
            text: "视界".into(),
            pinyin: "shi jie".into(),
        },
        uses: 1,
        last: 1,
        pinned: false,
        assembled: false,
    };
    index.remember(&h);
    assert_eq!(compose("shijie", &index).input.candidates()[0], "世界");
    h.uses = 10;
    h.last = 10;
    index.remember(&h);
    for code in ["shijie", "sj", "shij", "sjie"] {
        assert_eq!(compose(code, &index).input.candidates()[0], "视界");
    }
    h.pinned = true;
    h.phrase.text = "师姐".into();
    index.remember(&h);
    assert_eq!(compose("sj", &index).input.candidates()[0], "师姐");
    assert_eq!(
        compose("nihaoshijie", &index).input.candidates()[0],
        "你好师姐"
    );
}

#[test]
fn abbreviation_recovers_polyphonic_word_reading() {
    let index = Index::default();
    let mut s = compose("yh", &index);
    select(&mut s, "银行", &index);
    assert_eq!(s.take_selection().unwrap().phrase.pinyin, "yin hang");
}

#[test]
fn every_generated_three_character_name_is_recalled_after_one_pass() {
    // Cross product of synthetic character sets. Do not print candidate data.
    for first in ['贺', '赫'] {
        for middle in ['竟', '璟', '净'] {
            for last in ['轩', '萱', '玄'] {
                let text = String::from_iter([first, middle, last]);
                let mut index = Index::new(0, 100);
                let mut s = compose("hejingxuan", &index);
                s.apply_with(Singles, &index);
                for ch in text.chars() {
                    select(&mut s, &ch.to_string(), &index);
                }
                let selected = s.take_selection().unwrap();
                assert!(selected.assembled && selected.phrase.text == text);
                assert!(selected.phrase.initials() == "hjx");
                index.remember(&Habit {
                    phrase: selected.phrase,
                    uses: 1,
                    last: 1,
                    pinned: false,
                    assembled: true,
                });
                for code in ["hejingxuan", "hjx", "he'j'xuan", "hjingx"] {
                    assert!(compose(code, &index).input.candidates().first() == Some(&text));
                }
            }
        }
    }
}

#[test]
fn manual_spellings_support_joined_and_explicit_forms() {
    assert_eq!(
        Phrase::manual("赫竟萱", "hejingxuan").unwrap().pinyin,
        "he jing xuan"
    );
    assert_eq!(Phrase::manual("绿洲", "LÜZHOU").unwrap().initials(), "lz");
    assert_eq!(Phrase::manual("西安", "xi’an").unwrap().pinyin, "xi an");
    assert!(Phrase::manual("轨星", "guix").is_none());
    assert!(Phrase::manual("键", "jian1").is_none());
}

#[test]
fn old_frequent_homophones_can_be_overtaken() {
    let mut index = Index::new(500, 100);
    for (name, uses, last) in [("赫竟萱", 30, 100), ("贺静轩", 60, 500)] {
        index.remember(&Habit {
            phrase: Phrase::manual(name, "he jing xuan").unwrap(),
            uses,
            last,
            pinned: false,
            assembled: true,
        });
    }
    assert_eq!(compose("hjx", &index).input.candidates()[0], "贺静轩");
}

#[test]
fn eviction_prunes_only_the_personal_source_and_recycles_empty_branches() {
    let phrase = Phrase::manual("轨星链", "gui xing lian").unwrap();
    let overlap = Phrase::manual("轨星联", "gui xing lian").unwrap();
    let mut index = Index::new(10, 100);
    index.add_pack(phrase.clone(), 800);
    index.add_pack(overlap.clone(), 950);
    let pin = |p| Habit {
        phrase: p,
        uses: 1,
        last: 9,
        assembled: true,
        pinned: true,
    };
    index.remember(&pin(phrase.clone()));
    assert_eq!(compose("gxl", &index).input.candidates()[0], phrase.text);
    index.forget(&phrase);
    let mut restored = compose("guixinglian", &index);
    assert_eq!(restored.input.candidates()[0], overlap.text);
    select(&mut restored, &phrase.text, &index);
    let items: Vec<_> = (0..20)
        .map(|n| {
            Phrase::manual(
                &format!("轨星{}", char::from_u32(0x4e00 + n).unwrap()),
                "gui xing zhu",
            )
            .unwrap()
        })
        .collect();
    for item in &items {
        index.remember(&pin(item.clone()));
    }
    for item in items
        .iter()
        .step_by(2)
        .chain(items.iter().skip(1).step_by(2))
    {
        index.forget(item);
    }
    let mut check = compose("guixingzhu", &index);
    loop {
        assert!(
            !check
                .input
                .candidates()
                .iter()
                .any(|s| items.iter().any(|p| &p.text == s))
        );
        if check.input.page() + 1 >= check.input.page_count() {
            break;
        }
        check.apply_with(Next, &index);
    }
    let independent = Phrase::manual("赫玄", "he xuan").unwrap();
    index.remember(&pin(independent.clone()));
    assert_eq!(
        compose("hx", &index).input.candidates()[0],
        independent.text
    );
    assert_eq!(
        compose("guixinglian", &index).input.candidates()[0],
        overlap.text
    );
}
