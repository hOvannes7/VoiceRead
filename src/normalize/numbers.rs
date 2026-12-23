//! Числа, падежное управление, диапазоны, дроби, римские числа.

use super::*;

impl<'a> Normalization<'a> {
    pub(super) fn parse_amount(&self, mut index: usize) -> Option<Amount> {
        let mut amount = Amount::new(index);
        let mut currency_before: Option<crate::lexicon::Unit> = None;
        if index < self.tokens.len() && self.tokens[index].kind == TokenType::Symbol {
            if let Some(unit) = self.lexicon.find_unit(&self.tokens[index].text).cloned() {
                if self.lexicon.nouns[unit.noun].subunit.is_some() && self.is_number(index + 1) {
                    currency_before = Some(unit);
                    index += 1;
                } else if self.is_sign(index) {
                    amount.sign = if self.tokens[index].text == "+" { 1 } else { -1 };
                    index += 1;
                }
            } else if self.is_sign(index) {
                amount.sign = if self.tokens[index].text == "+" { 1 } else { -1 };
                index += 1;
            }
        }
        if !self.is_number(index) {
            return None;
        }
        amount.digits = self.tokens[index].text.clone();
        index += 1;
        // Группы по три цифры: «1 234 567».
        if amount.digits.len() <= 3 && !amount.digits.starts_with('0') {
            while self.is_number(index) && self.tokens[index].space && self.tokens[index].text.len() == 3 {
                amount.digits.push_str(&self.tokens[index].text);
                index += 1;
            }
        }
        if (self.is_symbol(index, ".") || self.is_symbol(index, ","))
            && self.glued(index)
            && self.is_number(index + 1)
            && self.glued(index + 1)
        {
            amount.fraction = self.tokens[index + 1].text.clone();
            index += 2;
        }
        let one_and_a_half = amount.digits == "1" && amount.fraction == "5";
        if (amount.fraction.is_empty() || one_and_a_half)
            && self.is_symbol(index, "-")
            && self.glued(index)
            && self.is_word(index + 1)
            && self.glued(index + 1)
            && self.tokens[index + 1].text.chars().next().map(|c| c as u32 >= 0x80).unwrap_or(false)
        {
            // «-й», «-го», «-комнатную»: не больше трёх кириллических букв — суффикс, иначе составное слово.
            let word = self.tokens[index + 1].lower.clone();
            if word.len() <= 6 {
                amount.suffix = word;
            } else {
                amount.compound = word;
            }
            index += 2;
        }
        if !amount.suffix.is_empty() {
            if let Some((unit, end)) = self.match_unit(index) {
                amount.units.push(unit);
                index = end;
            }
        } else if amount.compound.is_empty() {
            let year = amount.sign == 0 && amount.fraction.is_empty() && amount.digits.len() == 4;
            if year
                && currency_before.is_none()
                && !self.is_mass_word(amount.begin)
                && self.is_word(index)
                && (self.tokens[index].text == "г" || self.tokens[index].text == "гг")
                && self.is_symbol(index + 1, ".")
                && self.glued(index + 1)
                && self.noun_by_lemma("год").is_some()
            {
                amount.year_abbreviation = true;
                amount.year_plural = self.tokens[index].text == "гг";
                index = self.skip_abbreviation_dot(index + 1);
            } else {
                let limit = if currency_before.is_some() { 1 } else { 2 };
                while amount.units.len() < limit
                    && (amount.units.is_empty() || self.is_multipler(amount.units[0].noun))
                {
                    let Some((unit, end)) = self.match_unit(index) else { break };
                    const RESOLUTIONS: [u64; 9] = [1, 2, 4, 5, 6, 8, 10, 12, 16];
                    if self.is_word(index)
                        && self.tokens[index].text == "K"
                        && amount.digits.len() <= MAX_NUMERAL_DIGITS
                        && RESOLUTIONS.contains(&value_of(&amount.digits))
                    {
                        break;
                    }
                    amount.units.push(unit);
                    index = end;
                }
                if let Some(unit) = currency_before {
                    amount.units.push(unit);
                }
            }
        }
        amount.end = index;
        Some(amount)
    }

    pub(super) fn governed_before(&self, mut index: usize) -> Vec<Case> {
        let mut chain: Vec<usize> = Vec::new();
        let cases: Vec<Case>;
        loop {
            let known = self.governed.borrow().get(&index).cloned();
            if let Some(known) = known {
                cases = known;
                break;
            }
            chain.push(index);
            let mut step = Vec::new();
            match self.governed_step(index, &mut step) {
                Some(previous) => {
                    self.governed.borrow_mut().insert(index, step);
                    index = previous;
                }
                None => {
                    cases = step;
                    break;
                }
            }
        }
        for link in chain {
            self.governed.borrow_mut().insert(link, cases.clone());
        }
        cases
    }

    pub(super) fn governed_step(&self, index: usize, cases: &mut Vec<Case>) -> Option<usize> {
        cases.clear();
        if index > 0 && self.is_symbol(index - 1, "~") {
            *cases = vec![Case::Genitive];
            return None;
        }
        if index > 0 && self.is_symbol(index - 1, "=") {
            *cases = vec![Case::Dative];
            return None;
        }
        if index > 0
            && (self.is_symbol(index - 1, ">")
                || self.is_symbol(index - 1, "<")
                || (self.is_symbol(index - 1, "/") && self.glued(index)))
        {
            *cases = vec![Case::Genitive];
            return None;
        }
        let mut at = index;
        while at > 0
            && self.tokens[at].space
            && self.is_word(at - 1)
            && self.lexicon.is_service_word("transparent", &self.tokens[at - 1].lower)
        {
            at -= 1;
        }
        if at == 0 || !self.tokens[at].space {
            return None;
        }
        let mut unit = at - 1;
        if self.is_symbol(unit, ".") && !self.tokens[unit].space && unit > 0 {
            unit -= 1;
        }
        if unit > 0
            && self.is_number(unit - 1)
            && self.tokens[unit].kind != TokenType::Number
            && self.lexicon.find_unit(&self.tokens[unit].text).is_some()
            && self.lexicon.governed_cases(&self.tokens[unit].lower).is_empty()
        {
            return Some(self.number_start(unit - 1));
        }
        if !self.is_word(at - 1) {
            return None;
        }
        let written = self.tokens[at - 1].lower.clone();
        // «c 5 до 7» с латинской «c».
        let word = if written.chars().count() == 1 && "acoyk".contains(&written) {
            russian_letters(&written, true)
        } else {
            written.clone()
        };
        if at >= 2 && self.is_word(at - 2) {
            let phrase = format!("{} {}", self.tokens[at - 2].lower, word);
            *cases = self.lexicon.governed_cases(&phrase).to_vec();
        }
        if cases.is_empty() {
            *cases = self.lexicon.governed_cases(&word).to_vec();
        }
        if cases.is_empty() && (word == "и" || word == "или") && index >= 2 {
            for back in 2..=4usize {
                if back > index {
                    break;
                }
                if self.is_number(index - back) {
                    return Some(self.number_start(index - back));
                }
                if !self.is_word(index - back) {
                    break;
                }
            }
        }
        None
    }

    pub(super) fn noun_after(&self, index: usize, look_through: bool, plural_context: bool) -> NounContext {
        let mut context = NounContext::default();
        if !self.is_word(index) {
            return context;
        }
        let word = self.tokens[index].lower.clone();
        for month in 0..12 {
            let abbreviation = self.is_symbol(index + 1, ".")
                && self.glued(index + 1)
                && MONTH_ABBR[month].contains(&word.as_str());
            if same_word(MONTHS[month], &word) || abbreviation {
                context.month = month as isize;
                context.position = index;
                context.month_abbreviation = abbreviation;
                return context;
            }
        }
        if look_through && matches!(word.as_str(), "и" | "или" | "по" | "до") {
            let Some(next) = self.parse_amount(index + 1) else {
                return context;
            };
            return self.shared_noun(&next);
        }
        // «1 новую умную лампу», «в 3 соседних комнатах»: существительное после прилагательных.
        let mut noun_index = index;
        for _ in 0..3usize {
            if !self.is_word(noun_index + 1) {
                break;
            }
            let candidate = self.tokens[noun_index].lower.clone();
            // как в C++: окончание, если слово длиннее его на 4+ символа
            let ends = |ending: &str| candidate.chars().count() > ending.chars().count() + 2 && candidate.ends_with(ending);
            let plural_adjective = plural_context && (ends("ие") || ends("ые"));
            let next = self.tokens[noun_index + 1].lower.clone();
            let before_noun = self.lexicon.find_noun(&next).is_some() || !self.guess(&next).is_empty();
            let weak_adjective = before_noun && (ends("ой") || ends("ей") || ends("ом") || ends("ем"));
            let forms: Vec<WordForm> = self.lexicon.word_forms(&candidate);
            let has = |part: PartOfSpeech| forms.iter().any(|f| f.part == part);
            let dictionary_noun = has(PartOfSpeech::Noun) && (!before_noun || !has(PartOfSpeech::Adjective));
            let oblique = agreement::oblique_adjective_cases(&candidate);
            let disagrees = !oblique.is_empty() && {
                let cases: Vec<Case> = if agreement::looks_like_adjective(&next) {
                    agreement::adjective_cases(&next)
                } else {
                    match self.lexicon.find_noun(&next) {
                        Some(m) => m.readings.iter().map(|r| r.case).collect(),
                        None => self.guess(&next).iter().map(|r| r.case).collect(),
                    }
                };
                !cases.is_empty() && !oblique.iter().any(|c| cases.contains(c))
            };
            if self.lexicon.find_noun(&candidate).is_some()
                || dictionary_noun
                || disagrees
                || !(agreement::looks_like_adjective(&candidate) || plural_adjective || weak_adjective)
            {
                break;
            }
            noun_index += 1;
            context.adjective = true;
        }
        let noun_word = self.tokens[noun_index].lower.clone();
        if let Some(m) = self.lexicon.find_noun(&noun_word) {
            context.readings = m.readings.clone();
            context.ordinal_use = self.lexicon.nouns[m.noun].ordinal_use;
            context.noun = Some(m.noun);
            context.known = true;
        } else {
            let forms = if !self.lexicon.is_not_noun(&noun_word) {
                self.lexicon.word_forms(&noun_word)
            } else {
                Vec::new()
            };
            if !forms.is_empty() {
                // Словарь знает слово: его чтения-существительные или никакие.
                for form in &forms {
                    if form.part == PartOfSpeech::Noun {
                        context.readings.push(form.reading);
                        context.plural_only = context.plural_only || form.plural_only;
                    }
                }
                context.known = true;
            } else {
                context.readings = self.guess(&noun_word);
            }
        }
        // Прилагательное в косвенном падеже вместо существительного: «назначили 137 954 учащимся».
        if context.readings.is_empty() && noun_index == index {
            context.readings = agreement::oblique_adjective_readings(&noun_word);
        }
        // Субстантивированное прилагательное о людях: «осмотрел 21 больного».
        let adjective = self.tokens[if context.adjective { noun_index - 1 } else { noun_index }].lower.clone();
        if context.readings.is_empty()
            && (context.adjective || noun_index == index)
            && index > 0
            && self.is_number(index - 1)
            && self.lexicon.is_service_word("person", &adjective)
        {
            let start = self.number_start(index - 1);
            if !self.governed_before(start).is_empty() || !self.word_government(start).is_empty() {
                context.readings = agreement::substantive_readings(&adjective);
            }
        }
        context.position = noun_index;
        context
    }

    pub(super) fn shared_noun(&self, next: &Amount) -> NounContext {
        let mut shared = NounContext::default();
        if !next.units.is_empty() {
            let unit = &next.units[0];
            let unit_noun = &self.lexicon.nouns[unit.noun];
            shared.readings = vec![NounReading {
                gender: unit_noun.gender,
                plural: false,
                case: Case::Nominative,
                animate: false,
            }];
            shared.ordinal_use = unit_noun.ordinal_use;
        } else {
            shared = self.noun_after(next.end, false, false);
            shared.day_part = shared.position != 0 && self.is_day_part(shared.position);
        }
        let singular = shared.readings.iter().any(|r| !r.plural);
        if !singular {
            shared.ordinal_use = OrdinalUse::None;
        }
        let mut own = NumberContext::default();
        own.noun = shared.readings.clone();
        let ordinal = next.units.is_empty()
            && next.fraction.is_empty()
            && !own.noun.is_empty()
            && agreement::agree(value_of(&next.digits), &own).ordinal;
        let mut widened: Vec<NounReading> = Vec::new();
        for reading in &shared.readings {
            for plural in [false, true] {
                if ordinal && plural {
                    continue;
                }
                for case_index in 0..6 {
                    widened.push(NounReading {
                        gender: reading.gender,
                        plural,
                        case: Case::from_index(case_index),
                        animate: false,
                    });
                }
            }
        }
        for reading in &shared.readings {
            if !reading.animate {
                continue;
            }
            for wide in widened.iter_mut() {
                if wide.case == Case::Accusative && wide.gender == reading.gender && wide.plural == reading.plural {
                    wide.animate = true;
                }
            }
        }
        shared.readings = widened;
        shared.position = 0;
        shared
    }

    pub(super) fn phone_parts(group: &str) -> Vec<&str> {
        let mut parts = Vec::new();
        let mut g = group;
        while g.len() > 3 {
            let size = if g.len() % 2 == 1 { 3 } else { 2 };
            parts.push(&g[..size]);
            g = &g[size..];
        }
        parts.push(g);
        parts
    }

    pub(super) fn try_phone(&mut self, index: usize) -> Option<usize> {
        let plus = self.is_symbol(index, "+") && self.is_number(index + 1) && self.glued(index + 1);
        let current = if plus { index + 1 } else { index };
        if !self.is_number(current) || (index > 0 && !plus && !self.tokens[index].space && self.is_number(index - 1)) {
            return None;
        }
        let mut groups = vec![current];
        let mut dash = false;
        let mut brackets = false;
        while groups.len() < 8 {
            let next = *groups.last().unwrap() + 1;
            if self.is_symbol(next, "-") && self.glued(next) && self.is_number(next + 1) && self.glued(next + 1) {
                dash = true;
                groups.push(next + 1);
            } else if self.is_symbol(next, "(")
                && self.is_number(next + 1)
                && self.glued(next + 1)
                && self.is_symbol(next + 2, ")")
                && self.glued(next + 2)
                && self.is_number(next + 3)
            {
                brackets = true;
                groups.push(next + 1);
                groups.push(next + 3);
            } else if self.is_number(next) && self.tokens[next].space {
                groups.push(next);
            } else {
                break;
            }
        }
        let mut digits = 0usize;
        let mut thousands = !dash && !brackets && self.tokens[groups[0]].text.len() <= 3;
        for &group in &groups {
            digits += self.tokens[group].text.len();
            thousands = thousands && (group == groups[0] || self.tokens[group].text.len() == 3);
        }
        let phone = (plus && groups.len() >= 2 && digits >= 7 && !thousands)
            || (groups.len() >= 3 && (10..=12).contains(&digits) && !thousands);
        if !phone {
            return None;
        }
        let mut words = Words::new();
        if plus {
            words.add("плюс");
        }
        for &group in &groups {
            let text = self.tokens[group].text.clone();
            for part in Self::phone_parts(&text) {
                if !words.text.is_empty() && words.text != "плюс" {
                    words.add(",");
                }
                words.add(&read_group(part));
            }
        }
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(*groups.last().unwrap() + 1)
    }

    pub(super) fn try_number(&mut self, index: usize) -> Option<usize> {
        let sign = self.tokens[index].kind == TokenType::Symbol && self.is_number(index + 1);
        let currency = if sign {
            self.lexicon.find_unit(&self.tokens[index].text).cloned()
        } else {
            None
        };
        let starts = self.is_number(index)
            || (sign
                && (self.glued(index + 1)
                    || currency
                        .as_ref()
                        .map(|c| self.lexicon.nouns[c.noun].subunit.is_some())
                        .unwrap_or(false)));
        if !starts {
            return None;
        }
        // Пункты списка «1. Нарежьте», «2) Посолите» в начале строки.
        if self.is_list_item(index) {
            let line_numbers = self
                .tokens
                .iter()
                .filter(|t| t.line_start && t.kind == TokenType::Number)
                .count();
            if line_numbers > 1 {
                let items = (0..self.tokens.len()).filter(|&at| at != index && self.is_list_item(at)).count();
                if items > 0 {
                    return Some(index + 2);
                }
            }
        }
        if self.is_number(index) {
            if let Some(end) = self.try_reading(index) {
                return Some(end);
            }
        }
        if let Some(end) = self.try_phone(index) {
            return Some(end);
        }
        if self.is_number(index) && self.is_version_word(index) {
            if let Some(end) = self.try_dotted(index) {
                return Some(end);
            }
        }
        if self.is_number(index) {
            if let Some(end) = self.try_iso_date(index) {
                return Some(end);
            }
            if let Some(end) = self.try_time(index) {
                return Some(end);
            }
            if let Some(end) = self.try_numeric_date(index) {
                return Some(end);
            }
            if let Some(end) = self.try_dotted(index) {
                return Some(end);
            }
            if let Some(end) = self.try_sequence(index) {
                return Some(end);
            }
            if let Some(end) = self.try_slash(index) {
                return Some(end);
            }
            if let Some(end) = self.try_range(index) {
                return Some(end);
            }
        }
        let amount = self.parse_amount(index)?;
        Some(self.emit_amount(&amount))
    }

    pub(super) fn try_dotted(&mut self, index: usize) -> Option<usize> {
        let mut words = Words::new();
        let first = self.tokens[index].text.clone();
        words.add(&read_group(&first));
        let mut end = index + 1;
        let mut groups = 1usize;
        while self.is_symbol(end, ".")
            && self.glued(end)
            && self.is_number(end + 1)
            && self.glued(end + 1)
        {
            words.add("т+очка");
            let next = self.tokens[end + 1].text.clone();
            words.add(&read_group(&next));
            end += 2;
            groups += 1;
        }
        let min_groups = if self.is_version_word(index) { 2 } else { 3 };
        if groups < min_groups {
            return None;
        }
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(end)
    }

    pub(super) fn try_sequence(&mut self, index: usize) -> Option<usize> {
        let mut groups = vec![index];
        while self.is_symbol(*groups.last().unwrap() + 1, "-")
            && self.glued(*groups.last().unwrap() + 1)
            && self.is_number(*groups.last().unwrap() + 2)
            && self.glued(*groups.last().unwrap() + 2)
        {
            groups.push(*groups.last().unwrap() + 2);
        }
        if groups.len() < 3 {
            groups = vec![index];
            while self.is_number(*groups.last().unwrap() + 1) && self.tokens[*groups.last().unwrap() + 1].space {
                groups.push(*groups.last().unwrap() + 1);
            }
            let first = &self.tokens[index].text;
            let thousands = first.len() <= 3
                && !first.starts_with('0')
                && groups.iter().skip(1).all(|&g| self.tokens[g].text.len() == 3);
            let digits = &self.tokens[index].text;
            let decimal = (self.is_symbol(index + 1, ".") || self.is_symbol(index + 1, ","))
                && self.glued(index + 1)
                && self.is_number(index + 2)
                && self.glued(index + 2);
            let digit_by_digit =
                groups.len() == 1 && !decimal && ((digits.len() > 1 && digits.starts_with('0')) || digits.len() > MAX_NUMERAL_DIGITS);
            if !(groups.len() > 1 && !thousands) && !digit_by_digit {
                return None;
            }
        }
        let mut words = Words::new();
        for (gi, &group) in groups.iter().enumerate() {
            if gi > 0 {
                words.add(",");
            }
            let text = self.tokens[group].text.clone();
            words.add(&read_group(&text));
        }
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(*groups.last().unwrap() + 1)
    }

    pub(super) fn try_range(&mut self, index: usize) -> Option<usize> {
        let first_digits = self.tokens[index].text.clone();
        let dash = index + 1;
        let is_dash = self.is_symbol(dash, "-") || self.is_symbol(dash, "–") || self.is_symbol(dash, "—");
        if first_digits.len() > MAX_NUMERAL_DIGITS
            || (first_digits.len() > 1 && first_digits.starts_with('0'))
            || !is_dash
            || !self.glued(dash)
            || !self.is_number(dash + 1)
            || !self.glued(dash + 1)
        {
            return None;
        }
        let second = self.parse_amount(dash + 1)?;
        if !second.fraction.is_empty()
            || !second.suffix.is_empty()
            || !second.compound.is_empty()
            || second.digits.len() > MAX_NUMERAL_DIGITS
            || (second.digits.len() > 1 && second.digits.starts_with('0'))
        {
            return None;
        }
        let from = value_of(&first_digits);
        let to = value_of(&second.digits);
        if from >= to {
            return None;
        }
        if let Some(end) = self.try_year_pair(index, from, &second) {
            return Some(end);
        }
        if second.year_abbreviation {
            return None;
        }
        let shared = self.shared_noun(&second);
        if shared.month >= 0 {
            return self.try_day_range(index, from, &second);
        }
        let mut context = NumberContext::default();
        context.governed = self.governed_before(index);
        context.noun = shared.readings.clone();
        context.ordinal_use = shared.ordinal_use;
        // Без предлога «от ... до ...», если существительное не написано при диапазоне: «1-2 минуты».
        let mut explicit_bounds = context.governed.is_empty() && second.units.is_empty();
        if explicit_bounds {
            let noun = self.noun_after(second.end, false, false).readings;
            let genitive = NumeralReading {
                ordinal: false,
                case: Case::Genitive,
                gender: Gender::Masculine,
                plural: false,
                animate: false,
            };
            explicit_bounds = noun.iter().any(|r| agreement::fits(to, &genitive, r));
        }
        if explicit_bounds {
            context.governed = vec![Case::Genitive];
        }
        let mut words = Words::new();
        if explicit_bounds {
            words.add("от");
        }
        words.add(&agreement::read_number(from, &agreement::agree(from, &context)));
        words.add(if explicit_bounds { "до" } else { "-" });
        let governed = context.governed.clone();
        let end = self.add_amount(&mut words, &second, &governed, false);
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(end)
    }

    pub(super) fn try_roman(&mut self, index: usize) -> Option<usize> {
        let first = roman_value(&self.tokens[index].text);
        if first == 0 {
            return None;
        }
        let mut values = vec![first];
        let dash = self.is_symbol(index + 1, "-") || self.is_symbol(index + 1, "–") || self.is_symbol(index + 1, "—");
        if dash
            && self.glued(index + 1)
            && self.is_word(index + 2)
            && self.glued(index + 2)
            && roman_value(&self.tokens[index + 2].text) > first
        {
            values.push(roman_value(&self.tokens[index + 2].text));
        }
        let after = index + 2 * values.len() - 1;
        let governed = self.governed_before(index);
        let century = self.noun_by_lemma("век");
        let mut reading: Option<NounReading> = None;
        let mut noun = String::new();
        let mut end = after;
        let mut noun_at = after;
        if self.is_word(after)
            && (self.tokens[after].lower == "и" || self.tokens[after].lower == "или")
            && self.is_word(after + 1)
            && roman_value(&self.tokens[after + 1].text) != 0
        {
            noun_at = after + 2;
        }
        if let Some(century_idx) = century {
            if self.is_word(after)
                && (self.tokens[after].text == "в" || self.tokens[after].text == "вв")
                && self.is_symbol(after + 1, ".")
                && self.glued(after + 1)
            {
                let readings = any_case(self.lexicon.nouns[century_idx].gender, &[false]);
                let default_cases = vec![Case::Genitive];
                let use_cases = if governed.is_empty() { &default_cases } else { &governed };
                if let Some(mut r) = pick_reading(&readings, use_cases) {
                    if governed.contains(&Case::Prepositional) {
                        r.case = Case::Prepositional;
                    }
                    let ci = r.case.index();
                    let cnoun = &self.lexicon.nouns[century_idx];
                    noun = if self.tokens[after].text == "вв" || values.len() > 1 {
                        cnoun.plural[ci].clone()
                    } else {
                        cnoun.singular[ci].clone()
                    };
                    end = self.skip_abbreviation_dot(after + 1);
                    reading = Some(r);
                }
            }
        }
        if reading.is_none() {
            let matched = if self.is_word(noun_at) {
                self.lexicon.find_noun(&self.tokens[noun_at].lower).cloned()
            } else {
                None
            };
            if let Some(m) = matched.filter(|m| self.lexicon.nouns[m.noun].ordinal_use != OrdinalUse::None) {
                let mut readings = m.readings.clone();
                let singular = readings.iter().any(|r| !r.plural);
                if singular {
                    readings.retain(|r| !r.plural);
                }
                for r in readings.iter_mut() {
                    r.plural = false;
                }
                reading = pick_reading(&readings, &governed);
            } else if (values.len() == 1 || (index > 0 && self.is_ordinal_noun(index - 1)))
                && first <= MAX_ROMAN_AFTER_NAME
                && index > 0
                && self.tokens[index].space
                && self.is_word(index - 1)
                && self.tokens[index - 1].text.chars().next().map(|c| c as u32 >= 0x80).unwrap_or(false)
                && !self.lexicon.is_service_word("title", &self.tokens[index - 1].lower)
                && (starts_upper(&self.tokens[index - 1]) || self.is_ordinal_noun(index - 1))
            {
                let prev = self.tokens[index - 1].lower.clone();
                let mut readings = self.guess(&prev);
                if let Some(m) = self.lexicon.find_noun(&prev) {
                    readings = m.readings.clone();
                }
                readings.retain(|r| !(r.plural && values.len() == 1));
                for r in readings.iter_mut() {
                    r.plural = false;
                }
                let mut name_governed = self.governed_before(index - 1);
                if name_governed.is_empty() && starts_upper(&self.tokens[index - 1]) {
                    name_governed = self.word_government(index - 1);
                }
                if self.lexicon.find_noun(&prev).is_none() && name_governed.is_empty() {
                    let feminine = prev.ends_with('а') || prev.ends_with('я');
                    reading = Some(NounReading {
                        gender: if feminine { Gender::Feminine } else { Gender::Masculine },
                        plural: false,
                        case: Case::Nominative,
                        animate: false,
                    });
                } else {
                    reading = pick_reading(&readings, &name_governed);
                }
            }
        }
        let mut reading = reading?;
        if reading.animate {
            reading.case = Case::Genitive;
        }
        let mut words = Words::new();
        for (at, &value) in values.iter().enumerate() {
            if at > 0 {
                words.add("-");
            }
            words.add(&numerals::ordinal(value, reading.case, reading.gender, false));
        }
        words.add(&noun);
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(end)
    }

    pub(super) fn try_slash(&mut self, index: usize) -> Option<usize> {
        if !self.is_symbol(index + 1, "/")
            || !self.glued(index + 1)
            || !self.is_number(index + 2)
            || !self.glued(index + 2)
            || self.is_symbol(index + 3, "/")
        {
            return None;
        }
        let numerator_digits = self.tokens[index].text.clone();
        let second = self.parse_amount(index + 2)?;
        if numerator_digits.len() > MAX_NUMERAL_DIGITS
            || second.digits.len() > MAX_NUMERAL_DIGITS
            || !second.suffix.is_empty()
            || !second.compound.is_empty()
            || !second.fraction.is_empty()
        {
            return None;
        }
        let numerator = value_of(&numerator_digits);
        let denominator = value_of(&second.digits);
        if let Some(end) = self.try_year_pair(index, numerator, &second) {
            return Some(end);
        }
        let leading_zero = |digits: &str| digits.len() > 1 && digits.starts_with('0');
        let measured = !second.units.is_empty() || {
            let noun = self.noun_after(second.end, false, false);
            noun.noun.is_some() && noun.readings.iter().any(|r| !r.plural && r.case == Case::Genitive)
        };
        let mut words = Words::new();
        if (numerator < denominator || measured)
            && (2..=1000).contains(&denominator)
            && !leading_zero(&numerator_digits)
            && !leading_zero(&second.digits)
            && !second.year_abbreviation
        {
            let mut governed = self.governed_before(index);
            if governed.is_empty() {
                governed = self.word_government(index);
            }
            let grammatical_case = governed.first().copied().unwrap_or(Case::Nominative);
            let one = numerals::count_form_of(numerator) == numerals::CountForm::One;
            let direct = grammatical_case == Case::Nominative || grammatical_case == Case::Accusative;
            words.add(&numerals::cardinal(numerator, grammatical_case, Gender::Feminine));
            words.add(&numerals::ordinal(
                denominator,
                if one || !direct { grammatical_case } else { Case::Genitive },
                Gender::Feminine,
                !one,
            ));
            for unit in &second.units {
                words.add(&agreement::noun_after_decimal(&self.lexicon.nouns[unit.noun]));
                words.add(&unit.tail);
            }
            let space = self.tokens[index].space;
            self.push(&words.text, Kind::Word, space);
            return Some(second.end);
        }
        words.add(&read_group(&numerator_digits));
        words.add("др+обь");
        let end = self.add_amount(&mut words, &second, &[], false);
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(end)
    }

    pub(super) fn is_distance(&self, amount: &Amount) -> bool {
        amount.begin > 0
            && !amount.units.is_empty()
            && self.is_word(amount.begin - 1)
            && (self.tokens[amount.begin - 1].lower == "в" || self.tokens[amount.begin - 1].lower == "во")
            && self.is_word(amount.end)
            && self.lexicon.is_service_word("distance", &self.tokens[amount.end].lower)
    }

    pub(super) fn emit_amount(&mut self, amount: &Amount) -> usize {
        // «251 рубль 50 копеек»: пауза перед сотыми разделяет суммы.
        if amount.begin > 0 && self.is_word(amount.begin - 1) && amount.units.is_empty() {
            let currency = self
                .lexicon
                .find_noun(&self.tokens[amount.begin - 1].lower)
                .map(|m| m.noun);
            let noun = self.noun_after(amount.end, false, false);
            if let Some(c) = currency {
                if self.lexicon.nouns[c].subunit.is_some() && noun.noun == self.lexicon.nouns[c].subunit {
                    self.push(",", Kind::Clause, false);
                }
            }
        }
        let mut words = Words::new();
        let mut governed = self.governed_before(amount.begin);
        // «ок. 5 км»: падеж задаёт чтение сокращения перед числом.
        if governed.is_empty()
            && amount.begin > 0
            && self.is_symbol(amount.begin - 1, ".")
            && self.tokens[amount.begin].space
        {
            if let Some(last) = self.pieces.last() {
                if last.kind == Kind::Word {
                    let text = last.text.clone();
                    governed = self.lexicon.governed_cases(&lookup_key(&text)).to_vec();
                }
            }
        }
        let weak = governed.is_empty();
        if weak {
            governed = if self.noun_after(amount.end, false, false).month < 0 {
                self.word_government(amount.begin)
            } else {
                self.table_government(amount.begin)
            };
        } else if self.is_with_count(amount) {
            governed = vec![Case::Instrumental, Case::Genitive];
        } else if self.is_distance(amount) {
            governed = vec![Case::Prepositional];
        }
        let end = self.add_amount(&mut words, amount, &governed, weak);
        let space = self.tokens[amount.begin].space;
        self.push(&words.text, Kind::Word, space);
        end
    }

    pub(super) fn word_government(&self, index: usize) -> Vec<Case> {
        if index == 0 || !self.tokens[index].space || !self.is_word(index - 1) {
            return Vec::new();
        }
        let word = self.tokens[index - 1].lower.clone();
        let cases = self.lexicon.word_governed_cases(&word);
        if !cases.is_empty() {
            return cases.to_vec();
        }
        if (word == "и" || word == "или") && index >= 2 {
            let known = self.word_governed.borrow().get(&index).cloned();
            if let Some(known) = known {
                return known;
            }
            for back in 2..=4usize {
                if back > index {
                    break;
                }
                if self.is_number(index - back) {
                    let cases = self.word_government(self.number_start(index - back));
                    self.word_governed.borrow_mut().insert(index, cases.clone());
                    return cases;
                }
                if !self.is_word(index - back) {
                    break;
                }
            }
            return Vec::new();
        }
        let forms = self.lexicon.word_forms(&word);
        let transitive = !forms.is_empty()
            && forms.iter().all(|f| f.part == PartOfSpeech::Verb)
            && forms.iter().any(|f| f.transitive);
        // Глагол по окончанию: «принял», не «бюджет».
        if transitive || (forms.is_empty() && self.lexicon.looks_like_verb(&word) && self.lexicon.find_noun(&word).is_none()) {
            return vec![Case::Accusative];
        }
        Vec::new()
    }

    pub(super) fn is_with_count(&self, amount: &Amount) -> bool {
        if amount.begin == 0
            || !self.is_word(amount.begin - 1)
            || !amount.fraction.is_empty()
            || self.noun_after(amount.end, false, false).month >= 0
            || (self.tokens[amount.begin - 1].lower != "с" && self.tokens[amount.begin - 1].lower != "со")
        {
            return false;
        }
        if amount.begin >= 2
            && self.is_word(amount.begin - 2)
            && self.lexicon.is_service_word("with_from", &self.tokens[amount.begin - 2].lower)
        {
            return false;
        }
        let mut index = amount.end;
        while index < amount.end + 2 && index < self.tokens.len() {
            if self.is_word(index)
                && (self.tokens[index].lower == "до" || self.tokens[index].lower == "по" || self.is_day_part(index))
            {
                return false;
            }
            index += 1;
        }
        true
    }

    pub(super) fn add_amount(&mut self, words: &mut Words, amount: &Amount, governed: &[Case], weak: bool) -> usize {
        if amount.sign != 0 {
            words.add(if amount.sign < 0 { "м+инус" } else { "плюс" });
        }
        let end = amount.end;
        let unit = amount.units.first();
        if amount.digits.len() > MAX_NUMERAL_DIGITS {
            words.add(&read_digits(&amount.digits));
            if !amount.fraction.is_empty() {
                words.add("запят+ая");
                words.add(&read_digits(&amount.fraction));
            }
            if let Some(u) = unit {
                words.add(&self.lexicon.nouns[u.noun].plural[Case::Genitive.index()]);
                words.add(&u.tail);
            }
            if amount.units.len() > 1 {
                words.add(&self.lexicon.nouns[amount.units[1].noun].plural[Case::Genitive.index()]);
                words.add(&amount.units[1].tail);
            }
            return end;
        }
        let value = value_of(&amount.digits);
        if !amount.compound.is_empty() && !amount.fraction.is_empty() {
            // «1,5-литровая» -> «полуторалитровая».
            words.add(&format!("полутора{}", amount.compound));
            return end;
        }
        if !amount.compound.is_empty() {
            if (1..=999).contains(&value) {
                let mut prefix = numerals::compound_prefix(value);
                let compound = &amount.compound;
                let iotated = compound.starts_with('я')
                    || compound.starts_with('е')
                    || compound.starts_with('ё')
                    || compound.starts_with('ю');
                let ends_vowel = prefix
                    .chars()
                    .last()
                    .map(|c| "аеёиоуыэюя".contains(c))
                    .unwrap_or(true);
                if iotated && !prefix.is_empty() && !ends_vowel {
                    prefix.push('ъ');
                }
                words.add(&format!("{prefix}{compound}"));
            } else {
                words.add(&numerals::cardinal(value, Case::Nominative, Gender::Masculine));
                words.add(&amount.compound);
            }
            return end;
        }
        if !amount.fraction.is_empty() {
            return self.add_decimal(words, amount, governed, value);
        }
        let mut context = NumberContext::default();
        context.governed = governed.to_vec();
        context.governed_weak = weak;
        context.suffix = amount.suffix.clone();
        let year = if amount.year_abbreviation { self.noun_by_lemma("год") } else { None };
        let mut noun = NounContext::default();
        let mut day_part = false;
        if let Some(year_idx) = year {
            // «в 2001 г.» -> «в ... году», «фильм 2001 г.» -> «... года», «2001 г. был» -> «... год».
            let gender = self.lexicon.nouns[year_idx].gender;
            context.noun = any_case(gender, &[false]);
            let verb_before = amount.begin > 0
                && self.is_word(amount.begin - 1)
                && (governed.is_empty() || weak)
                && self.lexicon.looks_like_verb(&self.tokens[amount.begin - 1].lower);
            if !verb_before && (!governed.is_empty() || (amount.begin > 0 && self.is_word(amount.begin - 1))) {
                context.noun.retain(|r| r.case != Case::Accusative);
                context.noun.retain(|r| r.case != Case::Nominative);
            }
            context.ordinal_use = OrdinalUse::Oblique;
        } else if let Some(u) = unit {
            let unit_noun = &self.lexicon.nouns[u.noun];
            context.noun = any_case(unit_noun.gender, &[false, true]);
            context.ordinal_use = unit_noun.ordinal_use;
        } else {
            noun = self.noun_after(amount.end, true, numerals::count_form_of(value) != numerals::CountForm::One);
            context.noun = noun.readings.clone();
            context.noun_guessed = noun.noun.is_none() && !noun.known;
            context.noun = noun.readings.clone();
            if (noun.position != 0 && self.is_day_part(noun.position)) || noun.day_part {
                context.noun.clear();
                day_part = true;
            }
            context.ordinal_use = noun.ordinal_use;
            if noun.month >= 0 && (1..=31).contains(&value) {
                let after = if noun.position == 0 { amount.end } else { self.date_end(noun.position) };
                let day_text = self.read_day(value, amount.begin, after, governed, &amount.suffix);
                words.add(&day_text);
                if noun.position == 0 {
                    return end;
                }
                if noun.month_abbreviation {
                    words.add(MONTHS[noun.month as usize]);
                    let dot = self.skip_abbreviation_dot(noun.position + 1);
                    return self.add_year(words, dot, false);
                }
                words.add(&self.tokens[noun.position].lower.clone());
                return self.add_year(words, noun.position + 1, false);
            }
            if noun.month >= 0 {
                let word = self.tokens[noun.position].lower.clone();
                context.noun = self.guess(&word);
            }
            if self.is_label(amount.begin) && amount.suffix.is_empty() {
                context.governed.clear();
                if noun.noun.is_none() {
                    context.noun.clear();
                    context.ordinal_use = OrdinalUse::None;
                }
            } else if context.noun.is_empty() && amount.suffix.is_empty() {
                if let Some(gender) = self.counted_gender {
                    context.noun = any_case(gender, &[false, true]);
                }
            }
            // «это было в 2024»: год без существительного.
            if amount.digits.len() == 4
                && (agreement::K_MIN_CALENDAR_YEAR..=2100).contains(&value)
                && noun.readings.is_empty()
                && noun.month < 0
                && amount.suffix.is_empty()
                && amount.begin > 0
                && self.is_word(amount.begin - 1)
                && (self.tokens[amount.begin - 1].lower == "в" || self.tokens[amount.begin - 1].lower == "во")
            {
                words.add(&numerals::ordinal(value, Case::Prepositional, Gender::Masculine, false));
                return end;
            }
            // «в 80-е», «1990-х»: десятилетия во множественном.
            if !amount.suffix.is_empty() && value >= 20 && value.is_multiple_of(10) && noun.readings.is_empty() {
                context.noun = any_case(Gender::Masculine, &[true]);
                context.noun_guessed = false;
            }
            // «остался 1 этаж», «есть 1 свободное место»: счёт, а не порядок.
            if context.ordinal_use == OrdinalUse::Always
                && amount.suffix.is_empty()
                && (noun.adjective || self.is_counting_word(amount.begin))
            {
                context.ordinal_use = OrdinalUse::None;
            }
        }
        let reading = agreement::agree(value, &context);
        let agrees = context
            .noun
            .iter()
            .any(|nr| !nr.plural && agreement::fits(value, &reading, nr));
        let own_noun = unit.is_none() && year.is_none() && !noun.readings.is_empty() && noun.month < 0;
        if !reading.ordinal && own_noun && noun.noun.is_some() {
            self.counted_gender = Some(self.lexicon.nouns[noun.noun.unwrap()].gender);
        } else if !reading.ordinal && agrees {
            self.counted_gender = Some(reading.gender);
        } else if !reading.ordinal && own_noun {
            self.counted_gender = None;
        }
        let mut number = agreement::read_number(value, &reading);
        if !reading.ordinal && (noun.noun.is_some() || noun.plural_only) {
            let plural_only = match noun.noun {
                Some(i) => self.lexicon.nouns[i].plural_only,
                None => noun.plural_only,
            };
            number = count_of_noun(plural_only, value, &reading, number);
        }
        // «нас было 3», «вас осталось 4»: собирательные без существительного.
        if !reading.ordinal
            && noun.readings.is_empty()
            && unit.is_none()
            && year.is_none()
            && noun.month < 0
            && amount.suffix.is_empty()
            && amount.fraction.is_empty()
            && (2..=7).contains(&value)
            && self.counts_persons(amount.begin)
        {
            const PERSONS: [&str; 6] = ["дв+ое", "тр+ое", "ч+етверо", "п+ятеро", "ш+естеро", "с+емеро"];
            number = PERSONS[(value - 2) as usize].to_string();
        }
        // «в час ночи», «с часу до четырёх ночи».
        if day_part && value == 1 && !reading.ordinal && amount.suffix.is_empty() && amount.fraction.is_empty() {
            const ONE_HOUR: [&str; 6] = ["час", "ч+асу", "ч+асу", "час", "ч+асом", "час+е"];
            number = ONE_HOUR[reading.case.index()].to_string();
        }
        words.add(&number);
        if let Some(year_idx) = year {
            let year_noun = &self.lexicon.nouns[year_idx];
            if amount.year_plural {
                words.add(&year_noun.plural[reading.case.index()]);
            } else {
                words.add(&agreement::counted_noun(year_noun, value, &reading));
            }
        }
        if let Some(u) = unit {
            words.add(&agreement::counted_noun(&self.lexicon.nouns[u.noun], value, &reading));
            words.add(&u.tail);
        }
        if amount.units.len() > 1 {
            words.add(&self.lexicon.nouns[amount.units[1].noun].plural[Case::Genitive.index()]);
            words.add(&amount.units[1].tail);
        }
        // «2 минуты»: число и известное существительное сразу после него — одна группа.
        if own_noun && noun.noun.is_some() && noun.position == amount.end && !noun.adjective {
            words.add(&self.tokens[noun.position].lower.clone());
            return noun.position + 1;
        }
        end
    }

    pub(super) fn add_decimal(&mut self, words: &mut Words, amount: &Amount, governed: &[Case], value: u64) -> usize {
        let end = amount.end;
        let unit = amount.units.first();
        let mut currency: Option<usize> = None;
        let mut currency_word = NounContext::default();
        if let Some(u) = unit {
            if amount.units.len() == 1 && self.lexicon.nouns[u.noun].subunit.is_some() {
                currency = Some(u.noun);
            }
        } else if amount.units.is_empty() {
            currency_word = self.noun_after(amount.end, false, false);
            if let Some(n) = currency_word.noun {
                if self.lexicon.nouns[n].subunit.is_some() && currency_word.position != 0 {
                    currency = Some(n);
                }
            }
        }
        if let Some(currency_idx) = currency {
            // Деньги: «92,35 рубл+я» -> «девян+осто два рубл+я, тр+идцать пять коп+еек».
            if amount.fraction.len() == 2 {
                let mut cases = governed.to_vec();
                let mut written: Vec<Case> = Vec::new();
                for reading in &currency_word.readings {
                    if reading.case != Case::Genitive {
                        written.push(reading.case);
                    }
                }
                let candidates: &[Case] = if governed.is_empty() { &written } else { governed };
                for case in candidates {
                    if written.contains(case) {
                        cases = vec![*case];
                        break;
                    }
                }
                let subunit_idx = self.lexicon.nouns[currency_idx].subunit.unwrap();
                let fraction_value = value_of(&amount.fraction);
                for (count, noun_idx) in [(value, currency_idx), (fraction_value, subunit_idx)] {
                    if count == 0 && (noun_idx == subunit_idx || fraction_value != 0) {
                        continue;
                    }
                    if noun_idx == subunit_idx && value != 0 {
                        words.add(",");
                    }
                    let gender = self.lexicon.nouns[noun_idx].gender;
                    let mut context = NumberContext::default();
                    context.governed = cases.clone();
                    context.noun = any_case(gender, &[false, true]);
                    let reading = agreement::agree(count, &context);
                    words.add(&agreement::read_number(count, &reading));
                    if currency_word.adjective && (noun_idx == currency_idx || value == 0) {
                        let mut word = amount.end;
                        while word < currency_word.position {
                            let w = self.tokens[word].lower.clone();
                            words.add(&agree_adjective(&w, count, &reading, gender));
                            word += 1;
                        }
                    }
                    words.add(&agreement::counted_noun(&self.lexicon.nouns[noun_idx], count, &reading));
                }
                if let Some(u) = unit {
                    words.add(&u.tail);
                }
                return if currency_word.position != 0 {
                    currency_word.position + 1
                } else {
                    end
                };
            }
        }
        let grammatical_case = governed.first().copied().unwrap_or(Case::Nominative);
        // «1,5 час+а» -> «полтор+а час+а», «до 1,5 часа» -> «до пол+утора час+ов».
        if value == 1 && amount.fraction == "5" && amount.units.len() <= 1 {
            let mut noun: Option<usize> = unit.map(|u| u.noun);
            let mut noun_case = grammatical_case;
            let mut gender: Option<Gender> = None;
            let mut noun_end = end;
            if noun.is_none() {
                let after = self.noun_after(amount.end, false, false);
                for reading in &after.readings {
                    let allowed = governed.is_empty()
                        || reading.case == Case::Genitive
                        || governed.contains(&reading.case);
                    if (reading.plural || reading.case == Case::Genitive) && allowed {
                        gender = Some(reading.gender);
                        if reading.plural && reading.case != Case::Genitive {
                            noun_case = reading.case;
                        }
                        break;
                    }
                }
                if after.noun.is_some() && after.position == amount.end {
                    noun = after.noun;
                    noun_end = after.position + 1;
                }
            } else {
                gender = Some(self.lexicon.nouns[noun.unwrap()].gender);
            }
            if let Some(g) = gender {
                let direct = noun_case == Case::Nominative || noun_case == Case::Accusative;
                words.add(if direct {
                    if g == Gender::Feminine { "полтор+ы" } else { "полтор+а" }
                } else {
                    "пол+утора"
                });
                if let Some(n) = noun {
                    let nref = &self.lexicon.nouns[n];
                    if direct {
                        words.add(&nref.count.clone());
                    } else {
                        words.add(&nref.plural[noun_case.index()].clone());
                    }
                    if let Some(u) = unit {
                        words.add(&u.tail);
                    }
                    return noun_end;
                }
                return end;
            }
        }
        if amount.fraction.len() <= 3 {
            // Пауза после целой части: «пятн+адцать ц+елых, шесть дес+ятых».
            let mut decimal_text = numerals::decimal(value, &amount.fraction, grammatical_case);
            if let Some(pos) = decimal_text.find(" ц+ел") {
                let start = pos + 1;
                let whole_end = decimal_text[start..]
                    .find(' ')
                    .map(|p| start + p)
                    .unwrap_or(decimal_text.len());
                if value == 0 {
                    decimal_text.replace_range(start..whole_end, "ц+елых");
                }
                if let Some(at) = decimal_text[start..].find(' ').map(|p| start + p) {
                    decimal_text.insert(at, ',');
                }
            }
            words.add(&decimal_text);
        } else {
            words.add(&numerals::cardinal(value, grammatical_case, Gender::Masculine));
            words.add("запят+ая");
            words.add(&read_digits(&amount.fraction));
        }
        if let Some(u) = unit {
            words.add(&agreement::noun_after_decimal(&self.lexicon.nouns[u.noun]));
            words.add(&u.tail);
        }
        if amount.units.len() > 1 {
            words.add(&self.lexicon.nouns[amount.units[1].noun].plural[Case::Genitive.index()]);
            words.add(&amount.units[1].tail);
        }
        end
    }
}

pub(super) fn count_of_noun(plural_only: bool, value: u64, reading: &NumeralReading, number: String) -> String {
    let case_index = reading.case.index();
    let direct = reading.case == Case::Nominative || reading.case == Case::Accusative;
    let last_word = number.rfind(' ').map(|p| p + 1).unwrap_or(0);
    if plural_only && numerals::count_form_of(value) == numerals::CountForm::One {
        const ONE_PLURAL: [&str; 6] = ["одн+и", "одн+их", "одн+им", "одн+и", "одн+ими", "одн+их"];
        return format!("{}{}", &number[..last_word], ONE_PLURAL[case_index]);
    }
    if plural_only && direct && (2..=4).contains(&value) {
        const COLLECTIVE: [&str; 3] = ["дв+ое", "тр+ое", "ч+етверо"];
        return COLLECTIVE[(value - 2) as usize].to_string();
    }
    number
}

/// Прилагательное, записанное в родительном падеже единственного числа после дроби.
pub(super) fn agree_adjective(word: &str, count: u64, reading: &NumeralReading, gender: Gender) -> String {
    const VELAR: &str = "кгхжшчщ";
    for ending in ["ого", "его"] {
        if word.len() <= ending.len() || !word.ends_with(ending) {
            continue;
        }
        let stem = &word[..word.len() - ending.len()];
        let soft = ending == "его";
        let velar = !soft && stem.chars().last().map(|c| VELAR.contains(c)).unwrap_or(false);
        let i = soft || velar;
        let masculine: [&str; 6] = [
            if i { "ий" } else { "ый" },
            if soft { "его" } else { "ого" },
            if soft { "ему" } else { "ому" },
            if i { "ий" } else { "ый" },
            if i { "им" } else { "ым" },
            if soft { "ем" } else { "ом" },
        ];
        let feminine: [&str; 6] = [
            if soft { "яя" } else { "ая" },
            if soft { "ей" } else { "ой" },
            if soft { "ей" } else { "ой" },
            if soft { "юю" } else { "ую" },
            if soft { "ей" } else { "ой" },
            if soft { "ей" } else { "ой" },
        ];
        let plural: [&str; 6] = [
            if i { "ие" } else { "ые" },
            if i { "их" } else { "ых" },
            if i { "им" } else { "ым" },
            if i { "ие" } else { "ые" },
            if i { "ими" } else { "ыми" },
            if i { "их" } else { "ых" },
        ];
        let case_index = reading.case.index();
        let direct = reading.case == Case::Nominative || reading.case == Case::Accusative;
        if numerals::count_form_of(count) == numerals::CountForm::One {
            let suffix = if gender == Gender::Feminine { feminine[case_index] } else { masculine[case_index] };
            return format!("{stem}{suffix}");
        }
        if !direct {
            return format!("{stem}{}", plural[case_index]);
        }
        let few_feminine = numerals::count_form_of(count) == numerals::CountForm::Few && gender == Gender::Feminine;
        return format!(
            "{stem}{}",
            if few_feminine { plural[0] } else { plural[Case::Genitive.index()] }
        );
    }
    word.to_string()
}

impl Amount {
    pub(super) fn new(begin: usize) -> Self {
        Self {
            begin,
            end: begin,
            sign: 0,
            digits: String::new(),
            fraction: String::new(),
            suffix: String::new(),
            compound: String::new(),
            units: Vec::new(),
            year_abbreviation: false,
            year_plural: false,
        }
    }
}
