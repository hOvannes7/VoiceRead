//! Озвучка текста: подготовка текста -> синтез -> PCM / WAV.

pub mod acoustic;
pub mod agreement;
pub mod dict;
pub mod envelope;
pub mod latin;
pub mod lexicon;
pub mod normalize;
pub mod morph_dict;
pub mod numerals;
pub mod question_rules;
pub mod playback;
pub mod stress;

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

pub const MAX_CHUNK_CHARS: usize = 180;

pub struct Tts {
    model: acoustic::AcousticModel,
    stresser: stress::Stresser,
    normalizer: normalize::TextNormalizer,
}

impl Tts {
    pub fn load(models_part: &Path, threads: usize, onnxruntime_dll: &Path) -> Result<Self> {
        let env = ort::init_from(onnxruntime_dll)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .with_name("VoiceRead")
            .build()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let model_dir = models_part.join("models");
        let text_dir = models_part.join("text").join("ru");
        let model = acoustic::AcousticModel::load(&model_dir, threads, &env)?;
        let stresser = stress::Stresser::load(&text_dir, &env)?;
        let normalizer = normalize::TextNormalizer::load(&text_dir);
        Ok(Self { model, stresser, normalizer })
    }

    pub fn sample_rate(&self) -> u32 {
        self.model.sample_rate()
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.model.speed = speed.clamp(0.25, 4.0);
    }

    /// Живость голоса (`noise_scale`): разброс тембра и интонации.
    pub fn set_noise_scale(&mut self, v: f32) {
        self.model.voice.noise_scale = v.clamp(0.0, 2.0);
    }

    /// Разброс темпа (`noise_scale_w`): разброс длительностей звуков.
    pub fn set_noise_scale_w(&mut self, v: f32) {
        self.model.voice.noise_scale_w = v.clamp(0.0, 2.0);
    }

    pub fn set_gain_db(&mut self, gain_db: f32) {
        self.model.gain_db = gain_db.clamp(-60.0, 40.0);
    }

    /// Синтез текста в mono f32 PCM на `sample_rate()` (24 кГц).
    pub fn synthesize(&mut self, text: &str, speaker: usize) -> Result<Vec<f32>> {
        let mut pcm: Vec<f32> = Vec::new();
        self.synthesize_streaming(text, speaker, |chunk| {
            pcm.extend_from_slice(&chunk);
            true
        })?;
        Ok(pcm)
    }

    /// Синтез по кускам: после каждого готового куска (предложение или его часть с паузой)
    /// вызывается `on_chunk`. Если он вернёт false, синтез останавливается.
    pub fn synthesize_streaming(
        &mut self,
        text: &str,
        speaker: usize,
        mut on_chunk: impl FnMut(Vec<f32>) -> bool,
    ) -> Result<()> {
        let sentences = self.normalizer.normalize(text);
        if sentences.is_empty() {
            bail!("в тексте нет слов для озвучки");
        }
        let mut jobs: Vec<(String, u64)> = Vec::new();
        let sentence_count = sentences.len();
        for (si, sentence) in sentences.into_iter().enumerate() {
            let sentence_pause = if si + 1 < sentence_count { 500 } else { 0 };
            let mut pieces = split_long(&sentence, MAX_CHUNK_CHARS);
            if let Some(last) = pieces.last_mut() {
                last.1 = sentence_pause;
            }
            jobs.extend(pieces);
        }
        let rate = self.sample_rate() as usize;
        let alphabet = self.model.voice.alphabet.clone();
        let mut any_audio = false;
        for (text, pause_ms) in jobs {
            let prepared = self.stresser.prepare(&text, &alphabet)?;
            if std::env::var_os("VOICEREAD_DEBUG").is_some() {
                // что уходит в модель: заглавная гласная — ударная
                eprintln!("[VoiceRead] в модель: {}", prepared.marked);
            }
            if prepared.plain.trim().is_empty() {
                continue;
            }
            let mut chunk = self.model.synthesize_sentence(&prepared, speaker as i64)?;
            if pause_ms > 0 && (any_audio || !chunk.is_empty()) {
                chunk.extend(std::iter::repeat_n(0.0, rate * pause_ms as usize / 1000));
            }
            if chunk.is_empty() {
                continue;
            }
            any_audio = true;
            if !on_chunk(chunk) {
                break;
            }
        }
        Ok(())
    }
}

/// Режет слишком длинное предложение, как `sentence_splitter.cpp` из SDK: по последнему знаку `,;:` или тире
/// в пределах лимита, а если его нет — по пробелу. Отрезанному куску ставится точка: без знака модель
/// читает его как оборванную фразу. Возвращает куски и паузу после каждого (у последнего — 0).
pub fn split_long(text: &str, max_chars: usize) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    while rest.chars().count() > max_chars {
        let limit = rest.char_indices().nth(max_chars).map_or(rest.len(), |(i, _)| i);
        // пробел сразу за лимитом тоже годится
        let spaces = rest.char_indices().take_while(|&(i, _)| i <= limit).filter(|&(_, c)| c == ' ');
        let (mut clause, mut word) = (None, None);
        for (i, _) in spaces {
            let before = &rest[..i];
            if before.ends_with([',', ';', ':']) || before.ends_with(" -") || before.ends_with(" —") {
                clause = Some(i);
            }
            word = Some(i);
        }
        let cut = clause.or(word).unwrap_or(limit);
        let piece = rest[..cut].trim_end_matches([' ', ',', ';', ':', '-', '—']);
        if !piece.is_empty() {
            out.push((format!("{piece}."), if clause.is_some() { 150 } else { 20 }));
        }
        rest = rest[cut..].trim_start();
    }
    if !rest.is_empty() {
        out.push((rest.to_string(), 0));
    }
    out
}

/// Сохранение PCM в WAV 16 бит.
pub fn write_wav(path: &Path, pcm: &[f32], sample_rate: u32) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).with_context(|| format!("создаю {}", path.display()))?;
    for &s in pcm {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        writer.write_sample(v)?;
    }
    writer.finalize()?;
    Ok(())
}

fn has_voice_json(d: &std::path::Path) -> bool {
    d.join("models").join("tts").join("model").join("models").join("voice.json").exists()
}

/// Ищет корневую папку с моделями (`models/tts/model/models/voice.json`).
pub fn find_root(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        if has_voice_json(p) {
            return Ok(p.to_path_buf());
        }
        bail!("в {} нет модели (ожидаю models/tts/model/models/voice.json)", p.display());
    }
    if let Ok(home) = std::env::var("VOICEREAD_HOME") {
        let p = PathBuf::from(home);
        if has_voice_json(&p) {
            return Ok(p);
        }
    }
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            starts.push(d.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        let mut dir = Some(start.as_path());
        while let Some(d) = dir {
            if has_voice_json(d) {
                return Ok(d.to_path_buf());
            }
            dir = d.parent();
        }
    }
    bail!("не нашёл модель (models/tts/model/models/voice.json) рядом с программой — проверь папку models или задай VOICEREAD_HOME")
}

/// Ищет onnxruntime.dll рядом с моделью или по ORT_DYLIB_PATH.
pub fn find_dylib(root: &Path) -> Result<PathBuf> {
    if let Ok(dll) = std::env::var("ORT_DYLIB_PATH") {
        let p = PathBuf::from(dll);
        if p.exists() {
            return Ok(p);
        }
    }
    for c in [
        root.join("onnxruntime").join("onnxruntime.dll"),
        root.join("onnxruntime.dll"),
    ] {
        if c.exists() {
            return Ok(c);
        }
    }
    bail!("не нашёл onnxruntime.dll (ожидаю onnxruntime/onnxruntime.dll рядом с программой или ORT_DYLIB_PATH)")
}
#[cfg(test)]
mod tests {
    use super::split_long;

    #[test]
    fn long_sentence_is_cut_at_clause_marks() {
        let got = split_long("раз два, три четыре пять.", 16);
        assert_eq!(got, [("раз два.".to_string(), 150), ("три четыре пять.".to_string(), 0)]);
        let got = split_long("раз два три четыре.", 12);
        assert_eq!(got, [("раз два три.".to_string(), 20), ("четыре.".to_string(), 0)]);
        assert_eq!(split_long("коротко.", 180), [("коротко.".to_string(), 0)]);
    }
}
