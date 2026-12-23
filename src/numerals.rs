//! Русские числительные с ударениями (порт `numerals.cpp`): количественные, порядковые, дроби, составные основы.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Nominative = 0,
    Genitive = 1,
    Dative = 2,
    Accusative = 3,
    Instrumental = 4,
    Prepositional = 5,
}

impl Case {
    pub fn from_index(i: usize) -> Case {
        match i {
            1 => Case::Genitive,
            2 => Case::Dative,
            3 => Case::Accusative,
            4 => Case::Instrumental,
            5 => Case::Prepositional,
            _ => Case::Nominative,
        }
    }
    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gender {
    Masculine = 0,
    Feminine = 1,
    Neuter = 2,
}

impl Gender {
    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountForm {
    One,
    Few,
    Many,
}

pub fn count_form_of(value: u64) -> CountForm {
    let last_two = value % 100;
    let last = value % 10;
    if (11..=14).contains(&last_two) {
        return CountForm::Many;
    }
    if last == 1 {
        return CountForm::One;
    }
    if (2..=4).contains(&last) {
        return CountForm::Few;
    }
    CountForm::Many
}

type Forms = [&'static str; 6];

const ZERO: Forms = ["ноль", "нул+я", "нул+ю", "ноль", "нулём", "нул+е"];

const ONE: [Forms; 3] = [
    ["од+ин", "одног+о", "одном+у", "од+ин", "одн+им", "одн+ом"],
    ["одн+а", "одн+ой", "одн+ой", "одн+у", "одн+ой", "одн+ой"],
    ["одн+о", "одног+о", "одном+у", "одн+о", "одн+им", "одн+ом"],
];

const TWO_FEMININE: Forms = ["две", "двух", "двум", "две", "двум+я", "двух"];

const UNITS: [Forms; 20] = [
    ["", "", "", "", "", ""],
    ["", "", "", "", "", ""],
    ["два", "двух", "двум", "два", "двум+я", "двух"],
    ["три", "трёх", "трём", "три", "трем+я", "трёх"],
    ["чет+ыре", "четырёх", "четырём", "чет+ыре", "четырьм+я", "четырёх"],
    ["пять", "пят+и", "пят+и", "пять", "пять+ю", "пят+и"],
    ["шесть", "шест+и", "шест+и", "шесть", "шесть+ю", "шест+и"],
    ["семь", "сем+и", "сем+и", "семь", "семь+ю", "сем+и"],
    ["в+осемь", "восьм+и", "восьм+и", "в+осемь", "восемь+ю", "восьм+и"],
    ["д+евять", "девят+и", "девят+и", "д+евять", "девять+ю", "девят+и"],
    ["д+есять", "десят+и", "десят+и", "д+есять", "десять+ю", "десят+и"],
    ["од+иннадцать", "од+иннадцати", "од+иннадцати", "од+иннадцать", "од+иннадцатью", "од+иннадцати"],
    ["двен+адцать", "двен+адцати", "двен+адцати", "двен+адцать", "двен+адцатью", "двен+адцати"],
    ["трин+адцать", "трин+адцати", "трин+адцати", "трин+адцать", "трин+адцатью", "трин+адцати"],
    ["чет+ырнадцать", "чет+ырнадцати", "чет+ырнадцати", "чет+ырнадцать", "чет+ырнадцатью", "чет+ырнадцати"],
    ["пятн+адцать", "пятн+адцати", "пятн+адцати", "пятн+адцать", "пятн+адцатью", "пятн+адцати"],
    ["шестн+адцать", "шестн+адцати", "шестн+адцати", "шестн+адцать", "шестн+адцатью", "шестн+адцати"],
    ["семн+адцать", "семн+адцати", "семн+адцати", "семн+адцать", "семн+адцатью", "семн+адцати"],
    ["восемн+адцать", "восемн+адцати", "восемн+адцати", "восемн+адцать", "восемн+адцатью", "восемн+адцати"],
    ["девятн+адцать", "девятн+адцати", "девятн+адцати", "девятн+адцать", "девятн+адцатью", "девятн+адцати"],
];

const TENS: [Forms; 10] = [
    ["", "", "", "", "", ""],
    ["", "", "", "", "", ""],
    ["дв+адцать", "двадцат+и", "двадцат+и", "дв+адцать", "двадцать+ю", "двадцат+и"],
    ["тр+идцать", "тридцат+и", "тридцат+и", "тр+идцать", "тридцать+ю", "тридцат+и"],
    ["с+орок", "сорок+а", "сорок+а", "с+орок", "сорок+а", "сорок+а"],
    ["пятьдес+ят", "пят+идесяти", "пят+идесяти", "пятьдес+ят", "пять+юдесятью", "пят+идесяти"],
    ["шестьдес+ят", "шест+идесяти", "шест+идесяти", "шестьдес+ят", "шесть+юдесятью", "шест+идесяти"],
    ["с+емьдесят", "сем+идесяти", "сем+идесяти", "с+емьдесят", "семь+юдесятью", "сем+идесяти"],
    ["в+осемьдесят", "восьм+идесяти", "восьм+идесяти", "в+осемьдесят", "восемь+юдесятью", "восьм+идесяти"],
    ["девян+осто", "девян+оста", "девян+оста", "девян+осто", "девян+оста", "девян+оста"],
];

const HUNDREDS: [Forms; 10] = [
    ["", "", "", "", "", ""],
    ["сто", "ста", "ста", "сто", "ста", "ста"],
    ["дв+ести", "двухс+от", "двумст+ам", "дв+ести", "двумяст+ами", "двухст+ах"],
    ["тр+иста", "трёхс+от", "трёмст+ам", "тр+иста", "тремяст+ами", "трёхст+ах"],
    ["чет+ыреста", "четырёхс+от", "четырёмст+ам", "чет+ыреста", "четырьмяст+ами", "четырёхст+ах"],
    ["пятьс+от", "пятис+от", "пятист+ам", "пятьс+от", "пятьюст+ами", "пятист+ах"],
    ["шестьс+от", "шестис+от", "шестист+ам", "шестьс+от", "шестьюст+ами", "шестист+ах"],
    ["семьс+от", "семис+от", "семист+ам", "семьс+от", "семьюст+ами", "семист+ах"],
    ["восемьс+от", "восьмис+от", "восьмист+ам", "восемьс+от", "восемьюст+ами", "восьмист+ах"],
    ["девятьс+от", "девятис+от", "девятист+ам", "девятьс+от", "девятьюст+ами", "девятист+ах"],
];

struct GroupNoun {
    gender: Gender,
    singular: Forms,
    plural: Forms,
    ordinal_stem: &'static str,
}

const GROUP_NOUNS: [GroupNoun; 5] = [
    GroupNoun { gender: Gender::Masculine, singular: [""; 6], plural: [""; 6], ordinal_stem: "" },
    GroupNoun {
        gender: Gender::Feminine,
        singular: ["т+ысяча", "т+ысячи", "т+ысяче", "т+ысячу", "т+ысячей", "т+ысяче"],
        plural: ["т+ысячи", "т+ысяч", "т+ысячам", "т+ысячи", "т+ысячами", "т+ысячах"],
        ordinal_stem: "т+ысячн",
    },
    GroupNoun {
        gender: Gender::Masculine,
        singular: ["милли+он", "милли+она", "милли+ону", "милли+он", "милли+оном", "милли+оне"],
        plural: ["милли+оны", "милли+онов", "милли+онам", "милли+оны", "милли+онами", "милли+онах"],
        ordinal_stem: "милли+онн",
    },
    GroupNoun {
        gender: Gender::Masculine,
        singular: ["милли+ард", "милли+арда", "милли+арду", "милли+ард", "милли+ардом", "милли+арде"],
        plural: ["милли+арды", "милли+ардов", "милли+ардам", "милли+арды", "милли+ардами", "милли+ардах"],
        ordinal_stem: "милли+ардн",
    },
    GroupNoun {
        gender: Gender::Masculine,
        singular: ["трилли+он", "трилли+она", "трилли+ону", "трилли+он", "трилли+оном", "трилли+оне"],
        plural: ["трилли+оны", "трилли+онов", "трилли+онам", "трилли+оны", "трилли+онами", "трилли+онах"],
        ordinal_stem: "трилли+онн",
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum OrdinalType {
    Stem,
    Ending,
    Soft,
}

impl OrdinalType {
    fn index(self) -> usize {
        match self {
            OrdinalType::Stem => 0,
            OrdinalType::Ending => 1,
            OrdinalType::Soft => 2,
        }
    }
}

struct OrdinalStem {
    stem: &'static str,
    kind: OrdinalType,
}

const PLURAL_ENDINGS: usize = 3;

const ORDINAL_ENDINGS: [[Forms; 4]; 3] = [
    [
        ["ый", "ого", "ому", "ый", "ым", "ом"],
        ["ая", "ой", "ой", "ую", "ой", "ой"],
        ["ое", "ого", "ому", "ое", "ым", "ом"],
        ["ые", "ых", "ым", "ые", "ыми", "ых"],
    ],
    [
        ["+ой", "+ого", "+ому", "+ой", "+ым", "+ом"],
        ["+ая", "+ой", "+ой", "+ую", "+ой", "+ой"],
        ["+ое", "+ого", "+ому", "+ое", "+ым", "+ом"],
        ["+ые", "+ых", "+ым", "+ые", "+ыми", "+ых"],
    ],
    [
        ["ий", "ьего", "ьему", "ий", "ьим", "ьем"],
        ["ья", "ьей", "ьей", "ью", "ьей", "ьей"],
        ["ье", "ьего", "ьему", "ье", "ьим", "ьем"],
        ["ьи", "ьих", "ьим", "ьи", "ьими", "ьих"],
    ],
];

const fn o(stem: &'static str, kind: OrdinalType) -> OrdinalStem {
    OrdinalStem { stem, kind }
}

const ORDINAL_UNITS: [OrdinalStem; 20] = [
    o("нулев", OrdinalType::Ending),
    o("п+ерв", OrdinalType::Stem),
    o("втор", OrdinalType::Ending),
    o("тр+ет", OrdinalType::Soft),
    o("четвёрт", OrdinalType::Stem),
    o("п+ят", OrdinalType::Stem),
    o("шест", OrdinalType::Ending),
    o("седьм", OrdinalType::Ending),
    o("восьм", OrdinalType::Ending),
    o("дев+ят", OrdinalType::Stem),
    o("дес+ят", OrdinalType::Stem),
    o("од+иннадцат", OrdinalType::Stem),
    o("двен+адцат", OrdinalType::Stem),
    o("трин+адцат", OrdinalType::Stem),
    o("чет+ырнадцат", OrdinalType::Stem),
    o("пятн+адцат", OrdinalType::Stem),
    o("шестн+адцат", OrdinalType::Stem),
    o("семн+адцат", OrdinalType::Stem),
    o("восемн+адцат", OrdinalType::Stem),
    o("девятн+адцат", OrdinalType::Stem),
];

const ORDINAL_TENS: [OrdinalStem; 10] = [
    o("", OrdinalType::Stem),
    o("", OrdinalType::Stem),
    o("двадц+ат", OrdinalType::Stem),
    o("тридц+ат", OrdinalType::Stem),
    o("сороков", OrdinalType::Ending),
    o("пятидес+ят", OrdinalType::Stem),
    o("шестидес+ят", OrdinalType::Stem),
    o("семидес+ят", OrdinalType::Stem),
    o("восьмидес+ят", OrdinalType::Stem),
    o("девян+ост", OrdinalType::Stem),
];

const ORDINAL_HUNDREDS: [OrdinalStem; 10] = [
    o("", OrdinalType::Stem),
    o("с+от", OrdinalType::Stem),
    o("двухс+от", OrdinalType::Stem),
    o("трёхс+от", OrdinalType::Stem),
    o("четырёхс+от", OrdinalType::Stem),
    o("пятис+от", OrdinalType::Stem),
    o("шестис+от", OrdinalType::Stem),
    o("семис+от", OrdinalType::Stem),
    o("восьмис+от", OrdinalType::Stem),
    o("девятис+от", OrdinalType::Stem),
];

const WHOLE_STEM: OrdinalStem = o("ц+ел", OrdinalType::Stem);
const FRACTION_STEMS: [OrdinalStem; 4] = [
    o("", OrdinalType::Stem),
    o("дес+ят", OrdinalType::Stem),
    o("с+от", OrdinalType::Stem),
    o("т+ысячн", OrdinalType::Stem),
];

fn append_word(text: &mut String, word: &str) {
    if !text.is_empty() {
        text.push(' ');
    }
    text.push_str(word);
}

fn unit_word(value: usize, case_index: usize, gender: Gender) -> &'static str {
    if value == 1 {
        return ONE[gender.index()][case_index];
    }
    if value == 2 && gender == Gender::Feminine {
        return TWO_FEMININE[case_index];
    }
    UNITS[value][case_index]
}

fn append_triple(text: &mut String, value: usize, case_index: usize, gender: Gender) {
    if value >= 100 {
        append_word(text, HUNDREDS[value / 100][case_index]);
    }
    let mut rest = value % 100;
    if rest >= 20 {
        append_word(text, TENS[rest / 10][case_index]);
        rest %= 10;
    }
    if rest > 0 {
        append_word(text, unit_word(rest, case_index, gender));
    }
}

fn is_direct_case(case_index: usize) -> bool {
    case_index == Case::Nominative.index() || case_index == Case::Accusative.index()
}

const GENITIVE: usize = 1;
const NOMINATIVE: usize = 0;

fn append_group(text: &mut String, group: usize, value: usize, case_index: usize, gender: Gender) {
    if group == 0 {
        append_triple(text, value, case_index, gender);
        return;
    }
    let noun = &GROUP_NOUNS[group];
    if value != 1 || !text.is_empty() {
        append_triple(text, value, case_index, noun.gender);
    }
    match count_form_of(value as u64) {
        CountForm::One => append_word(text, noun.singular[case_index]),
        CountForm::Few => append_word(
            text,
            if is_direct_case(case_index) {
                noun.singular[GENITIVE]
            } else {
                noun.plural[case_index]
            },
        ),
        CountForm::Many => append_word(
            text,
            if is_direct_case(case_index) {
                noun.plural[GENITIVE]
            } else {
                noun.plural[case_index]
            },
        ),
    }
}

pub const MAX_NUMERAL: u64 = 999_999_999_999_999;

fn split_groups(mut value: u64) -> [usize; 5] {
    let mut groups = [0usize; 5];
    for g in groups.iter_mut() {
        *g = (value % 1000) as usize;
        value /= 1000;
    }
    groups
}

fn decline_ordinal(ordinal: &OrdinalStem, case_index: usize, endings: usize) -> String {
    let mut word = String::from(ordinal.stem);
    word.push_str(ORDINAL_ENDINGS[ordinal.kind.index()][endings][case_index]);
    word
}

fn counted_feminine(adjective: &OrdinalStem, count: u64, case_index: usize) -> String {
    if count_form_of(count) == CountForm::One {
        return decline_ordinal(adjective, case_index, Gender::Feminine.index());
    }
    decline_ordinal(
        adjective,
        if is_direct_case(case_index) { GENITIVE } else { case_index },
        PLURAL_ENDINGS,
    )
}

fn append_without_stress(text: &mut String, word: &str) {
    for ch in word.chars() {
        if ch != '+' {
            text.push(ch);
        }
    }
}

fn compound_prefix_of(value: usize) -> String {
    let mut prefix = String::new();
    if value >= 100 {
        let hundred = value / 100;
        append_without_stress(&mut prefix, if hundred == 1 { "сто" } else { HUNDREDS[hundred][GENITIVE] });
    }
    let mut rest = value % 100;
    if rest >= 20 {
        let ten = rest / 10;
        append_without_stress(&mut prefix, if ten == 9 { "девяносто" } else { TENS[ten][GENITIVE] });
        rest %= 10;
    }
    if rest == 1 {
        prefix.push_str("одно");
    } else if rest > 1 {
        append_without_stress(&mut prefix, UNITS[rest][GENITIVE]);
    }
    prefix
}

pub fn cardinal(value: u64, grammatical_case: Case, gender: Gender) -> String {
    if value > MAX_NUMERAL {
        return String::new();
    }
    let groups = split_groups(value);
    let case_index = grammatical_case.index();
    if value == 0 {
        return ZERO[case_index].to_string();
    }
    let mut text = String::new();
    for group in (0..5).rev() {
        if groups[group] != 0 {
            append_group(&mut text, group, groups[group], case_index, gender);
        }
    }
    text
}

pub fn ordinal(value: u64, grammatical_case: Case, gender: Gender, plural: bool) -> String {
    if value > MAX_NUMERAL {
        return String::new();
    }
    let groups = split_groups(value);
    let case_index = grammatical_case.index();
    let endings = if plural { PLURAL_ENDINGS } else { gender.index() };
    if value == 0 {
        return decline_ordinal(&ORDINAL_UNITS[0], case_index, endings);
    }
    let mut last_group = 0usize;
    while groups[last_group] == 0 {
        last_group += 1;
    }
    let mut text = String::new();
    for group in (last_group + 1..5).rev() {
        if groups[group] != 0 {
            append_group(&mut text, group, groups[group], NOMINATIVE, Gender::Masculine);
        }
    }
    let last = groups[last_group];
    if last_group > 0 {
        let mut word = if last == 1 { String::new() } else { compound_prefix_of(last) };
        word.push_str(&decline_ordinal(
            &OrdinalStem {
                stem: GROUP_NOUNS[last_group].ordinal_stem,
                kind: OrdinalType::Stem,
            },
            case_index,
            endings,
        ));
        append_word(&mut text, &word);
        return text;
    }
    let hundreds = last / 100;
    let rest = last % 100;
    if rest == 0 {
        append_word(&mut text, &decline_ordinal(&ORDINAL_HUNDREDS[hundreds], case_index, endings));
        return text;
    }
    if hundreds > 0 {
        append_word(&mut text, HUNDREDS[hundreds][NOMINATIVE]);
    }
    if rest < 20 {
        append_word(&mut text, &decline_ordinal(&ORDINAL_UNITS[rest], case_index, endings));
    } else if rest.is_multiple_of(10) {
        append_word(&mut text, &decline_ordinal(&ORDINAL_TENS[rest / 10], case_index, endings));
    } else {
        append_word(&mut text, TENS[rest / 10][NOMINATIVE]);
        append_word(&mut text, &decline_ordinal(&ORDINAL_UNITS[rest % 10], case_index, endings));
    }
    text
}

pub fn decimal(whole: u64, fraction_digits: &str, grammatical_case: Case) -> String {
    if fraction_digits.is_empty() || fraction_digits.len() > 3 {
        return String::new();
    }
    let mut numerator: u64 = 0;
    for ch in fraction_digits.chars() {
        if !ch.is_ascii_digit() {
            return String::new();
        }
        numerator = numerator * 10 + (ch as u64 - '0' as u64);
    }
    let case_index = grammatical_case.index();
    let mut text = cardinal(whole, grammatical_case, Gender::Feminine);
    append_word(&mut text, &counted_feminine(&WHOLE_STEM, whole, case_index));
    append_word(&mut text, &cardinal(numerator, grammatical_case, Gender::Feminine));
    append_word(
        &mut text,
        &counted_feminine(&FRACTION_STEMS[fraction_digits.len()], numerator, case_index),
    );
    text
}

pub fn compound_prefix(value: u64) -> String {
    if !(1..=999).contains(&value) {
        return String::new();
    }
    compound_prefix_of(value as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basics() {
        assert_eq!(cardinal(0, Case::Nominative, Gender::Masculine), "ноль");
        assert_eq!(cardinal(1, Case::Dative, Gender::Masculine), "одном+у");
        assert_eq!(cardinal(21, Case::Nominative, Gender::Masculine), "дв+адцать од+ин");
        assert_eq!(cardinal(22, Case::Genitive, Gender::Masculine), "двадцат+и двух");
        assert_eq!(cardinal(2024, Case::Prepositional, Gender::Masculine), "двух т+ысячах двадцат+и четырёх");
        assert_eq!(ordinal(2024, Case::Prepositional, Gender::Masculine, false), "две т+ысячи дв+адцать четвёртом");
        assert_eq!(ordinal(1990, Case::Nominative, Gender::Masculine, true), "т+ысяча девятьс+от девян+остые");
        assert_eq!(decimal(15, "6", Case::Nominative), "пятн+адцать ц+елых шесть дес+ятых");
    }
}
