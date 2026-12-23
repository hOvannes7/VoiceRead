//! Таблица омографов `homographs.tsv`: правила по соседним словам и умолчания.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Neighbour {
    Previous,
    Next,
    BeforePrevious,
    AfterNext,
    AnyFollowing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Match {
    Whole,
    Ending,
    Beginning,
}

#[derive(Debug, Clone)]
pub(super) struct Condition {
    pub(super) neighbour: Neighbour,
    pub(super) matcher: Match,
    pub(super) values: HashSet<String>,
}

#[derive(Debug, Clone)]
pub(super) struct Rule {
    pub(super) variant: String, // пусто = «?» (правила дальше не решают)
    pub(super) conditions: Vec<Condition>,
}

#[derive(Debug, Clone)]
pub(super) struct HomographRow {
    pub(super) default_variant: String,
    pub(super) rules: Vec<Rule>,
}

pub(super) struct HomographTable {
    pub(super) rows: HashMap<String, HomographRow>,
}

pub(super) fn trim_spaces(text: &str) -> &str {
    text.trim_matches(' ')
}

impl HomographTable {
    pub(super) fn parse(data: &str) -> Result<Self> {
        let mut rows = HashMap::new();
        let mut classes: HashMap<String, HashSet<String>> = HashMap::new();
        let mut templates: HashMap<String, String> = HashMap::new();
        let mut lines: Vec<(&str, usize)> = Vec::new();
        for (no, raw) in data.lines().enumerate() {
            let line = raw.trim_end_matches('\r');
            let line = line.strip_prefix('\u{feff}').unwrap_or(line);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            lines.push((line, no + 1));
        }
        // Сначала классы и шаблоны.
        for &(line, _no) in &lines {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() < 2 || fields[0].is_empty() {
                continue;
            }
            if let Some(name) = fields[0].strip_prefix('@') {
                let mut words = HashSet::new();
                for word in fields[1].split(',') {
                    if !word.is_empty() {
                        words.insert(fold_yo(word));
                    }
                }
                classes.insert(format!("@{name}"), words);
            } else if fields[0].starts_with('%') {
                templates.insert(fields[0].to_string(), fields[1].to_string());
            }
        }
        for &(line, no) in &lines {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() < 2 || fields[0].is_empty() {
                continue;
            }
            if fields[0].starts_with('@') || fields[0].starts_with('%') {
                continue;
            }
            let word = fold_yo(fields[0]);
            let default_variant = fields[1].to_string();
            if !is_stressed_word(&default_variant) || fold_yo(&without_marks(&default_variant)) != word {
                bail!("homographs.tsv:{no}: вариант '{default_variant}' не подходит к слову '{}'", fields[0]);
            }
            let mut spec = fields.get(2).copied().unwrap_or("").to_string();
            let mut variant_a = String::new();
            let mut variant_b = String::new();
            if spec.starts_with('%') {
                let open = spec.find('(').unwrap_or(usize::MAX);
                let close = if spec.ends_with(')') { Some(spec.len() - 1) } else { None };
                let comma = if open != usize::MAX { spec[open..].find(',').map(|c| c + open) } else { None };
                if open == usize::MAX || comma.is_none() || close.is_none() {
                    bail!("homographs.tsv:{no}: ожидалось %NAME(variantA,variantB)");
                }
                let comma = comma.unwrap();
                let close = close.unwrap();
                let name = &spec[..open];
                let template = templates
                    .get(name)
                    .ok_or_else(|| anyhow!("homographs.tsv:{no}: неизвестный шаблон '{name}'"))?;
                variant_a = spec[open + 1..comma].to_string();
                variant_b = spec[comma + 1..close].to_string();
                spec = template.clone();
            }
            let mut rules = Vec::new();
            for piece in spec.split(';') {
                let text = trim_spaces(piece);
                if text.is_empty() {
                    continue;
                }
                let Some((cond_text, variant_raw)) = text.split_once("=>") else {
                    bail!("homographs.tsv:{no}: ожидалось 'условие=>вариант' в '{text}'");
                };
                let mut variant = variant_raw.to_string();
                if !variant_a.is_empty() && variant == "A" {
                    variant = variant_a.clone();
                } else if !variant_b.is_empty() && variant == "B" {
                    variant = variant_b.clone();
                }
                if variant == "?" {
                    variant.clear();
                } else if !is_stressed_word(&variant) {
                    bail!("homographs.tsv:{no}: вариант '{variant}' не слово с ударением");
                }
                let mut conditions = Vec::new();
                for condition_text in cond_text.split('&') {
                    let Some((kind, values_text)) = condition_text.split_once(':') else {
                        bail!("homographs.tsv:{no}: ожидалось 'вид:значения' в '{condition_text}'");
                    };
                    let (neighbour, matcher) = match kind {
                        "p" => (Neighbour::Previous, Match::Whole),
                        "n" => (Neighbour::Next, Match::Whole),
                        "pp" => (Neighbour::BeforePrevious, Match::Whole),
                        "nn" => (Neighbour::AfterNext, Match::Whole),
                        "ps" => (Neighbour::Previous, Match::Ending),
                        "ns" => (Neighbour::Next, Match::Ending),
                        "pst" => (Neighbour::Previous, Match::Beginning),
                        "nst" => (Neighbour::Next, Match::Beginning),
                        "rs" => (Neighbour::AnyFollowing, Match::Ending),
                        other => bail!("homographs.tsv:{no}: неизвестное условие '{other}'"),
                    };
                    let mut values = HashSet::new();
                    for value in values_text.split(',') {
                        if value.is_empty() {
                            bail!("homographs.tsv:{no}: пустое значение в '{condition_text}'");
                        }
                        if value.starts_with('@') {
                            let class = classes
                                .get(value)
                                .ok_or_else(|| anyhow!("homographs.tsv:{no}: неизвестный класс '{value}'"))?;
                            values.extend(class.iter().cloned());
                        } else {
                            values.insert(fold_yo(value));
                        }
                    }
                    conditions.push(Condition {
                        neighbour,
                        matcher,
                        values,
                    });
                }
                rules.push(Rule { variant, conditions });
            }
            if rows.contains_key(&word) {
                bail!("homographs.tsv:{no}: слово '{word}' уже есть в таблице");
            }
            rows.insert(word, HomographRow { default_variant, rules });
        }
        Ok(Self { rows })
    }

    pub(super) fn variants(&self, word: &str) -> Option<Vec<String>> {
        let row = self.rows.get(word)?;
        let mut out = vec![row.default_variant.clone()];
        for rule in &row.rules {
            if !rule.variant.is_empty() && !out.contains(&rule.variant) {
                out.push(rule.variant.clone());
            }
        }
        Some(out)
    }

    pub(super) fn apply(
        &self,
        word: &str,
        previous: &str,
        next: &str,
        before_previous: &str,
        after_next: &str,
        following: &[String],
    ) -> Option<(String, bool)> {
        let row = self.rows.get(word)?;
        let neighbours = [previous, next, before_previous, after_next];
        let holds = |condition: &Condition| -> bool {
            if condition.neighbour == Neighbour::AnyFollowing {
                return following.iter().any(|other| {
                    condition
                        .values
                        .iter()
                        .any(|value| other.ends_with(value.as_str()) && other.len() > value.len())
                });
            }
            let neighbour = neighbours[condition.neighbour as usize];
            match condition.matcher {
                Match::Whole => condition.values.contains(neighbour),
                Match::Ending => {
                    if neighbour == NO_WORD_BEFORE || neighbour == NO_WORD_AFTER {
                        return false;
                    }
                    condition
                        .values
                        .iter()
                        .any(|value| neighbour.ends_with(value.as_str()) && neighbour.len() > value.len())
                }
                Match::Beginning => {
                    if neighbour == NO_WORD_BEFORE || neighbour == NO_WORD_AFTER {
                        return false;
                    }
                    condition
                        .values
                        .iter()
                        .any(|value| neighbour.starts_with(value.as_str()))
                }
            }
        };
        for rule in &row.rules {
            if rule.conditions.iter().all(holds) {
                if rule.variant.is_empty() {
                    break;
                }
                return Some((rule.variant.clone(), true));
            }
        }
        Some((row.default_variant.clone(), false))
    }
}
