//! Правила вопросительной интонации (порт `question_rules.cpp`): по тексту предложения находит
//! отрезки, которые надо прочитать с вопросительной мелодией (метки `question_label_dict`).

use crate::acoustic::PreparedSentence;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, Default)]
struct RulesJson {
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    sentence_starts: Vec<String>,
    #[serde(default)]
    before_particles: Vec<String>,
    #[serde(default)]
    before_question_mark: Vec<String>,
    #[serde(default)]
    contrast_conjunctions: Vec<String>,
}

pub struct QuestionRules {
    words: Vec<String>,
    sentence_starts: Vec<String>,
    before_particles: Vec<String>,
    before_question_mark: Vec<String>,
    contrast_conjunctions: Vec<String>,
}

/// 'ё' -> 'е': оба символа в UTF-8 занимают по два байта, смещения не сдвигаются.
fn fold_yo(text: &str) -> String {
    text.replace('ё', "е")
}

/// Диапазон в `plain`-тексте (байты).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextRange {
    pub begin: usize,
    pub size: usize,
}

fn normalize_list(list: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in list {
        let word = fold_yo(&item);
        if !word.is_empty() && !out.contains(&word) {
            out.push(word);
        }
    }
    out
}

impl QuestionRules {
    pub fn load(path: &std::path::Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let json: RulesJson = serde_json::from_str(&text).ok()?;
        Some(Self {
            words: normalize_list(json.words),
            sentence_starts: normalize_list(json.sentence_starts),
            before_particles: normalize_list(json.before_particles),
            before_question_mark: normalize_list(json.before_question_mark),
            contrast_conjunctions: normalize_list(json.contrast_conjunctions),
        })
    }

    /// Отрезки предложения, читаемые с вопросительной интонацией.
    pub fn find(&self, sentence: &PreparedSentence) -> Vec<TextRange> {
        let text = fold_yo(&sentence.plain);
        if !text.contains('?') {
            return Vec::new();
        }
        // Слова, соединённые пустым дефисом, — одно слово: «кто-то» не «кто».
        let bytes = text.as_bytes();
        let mut words: Vec<TextRange> = Vec::new();
        for &(plain_begin, plain_size, _mb, _ms) in &sentence.words {
            let range = TextRange { begin: plain_begin, size: plain_size };
            let last = words.last_mut();
            if let Some(last) = last {
                if last.begin + last.size + 1 == range.begin
                    && range.begin >= 1
                    && bytes.get(range.begin - 1) == Some(&b'-')
                {
                    last.size = range.begin + range.size - last.begin;
                    continue;
                }
            }
            words.push(range);
        }
        let end_of = |i: usize| words[i].begin + words[i].size;
        let word_at = |i: usize| -> &str {
            &text[words[i].begin..end_of(i)]
        };
        let before_question_mark = |i: usize| -> bool {
            let end = end_of(i);
            end < text.len() && bytes.get(end) == Some(&b'?')
        };
        let space_after = |i: usize| -> bool {
            i + 1 < words.len()
                && end_of(i) + 1 == words[i + 1].begin
                && bytes.get(end_of(i)) == Some(&b' ')
        };
        let mut spans: Vec<TextRange> = Vec::new();
        let mut keep_default = true;
        let mut add = |begin: usize, end: usize, in_any_clause: bool| {
            spans.push(TextRange { begin, size: end - begin });
            keep_default = keep_default && !in_any_clause && text[end..].contains(',');
        };
        for start in &self.sentence_starts {
            if text.starts_with(start.as_str()) {
                add(0, start.len(), false);
            }
        }
        for i in 0..words.len() {
            for phrase in &self.words {
                let end = words[i].begin + phrase.len();
                if !text[words[i].begin..].starts_with(phrase.as_str()) {
                    continue;
                }
                let mut last = i;
                while last < words.len() && end_of(last) <= end {
                    if end_of(last) == end {
                        add(words[i].begin, end, false);
                    }
                    last += 1;
                }
            }
            if i > 0 && self.before_particles.contains(&word_at(i).to_string()) {
                add(words[i - 1].begin, end_of(i - 1), true);
            }
            if before_question_mark(i) && self.before_question_mark.contains(&word_at(i).to_string()) {
                add(words[i].begin, end_of(i), true);
            }
            if self.contrast_conjunctions.contains(&word_at(i).to_string()) && space_after(i) {
                let begin = words[i].begin;
                let prev = if begin > 0 { bytes.get(begin - 1).copied() } else { None };
                if (prev == Some(b' ') || prev == Some(b',')) && i + 1 < words.len() && before_question_mark(i + 1) {
                    add(begin, end_of(i + 1), true);
                }
                if i + 1 < words.len()
                    && words[i + 1].size > 0
                    && text[words[i + 1].begin..].chars().next().map(|c| c.len_utf8() == words[i + 1].size).unwrap_or(false)
                    && space_after(i + 1)
                    && i + 2 < words.len()
                    && before_question_mark(i + 2)
                {
                    add(begin, end_of(i + 2), true);
                }
            }
        }
        if keep_default {
            if let Some(space) = text.rfind(' ') {
                spans.push(TextRange { begin: space, size: text.len() - space });
            }
        }
        spans
    }
}
