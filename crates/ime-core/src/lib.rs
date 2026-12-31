//! Offline Mandarin composition. The host owns committed text and cursor state.

mod lexicon;
pub mod personal;
use personal::{Index, Phrase};
pub mod session;

use lexicon::Choice;
pub use sallos_ime_wire::{
    CANDIDATE_FONT_SIZES, DEFAULT_CANDIDATE_FONT_SIZE, DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE,
    MIN_PAGE_SIZE,
};
use std::sync::Arc;

const MAX_LENGTH: usize = 96;
/// Default for callers using the original fixed-size API.
pub const PAGE_SIZE: usize = DEFAULT_PAGE_SIZE;

#[derive(Clone)]
pub struct Composition {
    spelling: String,
    choices: Arc<[Choice]>,
    visible: Vec<String>,
    page: usize,
    page_size: usize,
    singles: bool,
    context: Option<Arc<std::collections::HashMap<Phrase, u32>>>,
}

impl Default for Composition {
    fn default() -> Self {
        Self {
            spelling: String::new(),
            choices: Arc::default(),
            visible: Vec::new(),
            page: 0,
            page_size: DEFAULT_PAGE_SIZE,
            singles: false,
            context: None,
        }
    }
}

impl Composition {
    /// Snapshot for this composition, supplied by the host.
    pub fn set_context(&mut self, weights: Option<Arc<std::collections::HashMap<Phrase, u32>>>) {
        self.context = weights;
    }

    pub fn spelling(&self) -> &str {
        &self.spelling
    }

    /// The normalized buffer is ASCII. Apostrophes mark explicit syllable boundaries.
    pub fn push(&mut self, letter: char) -> bool {
        self.push_with(letter, &Index::default())
    }

    fn push_with(&mut self, letter: char, index: &Index) -> bool {
        let letter = match letter {
            'a'..='z' | 'A'..='Z' => letter.to_ascii_lowercase(),
            'ü' | 'Ü' => 'v',
            '\'' | '’' if !self.spelling.is_empty() && !self.spelling.ends_with('\'') => '\'',
            _ => return false,
        };
        if self.spelling.len() >= MAX_LENGTH {
            return false;
        }
        self.spelling.push(letter);
        self.refresh(index, false);
        true
    }

    pub fn backspace(&mut self) -> bool {
        self.backspace_with(&Index::default())
    }

    fn backspace_with(&mut self, index: &Index) -> bool {
        if self.spelling.pop().is_none() {
            return false;
        }
        self.refresh(index, false);
        true
    }

    pub fn clear(&mut self) {
        self.spelling.clear();
        self.refresh(&Index::default(), false);
    }

    pub fn take_raw(&mut self) -> String {
        let spelling = std::mem::take(&mut self.spelling);
        self.refresh(&Index::default(), false);
        spelling
    }

    pub fn candidates(&self) -> &[String] {
        &self.visible
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn page_size(&self) -> usize {
        self.page_size
    }

    /// An empty candidate list has zero pages.
    pub fn page_count(&self) -> usize {
        self.choices.len().div_ceil(self.page_size)
    }

    pub fn next_page(&mut self) -> bool {
        if self.page + 1 >= self.page_count() {
            return false;
        }
        self.show(self.page + 1);
        true
    }

    pub fn prev_page(&mut self) -> bool {
        if self.page == 0 {
            return false;
        }
        self.show(self.page - 1);
        true
    }

    /// The index is local to the visible page. A prefix commits just the selected word.
    pub fn select(&mut self, index: usize) -> Option<String> {
        self.select_with(index, &Index::default())
            .map(|(text, _)| text)
    }

    fn select_with(&mut self, index: usize, extra: &Index) -> Option<(String, Option<Phrase>)> {
        let text = self.visible.get(index)?.clone();
        let choice = &self.choices[self.page * self.page_size + index];
        let phrase = choice.phrase(&self.spelling);
        self.spelling.drain(..choice.consumed);
        self.refresh(extra, self.singles && !self.spelling.is_empty());
        Some((text, phrase))
    }

    pub fn singles(&self) -> bool {
        self.singles
    }

    fn refresh(&mut self, extra: &Index, singles: bool) {
        self.singles = singles;
        self.choices = lexicon::lookup(&self.spelling, extra, singles, self.context.as_deref());
        if singles && self.choices.is_empty() {
            self.singles = false;
            self.choices = lexicon::lookup(&self.spelling, extra, false, self.context.as_deref());
        }
        self.show(0);
    }

    fn show(&mut self, page: usize) {
        self.page = page;
        self.visible.clear();
        self.visible.extend(
            self.choices[page * self.page_size..]
                .iter()
                .take(self.page_size)
                .map(|choice| choice.text.to_string()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn type_letters(text: &str) -> Composition {
        let mut input = Composition::default();
        for letter in text.chars() {
            assert!(input.push(letter));
        }
        input
    }

    #[test]
    fn full_spellings_initials_and_contextual_readings() {
        for (code, word) in [
            ("NiHao", "你好"),
            ("n", "你"),
            ("m", "吗"),
            ("nh", "你好"),
            ("nih", "你好"),
            ("shijie", "世界"),
            ("zhongwen", "中文"),
            ("shurufa", "输入法"),
            ("srf", "输入法"),
            ("zwsrf", "中文输入法"),
            ("zhrmghg", "中华人民共和国"),
            ("zhongguo", "中国"),
            ("zg", "中国"),
            ("chongqing", "重庆"),
            ("yinhang", "银行"),
            ("yinyue", "音乐"),
            ("lüxing", "旅行"),
            ("nv", "女"),
            ("sallos", "Sallos"),
        ] {
            let mut input = type_letters(code);
            assert_eq!(input.select(0).as_deref(), Some(word), "{code}");
            assert!(input.spelling().is_empty());
            assert_eq!(input.select(0), None);
        }
    }

    #[test]
    fn explicit_boundaries_disambiguate_syllables() {
        assert_eq!(type_letters("xian").candidates()[0], "先");
        let mut input = type_letters("xi’an");
        assert_eq!(input.spelling(), "xi'an");
        assert_eq!(input.candidates()[0], "西安");
        assert!(!input.candidates().iter().any(|word| word == "先"));
        assert!(input.push('\''));
        assert!(!input.push('\''));
        assert_eq!(input.select(0).as_deref(), Some("西安"));
        assert!(input.spelling().is_empty());
        assert!(!input.push('\''));
    }

    #[test]
    fn combines_words_and_preserves_an_unselected_suffix() {
        for (code, sentence) in [
            ("nihaoshijie", "你好世界"),
            ("woaini", "我爱你"),
            ("jintiantianqihenhao", "今天天气很好"),
            ("woxihuanxuexizhongwen", "我喜欢学习中文"),
            ("zhongwenpinyinshurufa", "中文拼音输入法"),
        ] {
            let input = type_letters(code);
            assert_eq!(input.candidates()[0], sentence, "{code}");
        }
        let mut input = type_letters("ni'hao'shi'jie");
        let prefix = input.candidates().iter().position(|s| s == "你好").unwrap();
        let mut other = input.clone();
        assert_eq!(input.select(prefix).as_deref(), Some("你好"));
        assert_eq!(input.spelling(), "shi'jie");
        assert_eq!(input.select(0).as_deref(), Some("世界"));
        assert_eq!(other.select(0).as_deref(), Some("你好世界"));
    }

    #[test]
    fn paging_is_bounded_unique_and_resets_on_edit() {
        let mut input = type_letters("shi");
        assert!(input.page_count() >= 5);
        assert!(!input.prev_page());
        assert_eq!(input.candidates()[0], "是");
        let mut seen = HashSet::new();
        loop {
            assert!((1..=5).contains(&input.candidates().len()));
            assert_eq!(input.select(5), None);
            for word in input.candidates() {
                assert!(seen.insert(word.clone()));
            }
            if !input.next_page() {
                break;
            }
        }
        assert_eq!(input.page() + 1, input.page_count());
        assert!(input.prev_page());
        let mut other = input.clone();
        let expected = other.candidates()[2].clone();
        assert_eq!(other.select(2), Some(expected));
        assert_eq!(other.page_count(), 0);
        assert!(input.backspace());
        assert_eq!(input.page(), 0);
    }

    #[test]
    fn raw_and_invalid_keys_preserve_state() {
        let mut input = type_letters("RUST");
        assert_eq!(input.take_raw(), "rust");
        assert!(!input.backspace());
        assert!(!input.push('中'));
        assert!(!input.push('1'));
        for _ in 0..MAX_LENGTH {
            assert!(input.push('v'));
        }
        assert!(!input.push('a'));
        assert_eq!(input.select(0), None);
        input.clear();
        assert!(input.spelling().is_empty());
        assert!(input.candidates().is_empty());
    }
}
