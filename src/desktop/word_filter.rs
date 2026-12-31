//! Local display categories. Only explicit labels travel with the profile.
use sallos_ime_core::personal::Habit;
use sallos_ime_server::{
    profile::{MAX_WORDS, Profile},
    review::{Kind, memory_key},
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum WordFilter {
    #[default]
    All,
    Names,
    Phrases,
    Singles,
    Particles,
    Other,
    Noise,
    WithoutParticles,
}

impl WordFilter {
    pub const OPTIONS: [(Self, &'static str); 8] = [
        (Self::All, "全部"),
        (Self::Names, "人名"),
        (Self::Phrases, "词组"),
        (Self::Singles, "单字"),
        (Self::Particles, "单字虚词"),
        (Self::Other, "其他"),
        (Self::Noise, "疑似误记"),
        (Self::WithoutParticles, "隐藏虚词"),
    ];

    pub fn matches(self, info: WordInfo) -> bool {
        match self {
            Self::All => true,
            Self::Names => info.kind == Kind::Name,
            Self::Phrases => !info.single && info.kind == Kind::Phrase,
            Self::Singles => info.single,
            Self::Particles => info.particle,
            Self::WithoutParticles => !info.particle,
            Self::Other => info.label == Some(Kind::Other),
            Self::Noise => info.kind == Kind::Noise,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct WordInfo {
    pub label: Option<Kind>,
    kind: Kind,
    pub single: bool,
    particle: bool,
}

impl WordInfo {
    fn new(text: &str, label: Option<Kind>) -> Self {
        let single = text.chars().count() == 1;
        // Match the entire entry. Embedded characters in e.g. "目的" are irrelevant.
        const PARTICLES: &str = "的地得了着过和与及或而但却并且也就又都还才只便再更很最把被给对向从到在于为以由跟同因若如虽则之其所吗呢吧啊呀嘛啦哦哈哇呗么";
        let particle = single && PARTICLES.contains(text);
        let kind = label.unwrap_or_else(|| {
            if single {
                Kind::Other
            } else if likely_name(text) {
                Kind::Name
            } else {
                Kind::Phrase
            }
        });
        Self {
            label,
            kind,
            single,
            particle,
        }
    }

    pub fn caption(self) -> &'static str {
        match self.label {
            Some(Kind::Name) => "人名",
            Some(Kind::Noise) => Kind::Noise.label(),
            // Older labels do not distinguish single characters from phrases.
            _ if self.particle => "单字虚词",
            _ if self.single => "单字",
            Some(label) => label.label(),
            None if self.kind == Kind::Name => "疑似人名",
            None => "词组",
        }
    }
}

// A conservative hint for unlabelled records. Never infer a name merely from
// pinning, learning or assembling a word one character at a time.
fn likely_name(text: &str) -> bool {
    const SURNAMES: &str = "王李张刘陈杨黄赵吴周徐孙马朱胡郭何林高罗郑梁谢宋唐许韩冯邓曹彭曾肖萧田董袁潘于蒋蔡余杜叶程苏魏吕丁任沈姚卢姜崔钟谭陆汪范金石廖贾夏韦傅方白邹孟熊秦邱江尹薛闫阎段雷侯龙史陶黎贺顾毛郝龚邵万钱严赖覃武戴莫孔汤向易乔文安包赫";
    const COMPOUND: [&str; 12] = [
        "欧阳", "司马", "上官", "诸葛", "夏侯", "皇甫", "慕容", "尉迟", "司徒", "令狐", "公孙",
        "南宫",
    ];
    const ENDINGS: &str = "伟芳娜敏静丽强磊洋艳勇军杰娟涛超秀霞波斌宇浩凯婷佳俊鹏慧欣琳怡颖涵晨轩萱玥睿辰妍珊琪瑶璇雯昊毅航豪然彤铭泽清瑞博远宁梅华菲峰倩雪翔瑜曦明辉鑫平阳兰妤蕾彬楠骏悦三四五";
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let given = if let Some(rest) = COMPOUND.iter().find_map(|s| text.strip_prefix(s)) {
        rest
    } else if SURNAMES.contains(first) {
        chars.as_str()
    } else {
        return false;
    };
    // Prefer ordinary readings of common short expressions with ambiguous endings.
    if matches!(
        text,
        "周三" | "周四" | "周五" | "高三" | "高清" | "高峰" | "安静" | "安宁" | "文明"
    ) {
        return false;
    }
    (1..=2).contains(&given.chars().count()) && given.ends_with(|c| ENDINGS.contains(c))
}

pub(super) fn word_query(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .replace([' ', '\'', '’'], "")
        .replace('ü', "v")
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum SourceFilter {
    #[default]
    All,
    Assembled,
    Pinned,
}

impl SourceFilter {
    fn matches(self, habit: &Habit) -> bool {
        match self {
            Self::All => true,
            Self::Assembled => habit.assembled,
            Self::Pinned => habit.pinned,
        }
    }
}

pub(super) struct MemoryRow {
    pub index: usize,
    pub search: String,
    pub info: WordInfo,
}

pub(super) struct FrequentRow {
    pub text: String,
    pub count: u32,
    pub info: WordInfo,
}

#[derive(Default)]
pub(super) struct Lists {
    pub words: Vec<MemoryRow>,
    pub frequent: Vec<FrequentRow>,
}

impl Lists {
    // Build once on the desktop worker. Filtering during paint needs no key
    // formatting, label lookups or repeated Unicode scans.
    pub fn new(profile: &Profile) -> Self {
        let mut words: Vec<_> = profile
            .words
            .iter()
            .enumerate()
            .map(|(index, habit)| {
                let p = &habit.phrase;
                MemoryRow {
                    index,
                    search: format!(
                        "{}\0{}\0{}",
                        p.text,
                        p.pinyin.replace(' ', ""),
                        p.initials()
                    ),
                    info: WordInfo::new(&p.text, profile.labels.get(&memory_key(p)).copied()),
                }
            })
            .collect();
        words.sort_by_key(|row| {
            let w = &profile.words[row.index];
            std::cmp::Reverse((w.pinned, w.assembled, w.uses, w.last))
        });
        let frequent = profile
            .stats
            .top(MAX_WORDS)
            .into_iter()
            .map(|(text, count)| FrequentRow {
                text: text.to_owned(),
                count,
                info: WordInfo::new(text, profile.labels.get(text).copied()),
            })
            .collect();
        Self { words, frequent }
    }

    pub fn memory<'a>(
        &'a self,
        profile: &'a Profile,
        query: &'a str,
        filter: WordFilter,
        source: SourceFilter,
    ) -> impl Iterator<Item = (&'a Habit, WordInfo)> + Clone {
        self.words.iter().filter_map(move |row| {
            let habit = profile.words.get(row.index)?;
            (filter.matches(row.info)
                && source.matches(habit)
                && (query.is_empty() || row.search.contains(query)))
            .then_some((habit, row.info))
        })
    }

    pub fn top(&self, filter: WordFilter) -> impl Iterator<Item = &FrequentRow> {
        self.frequent
            .iter()
            .filter(move |row| filter.matches(row.info))
            .take(30)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sallos_ime_core::personal::Phrase;
    use sallos_ime_server::{
        profile::{Change, Data},
        review::{Record, Revision},
    };

    #[test]
    fn word_filter_distinguishes_single_characters_and_function_words() {
        use WordFilter::*;
        for text in ["的", "和", "地", "得", "了", "而", "与"] {
            let info = WordInfo::new(text, None);
            assert!(Singles.matches(info) && Particles.matches(info));
            assert!(!Phrases.matches(info) && !WithoutParticles.matches(info));
        }
        for label in [Kind::Phrase, Kind::Other] {
            let saved = WordInfo::new("的", Some(label));
            assert!(saved.label == Some(label) && !Phrases.matches(saved));
            assert_eq!(saved.caption(), "单字虚词");
        }
        for text in ["甲", "𠀀"] {
            let info = WordInfo::new(text, None);
            assert!(Singles.matches(info) && WithoutParticles.matches(info));
            assert!(!Particles.matches(info) && !Phrases.matches(info));
        }
        for text in ["星的轨迹", "甲和乙", "周三", "安静", "高清", "星轨"] {
            let info = WordInfo::new(text, None);
            assert!(Phrases.matches(info) && WithoutParticles.matches(info));
            assert!(!Singles.matches(info) && !Particles.matches(info));
        }
    }

    #[test]
    fn word_filter_names_are_hints_until_a_label_is_saved() {
        use WordFilter::*;
        for text in ["赫竟萱", "欧阳星萱", "林萱"] {
            let info = WordInfo::new(text, None);
            assert!(Names.matches(info) && !Phrases.matches(info));
            assert!(info.label.is_none());
            let corrected = WordInfo::new(text, Some(Kind::Phrase));
            assert!(Phrases.matches(corrected) && !Names.matches(corrected));
        }
        for (kind, filter) in [
            (Kind::Name, Names),
            (Kind::Noise, Noise),
            (Kind::Other, Other),
        ] {
            let info = WordInfo::new("星轨", Some(kind));
            assert!(filter.matches(info) && !Phrases.matches(info));
        }
    }

    #[test]
    fn word_filter_combines_search_and_source_without_merging_readings() {
        use WordFilter::*;
        let mut data = Data::default();
        let first = Phrase::manual("星行", "xing xing").unwrap();
        let second = Phrase::manual("星行", "xing hang").unwrap();
        for p in [&first, &second] {
            data = data.changed(Change::Pin(p.clone(), true)).unwrap();
        }
        data.profile.words[1].assembled = true;
        data.profile.stats.frequent.insert(first.text.clone(), 1);
        let edit = Revision {
            record: Record::Memory(first),
            before: None,
            after: Kind::Name,
        };
        let updated = data.changed(Change::Classify(vec![edit])).unwrap();
        assert!(
            updated.profile.words == data.profile.words
                && updated.profile.stats == data.profile.stats
        );
        let p = &updated.profile;
        let lists = Lists::new(p);
        let count = |query: &str, kind, source| lists.memory(p, query, kind, source).count();
        assert_eq!(count("星", All, SourceFilter::Pinned), 2);
        assert_eq!(count("xx", Names, SourceFilter::Pinned), 1);
        assert_eq!(count("xh", Names, SourceFilter::All), 0);
        assert_eq!(count("", Names, SourceFilter::Assembled), 0);
        assert_eq!(
            count(&word_query("Xing’Hang"), Phrases, SourceFilter::Assembled),
            1
        );
        assert_eq!(lists.top(Names).count(), 0);
        assert_eq!(lists.top(Phrases).count(), 1);
    }

    #[test]
    fn word_filter_uses_full_ranking_before_limiting_frequent_rows() {
        let mut profile = Profile::default();
        for i in 0..35 {
            let ch = char::from_u32(0x4e00 + i).unwrap();
            profile.stats.frequent.insert(format!("星{ch}"), i + 10);
        }
        profile.stats.frequent.insert("的".into(), 2);
        profile.stats.frequent.insert("和".into(), 1);
        let lists = Lists::new(&profile);
        assert_eq!(lists.top(WordFilter::All).count(), 30);
        let counts: Vec<_> = lists.top(WordFilter::Particles).map(|r| r.count).collect();
        assert_eq!(counts, [2, 1]);
    }
}
