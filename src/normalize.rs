//! Нормализация текста: числа, даты, единицы, деньги, проценты, сокращения.
//! Порт `normalizer*.cpp`, `lexicon.cpp`, `agreement.cpp` (без морфологического словаря слов).

use crate::agreement::{self, NumberContext, NumeralReading};
use crate::lexicon::{lookup_key, AbbrCondition, Lexicon, NounReading, OrdinalUse, PartOfSpeech, Unit, WordForm};
use crate::latin::{self, WordReader};
use crate::numerals::{self, Case, Gender};

pub struct TextNormalizer {
    lexicon: Lexicon,
    words: WordReader,
}

impl TextNormalizer {
    pub fn load(dir: &std::path::Path) -> Self {
        Self {
            lexicon: Lexicon::load(dir),
            words: WordReader::load(dir),
        }
    }

    pub fn normalize(&self, text: &str) -> Vec<String> {
        normalize_text(text, &self.lexicon, &self.words)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Word,
    Mark,
    Clause,
    End,
}

#[derive(Debug, Clone)]
pub struct Piece {
    pub text: String,
    pub kind: Kind,
    pub space: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenType {
    Word,
    Number,
    Symbol,
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokenType,
    text: String,
    lower: String,
    space: bool,
    line_start: bool,
}

fn is_space(ch: char) -> bool {
    ch == ' '
        || ('\t'..='\r').contains(&ch)
        || ch == '\u{a0}'
        || ('\u{2000}'..='\u{200b}').contains(&ch)
        || ch == '\u{202f}'
        || ch == '\u{205f}'
        || ch == '\u{3000}'
        || ch == '\u{feff}'
}

fn to_lower(ch: char) -> char {
    if ('А'..='Я').contains(&ch) {
        char::from_u32(ch as u32 + ('а' as u32 - 'А' as u32)).unwrap_or(ch)
    } else if ch.is_ascii_uppercase() {
        ch.to_ascii_lowercase()
    } else if ch == 'Ё' {
        'ё'
    } else {
        ch
    }
}

fn is_cyrillic_vowel(ch: char) -> bool {
    "аеёиоуыэюяАЕЁИОУЫЭЮЯ".contains(ch)
}

pub fn is_latin_diacritic(ch: char) -> bool {
    ('\u{c0}'..='\u{24f}').contains(&ch) && ch != '\u{d7}' && ch != '\u{f7}'
}

fn is_latin_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic() || is_latin_diacritic(ch)
}

fn is_combining_mark(ch: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&ch)
}

fn is_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ('А'..='я').contains(&ch) || ch == 'ё' || ch == 'Ё'
}

fn is_word_at(chars: &[char], pos: usize) -> bool {
    let ch = match chars.get(pos) {
        Some(&c) => c,
        None => return false,
    };
    if ch == '+' {
        return chars.get(pos + 1).map(|&n| is_cyrillic_vowel(n)).unwrap_or(false);
    }
    is_letter(ch) || is_latin_diacritic(ch)
}

const LATIN_LIST: &str = "aceopxykABCEHKMOPTXY";
const RUSSIAN_LIST: &str = "асеорхукавсенкмортху";

/// Русские буквы вместо латинских двойников: «cвeт» -> «свет».
pub fn russian_letters(word: &str, always: bool) -> String {
    let mut look_alike = always;
    for ch in word.chars() {
        if ('А'..='я').contains(&ch) || ch == 'ё' || ch == 'Ё' {
            look_alike = true;
        }
    }
    for ch in word.chars() {
        if ch.is_ascii() && ch != '+' && !LATIN_LIST.contains(ch) {
            look_alike = false;
        }
    }
    let mut out = String::new();
    for ch in word.chars() {
        if ch.is_ascii() && ch != '+' {
            if look_alike {
                if let Some(i) = LATIN_LIST.find(ch) {
                    if let Some(r) = RUSSIAN_LIST.chars().nth(i) {
                        out.push(r);
                    }
                }
            }
            continue;
        }
        out.push(to_lower(ch));
    }
    out
}

fn tokenize(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut space = false;
    let mut line_start = true;
    let mut pos = 0usize;
    while pos < chars.len() {
        let ch = chars[pos];
        if is_space(ch) {
            space = true;
            line_start = line_start || ch == '\n';
            pos += 1;
            continue;
        }
        if ch == '\u{1b}' && chars.get(pos + 1) == Some(&'[') {
            pos += 2;
            while pos < chars.len() && !('@'..='~').contains(&chars[pos]) {
                pos += 1;
            }
            pos += 1;
            continue;
        }
        let space_before = space;
        let line_begin = line_start;
        space = false;
        line_start = false;
        let begin = pos;
        let mut kind = TokenType::Symbol;
        let mut lower = String::new();
        if ch.is_ascii_digit() {
            kind = TokenType::Number;
            while pos < chars.len() && chars[pos].is_ascii_digit() {
                pos += 1;
            }
        } else if is_word_at(&chars, pos) {
            kind = TokenType::Word;
            while pos < chars.len() {
                let c = chars[pos];
                if c == '\u{301}' {
                    // знак ударения встаёт перед своей гласной
                    let letters: Vec<char> = lower.chars().collect();
                    let vowel = letters.len().saturating_sub(1);
                    let is_vowel = letters.get(vowel).map(|&v| is_cyrillic_vowel(v)).unwrap_or(false);
                    if is_vowel {
                        let prefix: String = letters[..vowel].iter().collect();
                        let suffix: String = letters[vowel..].iter().collect();
                        lower = format!("{prefix}+{suffix}");
                        pos += 1;
                        continue;
                    }
                }
                if is_combining_mark(c) {
                    if lower.chars().last().map(is_latin_letter).unwrap_or(false) {
                        lower.push(c);
                    }
                    pos += 1;
                    continue;
                }
                if !is_word_at(&chars, pos) {
                    break;
                }
                lower.push(to_lower(c));
                pos += 1;
            }
        } else {
            pos += 1;
        }
        tokens.push(Token {
            kind,
            text: chars[begin..pos].iter().collect(),
            lower,
            space: space_before,
            line_start: line_begin,
        });
    }
    tokens
}

fn output_symbol(symbol: &str) -> &str {
    match symbol {
        "«" | "»" | "“" | "”" | "„" | "‟" => "\"",
        "—" | "–" | "‒" | "―" | "−" => "-",
        _ => symbol,
    }
}

fn value_of(digits: &str) -> u64 {
    let mut value = 0u64;
    for ch in digits.chars() {
        value = value * 10 + (ch as u8 - b'0') as u64;
    }
    value
}

fn read_digits(digits: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for ch in digits.chars() {
        parts.push(numerals::cardinal((ch as u8 - b'0') as u64, Case::Nominative, Gender::Masculine));
    }
    parts.join(" ")
}

fn read_group(digits: &str) -> String {
    if (digits.len() > 1 && digits.starts_with('0')) || digits.len() > 15 {
        return read_digits(digits);
    }
    numerals::cardinal(value_of(digits), Case::Nominative, Gender::Masculine)
}

fn any_case(gender: Gender, plurals: &[bool]) -> Vec<NounReading> {
    let mut out = Vec::new();
    for &plural in plurals {
        for case_index in 0..6 {
            out.push(NounReading { gender, plural, case: Case::from_index(case_index), animate: false });
        }
    }
    out
}

fn roman_value(text: &str) -> u64 {
    const DIGITS: &str = "IVXLCDM";
    const VALUES: [u64; 7] = [1, 5, 10, 50, 100, 500, 1000];
    if text.is_empty() || text.len() > 15 || !text.chars().all(|c| DIGITS.contains(c)) {
        return 0;
    }
    let bytes = text.as_bytes();
    let mut value: i64 = 0;
    for i in 0..bytes.len() {
        let cur = VALUES[DIGITS.find(bytes[i] as char).unwrap_or(0)] as i64;
        let next = if i + 1 < bytes.len() {
            VALUES[DIGITS.find(bytes[i + 1] as char).unwrap_or(0)] as i64
        } else {
            0
        };
        value = if cur < next { value - cur } else { value + cur };
    }
    if value <= 0 {
        return 0;
    }
    let value = value as u64;
    if to_roman(value) == text {
        value
    } else {
        0
    }
}

fn to_roman(mut value: u64) -> String {
    const LIST: [(&str, u64); 13] = [
        ("M", 1000), ("CM", 900), ("D", 500), ("CD", 400), ("C", 100), ("XC", 90), ("L", 50),
        ("XL", 40), ("X", 10), ("IX", 9), ("V", 5), ("IV", 4), ("I", 1),
    ];
    let mut out = String::new();
    for (symbol, amount) in LIST {
        while value >= amount {
            out.push_str(symbol);
            value -= amount;
        }
    }
    out
}

fn pick_reading(readings: &[NounReading], governed: &[Case]) -> Option<NounReading> {
    let mut order: Vec<Case> = governed.to_vec();
    order.extend_from_slice(&[
        Case::Nominative,
        Case::Accusative,
        Case::Genitive,
        Case::Dative,
        Case::Prepositional,
        Case::Instrumental,
    ]);
    for case in order {
        for gender in [Gender::Masculine, Gender::Feminine, Gender::Neuter] {
            for r in readings {
                if r.case == case && r.gender == gender {
                    return Some(*r);
                }
            }
        }
    }
    None
}

struct Words {
    text: String,
}

impl Words {
    fn new() -> Self {
        Self { text: String::new() }
    }
    fn add(&mut self, words: &str) {
        if words.is_empty() {
            return;
        }
        if !self.text.is_empty() {
            self.text.push(' ');
        }
        self.text.push_str(words);
    }
}

#[derive(Debug, Clone, Default)]
struct Amount {
    begin: usize,
    end: usize,
    sign: i32,
    digits: String,
    fraction: String,
    suffix: String,
    compound: String,
    units: Vec<Unit>,
    year_abbreviation: bool,
    year_plural: bool,
}

#[derive(Debug, Clone)]
struct NounContext {
    readings: Vec<NounReading>,
    ordinal_use: OrdinalUse,
    noun: Option<usize>,
    position: usize,
    month: isize,
    month_abbreviation: bool,
    adjective: bool,
    known: bool,
    day_part: bool,
    plural_only: bool,
}

impl Default for NounContext {
    fn default() -> Self {
        Self {
            readings: Vec::new(),
            ordinal_use: OrdinalUse::None,
            noun: None,
            position: 0,
            month: -1,
            month_abbreviation: false,
            adjective: false,
            known: false,
            day_part: false,
            plural_only: false,
        }
    }
}

impl From<NounContext> for NumberContext {
    fn from(c: NounContext) -> Self {
        NumberContext {
            governed: Vec::new(),
            governed_weak: false,
            noun: c.readings,
            noun_guessed: c.noun.is_none() && !c.known,
            ordinal_use: c.ordinal_use,
            suffix: String::new(),
        }
    }
}

const MONTHS: [&str; 12] = [
    "янв+аря", "февр+аля", "м+арта", "апр+еля", "м+ая", "и+юня", "и+юля", "+августа", "сентябр+я",
    "октябр+я", "ноябр+я", "декабр+я",
];
const MONTH_ABBR: [&[&str]; 12] = [
    &["янв"], &["фев", "февр"], &["мар"], &["апр"], &[], &["июн"], &["июл"], &["авг"], &["сен", "сент"],
    &["окт"], &["ноя", "нояб"], &["дек"],
];
const MAX_NUMERAL_DIGITS: usize = 15;
const MAX_ROMAN_AFTER_NAME: u64 = 30;

struct Normalization<'a> {
    lexicon: &'a Lexicon,
    words: &'a WordReader,
    tokens: Vec<Token>,
    pieces: Vec<Piece>,
    governed: std::cell::RefCell<std::collections::HashMap<usize, Vec<Case>>>,
    word_governed: std::cell::RefCell<std::collections::HashMap<usize, Vec<Case>>>,
    lower_cyrillic: bool,
    counted_gender: Option<Gender>,
}

mod dates;
mod helpers;
mod numbers;
mod words;

use helpers::*;
pub use words::{normalize_text, normalize_to_string};
