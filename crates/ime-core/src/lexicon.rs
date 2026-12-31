//! Read-only, little-endian hash index built by tools/build_lexicon.py.
//! Querying touches only the probed buckets. No per-process dictionary reconstruction.
use super::{
    MAX_LENGTH,
    personal::{Index, Phrase, syllables},
};
use std::{borrow::Cow, collections::HashSet, sync::Arc};

static DATA: &[u8] = include_bytes!("../data/pinyin.bin");
const HASH_SEED: u32 = 2_166_136_261;
const HASH_FACTOR: u32 = 16_777_619;

#[derive(Clone)]
pub(crate) struct Choice {
    pub text: Cow<'static, str>,
    pub consumed: usize,
    pub cost: u32,
    pub reading: Reading,
}

#[derive(Clone)]
pub(crate) enum Reading {
    Built(u32),
    Custom(String),
    Sentence,
}

fn u32_at(offset: usize) -> u32 {
    u32::from_le_bytes(DATA[offset..offset + 4].try_into().unwrap())
}

fn u16_at(offset: usize) -> u16 {
    u16::from_le_bytes(DATA[offset..offset + 2].try_into().unwrap())
}

/// Entries have score, syllable-boundary mask, byte length and UTF-8 text.
struct Words {
    pos: usize,
    left: u16,
    required: u32,
}

impl Iterator for Words {
    type Item = (u32, &'static str, u32);

    fn next(&mut self) -> Option<Self::Item> {
        while self.left > 0 {
            self.left -= 1;
            let pos = self.pos;
            self.pos += 7 + DATA[pos + 6] as usize;
            if self.required & !u32_at(pos + 2) == 0 {
                let cost = u16_at(pos);
                let word = str::from_utf8(&DATA[pos + 7..self.pos]).unwrap();
                return Some((cost as u32, word, u32_at(pos + 2)));
            }
        }
        None
    }
}

fn bucket(code: &[u8], hash: u32, required: u32) -> Option<Words> {
    let mask = u32_at(0);
    let mut slot = hash & mask;
    loop {
        let pos = u32_at(8 + 4 * slot as usize) as usize;
        if pos == 0 {
            return None;
        }
        let end = pos + 1 + DATA[pos] as usize;
        if &DATA[pos + 1..end] == code {
            return Some(Words {
                pos: end + 2,
                left: u16_at(end),
                required,
            });
        }
        slot = (slot + 1) & mask;
    }
}

pub(crate) struct Query {
    pub code: String,
    pub raw_end: Vec<usize>,
    pub cuts: u128,
}

impl Query {
    fn new(raw: &str) -> Self {
        let mut q = Self {
            code: String::with_capacity(raw.len()),
            raw_end: vec![0],
            cuts: 0,
        };
        for (i, byte) in raw.bytes().enumerate() {
            if byte == b'\'' {
                q.cuts |= 1u128 << q.code.len();
                *q.raw_end.last_mut().unwrap() = i + 1;
            } else {
                q.code.push(byte as char);
                q.raw_end.push(i + 1);
            }
        }
        q
    }

    fn matches(&self, start: usize) -> impl Iterator<Item = (usize, Words)> + '_ {
        let bytes = self.code.as_bytes();
        let end = bytes.len().min(start + u32_at(4) as usize);
        let mut hash = HASH_SEED;
        (start + 1..=end).filter_map(move |finish| {
            hash = (hash ^ bytes[finish - 1] as u32).wrapping_mul(HASH_FACTOR);
            let bits = (1u64 << (finish - start)) - 2;
            let required = (self.cuts >> start) as u32 & bits as u32;
            bucket(&bytes[start..finish], hash, required).map(|words| (finish, words))
        })
    }
}

fn exact(code: &str) -> Option<Words> {
    let hash = code.bytes().fold(HASH_SEED, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(HASH_FACTOR)
    });
    bucket(code.as_bytes(), hash, 0)
}

// Resolve abbreviated readings only on selection. Whole-word readings take
// precedence over single-character fallbacks for polyphonic words.
fn resolve(text: &str, code: &str, cuts: u32) -> Option<String> {
    let mut parts = Vec::new();
    let mut start = 0;
    for end in 1..=code.len() {
        if end == code.len() || cuts & (1 << end) != 0 {
            parts.push(&code[start..end]);
            start = end;
        }
    }
    if parts.len() != text.chars().count() {
        return None;
    }
    if parts.iter().all(|p| p.len() > 1) {
        return Some(parts.join(" "));
    }
    let mut variants = vec![Vec::new()];
    for (ch, part) in text.chars().zip(parts) {
        let mut options = Vec::new();
        if part.len() > 1 {
            options.push((0, part));
        } else {
            for &syllable in syllables().iter().filter(|s| s.starts_with(part)) {
                if let Some((cost, _, _)) = exact(syllable)?.find(|(cost, word, _)| {
                    (*cost < 2300 || matches!(syllable, "m" | "n") && *cost >= 2700)
                        && word.starts_with(ch)
                        && word.chars().count() == 1
                }) {
                    options.push((cost, syllable));
                }
            }
            options.sort_unstable();
        }
        if options.is_empty() {
            return None;
        }
        variants = variants
            .iter()
            .flat_map(|prev| {
                options.iter().map(move |(_, opt)| {
                    let mut next = prev.clone();
                    next.push(*opt);
                    next
                })
            })
            .take(64)
            .collect();
    }
    let best = variants
        .iter()
        .find(|v| {
            exact(&v.concat())
                .is_some_and(|mut list| list.any(|(cost, w, _)| cost < 2300 && w == text))
        })
        .or_else(|| variants.first())?;
    Some(best.join(" "))
}

/// Split unspaced, manually entered full spellings on valid single-character
/// readings. Preserve explicit spaces for rare or user-supplied pronunciations.
pub(crate) fn split_reading(text: &str, code: &str) -> Option<String> {
    if !code.bytes().all(|c| c.is_ascii_lowercase()) || code.len() > MAX_LENGTH {
        return None;
    }
    let mut paths = std::collections::BTreeMap::from([(0, String::new())]);
    for ch in text.chars() {
        let mut next = std::collections::BTreeMap::new();
        for (start, path) in paths {
            for end in (start + 1..=code.len().min(start + 6)).rev() {
                let s = &code[start..end];
                if syllables().binary_search(&s).is_err() {
                    continue;
                }
                if exact(s).is_some_and(|mut list| {
                    list.any(|(cost, word, _)| {
                        cost < 2300 && word.starts_with(ch) && word.chars().count() == 1
                    })
                }) {
                    next.entry(end).or_insert_with(|| {
                        if path.is_empty() {
                            s.to_string()
                        } else {
                            format!("{path} {s}")
                        }
                    });
                }
            }
        }
        paths = next;
        if paths.is_empty() {
            return None;
        }
    }
    paths.remove(&code.len())
}

impl Choice {
    pub fn phrase(&self, raw: &str) -> Option<Phrase> {
        let pinyin = match &self.reading {
            Reading::Sentence => return None,
            Reading::Custom(s) => s.clone(),
            Reading::Built(cuts) => {
                resolve(&self.text, &raw[..self.consumed].replace('\'', ""), *cuts)?
            }
        };
        let phrase = Phrase {
            text: self.text.to_string(),
            pinyin,
        };
        phrase.valid().then_some(phrase)
    }
}

#[derive(Clone)]
struct Step {
    word: Cow<'static, str>,
    cost: u32,
    end: usize,
}

fn best_tails(q: &Query, index: &Index) -> [Option<Step>; MAX_LENGTH + 1] {
    let n = q.code.len();
    let mut tails = [const { None }; MAX_LENGTH + 1];
    tails[n] = Some(Step {
        word: "".into(),
        cost: 0,
        end: n,
    });
    for start in (1..n).rev() {
        let mut best = q
            .matches(start)
            .filter_map(|(end, mut words)| {
                let rest = tails[end].as_ref()?;
                let (cost, word, _) = words.next()?;
                Some(Step {
                    word: word.into(),
                    cost: cost + rest.cost,
                    end,
                })
            })
            .min_by_key(|step| step.cost);
        index.matches(q, start, |end, unit, phrase| {
            if let Some(rest) = &tails[end] {
                let cost = unit + rest.cost;
                if best.as_ref().is_none_or(|s| cost < s.cost) {
                    best = Some(Step {
                        word: phrase.text.clone().into(),
                        cost,
                        end,
                    });
                }
            }
        });
        tails[start] = best;
    }
    tails
}

pub(super) fn lookup(
    raw: &str,
    index: &Index,
    singles: bool,
    context: Option<&std::collections::HashMap<Phrase, u32>>,
) -> Arc<[Choice]> {
    if raw.is_empty() {
        return Arc::default();
    }
    let q = Query::new(raw);
    let n = q.code.len();
    let tails = best_tails(&q, index);
    let mut complete = Vec::new();
    let mut prefixes = Vec::new();
    let mut single_chars = Vec::new();
    let mut add = |end: usize, rank: usize, mut c: Choice| {
        let single = c.text.chars().count() == 1;
        if singles {
            if single && (end == n || tails[end].is_some()) {
                single_chars.push(c);
            }
            return;
        }
        if end == n {
            complete.push(c);
            return;
        }
        let suffix = tails[end].as_ref();
        c.cost += suffix.map_or(20_000, |s| s.cost);
        if rank < 3 && suffix.is_some() {
            let mut text = c.text.to_string();
            let mut pos = end;
            while pos < n
                && let Some(step) = &tails[pos]
            {
                text.push_str(&step.word);
                pos = step.end;
            }
            complete.push(Choice {
                text: text.into(),
                cost: c.cost,
                consumed: raw.len(),
                reading: Reading::Sentence,
            });
        }
        if rank < 12 || single {
            prefixes.push(c);
        }
    };
    for (end, words) in q.matches(0) {
        for (rank, (cost, word, cuts)) in words.enumerate() {
            // No rank limit on full single-syllable prefixes. A rare surname
            // must remain selectable even when there are hundreds of homophones.
            if end < n && rank >= 12 && (cost >= 2300 || word.chars().count() != 1) && !singles {
                continue;
            }
            add(
                end,
                rank,
                Choice {
                    text: word.into(),
                    cost,
                    consumed: q.raw_end[end],
                    reading: Reading::Built(cuts),
                },
            );
        }
    }
    // Bound ambiguous abbreviations before allocating strings. Retain the
    // best matches by cost rather than taking whichever trie branch came first.
    let mut extra = Vec::new();
    index.matches(&q, 0, |end, cost, phrase| {
        // Keep pinned terms first. A bounded proportional discount preserves
        // differences between frequently used homophones even at low costs.
        let cost = if cost > 1
            && let Some(bonus) = context.and_then(|m| m.get(phrase))
        {
            (cost * (100 - (*bonus).min(75)) / 100).max(2)
        } else {
            cost
        };
        extra.push((end, cost, phrase));
    });
    let key = |(end, cost, _): &(usize, u32, &Phrase)| (*end != n, *cost, std::cmp::Reverse(*end));
    if extra.len() > 512 {
        extra.select_nth_unstable_by_key(512, key);
        extra.truncate(512);
    }
    extra.sort_by_key(key);
    for (end, cost, phrase) in extra {
        add(
            end,
            0,
            Choice {
                text: phrase.text.clone().into(),
                cost,
                consumed: q.raw_end[end],
                reading: Reading::Custom(phrase.pinyin.clone()),
            },
        );
    }
    if singles {
        let mut seen = HashSet::new();
        single_chars.sort_by_key(|c| (std::cmp::Reverse(c.consumed), c.cost));
        single_chars.retain(|c| seen.insert(c.text.clone()));
        return single_chars.into();
    }
    let mut seen = HashSet::new();
    complete.sort_by_key(|c| c.cost);
    prefixes.sort_by_key(|c| (c.cost, std::cmp::Reverse(c.consumed)));
    let mut result: Vec<_> = complete
        .iter()
        .filter(|c| seen.insert(c.text.as_ref()))
        .cloned()
        .collect();
    let mut rest = prefixes.iter().filter(|c| seen.insert(c.text.as_ref()));
    if let Some(first) = rest.next() {
        result.insert(result.len().min(3), first.clone());
    }
    result.extend(rest.cloned());
    result.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_index_points_to_complete_sorted_buckets() {
        let slots = u32_at(0) as usize + 1;
        assert!(slots.is_power_of_two());
        let mut pos = 8 + slots * 4;
        let mut keys = 0;
        while pos < DATA.len() {
            let len = DATA[pos] as usize;
            assert!((1..=32).contains(&len));
            let code = &DATA[pos + 1..pos + 1 + len];
            assert!(code.iter().all(u8::is_ascii_lowercase));
            let hash = code
                .iter()
                .fold(HASH_SEED, |h, &b| (h ^ b as u32).wrapping_mul(HASH_FACTOR));
            let mut entries = bucket(code, hash, 0).unwrap();
            assert_eq!(entries.pos, pos + len + 3);
            assert!(entries.left > 0);
            let mut previous_cost = 0;
            for (cost, word, _) in entries.by_ref() {
                assert!(cost >= previous_cost && !word.is_empty());
                previous_cost = cost;
            }
            pos = entries.pos;
            keys += 1;
        }
        assert_eq!(pos, DATA.len());
        assert!(keys > 100_000 && keys < slots);
    }
}
