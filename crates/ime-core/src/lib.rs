//! A small offline full-pinyin table for exercising the composition lifecycle.
//! The host owns committed text. This crate only retains pending input.

const MAX_LETTERS: usize = 24;

#[derive(Default)]
pub struct Composition {
    spelling: String,
}

impl Composition {
    pub fn spelling(&self) -> &str {
        &self.spelling
    }

    pub fn push(&mut self, letter: char) -> bool {
        if !letter.is_ascii_alphabetic() || self.spelling.len() == MAX_LETTERS {
            return false;
        }
        self.spelling.push(letter.to_ascii_lowercase());
        true
    }

    pub fn backspace(&mut self) -> bool {
        self.spelling.pop().is_some()
    }

    pub fn clear(&mut self) {
        self.spelling.clear();
    }

    pub fn take_raw(&mut self) -> String {
        std::mem::take(&mut self.spelling)
    }

    pub fn candidates(&self) -> &'static [&'static str] {
        match self.spelling() {
            "ni" => &["你", "呢", "泥", "拟", "逆"],
            "hao" => &["好", "号", "浩", "毫", "豪"],
            "nihao" => &["你好", "拟好"],
            "shi" => &["是", "时", "事", "诗", "市"],
            "jie" => &["界", "接", "节", "解", "街"],
            "shijie" => &["世界", "时节", "视界", "师姐"],
            "zhong" => &["中", "种", "重", "钟"],
            "wen" => &["文", "问", "闻", "温"],
            "zhongwen" => &["中文", "重温"],
            "pinyin" => &["拼音"],
            "shurufa" => &["输入法"],
            "sallos" => &["Sallos", "Sallos的输入法"],
            _ => &[],
        }
    }

    /// Select by zero-based index. An out-of-range key leaves the input intact.
    pub fn select(&mut self, index: usize) -> Option<&'static str> {
        let word = *self.candidates().get(index)?;
        self.clear();
        Some(word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_letters(text: &str) -> Composition {
        let mut input = Composition::default();
        for letter in text.chars() {
            assert!(input.push(letter));
        }
        input
    }

    #[test]
    fn selection_commits_once_and_resets() {
        let mut input = type_letters("NiHao");
        assert_eq!(input.spelling(), "nihao");
        assert_eq!(input.select(0), Some("你好"));
        assert_eq!(input.select(0), None);
        assert!(input.spelling().is_empty());
    }

    #[test]
    fn invalid_selection_and_backspace_preserve_the_remaining_spelling() {
        let mut input = type_letters("shijiex");
        assert!(input.candidates().is_empty());
        assert!(input.backspace());
        assert_eq!(input.select(8), None);
        assert_eq!(input.select(2), Some("视界"));
        assert!(!input.backspace());
    }

    #[test]
    fn unknown_input_can_be_committed_or_cancelled() {
        let mut input = type_letters("rust");
        assert_eq!(input.select(0), None);
        assert_eq!(input.take_raw(), "rust");
        assert!(input.spelling().is_empty());
        input.push('x');
        input.clear();
        assert!(input.spelling().is_empty());
    }

    #[test]
    fn spelling_is_bounded_and_ascii_only() {
        let mut input = Composition::default();
        assert!(!input.push('中'));
        assert!(!input.push('1'));
        for _ in 0..MAX_LETTERS {
            assert!(input.push('a'));
        }
        assert!(!input.push('a'));
        assert!(input.backspace());
        assert!(input.push('b'));
    }
}
