//! Syllable inventory (design.md C-01) and the initial of each syllable.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::Initial;

/// Standard toneless Hanyu Pinyin syllables (GB/T 16159) plus `er`. `ü` is written `v` after
/// l and n, and `u` after j, q, x and y. `ê`, `m`, `n`, `ng`, `hm` and `hng` are excluded.
const TABLE: &[&str] = &[
    "a", "ai", "an", "ang", "ao", "e", "ei", "en", "eng", "er", "o", "ou", "ba", "bai", "ban",
    "bang", "bao", "bei", "ben", "beng", "bi", "bian", "biao", "bie", "bin", "bing", "bo", "bu",
    "pa", "pai", "pan", "pang", "pao", "pei", "pen", "peng", "pi", "pian", "piao", "pie", "pin",
    "ping", "po", "pou", "pu", "ma", "mai", "man", "mang", "mao", "me", "mei", "men", "meng", "mi",
    "mian", "miao", "mie", "min", "ming", "miu", "mo", "mou", "mu", "fa", "fan", "fang", "fei",
    "fen", "feng", "fo", "fou", "fu", "da", "dai", "dan", "dang", "dao", "de", "dei", "den",
    "deng", "di", "dian", "diao", "die", "ding", "diu", "dong", "dou", "du", "duan", "dui", "dun",
    "duo", "ta", "tai", "tan", "tang", "tao", "te", "teng", "ti", "tian", "tiao", "tie", "ting",
    "tong", "tou", "tu", "tuan", "tui", "tun", "tuo", "na", "nai", "nan", "nang", "nao", "ne",
    "nei", "nen", "neng", "ni", "nian", "niang", "niao", "nie", "nin", "ning", "niu", "nong",
    "nou", "nu", "nuan", "nuo", "nv", "nve", "la", "lai", "lan", "lang", "lao", "le", "lei",
    "leng", "li", "lia", "lian", "liang", "liao", "lie", "lin", "ling", "liu", "lo", "long", "lou",
    "lu", "luan", "lun", "luo", "lv", "lve", "ga", "gai", "gan", "gang", "gao", "ge", "gei", "gen",
    "geng", "gong", "gou", "gu", "gua", "guai", "guan", "guang", "gui", "gun", "guo", "ka", "kai",
    "kan", "kang", "kao", "ke", "ken", "keng", "kong", "kou", "ku", "kua", "kuai", "kuan", "kuang",
    "kui", "kun", "kuo", "ha", "hai", "han", "hang", "hao", "he", "hei", "hen", "heng", "hong",
    "hou", "hu", "hua", "huai", "huan", "huang", "hui", "hun", "huo", "ji", "jia", "jian", "jiang",
    "jiao", "jie", "jin", "jing", "jiong", "jiu", "ju", "juan", "jue", "jun", "qi", "qia", "qian",
    "qiang", "qiao", "qie", "qin", "qing", "qiong", "qiu", "qu", "quan", "que", "qun", "xi", "xia",
    "xian", "xiang", "xiao", "xie", "xin", "xing", "xiong", "xiu", "xu", "xuan", "xue", "xun",
    "zha", "zhai", "zhan", "zhang", "zhao", "zhe", "zhei", "zhen", "zheng", "zhi", "zhong", "zhou",
    "zhu", "zhua", "zhuai", "zhuan", "zhuang", "zhui", "zhun", "zhuo", "cha", "chai", "chan",
    "chang", "chao", "che", "chen", "cheng", "chi", "chong", "chou", "chu", "chua", "chuai",
    "chuan", "chuang", "chui", "chun", "chuo", "sha", "shai", "shan", "shang", "shao", "she",
    "shei", "shen", "sheng", "shi", "shou", "shu", "shua", "shuai", "shuan", "shuang", "shui",
    "shun", "shuo", "ran", "rang", "rao", "re", "ren", "reng", "ri", "rong", "rou", "ru", "ruan",
    "rui", "run", "ruo", "za", "zai", "zan", "zang", "zao", "ze", "zei", "zen", "zeng", "zi",
    "zong", "zou", "zu", "zuan", "zui", "zun", "zuo", "ca", "cai", "can", "cang", "cao", "ce",
    "cen", "ceng", "ci", "cong", "cou", "cu", "cuan", "cui", "cun", "cuo", "sa", "sai", "san",
    "sang", "sao", "se", "sen", "seng", "si", "song", "sou", "su", "suan", "sui", "sun", "suo",
    "ya", "yan", "yang", "yao", "ye", "yi", "yin", "ying", "yo", "yong", "you", "yu", "yuan",
    "yue", "yun", "wa", "wai", "wan", "wang", "wei", "wen", "weng", "wo", "wu",
];

const N: usize = TABLE.len();

/// Dense index of every syllable, for `Syllable::all()`.
static ALL: [Syllable; N] = make_all();

const fn make_all() -> [Syllable; N] {
    let mut a = [Syllable(0); N];
    let mut i = 0;
    while i < N {
        a[i] = Syllable(i as u16);
        i += 1;
    }
    a
}

fn spelling_index() -> &'static HashMap<&'static str, u16> {
    static IDX: OnceLock<HashMap<&'static str, u16>> = OnceLock::new();
    IDX.get_or_init(|| {
        TABLE
            .iter()
            .enumerate()
            .map(|(i, s)| (*s, i as u16))
            .collect()
    })
}

/// A toneless pinyin syllable (opaque, Copy, Eq, Ord, Hash).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Syllable(u16);

impl Syllable {
    /// Canonical toneless spelling; `lue` and `nue` are accepted as `lve` and `nve`.
    pub fn parse(s: &str) -> Option<Syllable> {
        let canonical = match s {
            "lue" => "lve",
            "nue" => "nve",
            other => other,
        };
        spelling_index().get(canonical).map(|i| Syllable(*i))
    }

    pub fn as_str(self) -> &'static str {
        TABLE[self.0 as usize]
    }

    pub fn initial(self) -> Initial {
        initial_of(self.as_str())
    }

    pub fn all() -> &'static [Syllable] {
        &ALL
    }

    /// Dense index in `0..Syllable::all().len()`. Used by the compiled lexicon format.
    pub fn index(self) -> u16 {
        self.0
    }

    /// Inverse of [`Syllable::index`]; `None` when out of range.
    pub fn from_index(i: u16) -> Option<Syllable> {
        if (i as usize) < N {
            Some(Syllable(i))
        } else {
            None
        }
    }
}

/// The initial of a canonical spelling (C-01): `zh`, `ch`, `sh`, a single consonant, `y`, `w`, or `Zero`.
pub fn initial_of(s: &str) -> Initial {
    for (prefix, ini) in [
        ("zh", Initial::Zh),
        ("ch", Initial::Ch),
        ("sh", Initial::Sh),
    ] {
        if s.starts_with(prefix) {
            return ini;
        }
    }
    match s.as_bytes().first().copied() {
        Some(b'b') => Initial::B,
        Some(b'p') => Initial::P,
        Some(b'm') => Initial::M,
        Some(b'f') => Initial::F,
        Some(b'd') => Initial::D,
        Some(b't') => Initial::T,
        Some(b'n') => Initial::N,
        Some(b'l') => Initial::L,
        Some(b'g') => Initial::G,
        Some(b'k') => Initial::K,
        Some(b'h') => Initial::H,
        Some(b'j') => Initial::J,
        Some(b'q') => Initial::Q,
        Some(b'x') => Initial::X,
        Some(b'r') => Initial::R,
        Some(b'z') => Initial::Z,
        Some(b'c') => Initial::C,
        Some(b's') => Initial::S,
        Some(b'y') => Initial::Y,
        Some(b'w') => Initial::W,
        _ => Initial::Zero,
    }
}

/// Spellings of the initials usable in abbreviation (C-02): one letter from `bpmfdtnlgkhjqxrzcsyw`,
/// or `zh`, `ch`, `sh`.
pub fn initial_spelling(span: &str) -> Option<Initial> {
    match span {
        "b" => Some(Initial::B),
        "p" => Some(Initial::P),
        "m" => Some(Initial::M),
        "f" => Some(Initial::F),
        "d" => Some(Initial::D),
        "t" => Some(Initial::T),
        "n" => Some(Initial::N),
        "l" => Some(Initial::L),
        "g" => Some(Initial::G),
        "k" => Some(Initial::K),
        "h" => Some(Initial::H),
        "j" => Some(Initial::J),
        "q" => Some(Initial::Q),
        "x" => Some(Initial::X),
        "r" => Some(Initial::R),
        "z" => Some(Initial::Z),
        "c" => Some(Initial::C),
        "s" => Some(Initial::S),
        "y" => Some(Initial::Y),
        "w" => Some(Initial::W),
        "zh" => Some(Initial::Zh),
        "ch" => Some(Initial::Ch),
        "sh" => Some(Initial::Sh),
        _ => None,
    }
}

/// Every syllable whose spelling starts with `prefix`.
pub fn syllables_with_prefix(prefix: &str) -> Vec<Syllable> {
    TABLE
        .iter()
        .enumerate()
        .filter(|(_, s)| s.starts_with(prefix))
        .map(|(i, _)| Syllable(i as u16))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_canonical_spellings_and_v_aliases() {
        assert!(Syllable::parse("ni").is_some());
        assert_eq!(Syllable::parse("lue"), Syllable::parse("lve"));
        assert_eq!(Syllable::parse("nue"), Syllable::parse("nve"));
        assert!(Syllable::parse("ng").is_none());
        assert!(Syllable::parse("hm").is_none());
        assert!(Syllable::parse("").is_none());
    }

    #[test]
    fn every_inventory_syllable_round_trips_through_its_spelling_and_index() {
        for &s in Syllable::all() {
            assert_eq!(Syllable::parse(s.as_str()), Some(s));
            assert_eq!(Syllable::from_index(s.index()), Some(s));
        }
        assert_eq!(Syllable::from_index(Syllable::all().len() as u16), None);
    }

    #[test]
    fn initial_of_follows_the_c01_rules() {
        assert_eq!(initial_of("zhi"), Initial::Zh);
        assert_eq!(initial_of("chi"), Initial::Ch);
        assert_eq!(initial_of("shi"), Initial::Sh);
        assert_eq!(initial_of("ba"), Initial::B);
        assert_eq!(initial_of("yi"), Initial::Y);
        assert_eq!(initial_of("wu"), Initial::W);
        assert_eq!(initial_of("a"), Initial::Zero);
        assert_eq!(initial_of("er"), Initial::Zero);
    }

    #[test]
    fn initial_spelling_accepts_one_letter_and_zh_ch_sh_only() {
        assert_eq!(initial_spelling("b"), Some(Initial::B));
        assert_eq!(initial_spelling("w"), Some(Initial::W));
        assert_eq!(initial_spelling("zh"), Some(Initial::Zh));
        assert_eq!(initial_spelling("sh"), Some(Initial::Sh));
        assert_eq!(initial_spelling("ng"), None);
        assert_eq!(initial_spelling(""), None);
    }

    #[test]
    fn syllables_with_prefix_lists_only_matching_spellings() {
        let zh = syllables_with_prefix("zh");
        assert!(zh.contains(&Syllable::parse("zhi").unwrap()));
        assert!(zh.iter().all(|s| s.as_str().starts_with("zh")));
        assert!(syllables_with_prefix("qqq").is_empty());
    }
}
