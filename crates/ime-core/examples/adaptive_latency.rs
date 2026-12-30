//! Synthetic depth/ambiguity benchmark. Only emit counts and latency.
use sallos_ime_core::{
    personal::{Index, Phrase},
    session::{Action, Session},
};
use std::{hint::black_box, time::Instant};

fn main() {
    let syllables: Vec<_> = include_str!("../data/syllables.txt")
        .split_whitespace()
        .collect();
    let start = Instant::now();
    let mut index = Index::new(0, 100);
    let mut seed = 21usize;
    let mut next = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        syllables[(seed >> 10) % syllables.len()]
    };
    for n in 0..120000u32 {
        let c = |x| char::from_u32(0x4e00 + x).unwrap();
        let word = Phrase {
            text: format!("{}{}{}", c(n % 400), c(n / 400), c(300)),
            pinyin: if n % 12 == 0 {
                "he jing xuan".into()
            } else {
                format!("{} {} {}", next(), next(), next())
            },
        };
        index.add_pack(word, (n % 1000 + 1) as u16);
    }
    println!(
        "120000 entries · {}ms indexing",
        start.elapsed().as_millis()
    );
    for (label, letters) in [
        ("typical", "nihaoshijie"),
        ("high collision", "hejingxuan"),
        ("short", "hjx"),
        ("long", "hejingxuanhejingxuanhejingxuan"),
    ] {
        let mut times = Vec::new();
        for _ in 0..20 {
            let mut session = Session::default();
            for c in letters.chars() {
                let start = Instant::now();
                black_box(session.apply_with(Action::Type(c), &index));
                times.push(start.elapsed().as_micros());
            }
        }
        times.sort_unstable();
        println!(
            "{label} · p50={}us p95={}us p99={}us max={}us",
            times[times.len() / 2],
            times[times.len() * 95 / 100],
            times[times.len() * 99 / 100],
            times.last().unwrap()
        );
    }
}
