//! A host-independent candidate cursor. A commit is returned to the caller only once.
use crate::{
    Composition, MAX_PAGE_SIZE, MIN_PAGE_SIZE,
    personal::{Index, Phrase},
};

pub use sallos_ime_wire::Action;

#[derive(Default, Clone)]
pub struct Session {
    pub input: Composition,
    pub selected: usize,
    parts: Vec<Phrase>,
    completed: Option<Selection>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub phrase: Phrase,
    pub assembled: bool,
}

impl Session {
    /// Re-page existing candidates while preserving the highlighted choice.
    pub fn set_page_size(&mut self, size: usize) {
        let size = size.clamp(MIN_PAGE_SIZE, MAX_PAGE_SIZE);
        let input = &mut self.input;
        if size == input.page_size {
            return;
        }
        let local = self.selected.min(input.visible.len().saturating_sub(1));
        let position = input.page * input.page_size + local;
        input.page_size = size;
        input.show(position / size);
        self.selected = position % size;
    }

    /// Only consume this after the host confirms insertion. Dropping a session
    /// discards all unconfirmed selections, including partial name spellings.
    pub fn take_selection(&mut self) -> Option<Selection> {
        self.completed.take()
    }

    pub fn pending(&self) -> bool {
        !self.input.spelling().is_empty()
    }

    pub fn apply(&mut self, action: Action) -> Option<String> {
        self.apply_with(action, &Index::default())
    }

    pub fn apply_with(&mut self, action: Action, extra: &Index) -> Option<String> {
        use Action::*;
        self.completed = None;
        if matches!(action, Type(_) | Erase | Cancel | Raw) {
            self.parts.clear();
        }
        let count = self.input.candidates().len();
        match action {
            Type(c) => {
                if self.input.push_with(c, extra) {
                    self.selected = 0;
                }
            }
            Erase => {
                self.input.backspace_with(extra);
                self.selected = 0;
            }
            Cancel => {
                self.input.clear();
                self.selected = 0;
            }
            Raw => {
                self.selected = 0;
                return Some(self.input.take_raw());
            }
            Singles => {
                self.input.refresh(extra, !self.input.singles());
                self.selected = 0;
            }
            Next => {
                if self.input.next_page() {
                    self.selected = 0;
                }
            }
            Prev => {
                if self.input.prev_page() {
                    self.selected = 0;
                }
            }
            Forward => {
                if self.selected + 1 < count {
                    self.selected += 1;
                } else if self.input.next_page() {
                    self.selected = 0;
                }
            }
            Back => {
                if self.selected > 0 {
                    self.selected -= 1;
                } else if self.input.prev_page() {
                    self.selected = self.input.candidates().len().saturating_sub(1);
                }
            }
            Choose(index) => {
                let (word, phrase) = self.input.select_with(index, extra)?;
                if let Some(phrase) = phrase {
                    self.parts.push(phrase);
                    if !self.pending() {
                        let phrase = Phrase {
                            text: self.parts.iter().map(|p| p.text.as_str()).collect(),
                            pinyin: self
                                .parts
                                .iter()
                                .map(|p| p.pinyin.as_str())
                                .collect::<Vec<_>>()
                                .join(" "),
                        };
                        if phrase.valid() {
                            self.completed = Some(Selection {
                                phrase,
                                assembled: self.parts.len() > 1,
                            });
                        }
                        self.parts.clear();
                    }
                } else {
                    self.parts.clear();
                }
                self.selected = 0;
                return Some(word);
            }
            Accept => {
                if count == 0 {
                    return self.apply_with(Raw, extra);
                }
                return self.apply_with(Choose(self.selected), extra);
            }
            Punctuation(ch) => {
                let mut text = String::new();
                if self.pending() {
                    text = self.apply_with(Accept, extra).unwrap_or_default();
                    // A partial candidate may still leave letters to convert.
                    while self.pending() {
                        let before = self.input.spelling().len();
                        text.push_str(&self.apply_with(Accept, extra).unwrap_or_default());
                        if self.input.spelling().len() >= before {
                            text.push_str(&self.input.take_raw());
                            break;
                        }
                    }
                }
                text.push(ch);
                return Some(text);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{Action::*, *};

    fn type_letters(letters: &str) -> Session {
        let mut session = Session::default();
        for ch in letters.chars() {
            assert!(session.apply(Type(ch)).is_none());
        }
        session
    }

    #[test]
    fn scrolls_across_pages_and_chooses_local_number() {
        let mut s = type_letters("shi");
        let word = s.input.candidates()[4].clone();
        s.apply(Next);
        assert_eq!(s.input.page(), 1);
        s.apply(Back);
        assert_eq!(s.selected, 4);
        assert_eq!(s.apply(Accept), Some(word));
        assert!(!s.pending());
        assert_eq!(s.selected, 0);
    }

    #[test]
    fn page_sizes_cover_each_candidate_once_and_respect_the_last_page() {
        let original = type_letters("shi");
        assert_eq!(original.input.page_size(), 5);
        let total = original.input.choices.len();
        for size in MIN_PAGE_SIZE..=MAX_PAGE_SIZE {
            let mut s = original.clone();
            s.set_page_size(size);
            assert_eq!(s.input.page_count(), total.div_ceil(size));
            for (page, chunk) in original.input.choices.chunks(size).enumerate() {
                assert_eq!(s.input.page(), page);
                assert_eq!(s.input.candidates().len(), chunk.len());
                assert!(
                    s.input
                        .candidates()
                        .iter()
                        .zip(chunk)
                        .all(|(text, choice)| text == &choice.text)
                );
                assert!(s.apply(Choose(chunk.len())).is_none());
                assert!(s.pending());
                s.apply(Next);
            }
            assert_eq!(s.input.page() + 1, s.input.page_count());
        }
    }

    #[test]
    fn page_size_changes_keep_the_highlight_and_numeric_choice_in_sync() {
        let mut s = Session::default();
        s.set_page_size(usize::MAX);
        assert_eq!(s.input.page_size(), 9);
        assert_eq!(s.input.page_count(), 0);
        for c in "shi".chars() {
            s.apply(Type(c));
        }
        s.apply(Singles);
        s.apply(Next);
        s.apply(Next);
        s.apply(Back);
        assert_eq!((s.input.page(), s.selected), (1, 8));
        let expected = s.input.candidates()[8].clone();
        let mut numeric = s.clone();
        assert_eq!(numeric.apply(Choose(8)), Some(expected.clone()));
        let choice = numeric.take_selection().unwrap();
        assert_eq!(choice.phrase.text, expected);
        s.set_page_size(0);
        assert_eq!(s.input.page_size(), 1);
        assert_eq!((s.input.page(), s.selected), (17, 0));
        s.set_page_size(4);
        s.set_page_size(4);
        assert_eq!((s.input.page(), s.selected), (4, 1));
        assert_eq!(s.apply(Accept), Some(expected));
        assert_eq!(s.take_selection(), Some(choice));
        assert_eq!(s.input.page_size(), 4);
    }

    #[test]
    fn punctuation_and_cancel_do_not_duplicate_commits() {
        let mut s = type_letters("nihao");
        assert_eq!(s.apply(Punctuation('，')).as_deref(), Some("你好，"));
        assert_eq!(s.apply(Punctuation('。')).as_deref(), Some("。"));
        s.apply(Type('a'));
        assert_eq!(s.apply(Cancel), None);
        assert!(!s.pending());
    }
}
