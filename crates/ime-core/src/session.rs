//! A host-independent candidate cursor. A commit is returned to the caller only once.
use crate::Composition;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Type(char),
    Erase,
    Cancel,
    Raw,
    Choose(usize),
    Accept,
    Next,
    Prev,
    Forward,
    Back,
    Punctuation(char),
}

#[derive(Default, Clone)]
pub struct Session {
    pub input: Composition,
    pub selected: usize,
}

impl Session {
    pub fn pending(&self) -> bool {
        !self.input.spelling().is_empty()
    }

    pub fn apply(&mut self, action: Action) -> Option<String> {
        use Action::*;
        let count = self.input.candidates().len();
        match action {
            Type(c) => {
                if self.input.push(c) {
                    self.selected = 0;
                }
            }
            Erase => {
                self.input.backspace();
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
                let word = self.input.select(index)?;
                self.selected = 0;
                return Some(word);
            }
            Accept => {
                if count == 0 {
                    return self.apply(Raw);
                }
                return self.apply(Choose(self.selected));
            }
            Punctuation(ch) => {
                let mut text = String::new();
                if self.pending() {
                    text = self.apply(Accept).unwrap_or_default();
                    // A partial candidate may still leave letters to convert.
                    while self.pending() {
                        let before = self.input.spelling().len();
                        text.push_str(&self.apply(Accept).unwrap_or_default());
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
    fn punctuation_and_cancel_do_not_duplicate_commits() {
        let mut s = type_letters("nihao");
        assert_eq!(s.apply(Punctuation('，')).as_deref(), Some("你好，"));
        assert_eq!(s.apply(Punctuation('。')).as_deref(), Some("。"));
        s.apply(Type('a'));
        assert_eq!(s.apply(Cancel), None);
        assert!(!s.pending());
    }
}
