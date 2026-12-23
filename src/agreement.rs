//! Согласование числительных с существительными (порт `agreement.cpp`).

use crate::lexicon::{lookup_key, Noun, NounReading, OrdinalUse};
use crate::numerals::{self, count_form_of, Case, CountForm, Gender};

pub const K_MIN_CALENDAR_YEAR: u64 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumeralReading {
    pub ordinal: bool,
    pub case: Case,
    pub gender: Gender,
    pub plural: bool,
    pub animate: bool,
}

impl NumeralReading {
    pub fn new(ordinal: bool, case: Case, gender: Gender, plural: bool, animate: bool) -> Self {
        Self { ordinal, case, gender, plural, animate }
    }
}

#[derive(Debug, Clone, Default)]
pub struct NumberContext {
    pub governed: Vec<Case>,
    pub governed_weak: bool,
    pub noun: Vec<NounReading>,
    pub noun_guessed: bool,
    pub ordinal_use: OrdinalUse,
    pub suffix: String,
}

pub fn is_round_thousands(value: u64) -> bool {
    value >= 1000 && value.is_multiple_of(1000)
}

fn is_direct(grammatical_case: Case) -> bool {
    matches!(grammatical_case, Case::Nominative | Case::Accusative)
}

pub fn fits(value: u64, numeral: &NumeralReading, noun: &NounReading) -> bool {
    if numeral.animate {
        if !noun.animate {
            return false;
        }
        if count_form_of(value) == CountForm::One {
            return !noun.plural;
        }
        return count_form_of(value) == CountForm::Few && noun.plural;
    }
    if noun.animate {
        return false;
    }
    if numeral.ordinal {
        return noun.case == numeral.case
            && noun.plural == numeral.plural
            && (noun.plural || noun.gender == numeral.gender);
    }
    if is_round_thousands(value) {
        return noun.plural && noun.case == Case::Genitive;
    }
    let direct = is_direct(numeral.case);
    match count_form_of(value) {
        CountForm::One => {
            !noun.plural && noun.case == numeral.case && noun.gender == numeral.gender
        }
        CountForm::Few => {
            if direct {
                !noun.plural && noun.case == Case::Genitive && noun.gender == numeral.gender
            } else {
                noun.plural && noun.case == numeral.case
            }
        }
        CountForm::Many => {
            noun.plural && noun.case == if direct { Case::Genitive } else { numeral.case }
        }
    }
}

fn ends_with(word: &str, suffix: &str) -> bool {
    word.chars().count() >= suffix.chars().count() && word.ends_with(suffix)
}

const ADJECTIVE_ENDINGS: [&str; 18] = [
    "ый", "ая", "яя", "ое", "ее", "ые", "ых", "их", "ого", "его", "ому", "ему", "ую", "юю", "ыми", "ими",
    "ым", "им",
];

pub fn looks_like_adjective(word: &str) -> bool {
    if word.chars().count() < 4 {
        return false;
    }
    let mut w = word;
    if w.ends_with("ся") && (w.contains('щ') || w.contains("вш")) {
        w = &w[..w.len() - "ся".len()];
    }
    ADJECTIVE_ENDINGS.iter().any(|ending| ends_with(w, ending))
}

fn cyrillic_word(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| ('а'..='я').contains(&c) || c == 'ё')
}

fn ending_readings(ending: &str) -> Option<Vec<NounReading>> {
    const M: Gender = Gender::Masculine;
    const F: Gender = Gender::Feminine;
    const N: Gender = Gender::Neuter;
    let r = |g: Gender, p: bool, c: Case, a: bool| NounReading { gender: g, plural: p, case: c, animate: a };
    Some(match ending {
        "ами" | "ями" => vec![r(M, true, Case::Instrumental, false)],
        "ам" | "ям" => vec![r(M, true, Case::Dative, false)],
        "ах" | "ях" => vec![r(M, true, Case::Prepositional, false)],
        "ов" | "ев" | "ёв" => vec![r(M, true, Case::Genitive, false), r(M, true, Case::Accusative, true)],
        "ей" => vec![
            r(M, true, Case::Genitive, false),
            r(M, true, Case::Accusative, true),
            r(F, false, Case::Instrumental, false),
        ],
        "ий" => vec![
            r(M, false, Case::Nominative, false),
            r(M, false, Case::Accusative, false),
            r(M, true, Case::Genitive, false),
        ],
        "ой" => vec![
            r(M, false, Case::Nominative, false),
            r(M, false, Case::Accusative, false),
            r(F, false, Case::Instrumental, false),
        ],
        "ом" | "ем" | "ём" => vec![r(M, false, Case::Instrumental, false)],
        "ие" => vec![
            r(N, false, Case::Nominative, false),
            r(N, false, Case::Accusative, false),
            r(N, false, Case::Prepositional, false),
        ],
        "ье" => vec![r(N, false, Case::Nominative, false), r(N, false, Case::Accusative, false)],
        "а" | "я" => vec![
            r(F, false, Case::Nominative, false),
            r(M, false, Case::Genitive, false),
            r(N, false, Case::Genitive, false),
            r(M, false, Case::Accusative, true),
        ],
        "ы" | "и" => vec![r(F, false, Case::Genitive, false)],
        "у" | "ю" => vec![r(F, false, Case::Accusative, false), r(M, false, Case::Dative, false)],
        "е" => vec![
            r(F, false, Case::Dative, false),
            r(F, false, Case::Prepositional, false),
            r(M, false, Case::Prepositional, false),
        ],
        "о" => vec![r(N, false, Case::Nominative, false), r(N, false, Case::Accusative, false)],
        "ель" => vec![
            r(M, false, Case::Nominative, false),
            r(M, false, Case::Accusative, false),
            r(F, false, Case::Nominative, false),
            r(F, false, Case::Accusative, false),
            r(F, true, Case::Genitive, false),
            r(F, true, Case::Accusative, true),
        ],
        "ь" => vec![
            r(M, false, Case::Nominative, false),
            r(M, false, Case::Accusative, false),
            r(F, false, Case::Nominative, false),
            r(F, false, Case::Accusative, false),
        ],
        "й" => vec![r(M, false, Case::Nominative, false), r(M, false, Case::Accusative, false)],
        _ => return None,
    })
}

pub fn guess_noun_readings(word: &str) -> Vec<NounReading> {
    if word.chars().count() < 3 || !cyrillic_word(word) || looks_like_adjective(word) {
        return Vec::new();
    }
    const VERB_ENDINGS: [&str; 11] = ["ет", "ит", "ут", "ют", "ешь", "ишь", "тся", "ться", "ся", "сь", ""];
    if VERB_ENDINGS[..10].iter().any(|e| ends_with(word, e)) {
        return Vec::new();
    }
    const TABLE_ORDER: [&str; 27] = [
        "ами", "ями", "ам", "ям", "ах", "ях", "ов", "ев", "ёв", "ей", "ий", "ой", "ом", "ем", "ём", "ие",
        "ье", "а", "я", "ы", "и", "у", "ю", "е", "о", "ель", "ь",
    ];
    for ending in TABLE_ORDER {
        if ends_with(word, ending) {
            if let Some(readings) = ending_readings(ending) {
                return readings;
            }
        }
    }
    if ends_with(word, "й") {
        if let Some(readings) = ending_readings("й") {
            return readings;
        }
    }
    const VOWELS: [&str; 11] = ["а", "е", "ё", "и", "о", "у", "ы", "э", "ю", "я", "ъ"];
    if VOWELS.iter().any(|v| ends_with(word, v)) {
        return Vec::new();
    }
    vec![
        NounReading { gender: Gender::Masculine, plural: false, case: Case::Nominative, animate: false },
        NounReading { gender: Gender::Masculine, plural: false, case: Case::Accusative, animate: false },
        NounReading { gender: Gender::Masculine, plural: true, case: Case::Genitive, animate: false },
    ]
}

pub fn adjective_cases(word: &str) -> Vec<Case> {
    if !looks_like_adjective(word) {
        return Vec::new();
    }
    let mut w = word;
    if w.ends_with("ся") {
        w = &w[..w.len() - "ся".len()];
    }
    let ends = |a: &str, b: &str| ends_with(w, a) || ends_with(w, b);
    if ends("ыми", "ими") {
        return vec![Case::Instrumental];
    }
    if ends("ым", "им") {
        return vec![Case::Dative, Case::Instrumental];
    }
    if ends("ому", "ему") {
        return vec![Case::Dative];
    }
    if ends("ого", "его") {
        return vec![Case::Genitive, Case::Accusative];
    }
    if ends("ом", "ем") {
        return vec![Case::Prepositional];
    }
    if ends("ых", "их") {
        return vec![Case::Genitive, Case::Accusative, Case::Prepositional];
    }
    if ends("ой", "ей") {
        return vec![
            Case::Nominative,
            Case::Accusative,
            Case::Genitive,
            Case::Dative,
            Case::Instrumental,
            Case::Prepositional,
        ];
    }
    if ends("ую", "юю") {
        return vec![Case::Accusative];
    }
    if ends("ая", "яя") {
        return vec![Case::Nominative];
    }
    vec![Case::Nominative, Case::Accusative]
}

pub fn oblique_adjective_cases(word: &str) -> Vec<Case> {
    let cases = adjective_cases(word);
    let direct = cases
        .iter()
        .any(|c| matches!(c, Case::Nominative | Case::Accusative | Case::Genitive));
    if direct {
        Vec::new()
    } else {
        cases
    }
}

pub fn oblique_adjective_readings(word: &str) -> Vec<NounReading> {
    let mut readings = Vec::new();
    for case in oblique_adjective_cases(word) {
        let plural_ending =
            ends_with(word, "ми") || ends_with(word, "мся") || ends_with(word, "ым") || ends_with(word, "им");
        if plural_ending {
            readings.push(NounReading { gender: Gender::Masculine, plural: true, case, animate: false });
        }
        if !ends_with(word, "ми") && (!plural_ending || case == Case::Instrumental) {
            readings.push(NounReading { gender: Gender::Masculine, plural: false, case, animate: false });
        }
    }
    readings
}

pub fn substantive_readings(word: &str) -> Vec<NounReading> {
    if !looks_like_adjective(word) {
        return Vec::new();
    }
    if ends_with(word, "ого") || ends_with(word, "его") {
        return vec![
            NounReading { gender: Gender::Masculine, plural: false, case: Case::Genitive, animate: false },
            NounReading { gender: Gender::Masculine, plural: false, case: Case::Accusative, animate: true },
        ];
    }
    if ends_with(word, "ых") || ends_with(word, "их") {
        return vec![
            NounReading { gender: Gender::Masculine, plural: true, case: Case::Genitive, animate: false },
            NounReading { gender: Gender::Masculine, plural: true, case: Case::Accusative, animate: true },
        ];
    }
    Vec::new()
}

pub fn read_number(value: u64, reading: &NumeralReading) -> String {
    if reading.ordinal {
        return numerals::ordinal(value, reading.case, reading.gender, reading.plural);
    }
    if reading.animate {
        if count_form_of(value) == CountForm::Few {
            return numerals::cardinal(value, Case::Genitive, reading.gender);
        }
        let number = numerals::cardinal(value, Case::Accusative, reading.gender);
        let last = number.rfind(' ').map(|p| p + 1).unwrap_or(0);
        return format!("{}{}", &number[..last], numerals::cardinal(1, Case::Genitive, reading.gender));
    }
    numerals::cardinal(value, reading.case, reading.gender)
}

fn is_cardinal_suffix(suffix: &str) -> bool {
    const CARDINAL: [&str; 10] = ["х", "ух", "ёх", "ех", "и", "ти", "ми", "мя", "ью", "умя"];
    CARDINAL.contains(&suffix)
}

pub fn agree(value: u64, context: &NumberContext) -> NumeralReading {
    let mut readings: Vec<NumeralReading> = Vec::new();
    for ordinal in [false, true] {
        for case_index in 0..6 {
            for gender in [Gender::Masculine, Gender::Feminine, Gender::Neuter] {
                for plural in [false, true] {
                    if !ordinal && plural {
                        continue;
                    }
                    let case = Case::from_index(case_index);
                    readings.push(NumeralReading { ordinal, case, gender, plural, animate: false });
                    if !ordinal && case == Case::Accusative && gender == Gender::Masculine {
                        readings.push(NumeralReading {
                            ordinal: false,
                            case,
                            gender,
                            plural: false,
                            animate: true,
                        });
                    }
                }
            }
        }
    }

    // «1-го», «3-комнатную»: суффикс читается как прилагательное — одушевлённость не в счёт
    if !context.suffix.is_empty() {
        readings.retain(|r| !r.animate);
    }
    let mut by_suffix = false;
    if !context.suffix.is_empty() {
        let suffix = lookup_key(&context.suffix);
        let cardinal_suffix = is_cardinal_suffix(&suffix);
        let mut matching: Vec<NumeralReading> = Vec::new();
        for preferred in [true, false] {
            for reading in &readings {
                if (reading.ordinal != cardinal_suffix || !preferred)
                    && lookup_key(&read_number(value, reading)).ends_with(&suffix)
                {
                    matching.push(*reading);
                }
            }
            if !matching.is_empty() {
                break;
            }
        }
        if !matching.is_empty() {
            readings = matching;
            by_suffix = true;
        }
    }
    if !by_suffix {
        let fits_noun = |r: &NumeralReading| context.noun.iter().any(|n| fits(value, r, n));
        let ordinal_only = context.ordinal_use == OrdinalUse::None
            && !context.noun_guessed
            && !readings.iter().any(|r| !r.ordinal && fits_noun(r))
            && readings.iter().any(|r| r.ordinal && !r.plural && fits_noun(r));
        readings.retain(|r| {
            !(r.plural || (r.ordinal && context.ordinal_use == OrdinalUse::None && !ordinal_only))
        });
    }
    let noun_weight = if context.noun_guessed { 2 } else { 5 };
    let governed_weight = if context.governed_weak { 1 } else { 4 };
    let weight = |r: &NumeralReading| -> i32 {
        let mut total = 0;
        if context.noun.iter().any(|n| fits(value, r, n)) {
            total += noun_weight;
        }
        if context.governed.contains(&r.case) {
            total += governed_weight;
        }
        total
    };
    let mut best_weight = 0;
    for r in &readings {
        best_weight = best_weight.max(weight(r));
    }

    readings.retain(|r| weight(r) == best_weight);
    if !by_suffix {
        let has = |pred: &dyn Fn(&NumeralReading) -> bool| readings.iter().any(pred);
        let mut ordinal = false;
        if context.ordinal_use == OrdinalUse::Always {
            ordinal = has(&|r| r.ordinal)
                && !(count_form_of(value) != CountForm::One && has(&|r| !r.ordinal));
        } else if context.ordinal_use == OrdinalUse::Oblique {
            ordinal = has(&|r| r.ordinal && (value >= K_MIN_CALENDAR_YEAR || r.case == Case::Prepositional))
                || !has(&|r| !r.ordinal);
        }
        // Narrow: если под условие не подошло ни одно чтение, оставляем как было.
        let kept: Vec<NumeralReading> = readings.iter().copied().filter(|r| r.ordinal == ordinal).collect();
        if !kept.is_empty() {
            readings = kept;
        }
    }
    const CASE_ORDER: [Case; 6] = [
        Case::Nominative,
        Case::Accusative,
        Case::Genitive,
        Case::Prepositional,
        Case::Dative,
        Case::Instrumental,
    ];
    let rank = |r: &NumeralReading| -> (usize, usize, bool, usize) {
        let governed_pos = context
            .governed
            .iter()
            .position(|c| *c == r.case)
            .unwrap_or(context.governed.len());
        let case_pos = CASE_ORDER.iter().position(|c| *c == r.case).unwrap_or(6);
        (governed_pos, case_pos, r.plural, r.gender.index())
    };
    *readings
        .iter()
        .min_by_key(|r| rank(r))
        .unwrap_or(&NumeralReading { ordinal: false, case: Case::Nominative, gender: Gender::Masculine, plural: false, animate: false })
}

pub fn counted_noun(noun: &Noun, value: u64, reading: &NumeralReading) -> String {
    let case_index = reading.case.index();
    if reading.ordinal {
        return if reading.plural {
            noun.plural[case_index].clone()
        } else {
            noun.singular[case_index].clone()
        };
    }
    if is_round_thousands(value) {
        return noun.plural[Case::Genitive.index()].clone();
    }
    let direct = is_direct(reading.case);
    match count_form_of(value) {
        CountForm::One => noun.singular[case_index].clone(),
        CountForm::Few => {
            if direct {
                noun.count.clone()
            } else {
                noun.plural[case_index].clone()
            }
        }
        CountForm::Many => {
            if direct {
                noun.plural[Case::Genitive.index()].clone()
            } else {
                noun.plural[case_index].clone()
            }
        }
    }
}

pub fn noun_after_decimal(noun: &Noun) -> String {
    noun.singular[Case::Genitive.index()].clone()
}
