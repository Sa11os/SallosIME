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
