/// One numeric key per visible candidate.
pub const MIN_PAGE_SIZE: usize = 1;
pub const DEFAULT_PAGE_SIZE: usize = 5;
pub const MAX_PAGE_SIZE: usize = 9;
pub const CANDIDATE_FONT_SIZES: [u8; 4] = [14, 17, 20, 23];
pub const DEFAULT_CANDIDATE_FONT_SIZE: u8 = 17;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Action {
    Type(char),
    Erase,
    Cancel,
    Raw,
    Singles,
    Choose(usize),
    Accept,
    Next,
    Prev,
    Forward,
    Back,
    Punctuation(char),
}

// Base key, printable symbol, and the only character accepted by the service.
// TSF gives us a virtual key plus Shift. GPUI can already supply the symbol.
const PUNCTUATION: &[(char, char, char)] = &[
    (',', ',', '，'),
    ('.', '.', '。'),
    (';', ';', '；'),
    ('\\', '\\', '、'),
    ('[', '[', '【'),
    (']', ']', '】'),
    ('1', '!', '！'),
    ('9', '(', '（'),
    ('0', ')', '）'),
    (';', ':', '：'),
    ('/', '?', '？'),
    (',', '<', '《'),
    ('.', '>', '》'),
];

impl Action {
    pub fn punctuation_for(key: char, shift: bool) -> Option<Self> {
        PUNCTUATION.iter().find_map(|&(base, symbol, output)| {
            let matches = if shift {
                base != symbol && (key == base || key == symbol)
            } else {
                key == symbol
            };
            matches.then_some(Self::Punctuation(output))
        })
    }

    pub fn supported_punctuation(c: char) -> bool {
        PUNCTUATION.iter().any(|&(_, _, output)| output == c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punctuation_keys_and_printable_symbols_agree() {
        for &(base, symbol, output) in PUNCTUATION {
            let expected = Some(Action::Punctuation(output));
            assert_eq!(Action::punctuation_for(base, base != symbol), expected);
            assert_eq!(Action::punctuation_for(symbol, false), expected);
            assert!(Action::supported_punctuation(output));
        }
        for key in ['1', '9', '0', '/', 'a', '\''] {
            assert_eq!(Action::punctuation_for(key, false), None);
            assert!(!Action::supported_punctuation(key));
        }
        assert_eq!(Action::punctuation_for('[', true), None);
    }
}
