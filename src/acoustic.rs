//! Модели и инференс VITS-синтезатора GigaEdge (ai-sage/GigaEdge-Models, часть `tts`).
//!
//! Пайплайн повторяет `giga_edge/modules/tts/.../vits/acoustic/acoustic_model.cpp`:
//! BERT-эмбеддинги -> паузы (опционально) -> text_qf0 (просодия и текстовые эмбеддинги)
//! -> full_text (длительности и распределения) -> length_regulator -> потоковый flow+decoder.

use anyhow::{anyhow, bail, Context, Result};
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

pub const K_MAX_SYMBOLS: usize = 800;
const K_MAX_FRAMES_PER_SYMBOL: f64 = 100.0;
const K_MAX_FRAMES_BY_POSITIONS: i64 = 1 << 23;
const K_REFERENCE_LEVEL_DB: f32 = 20.0;
const BERT_WINDOW: usize = 511;
const WORDPIECE_MAX_WORD_LENGTH: usize = 150;

#[derive(Debug, Clone, Deserialize)]
pub struct Streaming {
    pub num_frames: usize,
    pub flow_overlap: usize,
    pub decoder_overlap: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VoiceConfig {
    pub supported_characters: String,
    #[serde(default)]
    pub gain_db: f32,
    #[serde(default = "default_pause_threshold")]
    pub pause_threshold: f32,
    pub feature_names: Vec<String>,
    #[serde(default)]
    pub force_feature_label_dict: HashMap<String, usize>,
    #[serde(default)]
    pub question_label_dict: HashMap<String, usize>,
    pub embedding_dims: Vec<usize>,
    #[serde(default)]
    pub use_questions_rules: bool,
    pub blank_intersperse: bool,
    pub length_scale: f32,
    pub noise_scale: f32,
    pub noise_scale_w: f32,
    pub model_sample_rate: u32,
    #[serde(default)]
    pub n_speakers: usize,
    pub cpu_vits_configuration: Streaming,
    #[serde(skip)]
    pub alphabet: Vec<char>,
}

fn default_pause_threshold() -> f32 {
    0.7
}

impl VoiceConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("читаю {}", path.display()))?;
        let mut cfg: VoiceConfig =
            serde_json::from_str(&text).with_context(|| format!("разбираю {}", path.display()))?;
        cfg.alphabet = cfg.supported_characters.chars().collect();
        if cfg.alphabet.is_empty() {
            bail!("пустой supported_characters в {}", path.display());
        }
        Ok(cfg)
    }

    pub fn feature_index(&self, name: &str) -> Option<usize> {
        self.feature_names.iter().position(|n| n == name)
    }

    pub fn alphabet_index(&self, ch: char) -> Option<usize> {
        self.alphabet.iter().position(|&c| c == ch)
    }
}

/// Подготовленный текст: то, что читает BERT (plain) и то, что читает акустика (marked).
#[derive(Debug, Clone, Default)]
pub struct PreparedSentence {
    pub plain: String,
    pub marked: String,
    /// слова: (начало в plain, длина, начало в marked, длина)
    pub words: Vec<(usize, usize, usize, usize)>,
}

pub struct BertEmbeddings {
    pub tokens: Vec<WordPieceToken>,
    /// [tokens, size] построчно
    pub values: Vec<f32>,
    pub size: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct WordPieceToken {
    pub id: i64,
    pub range_begin: usize,
    pub range_size: usize,
    pub unknown: bool,
}

pub struct WordPiece {
    ids: HashMap<String, i64>,
    unknown_id: i64,
    max_word_length: usize,
}

impl WordPiece {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("читаю {}", path.display()))?;
        let mut ids = HashMap::new();
        let mut id: i64 = 0;
        for raw in text.split('\n') {
            let token = raw.strip_suffix('\r').unwrap_or(raw);
            if !token.is_empty() {
                ids.insert(token.to_string(), id);
                id += 1;
            }
        }
        let unknown_id = *ids
            .get("[UNK]")
            .ok_or_else(|| anyhow!("в словаре BERT нет [UNK]: {}", path.display()))?;
        Ok(Self {
            ids,
            unknown_id,
            max_word_length: WORDPIECE_MAX_WORD_LENGTH,
        })
    }

    pub fn tokenize(&self, text: &str) -> Vec<WordPieceToken> {
        let mut tokens = Vec::new();
        let bytes = text.as_bytes();
        let mut word: Option<usize> = None;
        let mut pos = 0;
        while pos < bytes.len() {
            let ch = text[pos..].chars().next().unwrap();
            let size = ch.len_utf8();
            let space = is_space(ch);
            let punct = is_punctuation(ch);
            if (space || punct) && word.is_some() {
                self.add_word(text, word.take().unwrap(), pos, &mut tokens);
            }
            if punct {
                self.add_word(text, pos, pos + size, &mut tokens);
            } else if !space && word.is_none() {
                word = Some(pos);
            }
            pos += size;
        }
        if let Some(begin) = word {
            self.add_word(text, begin, text.len(), &mut tokens);
        }
        tokens
    }

    fn add_word(&self, text: &str, begin: usize, end: usize, tokens: &mut Vec<WordPieceToken>) {
        let mut bounds = Vec::new();
        let mut pos = begin;
        while pos < end && bounds.len() <= self.max_word_length {
            bounds.push(pos);
            let ch = text[pos..].chars().next().unwrap();
            pos += ch.len_utf8();
        }
        bounds.push(end);
        let first = tokens.len();
        let n = bounds.len();
        if n <= self.max_word_length + 1 {
            let mut start = 0;
            while start + 1 < n {
                let mut stop = n - 1;
                let mut piece = String::new();
                let mut found = false;
                while stop > start {
                    piece.clear();
                    if start > 0 {
                        piece.push_str("##");
                    }
                    piece.push_str(&text[bounds[start]..bounds[stop]]);
                    if let Some(&id) = self.ids.get(&piece) {
                        tokens.push(WordPieceToken {
                            id,
                            range_begin: bounds[start],
                            range_size: bounds[stop] - bounds[start],
                            unknown: false,
                        });
                        found = true;
                        break;
                    }
                    stop -= 1;
                }
                if !found {
                    tokens.truncate(first);
                    break;
                }
                start = stop;
            }
        }
        if tokens.len() == first {
            tokens.push(WordPieceToken {
                id: self.unknown_id,
                range_begin: begin,
                range_size: end - begin,
                unknown: true,
            });
        }
    }
}

fn is_space(ch: char) -> bool {
    ch == ' ' || ('\t'..='\r').contains(&ch)
}

fn is_punctuation(ch: char) -> bool {
    ('!'..='/').contains(&ch) || (':'..='@').contains(&ch) || ('['..='`').contains(&ch) || ('{'..='~').contains(&ch)
}

fn session(env: &Environment, path: &Path, threads: usize) -> Result<Session> {
    let s = Session::builder(env)
        .map_err(|e| anyhow!("{e}"))
        .with_context(|| format!("ONNX Runtime: инициализация {}", path.display()))?
        .with_optimization_level(GraphOptimizationLevel::Level1)
        .map_err(|e| anyhow!("{e}"))?
        .with_intra_threads(threads.max(1))
        .map_err(|e| anyhow!("{e}"))?
        .commit_from_file(path)
        .map_err(|e| anyhow!("{e}"))
        .with_context(|| format!("загружаю модель {}", path.display()))?;
    Ok(s)
}

fn shape_of(v: &ort::value::DynValue) -> Vec<usize> {
    v.shape().iter().map(|&d| d as usize).collect()
}

/// Полный набор моделей VITS-бэкенда.
pub struct AcousticModel {
    pub voice: VoiceConfig,
    question_rules: Option<crate::question_rules::QuestionRules>,
    bert: Session,
    wordpiece: WordPiece,
    text_qf0: Session,
    full_text: Session,
    length_regulator: Session,
    flow: Session,
    decoder: Session,
    pauses: Option<Session>,
    decoder_takes_window: bool,
    pub speed: f32,
    pub gain_db: f32,
    flow_state: Vec<f32>,
    decoder_state: Vec<f32>,
    z_p: Vec<f32>,
    y_mask: Vec<i64>,
    channels: usize,
    decoder_frames: Vec<f32>,
    frames: usize,
    audio_frames_left: usize,
}

impl AcousticModel {
    pub fn load(models_dir: &Path, threads: usize, env: &Environment) -> Result<Self> {
        let voice = VoiceConfig::load(&models_dir.join("voice.json"))?;
        let wordpiece = WordPiece::load(&models_dir.join("bert_vocab.txt"))?;
        let bert = session(env, &models_dir.join("bert.onnx"), threads)?;
        let text_qf0 = session(env, &models_dir.join("text_qf0.onnx"), threads)?;
        let full_text = session(env, &models_dir.join("full_text.onnx"), threads)?;
        let length_regulator = session(env, &models_dir.join("length_regulator.onnx"), threads)?;
        let flow = session(env, &models_dir.join("flow.onnx"), threads)?;
        let decoder = session(env, &models_dir.join("decoder.onnx"), threads)?;
        let pause_path = models_dir.join("pause_predictor.onnx");
        let pauses = if pause_path.exists() {
            Some(session(env, &pause_path, threads)?)
        } else {
            None
        };
        let decoder_takes_window = decoder.inputs().iter().any(|i| i.name() == "num_frames");
        let question_rules = crate::question_rules::QuestionRules::load(&models_dir.join("question_rules.json"));
        Ok(Self {
            voice,
            question_rules,
            bert,
            wordpiece,
            text_qf0,
            full_text,
            length_regulator,
            flow,
            decoder,
            pauses,
            decoder_takes_window,
            speed: 1.0,
            gain_db: 0.0,
            flow_state: vec![0.0; (4 * 4) * 192 * 2],
            decoder_state: vec![0.0; 13800],
            z_p: Vec::new(),
            y_mask: Vec::new(),
            channels: 0,
            decoder_frames: Vec::new(),
            frames: 0,
            audio_frames_left: 0,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.voice.model_sample_rate
    }

    fn embed_bert(&mut self, plain: &str) -> Result<BertEmbeddings> {
        let tokens = self.wordpiece.tokenize(plain);
        let mut values = Vec::new();
        let mut size = 0usize;
        let mut begin = 0;
        while begin < tokens.len() {
            let count = BERT_WINDOW.min(tokens.len() - begin);
            let ids: Vec<i64> = tokens[begin..begin + count].iter().map(|t| t.id).collect();
            let mask = vec![1i64; count];
            let ids_t = Tensor::from_array((vec![1i64, count as i64], ids)).map_err(|e| anyhow!("{e}"))?;
            let mask_t = Tensor::from_array((vec![1i64, count as i64], mask)).map_err(|e| anyhow!("{e}"))?;
            let outputs = self
                .bert
                .run(ort::inputs!["token_ids" => ids_t, "attention_mask" => mask_t])
                .map_err(|e| anyhow!("{e}"))
                .context("bert.onnx")?;
            let enc = outputs
                .get("encodings")
                .ok_or_else(|| anyhow!("bert.onnx: нет выхода encodings"))?;
            let shape = shape_of(enc);
            if shape.len() != 3 || shape[0] != 1 || shape[1] != count || shape[2] < 1 {
                bail!("bert.onnx: неожиданная форма encodings {shape:?}");
            }
            if size != 0 && shape[2] != size {
                bail!("bert.onnx: размер эмбеддинга поменялся");
            }
            size = shape[2];
            let (_, data) = enc.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
            values.extend_from_slice(data);
            begin += count;
        }
        Ok(BertEmbeddings { tokens, values, size })
    }

    fn is_letter(&self, ch: char) -> bool {
        ch.is_alphabetic()
    }

    /// Сколько символов marked даст после вставки '^'; возвращает новый текст и сдвиги слов.
    fn add_pauses(&mut self, sentence: &PreparedSentence, bert: &BertEmbeddings) -> Result<PreparedSentence> {
        let Some(pauses) = self.pauses.as_mut() else {
            return Ok(sentence.clone());
        };
        if sentence.words.len() < 2 || bert.tokens.is_empty() {
            return Ok(sentence.clone());
        }
        let length = bert.tokens.len();
        let input = Tensor::from_array((
            vec![1i64, length as i64, bert.size as i64],
            bert.values.clone(),
        ))
        .map_err(|e| anyhow!("{e}"))?;
        let outputs = pauses
            .run(ort::inputs!["bert_embeddings" => input])
            .map_err(|e| anyhow!("{e}"))
            .context("pause_predictor.onnx")?;
        let scores = outputs
            .get("pause_scores")
            .ok_or_else(|| anyhow!("pause_predictor.onnx: нет выхода pause_scores"))?;
        let shape = shape_of(scores);
        if shape.len() != 3 || shape[0] != 1 || shape[1] != length || shape[2] != 2 {
            bail!("pause_predictor.onnx: неожиданная форма {shape:?}");
        }
        let (_, logits) = scores.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let logits: Vec<f32> = logits.to_vec();
        let marked_bytes = sentence.marked.as_bytes();
        let threshold = self.voice.pause_threshold;

        let mut result = PreparedSentence {
            plain: sentence.plain.clone(),
            marked: String::new(),
            words: Vec::with_capacity(sentence.words.len()),
        };
        let mut copied = 0usize;
        let mut token = 0usize;
        for &(plain_begin, plain_size, marked_begin, marked_size) in &sentence.words {
            let plain_end = plain_begin + plain_size;
            let mut last: Option<usize> = None;
            while token < bert.tokens.len() && bert.tokens[token].range_begin < plain_end {
                if bert.tokens[token].range_begin >= plain_begin {
                    last = Some(token);
                }
                token += 1;
            }
            let mut insert = false;
            if let Some(t) = last {
                let a = logits[t * 2];
                let b = logits[t * 2 + 1];
                if 1.0 / (1.0 + (a - b).exp()) > threshold {
                    let mut next = marked_begin + marked_size;
                    while next < marked_bytes.len() && marked_bytes[next] == b' ' {
                        next += 1;
                    }
                    if next < marked_bytes.len() {
                        let next_ch = sentence.marked[next..].chars().next().unwrap();
                        insert = next_ch.is_alphabetic();
                    }
                }
            }
            let end = marked_begin + marked_size;
            let new_begin = result.marked.len() + (marked_begin - copied);
            result.marked.push_str(&sentence.marked[copied..end]);
            copied = end;
            if insert {
                result.marked.push('^');
            }
            result.words.push((plain_begin, plain_size, new_begin, marked_size));
        }
        result.marked.push_str(&sentence.marked[copied..]);
        Ok(result)
    }

    fn encode_marked(&self, marked: &str) -> Vec<i64> {
        let mut ids = Vec::new();
        for ch in marked.chars() {
            let Some(pos) = self.voice.alphabet_index(ch) else {
                continue;
            };
            if self.voice.blank_intersperse {
                ids.push(0);
            }
            ids.push(pos as i64);
        }
        if self.voice.blank_intersperse {
            ids.push(0);
        }
        ids
    }

    /// Синтезирует одно предложение целиком; возвращает PCM float при `sample_rate()`.
    pub fn synthesize_sentence(&mut self, sentence: &PreparedSentence, speaker_id: i64) -> Result<Vec<f32>> {
        let plain = &sentence.plain;
        let bert = self.embed_bert(plain)?;
        if bert.tokens.is_empty() {
            bail!("в plain-тексте нет токенов BERT");
        }
        let paused = self.add_pauses(sentence, &bert)?;
        let ids = self.encode_marked(&paused.marked);
        if ids.len() > K_MAX_SYMBOLS * 2 + 1 {
            bail!("предложение длиннее одного окна акустической модели");
        }
        let symbol_count = if self.voice.blank_intersperse {
            ids.len() / 2
        } else {
            ids.len()
        };
        let has_letter = ids
            .iter()
            .enumerate()
            .any(|(i, &id)| (!self.voice.blank_intersperse || i % 2 == 1) && self.is_letter(self.voice.alphabet[id as usize]));
        if !has_letter {
            return Ok(Vec::new());
        }
        let length = ids.len();
        let tokens = bert.tokens.len();
        let features = self.voice.embedding_dims.len();
        let alphabet = self.voice.alphabet.clone();
        let is_letter_id = |id: i64| -> bool {
            let ch = alphabet[id as usize];
            ch.is_alphabetic()
        };

        // --- text_qf0
        let text_ids_t = Tensor::from_array((vec![1i64, length as i64], ids.clone())).map_err(|e| anyhow!("{e}"))?;
        let text_mask_t =
            Tensor::from_array((vec![1i64, length as i64], vec![1i64; length])).map_err(|e| anyhow!("{e}"))?;
        let bert_emb_t = Tensor::from_array((vec![1i64, tokens as i64, bert.size as i64], bert.values.clone()))
            .map_err(|e| anyhow!("{e}"))?;
        let bert_mask_t =
            Tensor::from_array((vec![1i64, tokens as i64], vec![1i64; tokens])).map_err(|e| anyhow!("{e}"))?;
        let speaker_ids_t = Tensor::from_array((vec![1i64], vec![speaker_id])).map_err(|e| anyhow!("{e}"))?;
        let out = self
            .text_qf0
            .run(ort::inputs![
                "text_ids" => text_ids_t, "text_mask" => text_mask_t, "bert_emb" => bert_emb_t,
                "bert_mask" => bert_mask_t, "speaker_ids" => speaker_ids_t
            ])
            .map_err(|e| anyhow!("{e}"))
            .context("text_qf0.onnx")?;
        let text_emb_ref = out.get("text_emb").ok_or_else(|| anyhow!("text_qf0: нет text_emb"))?;
        let text_emb_shape = shape_of(text_emb_ref);
        let (_, text_emb_data) = text_emb_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let text_emb = text_emb_data.to_vec();
        let qf0_ref = out.get("qf0_logits").ok_or_else(|| anyhow!("text_qf0: нет qf0_logits"))?;
        let qf0_shape = shape_of(qf0_ref);
        let (_, qf0_data) = qf0_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let qf0 = qf0_data.to_vec();
        drop(out);
        if text_emb_shape.len() != 3 || text_emb_shape[1] != length {
            bail!("text_qf0: неожиданная форма text_emb {text_emb_shape:?}");
        }
        if qf0_shape.len() != 4 || qf0_shape[0] != 1 || qf0_shape[1] != tokens || qf0_shape[3] != features {
            bail!("text_qf0: неожиданная форма qf0_logits {qf0_shape:?}");
        }
        let classes = qf0_shape[2];

        // --- метки просодии (prosody.cpp)
        let labels = self.make_prosody_labels(&paused, &bert, &qf0, classes, features)?;

        // --- full_text
        let text_emb_t = Tensor::from_array((
            vec![1i64, length as i64, text_emb_shape[2] as i64],
            text_emb.clone(),
        ))
        .map_err(|e| anyhow!("{e}"))?;
        let q_labels_t = Tensor::from_array((
            vec![1i64, length as i64, features as i64],
            labels.clone(),
        ))
        .map_err(|e| anyhow!("{e}"))?;
        let letter_scale = self.voice.length_scale / self.speed;
        let other_scale = 1.0 / self.speed;
        let length_scale: Vec<f32> = ids
            .iter()
            .map(|&id| if is_letter_id(id) { letter_scale } else { other_scale })
            .collect();
        let ls_t = Tensor::from_array((vec![1i64, length as i64], length_scale)).map_err(|e| anyhow!("{e}"))?;
        let nsw_t = Tensor::from_array((vec![1i64], vec![self.voice.noise_scale_w])).map_err(|e| anyhow!("{e}"))?;
        let text_mask_t2 =
            Tensor::from_array((vec![1i64, length as i64], vec![1i64; length])).map_err(|e| anyhow!("{e}"))?;
        let bert_emb_t2 = Tensor::from_array((vec![1i64, tokens as i64, bert.size as i64], bert.values.clone()))
            .map_err(|e| anyhow!("{e}"))?;
        let bert_mask_t2 =
            Tensor::from_array((vec![1i64, tokens as i64], vec![1i64; tokens])).map_err(|e| anyhow!("{e}"))?;
        let speaker_ids_t2 = Tensor::from_array((vec![1i64], vec![speaker_id])).map_err(|e| anyhow!("{e}"))?;
        let out = self
            .full_text
            .run(ort::inputs![
                "text_emb" => text_emb_t, "text_mask" => text_mask_t2, "q_labels" => q_labels_t,
                "bert_emb" => bert_emb_t2, "bert_mask" => bert_mask_t2, "speaker_ids" => speaker_ids_t2,
                "length_scale" => ls_t, "noise_scale_w" => nsw_t
            ])
            .map_err(|e| anyhow!("{e}"))
            .context("full_text.onnx")?;
        let m_p_ref = out.get("m_p").ok_or_else(|| anyhow!("full_text: нет m_p"))?;
        let logs_p_ref = out.get("logs_p").ok_or_else(|| anyhow!("full_text: нет logs_p"))?;
        let w_ceil_ref = out.get("w_ceil").ok_or_else(|| anyhow!("full_text: нет w_ceil"))?;
        let y_len_ref = out.get("y_lengths").ok_or_else(|| anyhow!("full_text: нет y_lengths"))?;
        let m_p_shape = shape_of(m_p_ref);
        let logs_p_shape = shape_of(logs_p_ref);
        let w_ceil_shape = shape_of(w_ceil_ref);
        let m_p = m_p_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?.1.to_vec();
        let logs_p = logs_p_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?.1.to_vec();
        let w_ceil = w_ceil_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?.1.to_vec();
        let y_lengths = y_len_ref.try_extract_tensor::<i64>().map_err(|e| anyhow!("{e}"))?.1.to_vec();
        drop(out);
        if m_p_shape.len() != 3 || m_p_shape[2] != length || logs_p_shape != m_p_shape {
            bail!("full_text: неожиданная форма m_p {m_p_shape:?} / logs_p {logs_p_shape:?}");
        }
        if w_ceil_shape.len() != 3 || w_ceil_shape[2] != length || y_lengths.is_empty() {
            bail!("full_text: неожиданная форма w_ceil {w_ceil_shape:?}");
        }
        let features_dim = m_p_shape[1];
        let max_frames = K_MAX_FRAMES_PER_SYMBOL * symbol_count as f64;
        let mut total: f64 = 0.0;
        for &d in &w_ceil {
            if !d.is_finite() || d < 0.0 {
                bail!("full_text: длительность не число >= 0");
            }
            total += d as f64;
        }
        let spec_frames = y_lengths[0];
        if spec_frames < 0 {
            bail!("full_text: отрицательное число кадров");
        }
        if total > max_frames || spec_frames as f64 > max_frames {
            bail!("full_text: слишком много кадров на символ");
        }
        let positions = length as i64;
        if spec_frames > K_MAX_FRAMES_BY_POSITIONS / positions {
            bail!("full_text: {spec_frames} кадров на {positions} позиций — слишком длинное предложение для этой скорости");
        }
        let audio_frames = (total.round() as i64).min(spec_frames) as usize;
        if audio_frames == 0 {
            return Ok(Vec::new());
        }
        let spec_frames = spec_frames as usize;

        // --- length_regulator
        let mp_t = Tensor::from_array((
            vec![1i64, features_dim as i64, length as i64],
            m_p.clone(),
        ))
        .map_err(|e| anyhow!("{e}"))?;
        let lp_t = Tensor::from_array((
            vec![1i64, features_dim as i64, length as i64],
            logs_p.clone(),
        ))
        .map_err(|e| anyhow!("{e}"))?;
        let wc_t = Tensor::from_array((vec![1i64, 1i64, length as i64], w_ceil.clone())).map_err(|e| anyhow!("{e}"))?;
        let attn_t = Tensor::from_array((
            vec![1i64, 1i64, spec_frames as i64, length as i64],
            vec![1i64; spec_frames * length],
        ))
        .map_err(|e| anyhow!("{e}"))?;
        let ns_t = Tensor::from_array((vec![1i64], vec![self.voice.noise_scale])).map_err(|e| anyhow!("{e}"))?;
        let out = self
            .length_regulator
            .run(ort::inputs![
                "m_p" => mp_t, "logs_p" => lp_t, "w_ceil" => wc_t, "attn_mask" => attn_t, "noise_scale" => ns_t
            ])
            .map_err(|e| anyhow!("{e}"))
            .context("length_regulator.onnx")?;
        let z_p_ref = out.get("z_p").ok_or_else(|| anyhow!("length_regulator: нет z_p"))?;
        let y_mask_ref = out.get("y_mask").ok_or_else(|| anyhow!("length_regulator: нет y_mask"))?;
        let z_shape = shape_of(z_p_ref);
        let y_mask: Vec<i64> = y_mask_ref.try_extract_tensor::<i64>().map_err(|e| anyhow!("{e}"))?.1.to_vec();
        let z_p: Vec<f32> = z_p_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?.1.to_vec();
        drop(out);
        if z_shape.len() != 3 || z_shape[0] != 1 || z_shape[1] < 1 || z_shape[2] != spec_frames {
            bail!("length_regulator: неожиданная форма z_p {z_shape:?}");
        }
        let flow_channels = z_shape[1];

        // --- потоковый flow + decoder
        self.z_p = z_p;
        self.y_mask = y_mask;
        self.channels = flow_channels;
        self.frames = spec_frames;
        self.audio_frames_left = audio_frames;
        let num_frames = self.voice.cpu_vits_configuration.num_frames;
        let flow_overlap = self.voice.cpu_vits_configuration.flow_overlap;
        let decoder_overlap = self.voice.cpu_vits_configuration.decoder_overlap;
        self.decoder_frames = vec![0.0; flow_channels * num_frames];
        self.flow_state.fill(0.0);
        self.decoder_state.fill(0.0);
        let gain = 10f32.powf((self.voice.gain_db + self.gain_db - K_REFERENCE_LEVEL_DB) / 20.0);
        let decoder_step = num_frames - decoder_overlap;
        let mut decoder_frames_count = 0usize;
        let mut step = 0usize;
        let mut out_audio: Vec<f32> = Vec::with_capacity(audio_frames * (self.sample_rate() as usize / 150));
        while self.audio_frames_left > 0 {
            let first = step == 0;
            let take = if first { num_frames } else { decoder_step };
            let begin = if first {
                0
            } else {
                num_frames + (step - 1) * decoder_step
            };
            let window = take + flow_overlap;
            if begin < self.frames {
                let valid = window.min(self.frames - begin);
                let mut x = vec![0.0f32; flow_channels * window];
                for ch in 0..flow_channels {
                    let from = &self.z_p[ch * self.frames + begin..ch * self.frames + begin + valid];
                    x[ch * window..ch * window + valid].copy_from_slice(from);
                }
                let mut mask = vec![0i64; window];
                mask[..valid].copy_from_slice(&self.y_mask[begin..begin + valid]);
                let x_t = Tensor::from_array((
                    vec![1i64, flow_channels as i64, window as i64],
                    x,
                ))
                .map_err(|e| anyhow!("{e}"))?;
                let mask_t = Tensor::from_array((vec![1i64, 1i64, window as i64], mask)).map_err(|e| anyhow!("{e}"))?;
                let state_t = Tensor::from_array((
                    vec![4i64, 4i64, 1i64, 192i64, 2i64],
                    self.flow_state.clone(),
                ))
                .map_err(|e| anyhow!("{e}"))?;
                let nf_t = Tensor::from_array((vec![1i64], vec![window as i64])).map_err(|e| anyhow!("{e}"))?;
                let ov_t = Tensor::from_array((vec![1i64], vec![flow_overlap as i64])).map_err(|e| anyhow!("{e}"))?;
                let speaker_flow_t = Tensor::from_array((vec![1i64], vec![speaker_id])).map_err(|e| anyhow!("{e}"))?;
                let out = self
                    .flow
                    .run(ort::inputs![
                        "x" => x_t, "x_mask" => mask_t, "prev_outputs" => state_t,
                        "num_frames" => nf_t, "overlap" => ov_t, "speaker_ids" => speaker_flow_t
                    ])
                    .map_err(|e| anyhow!("{e}"))
                    .context("flow.onnx")?;
                let out_ref = out.get("out").ok_or_else(|| anyhow!("flow: нет out"))?;
                let lat_ref = out.get("latents").ok_or_else(|| anyhow!("flow: нет latents"))?;
                let lat = lat_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?.1.to_vec();
                let out_shape = shape_of(out_ref);
                let out_data = out_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?.1.to_vec();
                drop(out);
                if out_shape.len() != 3 || out_shape[1] != flow_channels || out_shape[2] != window {
                    bail!("flow: неожиданная форма out {out_shape:?}");
                }
                if lat.len() != self.flow_state.len() {
                    bail!("flow: состояние поменяло размер: {} вместо {}", lat.len(), self.flow_state.len());
                }
                self.flow_state = lat;
                for ch in 0..flow_channels {
                    for i in 0..take {
                        self.decoder_frames[ch * num_frames + decoder_frames_count + i] =
                            out_data[ch * window + i];
                    }
                }
                decoder_frames_count += take;
            }

            let x_t = Tensor::from_array((
                vec![1i64, flow_channels as i64, num_frames as i64],
                self.decoder_frames.clone(),
            ))
            .map_err(|e| anyhow!("{e}"))?;
            let state_t = Tensor::from_array((vec![1i64, 13800i64], self.decoder_state.clone()))
                .map_err(|e| anyhow!("{e}"))?;
            let nf_t = Tensor::from_array((vec![1i64], vec![num_frames as i64])).map_err(|e| anyhow!("{e}"))?;
            let ov_t =
                Tensor::from_array((vec![1i64], vec![decoder_overlap as i64])).map_err(|e| anyhow!("{e}"))?;
            let speaker_dec_t = Tensor::from_array((vec![1i64], vec![speaker_id])).map_err(|e| anyhow!("{e}"))?;
            let out = if self.decoder_takes_window {
                self.decoder
                    .run(ort::inputs![
                        "x" => x_t, "prev_outputs" => state_t, "num_frames" => nf_t,
                        "overlap" => ov_t, "speaker_ids" => speaker_dec_t
                    ])
                    .map_err(|e| anyhow!("{e}"))
            } else {
                self.decoder
                    .run(ort::inputs![
                        "x" => x_t, "prev_outputs" => state_t, "speaker_ids" => speaker_dec_t
                    ])
                    .map_err(|e| anyhow!("{e}"))
            }
            .context("decoder.onnx")?;
            let wav_ref = out.get("wav").ok_or_else(|| anyhow!("decoder: нет wav"))?;
            let lat_ref = out.get("latents").ok_or_else(|| anyhow!("decoder: нет latents"))?;
            let lat = lat_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?.1.to_vec();
            let wav = wav_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?.1.to_vec();
            drop(out);
            if lat.len() != self.decoder_state.len() {
                bail!("decoder: состояние поменяло размер: {} вместо {}", lat.len(), self.decoder_state.len());
            }
            self.decoder_state = lat;
            let samples = wav.len();
            if samples == 0 || samples % num_frames != 0 {
                bail!("decoder: аудио неожиданного размера ({samples})");
            }
            let per_frame = samples / num_frames;
            let ready = decoder_step.min(self.audio_frames_left);
            let chunk = &wav[..ready * per_frame];
            out_audio.extend(chunk.iter().map(|&s| {
                let scaled = s * gain;
                if scaled.is_finite() {
                    scaled.clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            }));
            self.audio_frames_left -= ready;
            let kept = decoder_frames_count.saturating_sub(decoder_step);
            for ch in 0..flow_channels {
                let row = ch * num_frames;
                let src = row + decoder_frames_count - kept;
                for i in 0..kept {
                    self.decoder_frames[row + i] = self.decoder_frames[src + i];
                }
                for i in kept..num_frames {
                    self.decoder_frames[row + i] = 0.0;
                }
            }
            decoder_frames_count = kept;
            step += 1;
        }
        Ok(out_audio)
    }

    fn make_prosody_labels(
        &self,
        sentence: &PreparedSentence,
        bert: &BertEmbeddings,
        qf0: &[f32],
        classes: usize,
        features: usize,
    ) -> Result<Vec<i64>> {
        let plain = &sentence.plain;
        let marked = &sentence.marked;
        let dims = &self.voice.embedding_dims;
        let tokens = &bert.tokens;
        let mut token_at = vec![-1i64; plain.len()];
        for (ti, token) in tokens.iter().enumerate() {
            if token.range_begin > plain.len() || token.range_size > plain.len() - token.range_begin {
                bail!("токен {ti} вне plain-текста");
            }
            if !token.unknown && token.range_size > 0 {
                let first = plain[token.range_begin..].chars().next().unwrap();
                if first.is_alphabetic() {
                    for i in token.range_begin..token.range_begin + token.range_size {
                        token_at[i] = ti as i64;
                    }
                }
            }
        }
        // буквы marked: смещения байтов
        let mut symbols: Vec<usize> = Vec::new();
        let mut letters = 0usize;
        for (pos, ch) in marked.char_indices() {
            symbols.push(pos);
            if ch.is_alphabetic() {
                letters += 1;
            }
        }
        let mut rows: Vec<i64> = Vec::with_capacity(symbols.len() * features);
        for _ in 0..symbols.len() {
            rows.extend_from_slice(&dims.iter().map(|&d| d as i64).collect::<Vec<_>>());
        }
        // метки вопроса: отрезки из question_rules.cpp читаются с вопросительной интонацией
        let mut question = vec![false; plain.len()];
        if self.voice.use_questions_rules {
            if let Some(rules) = &self.question_rules {
                for span in rules.find(sentence) {
                    let end = (span.begin + span.size).min(question.len());
                    for at in span.begin..end {
                        question[at] = true;
                    }
                }
            }
        }
        let letter_offsets = |text: &str, begin: usize, size: usize| -> Vec<usize> {
            let mut out = Vec::new();
            for (pos, ch) in text[begin..begin + size].char_indices() {
                if ch.is_alphabetic() {
                    out.push(begin + pos);
                }
            }
            out
        };
        let mut symbol = 0usize;
        let mut word_letters = 0usize;
        for &(plain_begin, plain_size, marked_begin, marked_size) in &sentence.words {
            let from = letter_offsets(plain, plain_begin, plain_size);
            let to = letter_offsets(marked, marked_begin, marked_size);
            word_letters += to.len();
            if from.is_empty() {
                continue;
            }
            for k in 0..to.len() {
                let source = from[k * from.len() / to.len()];
                let token = token_at[source];
                if token < 0 {
                    continue;
                }
                while symbol < symbols.len() && symbols[symbol] != to[k] {
                    symbol += 1;
                }
                if symbol >= symbols.len() {
                    bail!("буква marked вне слов");
                }
                let t = token as usize;
                for feature in 0..features {
                    let mut best = 0usize;
                    let base = t * classes * features + feature;
                    for label in 1..dims[feature] {
                        if qf0[base + label * features] > qf0[base + best * features] {
                            best = label;
                        }
                    }
                    rows[symbol * features + feature] = best as i64;
                }
                for (name, &label) in &self.voice.force_feature_label_dict {
                    if let Some(idx) = self.voice.feature_index(name) {
                        rows[symbol * features + idx] = label as i64;
                    }
                }
                if question.get(source).copied().unwrap_or(false) {
                    for (name, &label) in &self.voice.question_label_dict {
                        if let Some(idx) = self.voice.feature_index(name) {
                            rows[symbol * features + idx] = label as i64;
                        }
                    }
                }
            }
        }
        if word_letters != letters {
            bail!("буква marked вне слов ({word_letters} != {letters})");
        }
        if !self.voice.blank_intersperse {
            return Ok(rows);
        }
        let mut result = Vec::with_capacity((2 * symbols.len() + 1) * features);
        result.extend_from_slice(&dims.iter().map(|&d| d as i64).collect::<Vec<_>>());
        for i in 0..symbols.len() {
            let row = &rows[i * features..(i + 1) * features];
            result.extend_from_slice(row);
            result.extend_from_slice(row);
        }
        Ok(result)
    }
}
