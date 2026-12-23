//! Слова, сокращения, адреса, пунктуация и главный цикл.

use super::*;

impl<'a> Normalization<'a> {
    pub(super) fn new(lexicon: &'a Lexicon, words: &'a WordReader, text: &str) -> Self {
        let tokens = tokenize(text);
        let lower_cyrillic = tokens
            .iter()
            .any(|t| t.kind == TokenType::Word && t.text.chars().any(|c| ('а'..='я').contains(&c) || c == 'ё'));
        Self {
            lexicon,
            words,
            tokens,
            pieces: Vec::new(),
            governed: std::cell::RefCell::new(std::collections::HashMap::new()),
            word_governed: std::cell::RefCell::new(std::collections::HashMap::new()),
            lower_cyrillic,
            counted_gender: None,
        }
    }

    pub(super) fn run(&mut self) -> usize {
        let mut index = 0usize;
        while index < self.tokens.len() {
            let first_piece = self.pieces.len();
            if let Some(end) = self.try_number(index) {
                index = end;
                self.agree_preposition(first_piece);
            } else if self.tokens[index].kind == TokenType::Word {
                let roman = self.try_roman(index);
                if roman.is_some() {
                    self.agree_preposition(first_piece);
                }
                index = match roman {
                    Some(end) => end,
                    None => self.add_word(index),
                };
            } else if self.is_sentence_end(index) {
                index = self.add_sentence_end(index);
            } else {
                index = self.add_symbol(index);
            }
        }
        self.pieces.len()
    }

    pub(super) fn try_reading(&mut self, index: usize) -> Option<usize> {
        const MAX_TOKENS: usize = 6;
        const JOINS: [&str; 7] = ["-", "&", "/", "'", "’", ".", "!"];
        let mut written = String::new();
        let mut written_lower = String::new();
        let mut best: Option<String> = None;
        let mut best_end = index;
        let end_limit = self.tokens.len().min(index + MAX_TOKENS);
        for end in index..end_limit {
            let token = &self.tokens[end];
            if token.kind == TokenType::Symbol && !JOINS.contains(&token.text.as_str()) {
                break;
            }
            if end > index && token.space {
                written.push(' ');
                written_lower.push(' ');
            }
            written.push_str(&token.text);
            written_lower.push_str(if token.kind == TokenType::Word { &token.lower } else { &token.text });
            // Ищем только пока ключ таблицы начинается так же.
            if !self.words.is_table_prefix(&written_lower) {
                break;
            }
            if end > index && token.kind != TokenType::Symbol {
                if let Some(reading) = self.words.from_table(&written) {
                    if !reading.is_empty() {
                        best = Some(reading.to_string());
                        best_end = end + 1;
                    }
                }
            }
        }
        let best = best?;
        let space = self.tokens[index].space;
        self.push(&best, Kind::Word, space);
        Some(best_end)
    }

    /// «2x3», «2х3»: «два на три».
    pub(super) fn add_word(&mut self, index: usize) -> usize {
        if let Some(end) = self.try_reading(index) {
            return end;
        }
        if let Some(end) = self.try_initial(index) {
            return end;
        }
        if let Some(end) = self.try_abbreviation(index) {
            return end;
        }
        if let Some(end) = self.try_net_address(index) {
            return end;
        }
        let token = self.tokens[index].clone();
        let mut latin = 0usize;
        let mut letters = 0usize;
        let mut capitals = 0usize;
        for ch in token.text.chars() {
            if ch == '+' || is_combining_mark(ch) {
                continue;
            }
            letters += 1;
            latin += usize::from(is_latin_letter(ch));
            capitals += usize::from(to_lower(ch) != ch);
        }
        if (token.lower == "x" || token.lower == "х")
            && index > 0
            && self.is_number(index - 1)
            && self.is_number(index + 1)
        {
            self.push("на", Kind::Word, token.space);
            return index + 1;
        }
        if latin == 0 {
            // Аббревиатура («МЧС») читается как слово или по буквам только в тексте с маленькими буквами.
            let abbreviation = self.lower_cyrillic
                && (2..=5).contains(&letters)
                && capitals == letters
                && !self.lexicon.is_service_word("word", &token.lower)
                && self.lexicon.word_forms(&token.lower).is_empty();
            let reading = if abbreviation {
                self.words.read_abbreviation(&token.text)
            } else {
                token.lower.clone()
            };
            self.push(&reading, Kind::Word, token.space);
            return index + 1;
        }
        if latin < letters {
            let mixed = self.read_mixed(&token.text);
            self.push(&mixed, Kind::Word, token.space);
            return index + 1;
        }
        if self.lexicon.is_service_word("garbage", &token.lower) {
            return index + 1;
        }
        // «c 5 до 7»: латинская «c» вместо русской.
        if token.text.chars().count() == 1 && self.lower_cyrillic && "acoyk".contains(&token.text) {
            let russian = russian_letters(&token.text, true);
            self.push(&russian, Kind::Word, token.space);
            return index + 1;
        }
        // «Wi-Fi», «R&B», «AC/DC», «Don't»: сначала таблица, потом по словам.
        const JOINS: [&str; 5] = ["-", "&", "/", "'", "’"];
        let mut end = index + 1;
        let mut key = token.text.clone();
        while end + 1 < self.tokens.len()
            && self.glued(end)
            && self.glued(end + 1)
            && self.is_latin_word(end + 1)
            && JOINS.contains(&self.tokens[end].text.as_str())
        {
            key.push_str(&self.tokens[end].text);
            key.push_str(&self.tokens[end + 1].text);
            end += 2;
        }
        let mut reading = self.words.from_table(&key).map(|s| s.to_string()).unwrap_or_default();

        if reading.is_empty() {
            let mut word = token.text.clone();
            let mut part = index + 1;
            while part <= end {
                let join = if part < end { self.tokens[part].text.clone() } else { String::new() };
                if join == "'" || join == "’" {
                    word.push_str(&self.tokens[part + 1].text);
                    part += 2;
                    continue;
                }
                reading.push_str(&self.words.read_latin(&word));
                reading.push_str(match join.as_str() {
                    "-" => "-",
                    "&" => " энд ",
                    "" => "",
                    _ => " ",
                });
                if part < end {
                    word = self.tokens[part + 1].text.clone();
                }
                part += 2;
            }
        }
        self.push(&reading, Kind::Word, token.space);
        end
    }

    /// «т. е.», «ул.», «д. 5», «Невский пр.»: самое длинное сокращение, у которого условие выполнено.
    pub(super) fn try_abbreviation(&mut self, index: usize) -> Option<usize> {
        const MAX_TOKENS: usize = 8;
        let mut written = String::new();
        let mut best: Option<(crate::lexicon::Abbreviation, usize)> = None;
        let end_limit = self.tokens.len().min(index + MAX_TOKENS);
        for end in index..end_limit {
            let token = &self.tokens[end];
            if token.kind == TokenType::Number
                || (token.kind == TokenType::Symbol && token.text != "." && token.text != "-")
            {
                break;
            }
            // Два слова подряд сохраняют границу: «в т. ч.» — «в_т.ч.».
            if end > index && token.kind == TokenType::Word && self.tokens[end - 1].kind == TokenType::Word {
                written.push('_');
            }
            written.push_str(if token.kind == TokenType::Word { &token.lower } else { &token.text });
            if !self.lexicon.is_abbreviation_prefix(&written) {
                break;
            }
            let abbreviations = self.lexicon.find_abbreviation(&written).cloned();
            let Some(abbreviations) = abbreviations else { continue };
            // Слова подряд — сокращение только с точкой или дефисом: «и т. д.», не «в т» для «вт».
            if end > index && !written.contains('.') && !written.contains('-') {
                continue;
            }
            for abbreviation in abbreviations {
                if self.holds(abbreviation.condition, index, end + 1) {
                    best = Some((abbreviation, end + 1));
                    break;
                }
            }
        }
        let (best, best_end) = best?;
        // «5 руб. Доставка завтра»: точка кончает предложение, если дальше не имя.
        let ends_sentence = self.is_symbol(best_end - 1, ".")
            && !best.before_name
            && self.capital_at(best_end);
        if best.noun.is_none() {
            let space = self.tokens[index].space;
            self.push(&best.reading, Kind::Word, space);
            if ends_sentence {
                self.push(".", Kind::End, false);
            }
            return Some(best_end);
        }
        // Место: «в г+ороде», «на +улице», «к д+ому»; после «смотр+и» винительный.
        let mut governed = self.governed_before(index);
        if governed.is_empty() {
            if let Some(last) = self.pieces.last() {
                if last.kind == Kind::Word {
                    let text = last.text.clone();
                    governed = self.lexicon.governed_cases(&lookup_key(&text)).to_vec();
                }
            }
        }
        let noun_idx = best.noun.unwrap();
        let noun = &self.lexicon.nouns[noun_idx];
        let mut grammatical_case = Case::Nominative;
        if noun.time || noun.animate {
            // «в сред+у», «до понед+ельника», «у проф+ессора»: падеж, который слово называет первым.
            grammatical_case = governed.first().copied().unwrap_or(Case::Nominative);
        } else {
            for preferred in [
                Case::Prepositional,
                Case::Dative,
                Case::Genitive,
                Case::Instrumental,
                Case::Accusative,
            ] {
                if governed.contains(&preferred) {
                    grammatical_case = preferred;
                    break;
                }
            }
        }
        let reading = self.lexicon.nouns[noun_idx].singular[grammatical_case.index()].clone();
        let space = self.tokens[index].space;
        self.push(&reading, Kind::Word, space);
        if ends_sentence {
            self.push(".", Kind::End, false);
        }
        Some(best_end)
    }

    pub(super) fn holds(&self, condition: AbbrCondition, begin: usize, end: usize) -> bool {
        match condition {
            AbbrCondition::Always => true,
            AbbrCondition::Number => self.is_number(end),
            AbbrCondition::Name => {
                let quote = end < self.tokens.len()
                    && (self.tokens[end].text == "«" || self.tokens[end].text == "\"" || self.tokens[end].text == "“");
                quote
                    || (self.is_word(end) && starts_upper(&self.tokens[end]))
                    || (begin > 0 && self.is_word(begin - 1) && starts_upper(&self.tokens[begin - 1]))
            }
            AbbrCondition::Address => {
                // «д.» раньше в предложении.
                const MAX_DISTANCE: usize = 16;
                let mut index = begin;
                while index > 0 && begin - index < MAX_DISTANCE {
                    if self.is_symbol(index - 1, "?") || self.is_symbol(index - 1, "!") {
                        return false;
                    }
                    if self.is_word(index - 1)
                        && (self.tokens[index - 1].lower == "д" || self.tokens[index - 1].lower == "корп")
                        && self.is_symbol(index, ".")
                    {
                        return true;
                    }
                    index -= 1;
                }
                false
            }
        }
    }

    /// «info@example.com», «www.example.ru», «index.html»: имя и хост, путь не читается.
    pub(super) fn try_net_address(&mut self, index: usize) -> Option<usize> {
        if !self.is_latin_word(index) {
            return None;
        }
        const PARTS: [&str; 13] = [".", "@", "-", "_", "/", ":", "?", "=", "&", "%", "#", "~", "+"];
        const MAX_ADDRESS_TOKENS: usize = 64;
        let mut end = index + 1;
        while end < self.tokens.len()
            && end < index + MAX_ADDRESS_TOKENS
            && self.glued(end)
            && (self.is_latin_word(end)
                || self.is_number(end)
                || PARTS.contains(&self.tokens[end].text.as_str()))
        {
            end += 1;
        }
        while end > index + 1 && self.tokens[end - 1].kind == TokenType::Symbol {
            end -= 1;
        }
        let mut host = index;
        let scheme = (self.tokens[index].lower == "http" || self.tokens[index].lower == "https")
            && self.is_symbol(index + 1, ":")
            && self.is_symbol(index + 2, "/")
            && self.is_symbol(index + 3, "/");
        if scheme {
            host = index + 4;
        }
        let mut at = 0usize;
        for current in index..end {
            if self.is_symbol(current, "@") {
                at = current;
                break;
            }
        }
        if at != 0 {
            host = at + 1;
        }
        if host + 1 < end && self.tokens[host].lower == "www" && self.is_symbol(host + 1, ".") {
            host += 2;
        }
        // Хост: слова и числа между точками и дефисами.
        let mut host_end = host;
        let mut dots = 0usize;
        while host_end < end
            && (self.is_word(host_end)
                || self.is_number(host_end)
                || self.is_symbol(host_end, ".")
                || self.is_symbol(host_end, "-"))
        {
            dots += usize::from(self.is_symbol(host_end, "."));
            host_end += 1;
        }
        if dots == 0 || host_end == host {
            return None;
        }
        let mut words = Words::new();
        let add_part = |part: usize, words: &mut Words| {
            if self.is_number(part) {
                words.add(&read_group(&self.tokens[part].text));
            } else if self.is_word(part) {
                words.add(&self.words.read_latin(&self.tokens[part].text));
            } else if self.is_symbol(part, ".") {
                words.add("т+очка");
            }
        };
        if at != 0 {
            let start = if scheme { index + 4 } else { index };
            for part in start..at {
                add_part(part, &mut words);
            }
            words.add("соб+ака");
        }
        for part in host..host_end {
            add_part(part, &mut words);
        }
        let space = self.tokens[index].space;
        self.push(&words.text, Kind::Word, space);
        Some(end)
    }

    /// Русское слово с латинскими буквами: двойники становятся русскими («cвeт»), иначе части — отдельные слова.
    pub(super) fn read_mixed(&self, word: &str) -> String {
        let russian = russian_letters(word, false);
        if russian.len() > word.len() {
            return russian;
        }
        let mut parts = Words::new();
        let mut part = String::new();
        let mut latin_part = false;
        for ch in word.chars() {
            let latin = if is_combining_mark(ch) {
                latin_part
            } else {
                is_latin_letter(ch) || (ch.is_ascii() && ch != '+')
            };
            if !part.is_empty() && latin != latin_part {
                let text = if latin_part {
                    self.words.read_latin(&part)
                } else {
                    part.clone()
                };
                parts.add(&text);
                part.clear();
            }
            latin_part = latin;
            if latin {
                part.push(ch);
            } else {
                part.push(to_lower(ch));
            }
        }
        if !part.is_empty() {
            let text = if latin_part {
                self.words.read_latin(&part)
            } else {
                part.clone()
            };
            parts.add(&text);
        }
        parts.text
    }

    pub(super) fn add_sentence_end(&mut self, index: usize) -> usize {
        let space_before = self.tokens[index].space;
        let mut question = false;
        let mut exclamation = false;
        let mut dots = 0usize;
        let mut closing: Vec<String> = Vec::new();
        let mut at = index;
        while at < self.tokens.len() {
            let text = self.tokens[at].text.clone();
            if self.is_sentence_end(at) {
                question = question || text == "?";
                exclamation = exclamation || text == "!";
                dots += if text == "…" { 2 } else if text == "." { 1 } else { 0 };
            } else if self.glued(at) && (text == "»" || text == "”" || text == "\"" || text == ")") {
                closing.push(output_symbol(&text).to_string());
            } else {
                break;
            }
            at += 1;
        }
        // «я жду... 2 минуты»: многоточие перед маленькой буквой или числом — пауза внутри.
        let pause = !question
            && !exclamation
            && dots > 1
            && closing.is_empty()
            && ((self.is_word(at) && !starts_upper(&self.tokens[at])) || self.is_number(at));
        if pause {
            self.push(".", Kind::Mark, space_before);
            return at;
        }
        self.push(if question { "?" } else if exclamation { "!" } else { "." }, Kind::End, space_before);
        for mark in closing {
            self.push(&mark, Kind::Mark, false);
        }
        self.counted_gender = None;
        at
    }

    pub(super) fn is_single_capital(&self, at: usize) -> bool {
        self.is_word(at) && starts_upper(&self.tokens[at]) && self.tokens[at].text.chars().count() == 1
    }

    /// «А. С. Пушкин», «Пушкин А. С.»: заглавная буква с точкой — инициал, точка не граница.
    pub(super) fn try_initial(&mut self, index: usize) -> Option<usize> {
        if !self.is_single_capital(index) || !self.is_symbol(index + 1, ".") || !self.glued(index + 1) {
            return None;
        }
        let name_after = self.is_word(index + 2) && starts_upper(&self.tokens[index + 2]);
        let initial_before = index >= 2 && self.is_symbol(index - 1, ".") && self.is_single_capital(index - 2);
        let name_before = index >= 1
            && self.is_word(index - 1)
            && starts_upper(&self.tokens[index - 1])
            && !self.is_single_capital(index - 1);
        let initial_after = self.is_single_capital(index + 2) && self.is_symbol(index + 3, ".");
        if !(name_after || initial_before || name_before)
            || (name_after && name_before && !initial_after && !initial_before)
        {
            return None;
        }
        let token = self.tokens[index].clone();
        let latin = self.is_latin_word(index);
        let reading = if latin {
            latin::spell_latin(&token.text)
        } else {
            latin::spell_cyrillic(&token.text)
        };
        self.push(&reading, Kind::Word, token.space);
        Some(index + 2)
    }

    /// Токен после первого `close` от `index` в пределах нескольких токенов, или `index`.
    pub(super) fn skip_to(&self, index: usize, close: &str, russian_allowed: bool) -> usize {
        const MAX_MARKUP_TOKENS: usize = 64;
        let end_limit = self.tokens.len().min(index + MAX_MARKUP_TOKENS);
        for end in (index + 1)..end_limit {
            if self.tokens[end].text == close {
                return end + 1;
            }
            if !russian_allowed
                && self.tokens[end].kind == TokenType::Word
                && self.tokens[end].text.chars().next().map(|c| c as u32 >= 0x80).unwrap_or(false)
            {
                return index;
            }
        }
        index
    }

    pub(super) fn add_symbol(&mut self, index: usize) -> usize {
        let token = self.tokens[index].clone();
        let text = token.text.as_str();
        let space = token.space;
        // «1,5–2,5 л»: граница диапазона дробей читается, единица — один раз после него.
        let range_dash = text == "-" || text == "–" || text == "—";
        if range_dash
            && index >= 3
            && self.is_number(index - 1)
            && (self.is_symbol(index - 2, ",") || self.is_symbol(index - 2, "."))
            && self.glued(index - 1)
            && self.is_number(index - 3)
            && self.is_number(index + 1)
            && self.glued(index + 1)
        {
            self.push("-", Kind::Clause, true);
            return index + 1;
        }
        // «<b>», «</speak>», «<!-- -->», «&amp;», «&#1055;», «[auto_wednesday]».
        if text == "<"
            && self.glued(index + 1)
            && (self.is_word(index + 1) || self.is_symbol(index + 1, "/") || self.is_symbol(index + 1, "!"))
        {
            let end = self.skip_to(index, ">", true);
            if end != index {
                return end;
            }
        }
        if text == "&" && self.glued(index + 1) && (self.is_word(index + 1) || self.is_symbol(index + 1, "#")) {
            let end = self.skip_to(index, ";", false);
            if end != index && end <= index + 4 {
                return end;
            }
        }
        // «[ссылка](https://…)»: адрес ссылки не читается.
        if text == "("
            && self.is_word(index + 1)
            && self.glued(index + 1)
            && matches!(self.tokens[index + 1].lower.as_str(), "http" | "https" | "www")
        {
            let end = self.skip_to(index, ")", false);
            if end != index {
                return end;
            }
        }
        // «[auto_wednesday]», «{user_name}», «{0}»: разметка и подстановки не читаются.
        if text == "[" || text == "{" {
            let close = if text == "[" { "]" } else { "}" };
            let end = self.skip_to(index, close, false);
            if end != index {
                const MARKUP: [&str; 5] = ["_", ":", "=", "/", "#"];
                let markup = self.tokens[(index + 1)..(end - 1)]
                    .iter()
                    .any(|t| MARKUP.iter().any(|m| t.text.contains(m)));
                let placeholder = text == "{"
                    && ((end == index + 3 && self.is_number(index + 1))
                        || (index > 0 && self.is_symbol(index - 1, "$") && self.glued(index)));
                if markup || placeholder {
                    return end;
                }
            }
        }
        // Между двумя числами.
        const OPERATORS: [(&str, &str); 9] = [
            ("=", "равн+о"),
            ("×", "на"),
            ("*", "умн+ожить на"),
            ("÷", "раздел+ить на"),
            ("/", "раздел+ить на"),
            ("<", "м+еньше"),
            (">", "б+ольше"),
            ("≤", "м+еньше или равн+о"),
            ("≥", "б+ольше или равн+о"),
        ];
        // «4.5/5»: оценка, «из»; «6 / 2»: деление.
        if text == "/"
            && index >= 3
            && self.is_number(index - 1)
            && self.is_number(index + 1)
            && self.glued(index)
            && (self.is_symbol(index - 2, ".") || self.is_symbol(index - 2, ","))
        {
            self.push("из", Kind::Word, space);
            return index + 1;
        }
        if index > 0 && self.is_number(index - 1) && (self.is_number(index + 1) || self.is_sign(index + 1)) {
            for (symbol, spoken) in OPERATORS {
                if text == symbol {
                    self.push(spoken, Kind::Word, space);
                    return index + 1;
                }
            }
        }
        // «Miyagi & Andy Panda», «свет & звук»; один — разметка.
        if text == "&" {
            if index > 0 && self.is_word(index - 1) && self.is_word(index + 1) {
                let latin = self.is_latin_word(index - 1) && self.is_latin_word(index + 1);
                self.push(if latin { "энд" } else { "и" }, Kind::Word, space);
            }
            return index + 1;
        }
        // «;» кончает предложение: следующая часть читается с интонацией нового предложения.
        if text == ";" {
            self.push(".", Kind::End, space);
            self.counted_gender = None;
            return index + 1;
        }
        const WORDS_LIST: [(&str, &str); 4] = [
            ("+", "плюс"),
            ("№", "н+омер"),
            ("§", "пар+аграф"),
            ("≈", "прим+ерно"),
        ];
        for (symbol, spoken) in WORDS_LIST {
            if text == symbol {
                self.push(spoken, Kind::Word, space);
                return index + 1;
            }
        }
        if text == "~" && self.is_number(index + 1) {
            self.push("+около", Kind::Word, space);
            return index + 1;
        }
        let symbol = output_symbol(text);
        const MARKS: [&str; 7] = [",", ";", ":", "-", "(", ")", "\""];
        if !MARKS.contains(&symbol) {
            return index + 1;
        }
        // Тире между словами, а не дефис внутри слова.
        let dash = symbol == "-"
            && (space || (index + 1 < self.tokens.len() && self.tokens[index + 1].space));
        let clause = symbol == "," || symbol == ";" || symbol == ":" || dash;
        self.push(symbol, if clause { Kind::Clause } else { Kind::Mark }, space);
        index + 1
    }

    /// Собирает предложения из кусков по образцу `sentence_splitter.cpp`: знак конца, закрывающие
    /// кавычки и скобки идут с ним; слова через пробел; знаки приклеиваются к предыдущему слову.
    pub(super) fn to_sentences(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let n = self.pieces.len();
        let mut begin = 0usize;
        let mut index = 0usize;
        while index < n {
            if self.pieces[index].kind != Kind::End {
                index += 1;
                continue;
            }
            let mut end = self.pieces[index].text.clone();
            let mut next = index + 1;
            while next < n
                && self.pieces[next].kind == Kind::Mark
                && !self.pieces[next].space
                && (self.pieces[next].text == "\"" || self.pieces[next].text == ")")
            {
                end.push_str(&self.pieces[next].text);
                next += 1;
            }
            self.add_sentence(&mut out, begin, index, &end);
            begin = next;
            index = next;
        }
        self.add_sentence(&mut out, begin, n, ".");
        out
    }

    pub(super) fn add_sentence(&self, out: &mut Vec<String>, begin: usize, end: usize, end_mark: &str) {
        let (text, _cuts) = render_pieces(&self.pieces, begin, end);
        add_rendered(out, &text, end_mark);
    }
}

pub(super) fn is_closing(text: &str, kind: Kind) -> bool {
    kind != Kind::Word && text.chars().count() == 1 && ".,;:?!)".contains(text)
}

/// Склеивает куски в одно предложение ([begin, end)) по правилам Render из `sentence_splitter.cpp`.
pub(super) fn render_pieces(pieces: &[Piece], begin: usize, end: usize) -> (String, Vec<(usize, bool)>) {
    let mut text = String::new();
    let mut cuts: Vec<(usize, bool)> = Vec::new();
    let mut last_word = false;
    let mut after_opening = false;
    let mut after_closing = false;
    let mut after_dash = false;
    let mut after_clause = false;
    for piece in &pieces[begin..end] {
        if piece.text.is_empty() {
            continue;
        }
        let dash = piece.kind == Kind::Clause && piece.text == "-";
        let closing = is_closing(&piece.text, piece.kind);
        let space = !text.is_empty()
            && !closing
            && !after_opening
            && (piece.space
                || dash
                || after_dash
                || (piece.kind == Kind::Word && (last_word || after_closing)));
        if !text.is_empty() && (after_clause || space) {
            cuts.push((text.len(), after_clause));
        }
        if space {
            text.push(' ');
        }
        text.push_str(&piece.text);
        last_word = piece.kind == Kind::Word;
        after_opening = piece.text == "(";
        after_closing = closing;
        after_dash = dash;
        after_clause = piece.kind == Kind::Clause;
    }
    (text, cuts)
}

pub(super) fn has_letters(text: &str) -> bool {
    text.chars().any(is_letter)
}

/// Оставляет буквы алфавита контракта: строчные русские, одиночные пробелы, знаки .,;:?!-()", '+' перед гласной.
/// Лишние символы становятся пробелом; скопления знаков сворачиваются к самому сильному.
pub(super) fn keep_alphabet(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut kept = String::new();
    for (i, &ch) in chars.iter().enumerate() {
        let russian = ('а'..='я').contains(&ch) || ch == 'ё';
        let mark = ".,;:?!-()\"".contains(ch);
        let stress = ch == '+' && chars.get(i + 1).map(|&n| "аеёиоуыэюя".contains(n)).unwrap_or(false);
        if russian || mark || stress {
            kept.push(ch);
        } else {
            kept.push(' ');
        }
    }
    // tidy: убираем лишние пробелы и сворачиваем скопления знаков
    let kept_chars: Vec<char> = kept.chars().collect();
    let mut tidy: Vec<char> = Vec::new();
    let mut pos = 0usize;
    const RANKS: &str = ",-:;.!?";
    while pos < kept_chars.len() {
        let letter = kept_chars[pos];
        if letter == ' ' {
            let next = kept_chars[pos..].iter().position(|&c| c != ' ').map(|o| pos + o);
            let skip = tidy.is_empty()
                || *tidy.last().unwrap() == '('
                || next.is_none()
                || ".,;:?!)".contains(kept_chars[next.unwrap()]);
            if skip {
                pos = next.unwrap_or(kept_chars.len());
                continue;
            }
            tidy.push(' ');
            pos = next.unwrap();
            continue;
        }
        let is_cyr_or_plus = |c: char| !c.is_ascii() || c == '+';
        let hyphen = letter == '-'
            && !tidy.is_empty()
            && is_cyr_or_plus(*tidy.last().unwrap())
            && pos + 1 < kept_chars.len()
            && is_cyr_or_plus(kept_chars[pos + 1]);
        let opening = tidy.iter().rposition(|&c| c != ' ');
        if RANKS.contains(letter)
            && !hyphen
            && opening.map(|o| tidy[o] == '(').unwrap_or(false)
            && ",-:;".contains(letter)
        {
            pos += 1;
            continue;
        }
        if letter == ')' {
            while let Some(&last) = tidy.last() {
                if " ,-:;".contains(last) {
                    tidy.pop();
                } else {
                    break;
                }
            }
        }
        if RANKS.contains(letter) && !hyphen {
            let back = tidy.iter().rposition(|&c| !" \")".contains(c));
            let dash_back = back.map(|b| tidy[b] == '-').unwrap_or(false);
            if let Some(b) = back {
                if RANKS.contains(tidy[b]) && (tidy[b] != '-' || dash_back) {
                    if RANKS.find(letter) > RANKS.find(tidy[b]) {
                        tidy.remove(b);
                        while tidy.last() == Some(&' ') {
                            tidy.pop();
                        }
                        if letter == '-' {
                            tidy.push(' ');
                            tidy.push('-');
                        } else {
                            tidy.push(letter);
                        }
                    }
                    pos += 1;
                    continue;
                }
            }
        }
        tidy.push(letter);
        pos += 1;
    }
    // single: пробелы заново, дефис после буквы — тире
    let mut single = String::new();
    for (i, &ch) in tidy.iter().enumerate() {
        if ch == ' ' {
            let next_ok = i + 1 < tidy.len() && tidy[i + 1] != ' ' && !".,;:?!)".contains(tidy[i + 1]);
            if single.is_empty() || single.ends_with('(') || !next_ok {
                continue;
            }
        }
        let glued_dash = ch == '-'
            && i > 0
            && (!tidy[i - 1].is_ascii() || tidy[i - 1] == '+')
            && (i + 1 >= tidy.len() || tidy[i + 1] == ' ');
        if glued_dash {
            single.push(' ');
        }
        single.push(ch);
    }
    single
}

/// Снимает висящие знаки в начале и конце: без «,», «-», «:», «)» впереди и без «-», «(», «:» позади.
pub(super) fn trim_marks(text: &str) -> &str {
    let chars: Vec<char> = text.chars().collect();
    let mut begin = 0usize;
    while begin < chars.len() && " ,-:).;!?".contains(chars[begin]) {
        begin += 1;
    }
    let mut end = chars.len();
    while end > begin && " ,;:-(.!?".contains(chars[end - 1]) {
        end -= 1;
    }
    let start_byte = chars[..begin].iter().map(|c| c.len_utf8()).sum::<usize>();
    let end_byte = chars[..end].iter().map(|c| c.len_utf8()).sum::<usize>();
    &text[start_byte..end_byte]
}

/// Дописывает предложение с концом и знаками закрытия; без букв — отбрасывает.
pub(super) fn add_rendered(out: &mut Vec<String>, text: &str, end_mark: &str) {
    let mut end = end_mark.to_string();
    let closing = end.chars().position(|c| c == ')' || c == '"');
    if let Some(pos) = closing {
        let allowed = pos + 4;
        if end.chars().count() > allowed {
            end = end.chars().take(allowed).collect();
        }
    }
    let kept = keep_alphabet(text);
    let trimmed = trim_marks(&kept);
    if trimmed.is_empty() || !has_letters(trimmed) {
        return;
    }
    // знак перед закрывающей кавычкой/скобкой в конце не читается: «шесть:». -> «шесть.»
    let body = trimmed.to_string();
    let body = {
        let chars: Vec<char> = body.chars().collect();
        let mut body = body;
        loop {
            let at = body.char_indices().rev().find(|(_, c)| !") \")".contains(*c)).map(|(i, _)| i);
            if let Some(at) = at {
                let ch = body[at..].chars().next().unwrap();
                if ",;:-.!?".contains(ch) && body.len() > at + ch.len_utf8() {
                    body.remove(at);
                    continue;
                }
            }
            let _ = chars;
            break;
        }
        body
    };
    out.push(format!("{body}{end}"));
}

/// Нормализует текст и делит его на предложения.
pub fn normalize_text(text: &str, lexicon: &Lexicon, words: &WordReader) -> Vec<String> {
    let mut n = Normalization::new(lexicon, words, text);
    n.run();
    n.to_sentences()
}

/// Нормализует и склеивает в одну строку (для отладки и тестов).
pub fn normalize_to_string(text: &str, lexicon: &Lexicon, words: &WordReader) -> String {
    normalize_text(text, lexicon, words).join(" ")
}
