//! Даты и время.

use super::*;

impl<'a> Normalization<'a> {
    pub(super) fn is_dot_time(&self, index: usize) -> bool {
        const TIME_PREPOSITIONS: [&str; 10] = ["в", "во", "к", "ко", "до", "с", "со", "после", "около", "от"];
        if index == 0
            || !self.tokens[index].space
            || !self.is_word(index - 1)
            || !TIME_PREPOSITIONS.contains(&self.tokens[index - 1].lower.as_str())
        {
            return false;
        }
        let after = index + 3;
        if (self.is_symbol(after, ".") && self.is_number(after + 1) && self.glued(after + 1))
            || self.match_unit(after).is_some()
        {
            return false;
        }
        if !self.is_word(after) {
            return true;
        }
        if self.is_day_part(after) {
            return true;
        }
        let readings = self.noun_after(after, false, false).readings;
        !readings.iter().any(|r| !r.plural && r.case == Case::Genitive)
    }

    pub(super) fn try_time(&mut self, index: usize) -> Option<usize> {
        let colon = self.is_symbol(index + 1, ":");
        let time_word = index > 0
            && self.is_word(index - 1)
            && matches!(self.tokens[index - 1].lower.as_str(), "в" | "во" | "к");
        if self.tokens[index].text.len() > 2
            || !(colon || self.is_symbol(index + 1, "."))
            || !self.glued(index + 1)
            || !self.is_number(index + 2)
            || !self.glued(index + 2)
            || self.tokens[index + 2].text.len() != 2
            || (!colon && (!self.is_dot_time(index) || (self.is_short_date(index) && !time_word)))
        {
            return None;
        }
        let hours = value_of(&self.tokens[index].text);
        let minutes = value_of(&self.tokens[index + 2].text);
        if minutes > 59 {
            return None;
        }
        let minute_noun = self.noun_by_lemma("минута");
        let second_noun = self.noun_by_lemma("секунда");
        // «90:00» у таймера: минуты и секунды.
        if hours > 24 && colon && minute_noun.is_some() && second_noun.is_some() && !self.is_symbol(index + 3, ":") {
            let mut words = Words::new();
            let governed = self.governed_before(index);
            let pairs = [(hours, minute_noun.unwrap()), (minutes, second_noun.unwrap())];
            for (value, noun_idx) in pairs {
                if value == 0 && Some(noun_idx) == second_noun {
                    continue;
                }
                let gender = self.lexicon.nouns[noun_idx].gender;
                let mut context = NumberContext::default();
                context.governed = governed.clone();
                context.noun = any_case(gender, &[false, true]);
                let reading = agreement::agree(value, &context);
                words.add(&agreement::read_number(value, &reading));
                words.add(&agreement::counted_noun(&self.lexicon.nouns[noun_idx], value, &reading));
            }
            let space = self.tokens[index].space;
            self.push(&words.text, Kind::Word, space);
            return Some(index + 3);
        }
        let mut seconds: Option<u64> = None;
        if colon
            && self.is_symbol(index + 3, ":")
            && self.glued(index + 3)
            && self.is_number(index + 4)
            && self.glued(index + 4)
            && self.tokens[index + 4].text.len() == 2
            && value_of(&self.tokens[index + 4].text) <= 59
        {
            seconds = Some(value_of(&self.tokens[index + 4].text));
        }
        // «25:01:00» — длительность; часов в сутках не больше 24.
        if hours > 24 && seconds.is_none() {
            return None;
        }
        let governed = self.governed_before(index);
        let grammatical_case = governed.first().copied().unwrap_or(Case::Nominative);
        let mut words = Words::new();
        let hour_noun = self.noun_by_lemma("час");
        if let (Some(sec), Some(hour_idx), Some(minute_idx), Some(second_idx)) =
            (seconds, hour_noun, minute_noun, second_noun)
        {
            // Длительность: «два час+а пятн+адцать мин+ут тр+идцать сек+унд»; нулевые части не читаются.
            let all_zero = hours == 0 && minutes == 0 && sec == 0;
            for (value, noun_idx) in [(hours, hour_idx), (minutes, minute_idx), (sec, second_idx)] {
                if value == 0 && !(all_zero && Some(noun_idx) == second_noun) {
                    continue;
                }
                let gender = self.lexicon.nouns[noun_idx].gender;
                let mut context = NumberContext::default();
                context.governed = governed.clone();
                context.noun = any_case(gender, &[false, true]);
                let reading = agreement::agree(value, &context);
                words.add(&agreement::read_number(value, &reading));
                words.add(&agreement::counted_noun(&self.lexicon.nouns[noun_idx], value, &reading));
            }
        } else {
            // «10:00–22:00»: «с десят+и ноль ноль до двадцат+и двух ноль ноль».
            let dash = index + 3;
            let range = seconds.is_none()
                && (self.is_symbol(dash, "-") || self.is_symbol(dash, "–") || self.is_symbol(dash, "—"))
                && self.is_number(dash + 1)
                && self.tokens[dash + 1].text.len() <= 2
                && self.is_symbol(dash + 2, ":")
                && self.is_number(dash + 3)
                && self.tokens[dash + 3].text.len() == 2
                && value_of(&self.tokens[dash + 1].text) <= 24
                && value_of(&self.tokens[dash + 3].text) <= 59;
            if range {
                let bound_case = if governed.is_empty() { Case::Genitive } else { grammatical_case };
                words.add(if governed.is_empty() { "с" } else { "" });
                words.add(&read_clock(hours, &[Some(minutes)], bound_case));
                words.add(if governed.is_empty() { "до" } else { "-" });
                words.add(&read_clock(
                    value_of(&self.tokens[dash + 1].text),
                    &[Some(value_of(&self.tokens[dash + 3].text))],
                    bound_case,
                ));
                let space = self.tokens[index].space;
                self.push(&words.text, Kind::Word, space);
                return Some(dash + 4);
            }
            words.add(&read_clock(hours, &[Some(minutes), seconds], grammatical_case));
        }
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(index + if seconds.is_some() { 5 } else { 3 })
    }

    pub(super) fn date_cases(&self, mut index: usize, after: usize) -> Vec<Case> {
        // «понед+ельник, шестн+адцатого ноября».
        if index >= 2
            && self.is_symbol(index - 1, ",")
            && self.is_word(index - 2)
            && self.lexicon.is_service_word("weekday", &self.tokens[index - 2].lower)
        {
            return vec![Case::Genitive];
        }
        // «сегодня уже 5 мая»: через слова, которые не управляют.
        while index > 1 && self.is_word(index - 1) && self.lexicon.is_service_word("transparent", &self.tokens[index - 1].lower) {
            index -= 1;
        }
        if index == 0 || !self.is_word(index - 1) {
            let start = index == 0
                || self.is_sentence_end(index - 1)
                || self.is_symbol(index - 1, ":")
                || self.is_symbol(index - 1, "(");
            let alone = after >= self.tokens.len()
                || self.is_sentence_end(after)
                || self.is_symbol(after, "—")
                || self.is_symbol(after, "–")
                || self.is_symbol(after, "-")
                || self.is_symbol(after, ":")
                || self.is_symbol(after, ";");
            return vec![if start && alone { Case::Nominative } else { Case::Genitive }];
        }
        let word = &self.tokens[index - 1].lower;
        vec![if self.lexicon.is_service_word("nominative_date", word) {
            Case::Nominative
        } else {
            Case::Genitive
        }]
    }

    pub(super) fn date_end(&self, month: usize) -> usize {
        let mut end = month + 1;
        if self.is_symbol(end, ".") && self.glued(end) {
            end += 1;
        }
        if self.is_number(end) && self.tokens[end].text.len() == 4 {
            end += 1;
            if self.is_word(end) && self.tokens[end].lower == "года" {
                end += 1;
            } else if self.is_word(end) && self.tokens[end].text == "г" && self.is_symbol(end + 1, ".") {
                end += 2;
            }
        }
        end
    }

    pub(super) fn read_day(
        &self,
        day: u64,
        index: usize,
        after: usize,
        governed: &[Case],
        suffix: &str,
    ) -> String {
        let mut context = NumberContext::default();
        context.governed = if governed.is_empty() { self.date_cases(index, after) } else { governed.to_vec() };
        if suffix.is_empty() {
            let case = context.governed.first().copied().unwrap_or(Case::Nominative);
            return numerals::ordinal(day, case, Gender::Neuter, false);
        }
        // «1-го января».
        context.noun = any_case(Gender::Neuter, &[false]);
        context.ordinal_use = OrdinalUse::Always;
        context.suffix = suffix.to_string();
        agreement::read_number(day, &agreement::agree(day, &context))
    }

    pub(super) fn add_year(&self, words: &mut Words, mut index: usize, always_noun: bool) -> usize {
        if self.is_number(index)
            && self.tokens[index].text.len() == 4
            && !self.is_symbol(index + 1, ":")
            && !((self.is_symbol(index + 1, ".") || self.is_symbol(index + 1, ","))
                && self.is_number(index + 2)
                && self.glued(index + 2))
        {
            let value = value_of(&self.tokens[index].text);
            words.add(&numerals::ordinal(value, Case::Genitive, Gender::Masculine, false));
            index += 1;
            if self.is_word(index) && self.tokens[index].text == "г" && self.is_symbol(index + 1, ".") && self.glued(index + 1) {
                words.add("г+ода");
                return self.skip_abbreviation_dot(index + 1);
            }
            if self.is_word(index) && self.tokens[index].lower == "года" {
                words.add(&self.tokens[index].lower.clone());
                return index + 1;
            }
            if always_noun {
                words.add("г+ода");
            }
        }
        index
    }

    pub(super) fn is_short_date(&self, index: usize) -> bool {
        if !self.is_symbol(index + 1, ".")
            || !self.is_number(index + 2)
            || self.tokens[index].text.len() != 2
            || self.tokens[index + 2].text.len() != 2
            || (!self.tokens[index].text.starts_with('0') && !self.tokens[index + 2].text.starts_with('0'))
        {
            return false;
        }
        let day = value_of(&self.tokens[index].text);
        let month = value_of(&self.tokens[index + 2].text);
        (1..=31).contains(&day) && (1..=12).contains(&month)
    }

    pub(super) fn try_iso_date(&mut self, index: usize) -> Option<usize> {
        if self.tokens[index].text.len() != 4
            || !self.is_symbol(index + 1, "-")
            || !self.glued(index + 1)
            || !self.is_number(index + 2)
            || !self.glued(index + 2)
            || self.tokens[index + 2].text.len() != 2
            || !self.is_symbol(index + 3, "-")
            || !self.glued(index + 3)
            || !self.is_number(index + 4)
            || !self.glued(index + 4)
            || self.tokens[index + 4].text.len() != 2
            || (self.is_symbol(index + 5, "-") && self.glued(index + 5))
        {
            return None;
        }
        let month = value_of(&self.tokens[index + 2].text);
        let day = value_of(&self.tokens[index + 4].text);
        if !(1..=31).contains(&day) || !(1..=12).contains(&month) {
            return None;
        }
        let governed = self.governed_before(index);
        let mut words = Words::new();
        words.add(&self.read_day(day, index, index + 5, &governed, ""));
        words.add(MONTHS[(month - 1) as usize]);
        words.add(&numerals::ordinal(value_of(&self.tokens[index].text), Case::Genitive, Gender::Masculine, false));
        words.add("г+ода");
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(index + 5)
    }

    pub(super) fn try_numeric_date(&mut self, index: usize) -> Option<usize> {
        if !self.is_symbol(index + 1, ".")
            || !self.glued(index + 1)
            || !self.is_number(index + 2)
            || !self.glued(index + 2)
            || self.tokens[index].text.len() > 2
            || self.tokens[index + 2].text.len() > 2
        {
            return None;
        }
        let year_digits = if self.is_number(index + 4) { self.tokens[index + 4].text.len() } else { 0 };
        let with_year = self.is_symbol(index + 3, ".")
            && self.glued(index + 3)
            && self.glued(index + 4)
            && (year_digits == 4 || year_digits == 2)
            && !(self.is_symbol(index + 5, ".") && self.is_number(index + 6) && self.glued(index + 6));
        let short_date = !with_year
            && self.tokens[index].text.len() == 2
            && self.tokens[index + 2].text.len() == 2
            && (self.tokens[index].text.starts_with('0') || self.tokens[index + 2].text.starts_with('0'))
            && !(self.is_symbol(index + 3, ".") && self.is_number(index + 4))
            && self.match_unit(index + 3).is_none()
            && (!self.is_word(index + 3) || self.noun_after(index + 3, false, false).readings.is_empty());
        if !with_year && !short_date {
            return None;
        }
        let day = value_of(&self.tokens[index].text);
        let month = value_of(&self.tokens[index + 2].text);
        if !(1..=31).contains(&day) || !(1..=12).contains(&month) {
            return None;
        }
        let mut words = Words::new();
        // «датирован 09.05.1963»: падеж задаёт таблица управления, а не догадка по окончанию.
        let mut governed = self.governed_before(index);
        if governed.is_empty() {
            governed = self.table_government(index);
        }
        let after = if with_year { self.date_end(index + 3) } else { index + 3 };
        words.add(&self.read_day(day, index, after, &governed, ""));
        words.add(MONTHS[(month - 1) as usize]);
        let mut end = index + 3;
        if with_year && year_digits == 2 {
            words.add(&numerals::ordinal(value_of(&self.tokens[index + 4].text), Case::Genitive, Gender::Masculine, false));
            words.add("г+ода");
            end = index + 5;
        } else if with_year {
            end = self.add_year(&mut words, index + 4, true);
        }
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(end)
    }

    pub(super) fn try_day_range(&mut self, index: usize, from: u64, second: &Amount) -> Option<usize> {
        let to = value_of(&second.digits);
        let month = self.noun_after(second.end, false, false);
        if !(1..=31).contains(&from) || to > 31 || month.month < 0 || month.position == 0 {
            return None;
        }
        let governed = self.governed_before(index);
        let mut words = Words::new();
        if governed.is_empty() {
            words.add("с");
            words.add(&numerals::ordinal(from, Case::Genitive, Gender::Neuter, false));
            words.add("по");
            words.add(&numerals::ordinal(to, Case::Accusative, Gender::Neuter, false));
        } else {
            let case = governed[0];
            words.add(&numerals::ordinal(from, case, Gender::Neuter, false));
            words.add("-");
            words.add(&numerals::ordinal(to, case, Gender::Neuter, false));
        }
        let mut end = month.position + 1;
        if month.month_abbreviation {
            words.add(MONTHS[month.month as usize]);
            end = self.skip_abbreviation_dot(end);
        } else {
            words.add(&self.tokens[month.position].lower.clone());
        }
        end = self.add_year(&mut words, end, false);
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(end)
    }

    pub(super) fn try_year_pair(&mut self, index: usize, from: u64, second: &Amount) -> Option<usize> {
        let year = self.noun_by_lemma("год")?;
        let to = value_of(&second.digits);
        if to < 1000 || !second.units.is_empty() || second.sign != 0 {
            return None;
        }
        let governed = self.governed_before(index);
        let mut cases: Vec<Case> = Vec::new();
        if second.year_abbreviation {
            if !second.year_plural {
                return None;
            }
            cases = vec![
                Case::Genitive,
                Case::Prepositional,
                Case::Dative,
                Case::Instrumental,
                Case::Accusative,
            ];
        } else {
            let noun = self.noun_after(second.end, false, false);
            if noun.noun != Some(year) {
                return None;
            }
            for reading in &noun.readings {
                if reading.plural {
                    cases.push(reading.case);
                }
            }
            if cases.is_empty() {
                return None;
            }
        }
        let mut grammatical_case = cases[0];
        for preferred in [
            Case::Prepositional,
            Case::Dative,
            Case::Genitive,
            Case::Instrumental,
            Case::Accusative,
            Case::Nominative,
        ] {
            if governed.contains(&preferred) && cases.contains(&preferred) {
                grammatical_case = preferred;
                break;
            }
        }
        let mut words = Words::new();
        words.add(&numerals::ordinal(from, grammatical_case, Gender::Masculine, false));
        words.add("-");
        words.add(&numerals::ordinal(to, grammatical_case, Gender::Masculine, false));
        if second.year_abbreviation {
            words.add(&self.lexicon.nouns[year].plural[grammatical_case.index()]);
        }
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(second.end)
    }
}

pub(super) fn read_clock(hours: u64, parts: &[Option<u64>], grammatical_case: Case) -> String {
    let mut words = Words::new();
    words.add(&numerals::cardinal(hours, grammatical_case, Gender::Masculine));
    for &value in parts {
        let Some(value) = value else { continue };
        if value < 10 {
            words.add("ноль");
        }
        if value == 0 {
            words.add("ноль");
        } else {
            words.add(&numerals::cardinal(value, grammatical_case, Gender::Masculine));
        }
    }
    words.text
}
