//! Чтение латинских слов и аббревиатур по-русски (порт `latin.cpp` + упрощённый `english.cpp`).

use std::collections::{HashMap, HashSet};
use std::path::Path;

const LATIN_LETTERS: [&str; 26] = [
    "эй", "би", "си", "ди", "и", "эф", "джи", "эйч", "ай", "джей", "кей", "эл", "эм", "эн", "оу", "пи", "кью", "ар",
    "эс", "ти", "ю", "ви", "дабл-ю", "икс", "уай", "зэд",
];

const CYRILLIC_LETTERS: [&str; 32] = [
    "а", "бэ", "вэ", "гэ", "дэ", "е", "жэ", "зэ", "и", "й", "ка", "эль", "эм", "эн", "о", "пэ", "эр", "эс", "тэ", "у",
    "эф", "ха", "цэ", "чэ", "ша", "ща", "", "ы", "", "э", "ю", "я",
];

const RULES: &[(&str, &str)] = &[
    ("tch", "ч"), ("sch", "ш"), ("igh", "ай"), ("ough", "оу"), ("sh", "ш"), ("ch", "ч"), ("zh", "ж"), ("kh", "х"),
    ("ph", "ф"), ("th", "т"), ("ck", "к"), ("qu", "кв"), ("wh", "у"), ("gh", "г"), ("ee", "и"), ("oo", "у"), ("ea", "и"),
    ("ou", "ау"), ("ai", "эй"), ("ay", "эй"), ("ey", "эй"), ("ei", "ай"), ("oy", "ой"), ("oi", "ой"), ("au", "о"),
    ("aw", "о"), ("ie", "и"), ("x", "кс"), ("j", "дж"), ("w", "у"), ("q", "к"), ("h", "х"), ("a", "а"), ("b", "б"),
    ("c", "к"), ("d", "д"), ("e", "е"), ("f", "ф"), ("g", "г"), ("i", "и"), ("k", "к"), ("l", "л"), ("m", "м"), ("n", "н"),
    ("o", "о"), ("p", "п"), ("r", "р"), ("s", "с"), ("t", "т"), ("u", "у"), ("v", "в"), ("z", "з"),
];

fn is_latin_vowel(ch: char) -> bool {
    matches!(ch, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

pub fn is_latin_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic() || (('\u{C0}'..='\u{24F}').contains(&ch) && ch != '\u{D7}' && ch != '\u{F7}')
}

pub fn is_latin_word(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| is_latin_letter(c) || c == '\'' || c == '-' || c == '’')
}

fn lower_ascii(ch: char) -> char {
    if ch.is_ascii_uppercase() {
        ch.to_ascii_lowercase()
    } else {
        ch.to_lowercase().next().unwrap_or(ch)
    }
}

/// Простые латинские буквы без диакритики (латиница-1, Extended-A — основные).
fn plain_latin(ch: char) -> Option<&'static str> {
    let c = ch as u32;
    if c < 0x80 {
        return None;
    }
    let table: [&str; 64] = [
        "a", "a", "a", "a", "a", "a", "ae", "c", "e", "e", "e", "e", "i", "i", "i", "i", "d", "n", "o", "o", "o", "o",
        "o", "", "o", "u", "u", "u", "u", "y", "th", "ss", "a", "a", "a", "a", "a", "a", "ae", "c", "e", "e", "e", "e",
        "i", "i", "i", "i", "d", "n", "o", "o", "o", "o", "o", "", "o", "u", "u", "u", "u", "y", "th", "y",
    ];
    if (0xC0..0x100).contains(&c) {
        return Some(table[(c - 0xC0) as usize]);
    }
    let lower = ch.to_lowercase().next().unwrap_or(ch) as u32;
    if (0x100..0x180).contains(&lower) {
        // упрощённо: большинство букв Extended-A — это базовая латинская буква
        let base = match lower {
            0x100..=0x105 => 'a',
            0x106..=0x10D => 'c',
            0x10E..=0x111 => 'd',
            0x112..=0x11B => 'e',
            0x11C..=0x123 => 'g',
            0x124..=0x127 => 'h',
            0x128..=0x131 => 'i',
            0x136..=0x138 => 'k',
            0x139..=0x142 => 'l',
            0x143..=0x14B => 'n',
            0x14C..=0x151 => 'o',
            0x152..=0x153 => return Some("oe"),
            0x154..=0x159 => 'r',
            0x15A..=0x161 => 's',
            0x162..=0x167 => 't',
            0x168..=0x173 => 'u',
            0x174..=0x175 => 'w',
            0x176..=0x178 => 'y',
            0x179..=0x17E => 'z',
            _ => return None,
        };
        return Some(match base {
            'a' => "a", 'c' => "c", 'd' => "d", 'e' => "e", 'g' => "g", 'h' => "h", 'i' => "i", 'k' => "k",
            'l' => "l", 'n' => "n", 'o' => "o", 'r' => "r", 's' => "s", 't' => "t", 'u' => "u", 'w' => "w",
            'y' => "y", 'z' => "z", _ => return None,
        });
    }
    None
}

pub fn plain_latin_word(word: &str) -> String {
    let mut out = String::new();
    for ch in word.chars() {
        if let Some(p) = plain_latin(ch) {
            let upper = ch.is_uppercase() || (('\u{C0}'..='\u{DE}').contains(&ch) && ch != '\u{D7}');
            if upper {
                out.push_str(&p.to_uppercase());
            } else {
                out.push_str(p);
            }
        } else if ('\u{300}'..='\u{36F}').contains(&ch) {
            // комбинируемый знак — пропускаем
        } else {
            out.push_str(&ch.to_lowercase().to_string());
        }
    }
    out
}

fn lower_key(word: &str) -> String {
    let plain = plain_latin_word(word);
    plain
        .chars()
        .map(|c| {
            if ('А'..='Я').contains(&c) || c == 'Ё' {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}

pub fn spell_latin(word: &str) -> String {
    let mut out = String::new();
    for ch in word.chars() {
        let c = lower_ascii(ch);
        if c.is_ascii_lowercase() {
            let idx = (c as u8 - b'a') as usize;
            if !out.is_empty() {
                out.push('-');
            }
            out.push_str(LATIN_LETTERS[idx]);
        }
    }
    out
}

pub fn spell_cyrillic(word: &str) -> String {
    let mut out = String::new();
    for ch in word.chars() {
        let c = ch.to_lowercase().next().unwrap_or(ch);
        let name = if c == 'ё' {
            "ё"
        } else if ('а'..='я').contains(&c) {
            CYRILLIC_LETTERS[(c as u32 - 'а' as u32) as usize]
        } else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(name);
    }
    out
}

pub fn transliterate(word: &str) -> String {
    let lower: String = word.chars().map(lower_ascii).collect();
    let bytes: Vec<char> = lower.chars().collect();
    let mut russian = String::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let letter = bytes[pos];
        if letter == 'y' {
            let consonant = pos == 0 || (pos + 1 < bytes.len() && is_latin_vowel(bytes[pos + 1]));
            russian.push_str(if consonant { "й" } else { "и" });
            pos += 1;
            continue;
        }
        if letter == 'c' && pos + 1 < bytes.len() && matches!(bytes[pos + 1], 'e' | 'i' | 'y') {
            russian.push('с');
            pos += 1;
            continue;
        }
        if letter == 'e'
            && pos + 1 == bytes.len()
            && bytes.len() > 3
            && !is_latin_vowel(bytes[pos - 1])
        {
            pos += 1;
            continue;
        }
        if letter == 'e' && (pos == 0 || (pos + 2 == bytes.len() && bytes[pos + 1] == 'r')) {
            russian.push('э');
            pos += 1;
            continue;
        }
        let mut matched = false;
        for (latin, rus) in RULES {
            let lc: Vec<char> = latin.chars().collect();
            if pos + lc.len() <= bytes.len() && bytes[pos..pos + lc.len()] == lc[..] {
                russian.push_str(rus);
                pos += lc.len();
                matched = true;
                break;
            }
        }
        if !matched {
            pos += 1;
        }
    }
    russian
}

// ---------------------------------------------------------------------------------------------
// Английский словарь (фонемы -> русские буквы)
// ---------------------------------------------------------------------------------------------

const PHONE_NAMES: [&str; 39] = [
    "AA", "AE", "AH", "AO", "AW", "AY", "EH", "ER", "EY", "IH", "IY", "OW", "OY", "UH", "UW", "B", "CH", "D", "DH",
    "F", "G", "HH", "JH", "K", "L", "M", "N", "NG", "P", "R", "S", "SH", "T", "TH", "V", "W", "Y", "Z", "ZH",
];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Sound {
    phone: usize, // индекс в PHONE_NAMES, 39 = NONE
    stress: i32,
    letter: usize,
}

const NONE_PHONE: usize = 39;

fn is_vowel_phone(p: usize) -> bool {
    p <= 14
}

fn is_consonant_phone(p: usize) -> bool {
    p != NONE_PHONE && !is_vowel_phone(p)
}

fn parse_phone(name: &str) -> Option<(usize, i32)> {
    let bytes = name.as_bytes();
    let mut stress = 0i32;
    let mut end = bytes.len();
    let mut marked = false;
    if let Some(&last) = bytes.last() {
        if (b'0'..=b'2').contains(&last) {
            stress = (last - b'0') as i32;
            end -= 1;
            marked = true;
        }
    }
    let core = &name[..end];
    let idx = PHONE_NAMES.iter().position(|&n| n == core)?;
    if is_vowel_phone(idx) == marked {
        Some((idx, stress))
    } else {
        None
    }
}

fn parse_chunks(word: &str, chunks: &str) -> Option<Vec<Sound>> {
    let mut sounds = Vec::new();
    let mut letter = 0usize;
    for chunk in chunks.split(' ') {
        if chunk != "_" {
            for part in chunk.split('.') {
                let (phone, stress) = parse_phone(part)?;
                if sounds.len() >= 128 {
                    return None;
                }
                sounds.push(Sound { phone, stress, letter });
            }
        }
        letter += 1;
    }
    if letter != word.len() {
        return None;
    }
    // одна основная ударная гласная
    let mut primary = sounds.len();
    for stress in [1, 2] {
        for (i, s) in sounds.iter().enumerate() {
            if is_vowel_phone(s.phone) && s.stress == stress && primary == sounds.len() {
                primary = i;
                break;
            }
        }
        if primary != sounds.len() {
            break;
        }
    }
    for (i, s) in sounds.iter_mut().enumerate() {
        if i == primary {
            s.stress = 1;
        } else if s.stress == 1 {
            s.stress = 2;
        }
    }
    Some(sounds)
}

fn is_vowel_letter(ch: char) -> bool {
    matches!(ch, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

fn vowel_spelling(sounds: &[Sound], k: usize, word: &[char], occupied: &[bool]) -> char {
    let letter = sounds[k].letter;
    if is_vowel_letter(word[letter]) {
        return word[letter];
    }
    let silent_vowel = |idx: usize| -> bool {
        idx < word.len() && is_vowel_letter(word[idx]) && !occupied[idx]
    };
    if letter > 0 && silent_vowel(letter - 1) {
        return word[letter - 1];
    }
    if silent_vowel(letter + 1) {
        return word[letter + 1];
    }
    if letter > 1
        && is_vowel_letter(word[letter - 1])
        && k > 1
        && is_consonant_phone(sounds[k - 1].phone)
        && sounds[k - 1].letter == letter - 1
        && is_consonant_phone(sounds[k - 2].phone)
    {
        return word[letter - 1];
    }
    word[letter]
}

fn reduced_vowel(ch: char) -> &'static str {
    match ch {
        'a' | 'u' => "а",
        'o' => "о",
        'e' => "э",
        'i' | 'y' => "и",
        _ => "",
    }
}

fn vowel_letters(sounds: &[Sound], k: usize, word: &[char], occupied: &[bool], russian_stressed: bool) -> &'static str {
    let sound = sounds[k];
    let letter = vowel_spelling(sounds, k, word, occupied);
    let prev = if k > 0 { sounds[k - 1].phone } else { NONE_PHONE };
    let next = if k + 1 < sounds.len() { sounds[k + 1].phone } else { NONE_PHONE };
    match sound.phone {
        0 => {
            // AA
            if letter == 'o' {
                "о"
            } else {
                "а"
            }
        }
        1 => {
            // AE
            if russian_stressed && sound.stress != 2 {
                "э"
            } else {
                "а"
            }
        }
        2 => {
            // AH
            if sound.stress != 0 {
                return "а";
            }
            if (prev == 31 || prev == 38) && next == 26 {
                // SH/ZH + N
                return "";
            }
            reduced_vowel(letter)
        }
        3 => "о", // AO
        4 => "ау",
        5 => "ай",
        6 => "э",
        7 => {
            // ER
            if sound.stress == 0 {
                return if letter == 'o' {
                    "ор"
                } else if letter == 'a' {
                    "ар"
                } else {
                    "эр"
                };
            }
            if letter == 'o' && prev == 35 {
                return "ор";
            }
            if is_consonant_phone(prev) && prev != 35 && prev != 36 {
                "ёр"
            } else {
                "эр"
            }
        }
        8 => "эй",
        9 | 10 => "и",
        11 => {
            // OW
            let start = if sound.letter > 0 { sound.letter - 1 } else { 0 };
            let end = (start + 4).min(word.len());
            let spelling: String = word[start..end].iter().collect();
            let spelled_ow = spelling.contains("ow");
            let written_diphthong = spelled_ow || spelling.contains("ou") || spelling.contains("oa");
            let plain_o = !russian_stressed && letter == 'o' && !spelled_ow;
            if !plain_o && (next == NONE_PHONE || is_vowel_phone(next) || written_diphthong) {
                "оу"
            } else {
                "о"
            }
        }
        12 => "ой",
        _ => "у", // UH, UW
    }
}

fn consonant_letters(sounds: &[Sound], k: usize) -> &'static str {
    let prev = if k > 0 { sounds[k - 1].phone } else { NONE_PHONE };
    let next = if k + 1 < sounds.len() { sounds[k + 1].phone } else { NONE_PHONE };
    match sounds[k].phone {
        15 => "б",
        16 => "ч",
        17 => "д",
        18 | 37 => "з",
        19 => "ф",
        20 => "г",
        21 => "х",
        22 => "дж",
        23 => "к",
        24 => "л",
        25 => "м",
        26 => "н",
        27 => {
            if next == 23 || next == 20 {
                "н"
            } else {
                "нг"
            }
        }
        28 => "п",
        29 => "р",
        30 | 33 => "с",
        31 => "ш",
        32 => "т",
        34 => "в",
        35 => {
            // W
            if is_consonant_phone(prev) || next == 14 || next == 13 || !is_vowel_phone(next) {
                "в"
            } else {
                "у"
            }
        }
        36 => "й",
        _ => "ж",
    }
}

fn iotated(letters: &str, after_consonant: bool, stressed: bool, prefix: &mut &'static str) -> &'static str {
    *prefix = if after_consonant { "ь" } else { "" };
    if letters.starts_with('а') {
        return "я";
    }
    if letters.starts_with('у') {
        return "ю";
    }
    if letters.starts_with('э') {
        return "е";
    }
    if letters.starts_with('о') && stressed {
        return "ё";
    }
    *prefix = if after_consonant { "ь" } else { "й" };
    match letters.chars().next() {
        Some('а') => "а",
        Some('у') => "у",
        Some('э') => "э",
        Some('о') => "о",
        Some('и') => "и",
        _ => "и",
    }
}

fn russian_from_sounds(sounds: &[Sound], word: &[char]) -> String {
    let mut occupied = vec![false; word.len()];
    for s in sounds {
        if s.letter < occupied.len() {
            occupied[s.letter] = true;
        }
    }
    let mut primary = sounds.len();
    let mut first = sounds.len();
    for (i, s) in sounds.iter().enumerate() {
        if !is_vowel_phone(s.phone) {
            continue;
        }
        if s.stress == 1 && primary == sounds.len() {
            primary = i;
        }
        if first == sounds.len() && !vowel_letters(sounds, i, word, &occupied, false).is_empty() {
            first = i;
        }
    }
    let stressed = if primary == sounds.len() { first } else { primary };
    let mut result = String::new();
    for (k, s) in sounds.iter().enumerate() {
        let phone = s.phone;
        let prev = if k > 0 { sounds[k - 1].phone } else { NONE_PHONE };
        if !is_vowel_phone(phone) {
            let iotation_follows = phone == 36 && k + 1 < sounds.len() && is_vowel_phone(sounds[k + 1].phone);
            if !iotation_follows {
                result.push_str(consonant_letters(sounds, k));
            }
            continue;
        }
        let letters = vowel_letters(sounds, k, word, &occupied, k == stressed);

        if letters.is_empty() {
            continue;
        }
        let before_previous = if k >= 2 { sounds[k - 2].phone } else { NONE_PHONE };
        let after_short_i = matches!(before_previous, 5 | 8 | 12); // AY, EY, OY
        let mut prefix: &'static str = "";
        let head: String = letters.chars().take(2).collect();
        let tail_start = letters.char_indices().nth(2).map(|(i, _)| i).unwrap_or(letters.len());
        let tail = &letters[tail_start..];
        let is_iot = (prev == 36 && !after_short_i) || (prev == 24 && phone == 14 && before_previous == 15);
        let first: &str = if is_iot {
            iotated(&head, prev == 36 && is_consonant_phone(before_previous), k == stressed, &mut prefix)
        } else {
            &head
        };
        result.push_str(prefix);
        if k == stressed {
            result.push('+');
        }
        result.push_str(first);
        result.push_str(tail);
        let _ = letters;
    }
    result
}

pub struct WordReader {
    readings: HashMap<String, String>,
    prefixes: HashSet<String>,
    english: HashMap<String, String>,
}

impl WordReader {
    pub fn load(dir: &Path) -> Self {
        let mut readings = HashMap::new();
        let mut prefixes = HashSet::new();
        if let Ok(text) = std::fs::read_to_string(dir.join("readings.tsv")) {
            for raw in text.lines() {
                let line = raw.trim_end_matches('\r');
                let line = line.strip_prefix('\u{feff}').unwrap_or(line);
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((word, reading)) = line.split_once('\t') {
                    if reading.contains('\t') {
                        continue;
                    }
                    let key = lower_key(word);
                    for size in 1..=key.len() {
                        if key.is_char_boundary(size) {
                            prefixes.insert(key[..size].to_string());
                        }
                    }
                    readings.insert(key, reading.to_string());
                }
            }
        }
        let mut english = HashMap::new();
        if let Ok(text) = std::fs::read_to_string(dir.join("english.dict")) {
            for raw in text.lines() {
                let line = raw.trim_end_matches('\r');
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((word, chunks)) = line.split_once('\t') {
                    if !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'') {
                        english.insert(word.to_string(), chunks.to_string());
                    }
                }
            }
        }
        Self {
            readings,
            prefixes,
            english,
        }
    }

    pub fn is_table_prefix(&self, text: &str) -> bool {
        self.prefixes.contains(&lower_key(text))
    }

    pub fn from_table(&self, word: &str) -> Option<&str> {
        self.readings.get(&lower_key(word)).map(|s| s.as_str())
    }

    fn english_read(&self, word: &str) -> Option<String> {
        let chunks = self.english.get(word)?;
        let sounds = parse_chunks(word, chunks)?;
        if sounds.is_empty() {
            return None;
        }
        let letters: Vec<char> = word.chars().collect();
        let out = russian_from_sounds(&sounds, &letters);
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }

    /// Латинское слово -> русское чтение с '+' перед ударной гласной.
    pub fn read_latin(&self, written: &str) -> String {
        if let Some(reading) = self.from_table(written) {
            return reading.to_string();
        }
        let plain = plain_latin_word(written);
        let mut capitals = 0usize;
        let mut vowels = 0usize;
        for ch in plain.chars() {
            if ch.is_ascii_uppercase() {
                capitals += 1;
            }
            if is_latin_vowel(ch.to_ascii_lowercase()) {
                vowels += 1;
            }
        }
        let all_capitals = capitals == plain.chars().count();
        if plain.chars().count() == 1
            || vowels == 0
            || (all_capitals
                && (plain.chars().count() <= 3 || (plain.chars().count() == 4 && vowels <= 1)))
        {
            return spell_latin(&plain);
        }
        // части через дефис читаем по отдельности
        if written.contains('-') {
            let parts: Vec<String> = written
                .split('-')
                .filter(|p| !p.is_empty())
                .map(|p| self.read_latin(p))
                .collect();
            if parts.iter().all(|p| !p.is_empty()) {
                return parts.join("-");
            }
        }
        let lower = plain.to_lowercase();
        // словарь английских слов: точное совпадение, затем простые окончания
        if let Some(r) = self.english_read(&lower) {
            return r;
        }
        for (suffix, repl) in [("s", "с"), ("es", "из"), ("ed", "д"), ("ing", "инг")] {
            if lower.len() > suffix.len() + 2 && lower.ends_with(suffix) {
                let base = &lower[..lower.len() - suffix.len()];
                if let Some(mut r) = self.english_read(base) {
                    if !r.ends_with('+') {
                        r.push_str(repl);
                    }
                    return r;
                }
            }
        }
        // без ударения: его ставит следующий этап (stress)
        transliterate(&lower)
    }

    /// Чтение латинского слова из english.dict или обычная транслитерация (без ударений).
    pub fn read_latin_plain(&self, written: &str) -> String {
        if let Some(reading) = self.from_table(written) {
            return reading.to_string();
        }
        let lower = plain_latin_word(written).to_lowercase();
        if let Some(r) = self.english_read(&lower) {
            return r;
        }
        transliterate(&lower)
    }
    /// Аббревиатура кириллицей в верхнем регистре: таблица, побуквенно или как слово.
    pub fn read_abbreviation(&self, written: &str) -> String {
        if let Some(reading) = self.from_table(written) {
            return reading.to_string();
        }
        let letters: Vec<char> = written.chars().collect();
        let vowels = "АЕЁИОУЫЭЮЯ";
        let has_vowel = letters.iter().any(|c| vowels.contains(*c));
        let two_consonants = letters.len() >= 2 && !vowels.contains(letters[0]) && !vowels.contains(letters[1]);
        if !has_vowel || two_consonants || letters.len() == 2 {
            return spell_cyrillic(written);
        }
        lower_key(written)
    }
}
