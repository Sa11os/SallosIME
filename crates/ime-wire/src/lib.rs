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
