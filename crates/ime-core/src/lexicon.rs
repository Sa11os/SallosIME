//! Read-only, little-endian hash index built by tools/build_lexicon.py.
//! Querying touches only the probed buckets. No per-process dictionary reconstruction.
use super::MAX_LENGTH;
use std::{borrow::Cow, collections::HashSet, sync::Arc};

static DATA: &[u8] = include_bytes!("../data/pinyin.bin");
const HASH_SEED: u32 = 2_166_136_261;
const HASH_FACTOR: u32 = 16_777_619;

#[derive(Clone)]
pub(super) struct Choice {
    pub text: Cow<'static, str>,
    pub consumed: usize,
    cost: u32,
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
    type Item = (u32, &'static str);

    fn next(&mut self) -> Option<Self::Item> {
        while self.left > 0 {
            self.left -= 1;
            let pos = self.pos;
            self.pos += 7 + DATA[pos + 6] as usize;
            if self.required & !u32_at(pos + 2) == 0 {
                let cost = u16_at(pos);
                let word = str::from_utf8(&DATA[pos + 7..self.pos]).unwrap();
                return Some((cost as u32, word));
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

struct Query {
    code: String,
    raw_end: Vec<usize>,
    cuts: u128,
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

#[derive(Clone, Copy)]
struct Step {
    word: &'static str,
    cost: u32,
    end: usize,
}

/// Minimize the sum of frequency costs from each letter to the end. Store backpointers
/// rather than allocating a candidate sentence for every possible segmentation.
fn best_tails(q: &Query) -> [Option<Step>; MAX_LENGTH + 1] {
    let n = q.code.len();
    let mut tails = [None; MAX_LENGTH + 1];
    tails[n] = Some(Step {
        word: "",
        cost: 0,
        end: n,
    });
    for start in (1..n).rev() {
        tails[start] = q
            .matches(start)
            .filter_map(|(end, mut words)| {
                let rest = tails[end]?;
                let (cost, word) = words.next()?;
                Some(Step {
                    word,
                    cost: cost + rest.cost,
                    end,
                })
            })
            .min_by_key(|step| step.cost);
    }
    tails
}

pub(super) fn lookup(raw: &str) -> Arc<[Choice]> {
    if raw.is_empty() {
        return Arc::default();
    }
    let q = Query::new(raw);
    let n = q.code.len();
    let tails = best_tails(&q);
    let mut complete = Vec::new();
    let mut prefixes = Vec::new();
    for (end, words) in q.matches(0) {
        if end == n {
            complete.extend(words.map(|(cost, word)| Choice {
                text: Cow::Borrowed(word),
                cost,
                consumed: raw.len(),
            }));
            continue;
        }
        let suffix = tails[end];
        let mut tail = String::new();
        let mut pos = end;
        while pos < n
            && let Some(step) = tails[pos]
        {
            tail.push_str(step.word);
            pos = step.end;
        }
        for (rank, (cost, word)) in words.take(12).enumerate() {
            let cost = cost + suffix.map_or(20_000, |s| s.cost);
            if rank < 3 && suffix.is_some() {
                complete.push(Choice {
                    text: Cow::Owned(format!("{word}{tail}")),
                    cost,
                    consumed: raw.len(),
                });
            }
            prefixes.push(Choice {
                text: Cow::Borrowed(word),
                cost,
                consumed: q.raw_end[end],
            });
        }
    }
    complete.sort_by_key(|c| c.cost);
    prefixes.sort_by_key(|c| (c.cost, std::cmp::Reverse(c.consumed)));

    // Keep the best shorter choice reachable on the first page, even for long sentences.
    let mut seen = HashSet::new();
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
            for (cost, word) in entries.by_ref() {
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
