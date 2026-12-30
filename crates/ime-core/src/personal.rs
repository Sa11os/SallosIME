//! Additional phrases are indexed by syllable, without generating 2^n aliases.
//! Traversal can consume either a syllable or its initial at every node.
use crate::lexicon::Query;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::OnceLock};

pub const MAX_PHRASE: usize = 12;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(deny_unknown_fields)]
pub struct Phrase {
    pub text: String,
    pub pinyin: String,
}

pub fn han(c: char) -> bool {
    matches!(c, '〇' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{20000}'..='\u{323af}')
}

pub(crate) fn syllables() -> &'static [&'static str] {
    static SYLLABLES: OnceLock<Vec<&str>> = OnceLock::new();
    SYLLABLES.get_or_init(|| {
        include_str!("../data/syllables.txt")
            .split_ascii_whitespace()
            .collect()
    })
}

impl Phrase {
    pub fn manual(text: &str, spelling: &str) -> Option<Self> {
        let text = text.trim();
        if !(1..=MAX_PHRASE).contains(&text.chars().count()) || !text.chars().all(han) {
            return None;
        }
        let mut pinyin = spelling
            .to_lowercase()
            .replace('ü', "v")
            .replace(['’', '\''], " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !pinyin.contains(' ') && text.chars().count() > 1 {
            pinyin = crate::lexicon::split_reading(text, &pinyin)?;
        }
        let phrase = Self {
            text: text.into(),
            pinyin,
        };
        phrase.valid().then_some(phrase)
    }

    pub fn valid(&self) -> bool {
        let n = self.text.chars().count();
        (1..=MAX_PHRASE).contains(&n)
            && self.text.chars().all(han)
            && self.pinyin.len() <= 7 * n
            && self.pinyin.split(' ').count() == n
            && self
                .pinyin
                .split(' ')
                .all(|part| syllables().binary_search(&part).is_ok())
    }

    pub fn initials(&self) -> String {
        self.pinyin
            .split_whitespace()
            .filter_map(|s| s.chars().next())
            .collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Habit {
    pub phrase: Phrase,
    pub uses: u32,
    pub last: u64,
    pub assembled: bool,
    pub pinned: bool,
}

#[derive(Default)]
struct Node {
    children: HashMap<u8, Vec<(Box<str>, usize)>>,
    words: Vec<Term>,
    positions: Option<HashMap<String, usize>>,
}

struct Term {
    phrase: Phrase,
    rank: Rank,
    pack: Option<u16>,
}

enum Rank {
    Pack(u16),
    Habit {
        uses: u32,
        last: u64,
        assembled: bool,
        pinned: bool,
    },
}

#[derive(Default)]
pub struct Index {
    nodes: Vec<Node>,
    vacant: Vec<usize>,
    serial: u64,
    strength: u16,
}

impl Index {
    pub fn new(serial: u64, strength: u16) -> Self {
        Self {
            nodes: vec![Node::default()],
            vacant: Vec::new(),
            serial,
            strength: strength.clamp(25, 200),
        }
    }

    pub fn add_pack(&mut self, phrase: Phrase, weight: u16) {
        self.insert(phrase, Rank::Pack(weight.clamp(1, 1000)));
    }

    pub fn remember(&mut self, habit: &Habit) {
        self.serial = self.serial.max(habit.last);
        self.insert(
            habit.phrase.clone(),
            Rank::Habit {
                uses: habit.uses,
                last: habit.last,
                assembled: habit.assembled,
                pinned: habit.pinned,
            },
        );
    }

    /// Eviction must not erase a dictionary source for the same word. Recycle
    /// empty branches so a long-lived Server remains bounded as words turn over.
    pub fn forget(&mut self, phrase: &Phrase) {
        if self.nodes.is_empty() || !phrase.valid() {
            return;
        }
        let mut at = 0;
        let mut path = Vec::new();
        for part in phrase.pinyin.split(' ') {
            let initial = part.as_bytes()[0];
            let Some((_, next)) = self.nodes[at]
                .children
                .get(&initial)
                .and_then(|edges| edges.iter().find(|(s, _)| &**s == part))
            else {
                return;
            };
            path.push((at, initial, *next));
            at = *next;
        }
        let node = &mut self.nodes[at];
        let pos = match &node.positions {
            Some(map) => map.get(&phrase.text).copied(),
            None => node.words.iter().position(|t| t.phrase.text == phrase.text),
        };
        let Some(pos) = pos else { return };
        if let Some(weight) = node.words[pos].pack {
            node.words[pos].rank = Rank::Pack(weight);
            return;
        }
        node.words.swap_remove(pos);
        if let Some(map) = &mut node.positions {
            map.remove(&phrase.text);
            if let Some(moved) = node.words.get(pos) {
                map.insert(moved.phrase.text.clone(), pos);
            }
        }
        for (parent, initial, child) in path.into_iter().rev() {
            if !self.nodes[child].words.is_empty() || !self.nodes[child].children.is_empty() {
                break;
            }
            self.nodes[child] = Node::default();
            self.vacant.push(child);
            let branches = &mut self.nodes[parent].children;
            if let Some(edges) = branches.get_mut(&initial) {
                edges.retain(|(_, next)| *next != child);
                if edges.is_empty() {
                    branches.remove(&initial);
                }
            }
        }
    }

    fn insert(&mut self, phrase: Phrase, rank: Rank) {
        if !phrase.valid() {
            return;
        }
        if self.nodes.is_empty() {
            self.nodes.push(Node::default());
            self.strength = 100;
        }
        let mut at = 0;
        for part in phrase.pinyin.split(' ') {
            let new = self.nodes.len();
            let edges = self.nodes[at]
                .children
                .entry(part.as_bytes()[0])
                .or_default();
            at = match edges.iter().find(|(s, _)| &**s == part) {
                Some((_, pos)) => *pos,
                None => {
                    let pos = self.vacant.pop().unwrap_or(new);
                    edges.push((part.into(), pos));
                    if pos == new {
                        self.nodes.push(Node::default());
                    }
                    pos
                }
            };
        }
        let node = &mut self.nodes[at];
        let words = &mut node.words;
        if words.len() >= 12 && node.positions.is_none() {
            node.positions = Some(
                words
                    .iter()
                    .enumerate()
                    .map(|(i, t)| (t.phrase.text.clone(), i))
                    .collect(),
            );
        }
        let pos = match &node.positions {
            Some(map) => map.get(&phrase.text).copied(),
            None => words.iter().position(|t| t.phrase.text == phrase.text),
        };
        if let Some(pos) = pos {
            let found = &mut words[pos];
            match rank {
                Rank::Pack(weight) => found.pack = Some(found.pack.unwrap_or_default().max(weight)),
                h @ Rank::Habit { .. } => found.rank = h,
            }
        } else {
            if let Some(map) = &mut node.positions {
                map.insert(phrase.text.clone(), words.len());
            }
            let pack = match rank {
                Rank::Pack(weight) => Some(weight),
                _ => None,
            };
            words.push(Term { phrase, rank, pack });
        }
    }

    fn cost(&self, term: &Term, shortened: bool) -> u32 {
        // Lower is better. Built-in words typically cost 400..1800. A user's
        // explicit multi-step spelling is a stronger signal than pressing space.
        let (base, shortcut) = match term.rank {
            Rank::Pack(_) => (1350 - term.pack.unwrap_or_default() as u32, 2050),
            Rank::Habit { pinned: true, .. } => (1, 0),
            Rank::Habit {
                uses,
                last,
                assembled,
                ..
            } => {
                let age = self.serial.saturating_sub(last).min(2048) as u32;
                let recent = 180 * 128 / (128 + age);
                let frequency = ((uses as f64 + 1.).log2() * 236.) as u32;
                let bonus = (recent + frequency) * u32::from(self.strength) / 100;
                if assembled {
                    (150_000 / (bonus + 400), 90)
                } else {
                    // A soft floor keeps two heavily used homophones responsive
                    // to further selections instead of permanently tying them.
                    let base = if bonus < 940 {
                        1210 - bonus
                    } else {
                        94_500 / (bonus - 590)
                    };
                    let base = term.pack.map_or(base, |w| base.min(1350 - u32::from(w)));
                    let penalty = if term.phrase.text.chars().count() == 1 {
                        2200
                    } else {
                        1800u32.saturating_sub(bonus).max(400)
                    };
                    (base, penalty)
                }
            }
        };
        base + if shortened { shortcut } else { 0 }
    }

    pub(crate) fn matches<'a>(
        &'a self,
        q: &Query,
        start: usize,
        mut emit: impl FnMut(usize, u32, &'a Phrase),
    ) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![(0, start, false)];
        while let Some((node, pos, abbreviated)) = stack.pop() {
            let node = &self.nodes[node];
            for term in &node.words {
                emit(pos, self.cost(term, abbreviated), &term.phrase);
            }
            let Some(initial) = q.code.as_bytes().get(pos) else {
                continue;
            };
            let Some(edges) = node.children.get(initial) else {
                continue;
            };
            for (part, next) in edges {
                if part.len() > 1 {
                    stack.push((*next, pos + 1, true));
                }
                let end = pos + part.len();
                if q.code[pos..].starts_with(&**part)
                    && (q.cuts >> pos) & ((1 << part.len()) - 2) == 0
                {
                    stack.push((*next, end, abbreviated));
                }
            }
        }
    }
}
