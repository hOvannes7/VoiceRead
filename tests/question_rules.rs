use voiceread::question_rules::QuestionRules;
use std::path::PathBuf;

fn rules_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("VOICEREAD_QRULES") {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(home) = std::env::var("VOICEREAD_HOME") {
        candidates.push(PathBuf::from(&home).join("models/tts/model/models/question_rules.json"));
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("models/tts/model/models/question_rules.json"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("dist/models/tts/model/models/question_rules.json"));
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join("Temp/gigatool/tts-proto/models/tts/model/models/question_rules.json"));
    }
    candidates.into_iter().find(|p| p.exists())
}

fn letter_runs(text: &str) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut in_run = false;
    for (pos, ch) in text.char_indices() {
        let letter = ch.is_alphabetic();
        if letter && !in_run {
            runs.push((pos, 0));
        }
        if letter {
            let last = runs.last_mut().unwrap();
            last.1 = pos + ch.len_utf8() - last.0;
        }
        in_run = letter;
    }
    runs
}

fn make_sentence(plain: &str) -> voiceread::acoustic::PreparedSentence {
    let from = letter_runs(plain);
    let words = from.iter().map(|&(b, s)| (b, s, b, s)).collect();
    voiceread::acoustic::PreparedSentence {
        plain: plain.to_string(),
        marked: plain.to_string(),
        words,
    }
}

fn spans(rules: &QuestionRules, plain: &str) -> String {
    let sentence = make_sentence(plain);
    rules
        .find(&sentence)
        .iter()
        .map(|s| &plain[s.begin..s.begin + s.size])
        .collect::<Vec<_>>()
        .join("|")
}

#[test]
fn question_rules_examples() {
    let Some(path) = rules_path() else {
        eprintln!("question_rules.json не найден — пропускаю");
        return;
    };
    let rules = QuestionRules::load(&path).expect("загружаю question_rules.json");
    let cases: &[(&str, &str)] = &[
        ("", ""),
        ("включил свет.", ""),
        ("что включить.", ""),
        ("?", ""),
        ("свет на кухне?", " кухне?"),
        ("кухня?", ""),
        ("какую температуру поставить в спальне?", "какую"),
        ("еще свет?", "еще"),
        ("о чем?", "чем"),
        ("о чём?", "чём"),
        ("так же светло?", "так же"),
        ("что именно?", "что|что именно"),
        ("кто-то пришёл?", " пришёл?"),
        ("свет-кто?", ""),
        ("что, свет на кухне?", "что| кухне?"),
        ("свет на кухне, что?", "что"),
        ("включиться бы?", "включить"),
        ("включить, свет?", "включить| свет?"),
        ("свет включить?", " включить?"),
        ("ты хочешь включить свет или выключить?", "хочешь|свет"),
        ("свет, или нет?", "свет"),
        ("свет ли горит?", "свет"),
        ("или нет?", " нет?"),
        ("это лишь шутка?", " шутка?"),
        ("хорошо?", "хорошо"),
        ("хорошо ?", " ?"),
        ("хорошо, а потом?", "а потом"),
        ("так?", "так"),
        ("так ли?", "так"),
        ("хорошо бы?", " бы?"),
        ("свет, а ты?", "а ты"),
        ("свет,а ты?", "а ты"),
        ("а ты?", " ты?"),
        ("свет (а ты?)", " ты?)"),
        ("а в спальне?", "а в спальне"),
        ("свет (а в спальне?)", "а в спальне"),
        ("свет, а в спальне?", "а в спальне"),
        ("а во дворе?", " дворе?"),
        ("свет, а ты, мама?", " мама?"),
    ];
    let mut failed = 0;
    for (plain, expected) in cases {
        let got = spans(&rules, plain);
        if got != *expected {
            failed += 1;
            eprintln!("ВХОД: {plain:?}\n  ЖДАЛИ: {expected:?}\n  ПОЛУЧИЛИ: {got:?}");
        }
    }
    assert_eq!(failed, 0, "не совпало примеров: {failed}");
}

#[test]
fn question_rules_custom() {
    let dir = std::env::temp_dir().join("VoiceRead-qrules-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("q.json");
    std::fs::write(&path, r#"{"words": ["так же"], "before_particles": ["ли"], "contrast_conjunctions": ["но"]}"#).unwrap();
    let rules = QuestionRules::load(&path).expect("свои правила");
    let cases: &[(&str, &str)] = &[
        ("так  же?", " же?"),
        ("так же?", "так же"),
        ("так жена?", " жена?"),
        ("свет, но ты?", "но ты"),
        ("ли?", ""),
    ];
    for (plain, expected) in cases {
        let got = spans(&rules, plain);
        assert_eq!(got, *expected, "вход {plain:?}");
    }
}
