//! Словарь нормализатора (порт `lexicon.cpp`): существительные с формами, единицы измерения,
//! сокращения, служебные слова и управление падежами из `words.tsv` / `government.tsv`.

use crate::numerals::{Case, Gender};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NounReading {
    pub gender: Gender,
    pub plural: bool,
    pub case: Case,
    pub animate: bool,
}

impl Default for NounReading {
    fn default() -> Self {
        Self { gender: Gender::Masculine, plural: false, case: Case::Nominative, animate: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrdinalUse {
    #[default]
    None,
    Always,
    Oblique,
}

#[derive(Debug, Clone)]
pub struct Noun {
    pub gender: Gender,
    pub ordinal_use: OrdinalUse,
    pub label: bool,
    pub plural_only: bool,
    pub time: bool,
    pub animate: bool,
    pub singular: [String; 6],
    pub plural: [String; 6],
    pub count: String,
    pub subunit: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Unit {
    pub noun: usize,
    pub tail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbbrCondition {
    Always,
    Number,
    Name,
    Address,
}

#[derive(Debug, Clone)]
pub struct Abbreviation {
    pub reading: String,
    pub noun: Option<usize>,
    pub condition: AbbrCondition,
    pub before_name: bool,
}

#[derive(Debug, Clone, Default)]
pub struct NounMatch {
    pub noun: usize,
    pub readings: Vec<NounReading>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PartOfSpeech {
    #[default]
    Other,
    Noun,
    Adjective,
    Verb,
}

/// Разбор слова из морфологического словаря.
#[derive(Debug, Clone, Copy, Default)]
pub struct WordForm {
    pub part: PartOfSpeech,
    pub reading: NounReading,
    pub indeclinable: bool,
    pub plural_only: bool,
    pub transitive: bool,
}

impl WordForm {
    pub fn other() -> Self {
        Self::default()
    }
}

/// Ключ сравнения: без `+` и с `ё` как `е`.
pub fn lookup_key(word: &str) -> String {
    let mut key = String::with_capacity(word.len());
    for ch in word.chars() {
        match ch {
            '+' => {}
            'ё' => key.push('е'),
            c => key.push(c),
        }
    }
    key
}

/// Обозначение сокращения: пробелы опускаются, но между двумя словами ставится `_`: «в т. ч.» -> «в_т.ч.».
fn abbreviation_key(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::new();
    for (i, &ch) in chars.iter().enumerate() {
        if ch != ' ' {
            result.push(ch);
        } else if !result.is_empty() {
            let back = result.chars().last().unwrap();
            let next_exists = i + 1 < chars.len() && chars[i + 1] != ' ';
            if back != '.' && back != '-' && back != '_' && next_exists {
                result.push('_');
            }
        }
    }
    result
}

fn parse_cases(letters: &str) -> Vec<Case> {
    const CASE_LETTERS: &str = "NGDAIP";
    let mut cases = Vec::new();
    for ch in letters.chars() {
        if let Some(pos) = CASE_LETTERS.find(ch) {
            cases.push(Case::from_index(pos));
        }
    }
    cases
}

fn parse_gender(text: &str) -> Gender {
    match text {
        "f" => Gender::Feminine,
        "n" => Gender::Neuter,
        _ => Gender::Masculine,
    }
}

fn read_table(path: &Path) -> Option<Vec<Vec<String>>> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut rows = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        rows.push(line.split('\t').map(|s| s.to_string()).collect());
    }
    Some(rows)
}

pub struct Lexicon {
    pub nouns: Vec<Noun>,
    forms: HashMap<String, NounMatch>,
    units: HashMap<String, Unit>,
    abbreviations: HashMap<String, Vec<Abbreviation>>,
    abbreviation_prefixes: HashSet<String>,
    government: HashMap<String, Vec<Case>>,
    service_words: HashMap<String, HashSet<String>>,
    word_government: HashMap<String, Vec<Case>>,
    verb_endings: Vec<String>,
    not_verbs: HashSet<String>,
    morph: Option<crate::morph_dict::MorphDict>,
}

impl Lexicon {
    pub fn load(dir: &Path) -> Self {
        let mut lex = Lexicon {
            nouns: Vec::new(),
            forms: HashMap::new(),
            units: HashMap::new(),
            abbreviations: HashMap::new(),
            abbreviation_prefixes: HashSet::new(),
            government: HashMap::new(),
            service_words: HashMap::new(),
            word_government: HashMap::new(),
            verb_endings: Vec::new(),
            not_verbs: HashSet::new(),
            morph: crate::morph_dict::MorphDict::load(&dir.join("morph.dict")),
        };
        let mut alternatives: Vec<Vec<Vec<String>>> = Vec::new();
        let mut subunits: Vec<String> = Vec::new();
        if let Some(rows) = read_table(&dir.join("nouns.tsv")) {
            for cols in rows {
                if cols.len() != 4 && cols.len() != 5 {
                    continue;
                }
                let mut noun = Noun {
                    gender: parse_gender(&cols[0]),
                    ordinal_use: OrdinalUse::None,
                    label: false,
                    plural_only: false,
                    time: false,
                    animate: false,
                    singular: Default::default(),
                    plural: Default::default(),
                    count: String::new(),
                    subunit: None,
                };
                let use_col = cols[1].as_str();
                let mut subunit = String::new();
                if use_col == "ordinal" {
                    noun.ordinal_use = OrdinalUse::Always;
                } else if use_col == "year" {
                    noun.ordinal_use = OrdinalUse::Oblique;
                } else if use_col == "label" {
                    noun.label = true;
                } else if use_col == "plural" {
                    noun.plural_only = true;
                } else if use_col == "time" {
                    noun.time = true;
                } else if let Some(rest) = use_col.strip_prefix("money:") {
                    if !rest.is_empty() {
                        subunit = lookup_key(rest);
                    }
                }
                let mut forms: Vec<Vec<String>> = Vec::with_capacity(12);
                for number in 0..2 {
                    let cells: Vec<&str> = cols[2 + number].split('|').collect();
                    for case_index in 0..6 {
                        let cell = cells.get(case_index).copied().unwrap_or("");
                        let alts: Vec<String> = cell.split('/').map(|s| s.to_string()).collect();
                        let primary = alts.first().cloned().unwrap_or_default();
                        if number == 0 {
                            noun.singular[case_index] = primary;
                        } else {
                            noun.plural[case_index] = primary;
                        }
                        forms.push(alts);
                    }
                }
                noun.count = if cols.len() == 5 { cols[4].clone() } else { noun.singular[1].clone() };
                noun.animate = noun.gender == Gender::Masculine
                    && noun.singular[3] == noun.singular[1]
                    && noun.singular[3] != noun.singular[0];
                lex.nouns.push(noun);
                alternatives.push(forms);
                subunits.push(subunit);
            }
        }
        for index in 0..lex.nouns.len() {
            let noun = &lex.nouns[index];
            for form in 0..12 {
                let case_index = form % 6;
                let plural = form >= 6;
                let forms_ref = if plural { &noun.plural } else { &noun.singular };
                let animate = case_index == 3 && forms_ref[3] == forms_ref[1] && forms_ref[3] != forms_ref[0];
                let reading = NounReading {
                    gender: noun.gender,
                    plural,
                    case: Case::from_index(case_index),
                    animate,
                };
                for alternative in &alternatives[index][form] {
                    let key = lookup_key(alternative);
                    if key.is_empty() {
                        continue;
                    }
                    let entry = lex
                        .forms
                        .entry(key)
                        .or_insert_with(|| NounMatch { noun: index, readings: Vec::new() });
                    if entry.noun == index {
                        entry.readings.push(reading);
                    }
                }
            }
        }
        for index in 0..lex.nouns.len() {
            if subunits[index].is_empty() {
                continue;
            }
            let subunit = lex.find_noun(&subunits[index]).map(|m| m.noun);
            lex.nouns[index].subunit = subunit;
        }

        if let Some(rows) = read_table(&dir.join("units.tsv")) {
            for cols in rows {
                if cols.len() != 2 && cols.len() != 3 {
                    continue;
                }
                let lemma = lookup_key(&cols[1]);
                let Some(m) = lex.find_noun(&lemma) else { continue };
                if lookup_key(&lex.nouns[m.noun].singular[0]) != lemma {
                    continue;
                }
                let noun = m.noun;
                let tail = cols.get(2).cloned().unwrap_or_default();
                if !cols[0].is_empty() {
                    lex.units.insert(cols[0].clone(), Unit { noun, tail });
                }
            }
        }

        if let Some(rows) = read_table(&dir.join("abbreviations.tsv")) {
            for cols in rows {
                if cols.len() != 2 && cols.len() != 3 {
                    continue;
                }
                if cols[0].is_empty() || cols[1].is_empty() {
                    continue;
                }
                let mut abbreviation = Abbreviation {
                    reading: String::new(),
                    noun: None,
                    condition: AbbrCondition::Always,
                    before_name: false,
                };
                if let Some(lemma_raw) = cols[1].strip_prefix("noun:") {
                    let lemma = lookup_key(lemma_raw);
                    if let Some(m) = lex.find_noun(&lemma) {
                        if lookup_key(&lex.nouns[m.noun].singular[0]) == lemma {
                            abbreviation.noun = Some(m.noun);
                        }
                    }
                } else {
                    abbreviation.reading = cols[1].clone();
                }
                let condition = cols.get(2).map(|s| s.as_str()).unwrap_or("-");
                match condition {
                    "number" => abbreviation.condition = AbbrCondition::Number,
                    "name" => {
                        abbreviation.condition = AbbrCondition::Name;
                        abbreviation.before_name = true;
                    }
                    "before-name" => abbreviation.before_name = true,
                    "address" => abbreviation.condition = AbbrCondition::Address,
                    _ => {}
                }
                let key = abbreviation_key(&cols[0]);
                for size in 1..=key.len() {
                    if key.is_char_boundary(size) {
                        lex.abbreviation_prefixes.insert(key[..size].to_string());
                    }
                }
                lex.abbreviations.entry(key).or_default().push(abbreviation);
            }
        }

        if let Some(rows) = read_table(&dir.join("words.tsv")) {
            for cols in rows {
                if cols.len() < 2 || cols[1].is_empty() {
                    continue;
                }
                let section = cols[0].as_str();
                if section == "govern" {
                    if cols.len() >= 3 {
                        let cases = parse_cases(&cols[2]);
                        lex.government.insert(cols[1].clone(), cases);
                    }
                    continue;
                }
                lex.service_words
                    .entry(section.to_string())
                    .or_default()
                    .insert(cols[1].clone());
            }
        }

        if let Some(rows) = read_table(&dir.join("government.tsv")) {
            for cols in rows {
                if cols.len() != 3 {
                    continue;
                }
                let kind = cols[0].as_str();
                let not_verb = kind == "not_verb";
                let cases = if not_verb { Vec::new() } else { parse_cases(&cols[1]) };
                for form in cols[2].split(',') {
                    if form.is_empty() {
                        continue;
                    }
                    let key = lookup_key(form);
                    if kind == "verb_ending" {
                        lex.verb_endings.push(key);
                    } else if not_verb {
                        lex.not_verbs.insert(key);
                    } else {
                        lex.word_government.entry(key).or_insert_with(|| cases.clone());
                    }
                }
            }
        }
        lex
    }

    pub fn find_noun(&self, word: &str) -> Option<&NounMatch> {
        self.forms.get(&lookup_key(word))
    }

    pub fn find_unit(&self, abbreviation: &str) -> Option<&Unit> {
        self.units.get(abbreviation)
    }

    pub fn find_abbreviation(&self, written: &str) -> Option<&Vec<Abbreviation>> {
        self.abbreviations.get(written)
    }

    pub fn is_abbreviation_prefix(&self, written: &str) -> bool {
        self.abbreviation_prefixes.contains(written)
    }

    pub fn governed_cases(&self, word: &str) -> &[Case] {
        self.government.get(word).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn is_service_word(&self, section: &str, word: &str) -> bool {
        self.service_words
            .get(section)
            .map(|set| set.contains(word))
            .unwrap_or(false)
    }

    pub fn is_not_noun(&self, word: &str) -> bool {
        !self.governed_cases(word).is_empty() || self.is_service_word("function", word)
    }

    pub fn word_governed_cases(&self, word: &str) -> &[Case] {
        let key = lookup_key(word);
        self.word_government.get(&key).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn looks_like_verb(&self, word: &str) -> bool {
        let key = lookup_key(word);
        if self.not_verbs.contains(&key) {
            return false;
        }
        self.verb_endings
            .iter()
            .any(|ending| key.len() > ending.len() && key.ends_with(ending.as_str()))
    }

    /// Разбор слова по морфологическому словарю; пусто, если словарь не загружен или слова нет.
    pub fn word_forms(&self, word: &str) -> Vec<WordForm> {
        match &self.morph {
            Some(morph) => morph.find(&word.to_lowercase().replace('ё', "е")),
            None => Vec::new(),
        }
    }

    pub fn noun_by_lemma(&self, lemma: &str) -> Option<usize> {
        let m = self.find_noun(lemma)?;
        if lookup_key(&self.nouns[m.noun].singular[0]) == lemma {
            Some(m.noun)
        } else {
            None
        }
    }
}
