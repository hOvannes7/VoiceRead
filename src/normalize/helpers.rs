//! Общие помощники Normalization.

use super::*;

impl<'a> Normalization<'a> {
    pub(super) fn is_number(&self, index: usize) -> bool {
        index < self.tokens.len() && self.tokens[index].kind == TokenType::Number
    }

    pub(super) fn is_word(&self, index: usize) -> bool {
        index < self.tokens.len() && self.tokens[index].kind == TokenType::Word
    }

    pub(super) fn is_sentence_end(&self, index: usize) -> bool {
        self.is_symbol(index, ".") || self.is_symbol(index, "!") || self.is_symbol(index, "?") || self.is_symbol(index, "…")
    }

    pub(super) fn is_symbol(&self, index: usize, symbol: &str) -> bool {
        index < self.tokens.len() && self.tokens[index].kind == TokenType::Symbol && self.tokens[index].text == symbol
    }

    /// Без пробела перед токеном.
    pub(super) fn glued(&self, index: usize) -> bool {
        index < self.tokens.len() && !self.tokens[index].space
    }

    /// Знак перед числом: «-5» в начале или после пробела/знака, «1-2» и «-7°» — нет.
    pub(super) fn is_sign(&self, index: usize) -> bool {
        if !(self.is_symbol(index, "-") || self.is_symbol(index, "−") || self.is_symbol(index, "+"))
            || !self.is_number(index + 1)
            || !self.glued(index + 1)
        {
            return false;
        }
        index == 0 || self.tokens[index].space || self.tokens[index - 1].kind == TokenType::Symbol
    }

    pub(super) fn noun_by_lemma(&self, lemma: &str) -> Option<usize> {
        self.lexicon.noun_by_lemma(lemma)
    }

    /// Единица измерения с токена `index`: самое длинное совпадение (с точкой-сокращением).
    pub(super) fn match_unit(&self, index: usize) -> Option<(Unit, usize)> {
        const MAX_UNIT_TOKENS: usize = 6;
        let mut best: Option<Unit> = None;
        let mut end = index;
        let mut abbreviation = String::new();
        let mut current = index;
        while current < self.tokens.len() && current < index + MAX_UNIT_TOKENS {
            if self.tokens[current].kind == TokenType::Number {
                break;
            }
            if current > index && !self.glued(current) {
                abbreviation.push(' ');
            }
            abbreviation.push_str(&self.tokens[current].text);
            if let Some(unit) = self.lexicon.find_unit(&abbreviation) {
                best = Some(unit.clone());
                end = current + 1;
            }
            current += 1;
        }
        let best = best?;
        let first = &self.tokens[index];
        const LETTER_WORDS: [&str; 7] = ["с", "в", "к", "о", "у", "а", "и"];
        if end == index + 1 && first.kind == TokenType::Word && LETTER_WORDS.contains(&first.lower.as_str()) {
            let mut after = end;
            if self.is_symbol(after, ".") && self.glued(after) {
                after += 1;
            }
            // «14 мин 26 с»: секунды после минут.
            let mut unit_before = if index >= 2 && self.is_number(index - 1) { index - 2 } else { 0 };
            if unit_before > 0 && self.is_symbol(unit_before, ".") {
                unit_before -= 1;
            }
            let minutes = self.noun_by_lemma("минута");
            let previous = if unit_before > 0 && self.is_word(unit_before) {
                self.lexicon.find_unit(&self.tokens[unit_before].text).map(|u| u.noun)
            } else {
                None
            };
            let after_minutes = previous.is_some() && minutes == previous && Some(best.noun) != minutes;
            if (self.is_word(after) || self.is_number(after)) && !after_minutes {
                return None;
            }
        }
        Some((best, self.skip_abbreviation_dot(end)))
    }

    /// Заглавная буква на токене `index`, в том числе после кавычек и скобок: «Доставка», «„Доставка».
    pub(super) fn capital_at(&self, index: usize) -> bool {
        let mut i = index;
        while i < self.tokens.len()
            && self.tokens[i].kind == TokenType::Symbol
            && matches!(self.tokens[i].text.as_str(), "«" | "\"" | "„" | "“" | "(")
        {
            i += 1;
        }
        self.is_word(i) && starts_upper(&self.tokens[i])
    }

    /// Пропускает точку сокращения, если она не кончает предложение.
    pub(super) fn skip_abbreviation_dot(&self, index: usize) -> usize {
        let ends_sentence = index + 1 >= self.tokens.len() || self.capital_at(index + 1);
        if self.is_symbol(index, ".") && self.glued(index) && !ends_sentence {
            index + 1
        } else {
            index
        }
    }

    pub(super) fn is_day_part(&self, index: usize) -> bool {
        self.is_word(index) && self.lexicon.is_service_word("day_part", &self.tokens[index].lower)
    }

    pub(super) fn previous_word_in(&self, index: usize, section: &str) -> bool {
        let mut i = index;
        if i > 1 && self.is_symbol(i - 1, ".") && !self.tokens[i - 1].space && self.tokens[i].space {
            i -= 1;
            return self.is_word(i - 1) && self.lexicon.is_service_word(section, &self.tokens[i - 1].lower);
        }
        i > 0 && self.tokens[i].space && self.is_word(i - 1) && self.lexicon.is_service_word(section, &self.tokens[i - 1].lower)
    }

    pub(super) fn is_mass_word(&self, index: usize) -> bool {
        self.previous_word_in(index, "mass")
    }

    pub(super) fn is_version_word(&self, index: usize) -> bool {
        self.previous_word_in(index, "version")
    }

    pub(super) fn is_counting_word(&self, index: usize) -> bool {
        self.previous_word_in(index, "counting")
    }

    pub(super) fn is_multipler(&self, noun: usize) -> bool {
        ["тысяча", "миллион", "миллиард", "триллион"]
            .iter()
            .any(|lemma| self.noun_by_lemma(lemma) == Some(noun))
    }

    /// Числительное после «лампа»: это имя, а не счёт.
    pub(super) fn is_label(&self, index: usize) -> bool {
        if index == 0 || !self.tokens[index].space {
            return false;
        }
        if self.is_symbol(index - 1, "№") {
            return true;
        }
        if index >= 2 && self.is_symbol(index - 1, ".") && self.glued(index - 1) && self.is_word(index - 2) {
            if let Some(abbrs) = self.lexicon.find_abbreviation(&format!("{}.", self.tokens[index - 2].lower)) {
                if abbrs.iter().any(|a| a.noun.is_some() && a.condition == AbbrCondition::Number) {
                    return true;
                }
            }
        }
        if self.is_word(index - 1) {
            if let Some(m) = self.lexicon.find_noun(&self.tokens[index - 1].lower) {
                return self.lexicon.nouns[m.noun].label;
            }
        }
        false
    }

    pub(super) fn is_latin_word(&self, index: usize) -> bool {
        if !self.is_word(index) {
            return false;
        }
        self.tokens[index].text.chars().next().map(is_latin_letter).unwrap_or(false)
    }

    pub(super) fn is_ordinal_noun(&self, index: usize) -> bool {
        if !self.is_word(index) {
            return false;
        }
        self.lexicon
            .find_noun(&self.tokens[index].lower)
            .map(|m| self.lexicon.nouns[m.noun].ordinal_use != OrdinalUse::None)
            .unwrap_or(false)
    }

    pub(super) fn is_list_item(&self, index: usize) -> bool {
        self.is_number(index)
            && self.tokens[index].line_start
            && self.tokens[index].text.len() <= 2
            && (self.is_symbol(index + 1, ".") || self.is_symbol(index + 1, ")"))
            && self.glued(index + 1)
            && self.is_word(index + 2)
            && self.tokens[index + 2].space
            && starts_upper(&self.tokens[index + 2])
    }

    /// «нас было 3»: слово о количестве людей прямо перед числом.
    pub(super) fn counts_persons(&self, index: usize) -> bool {
        for back in 1..=2usize {
            if back > index || !self.is_word(index - back) {
                return false;
            }
            if self.lexicon.is_service_word("persons", &self.tokens[index - back].lower) {
                return true;
            }
        }
        false
    }

    /// Падежи по таблице управления перед числом: «датирован».
    pub(super) fn table_government(&self, index: usize) -> Vec<Case> {
        if index == 0 || !self.tokens[index].space || !self.is_word(index - 1) {
            return Vec::new();
        }
        self.lexicon.word_governed_cases(&self.tokens[index - 1].lower).to_vec()
    }

    /// Чтение неизвестного слова по окончанию; пусто для служебных.
    pub(super) fn guess(&self, word: &str) -> Vec<NounReading> {
        if self.lexicon.is_not_noun(word) {
            return Vec::new();
        }
        let ends = |ending: &str| word.len() > ending.len() && word.ends_with(ending);
        if ends("ость") || ends("есть") || ends("знь") || self.lexicon.is_service_word("feminine", word) {
            return vec![
                NounReading { gender: Gender::Feminine, plural: false, case: Case::Nominative, animate: false },
                NounReading { gender: Gender::Feminine, plural: false, case: Case::Accusative, animate: false },
            ];
        }
        agreement::guess_noun_readings(word)
    }

    pub(super) fn push(&mut self, text: &str, kind: Kind, space_before: bool) {
        if text.is_empty() {
            return;
        }
        let mut space = space_before;
        if text == "\"" && self.pieces.last().map(|p| p.text == "\"").unwrap_or(false) {
            self.pieces.pop();
            return;
        }
        while kind == Kind::End
            && self
                .pieces
                .last()
                .map(|p| p.kind == Kind::Clause || (p.kind == Kind::Mark && p.text == "."))
                .unwrap_or(false)
        {
            let last = self.pieces.pop().unwrap();
            space = space && last.space;
        }
        if kind == Kind::Clause && self.pieces.last().map(|p| p.kind == Kind::Clause).unwrap_or(false) {
            const ORDER: &str = ",-:";
            let before = self.pieces.last_mut().unwrap();
            if let (Some(pos), Some(prev)) = (ORDER.find(text), ORDER.find(&before.text)) {
                if pos > prev {
                    before.text = text.to_string();
                }
            }
            return;
        }
        self.pieces.push(Piece { text: text.to_string(), kind, space });
    }

    /// Склонение предлога перед словом числа: «со ст+а», «во втор+ом», «об од+иннадцати», «ко втор+ому».
    pub(super) fn agree_preposition(&mut self, first_piece: usize) {
        if first_piece == 0 || first_piece >= self.pieces.len() {
            return;
        }
        if self.pieces[first_piece - 1].kind != Kind::Word {
            return;
        }
        let word = lookup_key(&self.pieces[first_piece].text);
        let starts = |prefix: &str| word.starts_with(prefix);
        let cluster = starts("ст") || starts("вт") || starts("вс") || starts("мн");
        let prep = self.pieces[first_piece - 1].text.clone();
        if prep == "с" && cluster {
            self.pieces[first_piece - 1].text = "со".to_string();
        } else if (prep == "в" || prep == "к") && (starts("вт") || starts("вс") || starts("мн")) {
            self.pieces[first_piece - 1].text = format!("{prep}о");
        } else if prep == "о" && (starts("о") || starts("а") || starts("у") || starts("и") || starts("э")) {
            self.pieces[first_piece - 1].text = "об".to_string();
        }
    }

    /// Номера начала числа, которое кончается на токене `index`.
    pub(super) fn number_start(&self, mut index: usize) -> usize {
        while index > 0
            && (!self.tokens[index].space || self.is_number(index - 1))
            && self.tokens[index - 1].kind != TokenType::Word
        {
            index -= 1;
        }
        index
    }
}

pub(super) fn starts_upper(token: &Token) -> bool {
    token.text.chars().next().map(|c| to_lower(c) != c).unwrap_or(false)
}

pub(super) fn same_word(a: &str, b: &str) -> bool {
    lookup_key(a) == lookup_key(b)
}
