//! Подготовка русского текста для акустической модели: ударения, «ё», омографы, паузы.
//! Порт `stress.cpp`, `marked.cpp`, `homographs.cpp`, `letters.h` из giga-edge-sdk
//! (без моделей омографов-классификаторов: таблица правил + приоры + словарь + модель ударений).

use crate::acoustic::PreparedSentence;
use crate::dict::{Marks, StressDict};
use anyhow::{anyhow, bail, Context, Result};
use ort::value::Tensor;
use std::collections::{HashMap, HashSet};
use std::path::Path;

mod homograph_table;
mod model;
use homograph_table::*;
use model::*;

const VOWELS: &str = "аеёиоуыэюя";
const K_PAUSE: char = '^';
const NO_WORD_BEFORE: &str = "^";
const NO_WORD_AFTER: &str = "$";

#[inline]
pub fn is_russian_lower(ch: char) -> bool {
    ('а'..='я').contains(&ch) || ch == 'ё'
}

#[inline]
pub fn is_vowel(ch: char) -> bool {
    VOWELS.contains(ch)
}

#[inline]
pub fn is_russian_word(word: &str) -> bool {
    !word.is_empty() && word.chars().all(is_russian_lower)
}

#[inline]
pub fn has_yo(text: &str) -> bool {
    text.contains('ё')
}

#[inline]
pub fn fold_yo(text: &str) -> String {
    text.replace('ё', "е")
}

#[inline]
pub fn without_marks(text: &str) -> String {
    text.replace('+', "")
}

fn letter_count(word: &str) -> usize {
    word.chars().count()
}

fn count_vowels(word: &str) -> usize {
    word.chars().filter(|&c| is_vowel(c)).count()
}

/// Слово с `+` перед ударными гласными.
pub fn is_stressed_word(stressed: &str) -> bool {
    let chars: Vec<char> = stressed.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '+' && (i + 1 >= chars.len() || !is_vowel(chars[i + 1])) {
            return false;
        }
    }
    is_russian_word(&without_marks(stressed))
}

#[inline]
fn to_upper_letter(ch: char) -> char {
    if ch == 'ё' {
        'Ё'
    } else if ('а'..='я').contains(&ch) {
        char::from_u32(ch as u32 - ('а' as u32 - 'А' as u32)).unwrap_or(ch)
    } else {
        ch
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Join {
    None,
    Next,
    Previous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    None,
    User,
    Clitic,
    Override,
    HomographRule,
    HomographDefault,
    NoVowels,
    OneVowel,
    Dictionary,
    Yo,
    Model,
    Fallback,
}

#[derive(Debug, Clone)]
struct StressItem {
    is_word: bool,
    written: String,
    text: String,
    stressed: String,
    source: Source,
    join: Join,
    compound: bool,
}

impl StressItem {
    fn separator(text: &str) -> Self {
        Self {
            is_word: false,
            written: text.to_string(),
            text: text.to_string(),
            stressed: text.to_string(),
            source: Source::None,
            join: Join::None,
            compound: false,
        }
    }

    fn word(written: &str, text: &str, stressed: &str) -> Self {
        Self {
            is_word: true,
            written: written.to_string(),
            text: text.to_string(),
            stressed: stressed.to_string(),
            source: Source::None,
            join: Join::None,
            compound: false,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Stresser
// ---------------------------------------------------------------------------------------------

pub struct Stresser {
    dictionary: StressDict,
    yo: Option<StressDict>,
    yo_extra: HashMap<String, String>,
    overrides: HashMap<String, String>,
    e_to_eh: HashMap<String, String>,
    yo_first: HashMap<String, String>,
    homographs: Option<HomographTable>,
    prefixes: HashSet<String>,
    suffixes: HashSet<String>,
    letter_names: HashSet<String>,
    no_pause: Vec<Vec<String>>,
    priors: HashMap<String, (String, f64)>,
    model: Option<StressModel>,
}

fn read_table(path: &Path) -> Result<Vec<(usize, Vec<String>)>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("читаю {}", path.display()))?;
    let mut rows = Vec::new();
    for (no, raw) in text.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<String> = line.split('\t').map(|s| s.to_string()).collect();
        rows.push((no + 1, fields));
    }
    Ok(rows)
}

impl Stresser {
    pub fn load(dir: &Path, env: &ort::environment::Environment) -> Result<Self> {
        let dictionary = StressDict::load(&dir.join("stress.dict"))?;
        let yo_path = dir.join("yo.dict");
        let yo = if yo_path.exists() {
            Some(StressDict::load(&yo_path)?)
        } else {
            None
        };
        let mut yo_extra = HashMap::new();
        for (_no, row) in read_table(&dir.join("yo_extra.tsv"))? {
            if row.len() >= 2 && is_russian_word(&row[1]) && fold_yo(&row[1]) == fold_yo(&row[0]) {
                yo_extra.insert(row[0].clone(), row[1].clone());
            }
        }
        let mut overrides = HashMap::new();
        for (_no, row) in read_table(&dir.join("stress_overrides.tsv"))? {
            if row.len() >= 2 && is_stressed_word(&row[1]) {
                overrides.insert(row[0].clone(), row[1].clone());
            }
        }
        let mut prefixes = HashSet::new();
        let mut suffixes = HashSet::new();
        let mut letter_names = HashSet::new();
        let mut yo_first = HashMap::new();
        for (_no, row) in read_table(&dir.join("hyphen.tsv"))? {
            if row.len() < 2 {
                continue;
            }
            match row[0].as_str() {
                "prefix" => {
                    prefixes.insert(row[1].clone());
                }
                "suffix" => {
                    suffixes.insert(row[1].clone());
                }
                "letters" => {
                    for name in row[1].split(',') {
                        letter_names.insert(name.to_string());
                    }
                }
                "yo"
                    if is_russian_word(&row[1]) && has_yo(&row[1]) => {
                        yo_first.insert(fold_yo(&row[1]), row[1].clone());
                    }
                _ => {}
            }
        }
        let mut no_pause: Vec<Vec<String>> = Vec::new();
        if let Ok(text) = std::fs::read_to_string(dir.join("no_pause_words.txt")) {
            for raw in text.lines() {
                let line = raw.trim_end_matches('\r');
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let mut phrase = Vec::new();
                for by_space in line.split(' ') {
                    for word in by_space.split('-') {
                        if !word.is_empty() {
                            phrase.push(fold_yo(word));
                        }
                    }
                }
                if !phrase.is_empty() {
                    no_pause.push(phrase);
                }
            }
        }
        no_pause.sort_by(|a, b| b.len().cmp(&a.len()));

        let mut priors = HashMap::new();
        for (_no, row) in read_table(&dir.join("homographs_priors.tsv"))? {
            if row.len() < 3 {
                continue;
            }
            let confidence = match row[2].as_str() {
                "strong" | "mild" => 0.9,
                _ => 0.0,
            };
            let is_reading = is_russian_word(&row[0])
                && !has_yo(&row[0])
                && is_stressed_word(&row[1])
                && fold_yo(&without_marks(&row[1])) == row[0];
            if is_reading {
                priors.insert(row[0].clone(), (row[1].clone(), confidence));
            }
        }

        // e_to_eh.tsv: слово -> слово с «э»
        let mut e_to_eh = HashMap::new();
        let mut classes: HashMap<String, Vec<String>> = HashMap::new();
        for (_no, row) in read_table(&dir.join("e_to_eh.tsv"))? {
            if row.len() < 2 {
                continue;
            }
            let stem = &row[0];
            let hard = &row[1];
            if let Some(name) = stem.strip_prefix('@') {
                let _ = name;
                classes.insert(stem.clone(), hard.split(',').map(|s| s.to_string()).collect());
                continue;
            }
            if stem.chars().count() != hard.chars().count() || stem == hard || !is_russian_word(stem) {
                continue;
            }
            let mut same = true;
            for (a, b) in stem.chars().zip(hard.chars()) {
                if a != b && !(a == 'е' && b == 'э') {
                    same = false;
                    break;
                }
            }
            if !same {
                continue;
            }
            let mut endings: Vec<String> = Vec::new();
            if row.len() > 2 {
                for item in row[2].split(',') {
                    if let Some(name) = item.strip_prefix('@') {
                        if let Some(class) = classes.get(&format!("@{name}")) {
                            endings.extend(class.iter().cloned());
                        }
                    } else {
                        endings.push(item.to_string());
                    }
                }
            }
            for ending in endings {
                e_to_eh.insert(format!("{stem}{ending}"), format!("{hard}{ending}"));
            }
        }

        let homographs_path = dir.join("homographs.tsv");
        let homographs = if homographs_path.exists() {
            Some(HomographTable::parse(&std::fs::read_to_string(&homographs_path)?)?)
        } else {
            None
        };

        let model = if dir.join("stress.onnx").exists() {
            Some(StressModel::load(dir, env)?)
        } else {
            None
        };

        Ok(Self {
            dictionary,
            yo,
            yo_extra,
            overrides,
            e_to_eh,
            yo_first,
            homographs,
            prefixes,
            suffixes,
            letter_names,
            no_pause,
            priors,
            model,
        })
    }

    pub fn knows_word(&self, word: &str) -> bool {
        if self.dictionary.find(word).is_some() {
            return true;
        }
        let Some(yo) = &self.yo else { return false };
        let Some(marks) = yo.find(&fold_yo(word)) else {
            return false;
        };
        let mut letter = 0usize;
        for ch in word.chars() {
            if ch == 'ё' && !marks.test(letter) {
                return false;
            }
            if ch != '-' {
                letter += 1;
            }
        }
        true
    }

    fn restore_yo(&self, part: &mut StressItem) {
        if part.source != Source::None || has_yo(&part.text) || !part.text.contains('е') {
            return;
        }
        if let Some(extra) = self.yo_extra.get(&part.text) {
            part.text = extra.clone();
        } else if let Some(yo) = &self.yo {
            if let Some(marks) = yo.find(&part.text) {
                let mut replaced = String::new();
                for (i, ch) in part.text.chars().enumerate() {
                    if ch == 'е' && marks.test(i) {
                        replaced.push('ё');
                    } else {
                        replaced.push(ch);
                    }
                }
                part.text = replaced;
            }
        }
        part.stressed = part.text.clone();
    }

    fn stress_compound(&self, part: &mut StressItem) -> bool {
        let stem: String = part.text.chars().rev().skip(1).collect::<Vec<_>>().into_iter().rev().collect();
        let stem_letters = letter_count(&stem);
        for ending in ["", "ий", "ый", "ой", "а", "я"] {
            let candidate = format!("{stem}{ending}");
            if let Some(marks) = self.dictionary.find(&candidate) {
                let mut kept = marks;
                for i in stem_letters..kept.size() {
                    if kept.test(i) {
                        kept.0 &= !(1u128 << i);
                    }
                }
                if marks_has_vowel(&part.text, &kept) {
                    mark_letters(part, &kept);
                    return true;
                }
            }
        }
        false
    }

    fn stress_word(&mut self, part: &mut StressItem) {
        let chars: Vec<char> = part.text.chars().collect();
        let letters = chars.len();
        let mut vowels = 0usize;
        let mut last_vowel = 0usize;
        let mut vowel_before_last = 0usize;
        for (i, &ch) in chars.iter().enumerate() {
            if is_vowel(ch) {
                vowels += 1;
                vowel_before_last = last_vowel;
                last_vowel = i;
            }
        }
        if vowels == 0 {
            part.source = Source::NoVowels;
        } else if let Some(found) = self.overrides.get(&part.text) {
            set_variant(part, found, Source::Override);
        } else if vowels == 1 {
            mark_letter(part, last_vowel, &chars);
            part.source = Source::OneVowel;
        } else if part.compound && self.stress_compound(part) {
            // ударение уже проставлено
        } else if let Some(marks) = self.dictionary.find(&part.text) {
            if marks_has_vowel(&part.text, &marks) {
                mark_letters(part, &marks);
            } else {
                self.stress_fallback(part, &chars, vowel_before_last);
            }
        } else if let Some(yo_pos) = part.text.rfind('ё') {
            let letter = part.text[..yo_pos].chars().count();
            mark_letter(part, letter, &chars);
            part.source = Source::Yo;
        } else if self.model.is_some() {
            let mut letter = vowel_before_last;
            let mut used_model = false;
            if letters <= self.model.as_ref().unwrap().max_letters {
                if let Ok(found) = self.model.as_mut().unwrap().stressed_letter(&part.text) {
                    letter = found;
                    used_model = true;
                }
            }
            mark_letter(part, letter, &chars);
            part.source = if used_model { Source::Model } else { Source::Fallback };
        } else {
            self.stress_fallback(part, &chars, vowel_before_last);
        }
    }

    fn stress_fallback(&self, part: &mut StressItem, chars: &[char], vowel_before_last: usize) {
        mark_letter(part, vowel_before_last, chars);
        part.source = Source::Fallback;
    }

    fn make_clitic(part: &mut StressItem, join: Join) {
        part.source = Source::Clitic;
        part.join = join;
    }

    fn mark_hyphenated(&self, parts: &mut Vec<StressItem>) {
        let count = parts.len();
        for i in 0..count.saturating_sub(1) {
            let text = parts[i].text.clone();
            if parts[i].source == Source::None {
                if let Some(yo) = self.yo_first.get(&text) {
                    parts[i].text = yo.clone();
                    parts[i].stressed = yo.clone();
                }
            }
        }
        let by_letters = parts.iter().all(|p| self.letter_names.contains(&p.text));
        for i in 0..count {
            let is_free = parts[i].source == Source::None;
            if by_letters {
                if i + 1 < count && is_free {
                    Self::make_clitic(&mut parts[i], Join::Next);
                }
            } else if is_free {
                let clitic = if i == 0 {
                    self.prefixes.contains(&parts[i].text)
                } else {
                    self.suffixes.contains(&parts[i].text)
                };
                if clitic {
                    Self::make_clitic(&mut parts[i], if i == 0 { Join::Next } else { Join::Previous });
                }
            }
        }
        if !by_letters {
            for i in 0..count.saturating_sub(1) {
                let one_vowel = count_vowels(&parts[i].text) == 1;
                let next_one = count_vowels(&parts[i + 1].text) == 1;
                let free_a = parts[i].source == Source::None;
                let free_b = parts[i + 1].source == Source::None;
                if one_vowel && next_one && free_a && free_b {
                    Self::make_clitic(&mut parts[i], Join::Next);
                }
                let last = parts[i].text.chars().last();
                let is_compound = parts[i].source == Source::None
                    && !one_vowel
                    && matches!(last, Some('о') | Some('е'))
                    && parts[i + 1].source != Source::Clitic;
                parts[i].compound = is_compound;
            }
        }
        // Группы связанных частей: если ни одна не несёт ударения, первая с гласной становится обычным словом.
        let mut begin = 0usize;
        while begin < count {
            let mut end = begin + 1;
            while end < count && (parts[end - 1].join == Join::Next || parts[end].join == Join::Previous) {
                end += 1;
            }
            let mut first: Option<usize> = None;
            let mut has_stress = false;
            for i in begin..end {
                if count_vowels(&parts[i].text) > 0 {
                    if first.is_none() {
                        first = Some(i);
                    }
                    has_stress = has_stress || parts[i].source != Source::Clitic;
                }
            }
            if let Some(idx) = first {
                if !has_stress {
                    parts[idx].source = Source::None;
                }
            }
            begin = end;
        }
    }

    fn parse(&self, text: &str) -> Vec<StressItem> {
        // '+' не перед гласной выбрасывается
        let cleaned: String;
        let text = if text.contains('+') {
            let chars: Vec<char> = text.chars().collect();
            let mut out = String::with_capacity(text.len());
            for (i, &ch) in chars.iter().enumerate() {
                if ch == '+' && !(i + 1 < chars.len() && is_vowel(chars[i + 1])) {
                    continue;
                }
                out.push(ch);
            }
            cleaned = out;
            cleaned.as_str()
        } else {
            text
        };
        let symbols: Vec<char> = text.chars().collect();
        let count = symbols.len();
        let is_word_symbol = |i: usize| -> bool {
            i < count && (is_russian_lower(symbols[i]) || symbols[i] == '+')
        };
        let mut items: Vec<StressItem> = Vec::new();
        let mut i = 0usize;
        while i < count {
            if !is_word_symbol(i) {
                items.push(StressItem::separator(&symbols[i].to_string()));
                i += 1;
                continue;
            }
            let mut end = i;
            while is_word_symbol(end) || (end < count && symbols[end] == '-' && is_word_symbol(end + 1)) {
                end += 1;
            }
            let word: String = symbols[i..end].iter().collect();
            i = end;

            if word.contains('-') {
                if let Some(found) = self.overrides.get(&word) {
                    let written: Vec<&str> = word.split('-').collect();
                    let stressed: Vec<&str> = found.split('-').collect();
                    for (part, s) in stressed.iter().enumerate() {
                        if part > 0 {
                            items.push(StressItem::separator("-"));
                        }
                        let w = written.get(part).copied().unwrap_or(s);
                        let mut item = StressItem::word(&without_marks(w), &without_marks(s), s);
                        item.source = Source::Override;
                        item.join = if part + 1 < stressed.len() { Join::Next } else { Join::None };
                        items.push(item);
                    }
                    continue;
                }
            }
            let parts: Vec<&str> = word.split('-').collect();
            let mut local: Vec<StressItem> = parts
                .iter()
                .map(|part| {
                    let mut item = StressItem::word(&without_marks(part), &without_marks(part), part);
                    if part.contains('+') {
                        item.source = Source::User;
                    }
                    item
                })
                .collect();
            if local.len() > 1 {
                self.mark_hyphenated(&mut local);
            }
            for (k, item) in local.into_iter().enumerate() {
                if k > 0 {
                    items.push(StressItem::separator("-"));
                }
                items.push(item);
            }
        }
        items
    }

    fn stress(&mut self, text: &str) -> Vec<StressItem> {
        let mut items = self.parse(text);
        for item in items.iter_mut().filter(|i| i.is_word) {
            self.restore_yo(item);
        }
        self.read_homographs(&mut items);
        for item in items.iter_mut().filter(|i| i.is_word) {
            if item.source == Source::None {
                self.stress_word(item);
            }
        }
        items
    }

    fn read_homographs(&self, items: &mut [StressItem]) {
        let use_table = self.homographs.is_some();
        if !use_table && self.priors.is_empty() {
            return;
        }
        let positions: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.is_word)
            .map(|(i, _)| i)
            .collect();
        let n = positions.len();
        if n == 0 {
            return;
        }
        let folded: Vec<String> = positions.iter().map(|&p| fold_yo(&items[p].text)).collect();
        let mut joined = vec![false; n];
        for i in 1..n {
            joined[i] = items[positions[i - 1] + 1..positions[i]]
                .iter()
                .all(|sep| !sep.is_word && (sep.text == " " || sep.text == "-"));
        }
        let mut following = vec![0usize; n];
        for i in (1..n).rev() {
            following[i - 1] = if joined[i] { following[i] + 1 } else { 0 };
        }
        for i in 0..n {
            let part = &mut items[positions[i]];
            if part.source != Source::None || has_yo(&part.text) {
                continue;
            }
            if let Some(table) = &self.homographs {
                if let Some(_variants) = table.variants(&folded[i]) {
                    let previous = if joined[i] { folded[i - 1].as_str() } else { NO_WORD_BEFORE };
                    let before_previous = if joined[i] && i >= 2 && joined[i - 1] {
                        folded[i - 2].as_str()
                    } else {
                        NO_WORD_BEFORE
                    };
                    let next = if i + 1 < n && joined[i + 1] {
                        folded[i + 1].as_str()
                    } else {
                        NO_WORD_AFTER
                    };
                    let after_next = if next == NO_WORD_AFTER {
                        NO_WORD_AFTER
                    } else if i + 2 < n && joined[i + 2] {
                        folded[i + 2].as_str()
                    } else {
                        NO_WORD_AFTER
                    };
                    let following_words: Vec<String> = folded[i + 1..(i + 1 + following[i]).min(n)].to_vec();
                    if let Some((variant, by_rule)) = table.apply(
                        &folded[i],
                        previous,
                        next,
                        before_previous,
                        after_next,
                        &following_words,
                    ) {
                        set_variant(
                            part,
                            &variant,
                            if by_rule { Source::HomographRule } else { Source::HomographDefault },
                        );
                        continue;
                    }
                }
            }
            if let Some((reading, _confidence)) = self.priors.get(&part.text) {
                set_variant(part, reading, Source::HomographDefault);
            }
        }
    }

    /// Готовит предложение: plain для BERT и marked для акустики (порт `Stresser::Prepare`).
    pub fn prepare(&mut self, text: &str, alphabet: &[char]) -> Result<PreparedSentence> {
        if !alphabet.contains(&' ') {
            bail!("в алфавите голоса нет пробела");
        }
        let items = self.stress(text);
        let is_contract_symbol = |ch: char| {
            is_russian_lower(ch) || "АЕЁИОУЫЭЮЯ .,;:?!-()\"^".contains(ch)
        };
        let is_known = |ch: char| is_contract_symbol(ch) && alphabet.contains(&ch);
        let mut dropped = String::new();

        let acoustic_word = |item: &StressItem, dropped: &mut String| -> String {
            let respelled: Vec<char> = self
                .e_to_eh
                .get(&item.text)
                .map(|s| s.chars().collect())
                .unwrap_or_default();
            let mut word = String::new();
            let mut stress = false;
            let mut letter = 0usize;
            for ch in item.stressed.chars() {
                if ch == '+' {
                    stress = true;
                    continue;
                }
                let mut symbol = ch;
                if !respelled.is_empty() {
                    if let Some(&r) = respelled.get(letter) {
                        symbol = r;
                    }
                }
                letter += 1;
                let upper = stress || symbol == 'ё';
                stress = false;
                if upper && is_known(to_upper_letter(symbol)) {
                    word.push(to_upper_letter(symbol));
                } else if is_known(symbol) {
                    word.push(symbol);
                    if upper {
                        dropped.push(to_upper_letter(symbol));
                    }
                } else {
                    dropped.push(symbol);
                }
            }
            word
        };

        // 1. Слова и знаки с нормализацией пробелов.
        let mut spaced: Vec<Tok> = Vec::new();
        let mut quote_open = false;
        for (idx, item) in items.iter().enumerate() {
            if item.is_word {
                spaced.push(Tok {
                    kind: Kind::Word,
                    text: acoustic_word(item, &mut dropped),
                    item: idx,
                });
                continue;
            }
            let space = item.text == " ";
            let first = item.text.chars().next().unwrap_or(' ');
            if !space && (first == K_PAUSE || !is_known(first)) {
                // выбрасывается, но разделяет слова
            } else if !space {
                let attach = matches!(first, '.' | ',' | ':' | ';' | '?' | '!' | ')')
                    || (first == '"' && quote_open);
                if attach {
                    while spaced.last().map(|t| t.kind == Kind::Space).unwrap_or(false) {
                        spaced.pop();
                    }
                }
                quote_open = quote_open != (first == '"');
                spaced.push(Tok {
                    kind: Kind::Mark,
                    text: item.text.clone(),
                    item: idx,
                });
                continue;
            }
            if !spaced.is_empty() && spaced.last().unwrap().kind != Kind::Space {
                spaced.push(Tok {
                    kind: Kind::Space,
                    text: " ".to_string(),
                    item: idx,
                });
            }
        }

        // 2. Без пробела после открывающей скобки/кавычки и по краям.
        let mut tokens: Vec<Tok> = Vec::with_capacity(spaced.len());
        let mut quote_open = false;
        for tok in spaced {
            if tok.kind == Kind::Space && !tokens.is_empty() {
                let back = tokens.last().unwrap();
                if back.kind == Kind::Mark
                    && (back.text == "(" || (back.text == "\"" && quote_open))
                {
                    continue;
                }
            }
            quote_open = quote_open != (tok.kind == Kind::Mark && tok.text == "\"");
            tokens.push(tok);
        }
        while tokens.last().map(|t| t.kind == Kind::Space).unwrap_or(false) {
            tokens.pop();
        }

        // 3. plain и диапазоны слов; паузы меняют только marked.
        let mut plain = String::new();
        let mut plain_ranges: Vec<(usize, usize)> = vec![(0, 0); items.len()];
        for tok in &tokens {
            if tok.kind == Kind::Word {
                let w = &items[tok.item].written;
                plain_ranges[tok.item] = (plain.len(), w.len());
                plain.push_str(w);
            } else {
                plain.push_str(&tok.text);
            }
        }
        let marked_tokens: Vec<Tok> = if is_known(K_PAUSE) {
            let mut t = add_pauses(&tokens);
            drop_pauses_at_phrases(&mut t, &items, &self.no_pause);
            t
        } else {
            tokens.clone()
        };

        // 4. marked и диапазоны слов.

        let mut marked = String::new();
        let mut marked_ranges: Vec<(usize, usize)> = vec![(0, 0); items.len()];
        for tok in &marked_tokens {
            let text: String = match tok.kind {
                Kind::Space => " ".to_string(),
                Kind::Pause => "^".to_string(),
                _ => tok.text.clone(),
            };
            if tok.kind == Kind::Word {
                marked_ranges[tok.item] = (marked.len(), text.len());
            }
            marked.push_str(&text);
        }

        // 6. Слова: части дефисных слов, связанные join-ом, — одно слово.
        let mut words: Vec<(usize, usize, usize, usize)> = Vec::new();
        let mut previous_join = Join::None;
        for (i, item) in items.iter().enumerate() {
            if !item.is_word {
                continue;
            }
            let (pb, pl) = plain_ranges[i];
            let (mb, ml) = marked_ranges[i];
            if !words.is_empty() && (previous_join == Join::Next || item.join == Join::Previous) {
                let word = words.last_mut().unwrap();
                word.1 = pb + pl - word.0;
                word.3 = mb + ml - word.2;
            } else {
                words.push((pb, pl, mb, ml));
            }
            previous_join = item.join;
        }
        Ok(PreparedSentence { plain, marked, words })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Word,
    Mark,
    Space,
    Pause,
}

#[derive(Debug, Clone)]
struct Tok {
    kind: Kind,
    text: String,
    item: usize,
}

fn add_pauses(tokens: &[Tok]) -> Vec<Tok> {
    let count = tokens.len();
    let last_word = tokens.iter().rposition(|t| t.kind == Kind::Word).unwrap_or(0);
    let is_mark = |t: &Tok, marks: &str| {
        t.kind == Kind::Mark && t.text.chars().count() == 1 && marks.contains(t.text.chars().next().unwrap())
    };
    let mut result: Vec<Tok> = Vec::new();
    let add_pause = |result: &mut Vec<Tok>| {
        if result.last().map(|t| t.kind != Kind::Pause).unwrap_or(true) {
            result.push(Tok {
                kind: Kind::Pause,
                text: "^".to_string(),
                item: 0,
            });
        }
    };
    for i in 0..count {
        let tok = &tokens[i];
        let dash = is_mark(tok, "-")
            && i > 0
            && i + 1 < count
            && tokens[i - 1].kind == Kind::Space
            && tokens[i + 1].kind == Kind::Space;
        if is_mark(tok, ",:;") || (is_mark(tok, ")") && i < last_word) {
            add_pause(&mut result);
            result.push(tok.clone());
        } else if dash {
            let space = result.pop().unwrap_or_else(|| Tok {
                kind: Kind::Space,
                text: " ".to_string(),
                item: 0,
            });
            add_pause(&mut result);
            result.push(space);
            result.push(tok.clone());
        } else {
            result.push(tok.clone());
            if is_mark(tok, ".?!") && i + 1 < count && !is_mark(&tokens[i + 1], ".?!") {
                add_pause(&mut result);
            }
        }
    }
    result
}

fn drop_pauses_at_phrases(tokens: &mut Vec<Tok>, items: &[StressItem], phrases: &[Vec<String>]) {
    if phrases.is_empty() {
        return;
    }
    let is_comma_pause = |tokens: &[Tok], i: usize| {
        tokens[i].kind == Kind::Pause
            && i + 1 < tokens.len()
            && tokens[i + 1].kind == Kind::Mark
            && tokens[i + 1].text == ","
    };
    let words: Vec<usize> = tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == Kind::Word)
        .map(|(i, _)| i)
        .collect();
    if !(0..tokens.len()).any(|i| is_comma_pause(tokens, i)) {
        return;
    }
    let folded: Vec<String> = words.iter().map(|&idx| fold_yo(&items[tokens[idx].item].text)).collect();
    let is_inside = |t: &Tok| t.kind == Kind::Word || t.kind == Kind::Space || (t.kind == Kind::Mark && t.text == "-");
    let is_glued = |first: usize, last: usize| -> bool {
        (first > 0 && tokens[first - 1].kind == Kind::Mark && tokens[first - 1].text == "-")
            || (last + 1 < tokens.len() && tokens[last + 1].kind == Kind::Mark && tokens[last + 1].text == "-")
    };
    let mut drop = vec![false; tokens.len()];
    'words: for word in 0..words.len() {
        for phrase in phrases {
            if phrase.len() > words.len() - word
                || !phrase.iter().enumerate().all(|(k, w)| &folded[word + k] == w)
            {
                continue;
            }
            let first = words[word];
            let last = words[word + phrase.len() - 1];
            if !tokens[first..=last].iter().all(is_inside) || is_glued(first, last) {
                continue;
            }
            for step in [-1i64, 1] {
                let mut i = if step < 0 { first as i64 - 1 } else { last as i64 + 1 };
                while i >= 0 && (i as usize) < tokens.len() && tokens[i as usize].kind != Kind::Word {
                    let iu = i as usize;
                    if tokens[iu].kind == Kind::Pause {
                        drop[iu] = is_comma_pause(tokens, iu);
                        break;
                    }
                    i += step;
                }
            }
            continue 'words;
        }
    }
    let mut kept = Vec::with_capacity(tokens.len());
    for (i, t) in tokens.iter().enumerate() {
        if !drop[i] {
            kept.push(t.clone());
        }
    }
    *tokens = kept;
}

fn marks_has_vowel(word: &str, marks: &Marks) -> bool {
    word.chars().enumerate().any(|(i, ch)| marks.test(i) && is_vowel(ch))
}

fn mark_letters(part: &mut StressItem, marks: &Marks) {
    let mut out = String::new();
    for (i, ch) in part.text.chars().enumerate() {
        if marks.test(i) && is_vowel(ch) {
            out.push('+');
        }
        out.push(ch);
    }
    part.stressed = out;
    part.source = Source::Dictionary;
}

fn mark_letter(part: &mut StressItem, letter: usize, chars: &[char]) {
    let mut out = String::new();
    for (i, &ch) in chars.iter().enumerate() {
        if i == letter {
            out.push('+');
        }
        out.push(ch);
    }
    part.stressed = out;
}

fn set_variant(part: &mut StressItem, variant: &str, source: Source) {
    part.text = without_marks(variant);
    part.stressed = variant.to_string();
    part.source = source;
}
