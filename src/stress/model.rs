//! Модель ударений RUAccent (`stress.onnx`).

use super::*;

pub(super) struct StressModel {
    pub(super) session: ort::session::Session,
    pub(super) bos: i64,
    pub(super) eos: i64,
    pub(super) letter_ids: HashMap<char, i64>,
    pub(super) max_letters: usize,
}

impl StressModel {
    pub(super) fn load(dir: &Path, env: &ort::environment::Environment) -> Result<Self> {
        let vocab = std::fs::read_to_string(dir.join("stress_vocab.txt")).context("читаю stress_vocab.txt")?;
        let mut bos = 0i64;
        let mut eos = 0i64;
        let mut letter_ids = HashMap::new();
        let mut id = 0i64;
        let mut positions = 0usize;
        for raw in vocab.split('\n') {
            let token = raw.trim_end_matches('\r');
            if let Some(rest) = token.strip_prefix("[positions]\t") {
                positions = rest.trim().parse().unwrap_or(0);
            }
            if token == "[bos]" {
                bos = id;
            } else if token == "[eos]" {
                eos = id;
            } else if is_russian_word(token) && token.chars().count() == 1 {
                letter_ids.insert(token.chars().next().unwrap(), id);
            }
            id += 1;
        }
        let session = ort::session::Session::builder(env)
            .map_err(|e| anyhow!("{e}"))?
            .with_intra_threads(1)
            .map_err(|e| anyhow!("{e}"))?
            .commit_from_file(dir.join("stress.onnx"))
            .map_err(|e| anyhow!("{e}"))
            .context("загружаю stress.onnx")?;
        Ok(Self {
            session,
            bos,
            eos,
            letter_ids,
            max_letters: positions.saturating_sub(2),
        })
    }

    pub(super) fn stressed_letter(&mut self, word: &str) -> Result<usize> {
        let chars: Vec<char> = word.chars().collect();
        let count = chars.len();
        let mut ids = vec![0i64; count + 2];
        ids[0] = self.bos;
        for (i, &ch) in chars.iter().enumerate() {
            ids[i + 1] = *self.letter_ids.get(&ch).unwrap_or(&0);
        }
        ids[count + 1] = self.eos;
        let mask = vec![1i64; count + 2];
        let zero = vec![0i64; count + 2];
        let ids_t = Tensor::from_array((vec![1i64, (count + 2) as i64], ids)).map_err(|e| anyhow!("{e}"))?;
        let mask_t = Tensor::from_array((vec![1i64, (count + 2) as i64], mask)).map_err(|e| anyhow!("{e}"))?;
        let zero_t = Tensor::from_array((vec![1i64, (count + 2) as i64], zero)).map_err(|e| anyhow!("{e}"))?;
        let out = self
            .session
            .run(ort::inputs!["input_ids" => ids_t, "attention_mask" => mask_t, "token_type_ids" => zero_t])
            .map_err(|e| anyhow!("{e}"))
            .context("stress.onnx")?;
        let logits_ref = out.get("logits").ok_or_else(|| anyhow!("stress.onnx: нет выхода logits"))?;
        let shape: Vec<usize> = logits_ref.shape().iter().map(|&d| d as usize).collect();
        if shape.len() != 3 || shape[0] != 1 || shape[1] != count + 2 || shape[2] != 3 {
            bail!("stress.onnx: неожиданная форма logits {shape:?}");
        }
        let logits = logits_ref.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?.1;
        let mut best: Option<usize> = None;
        let mut best_margin = 0.0f64;
        for (i, &ch) in chars.iter().enumerate() {
            if !is_vowel(ch) {
                continue;
            }
            let row = &logits[(i + 1) * 3..(i + 1) * 3 + 3];
            let none = row[0] as f64;
            let secondary = row[2] as f64;
            let max_other = none.max(secondary);
            let margin = row[1] as f64 - (max_other + (-(none - secondary).abs()).exp().ln_1p());
            if !margin.is_finite() {
                bail!("stress.onnx: в logits не число");
            }
            if best.is_none() || margin >= best_margin {
                best = Some(i);
                best_margin = margin;
            }
        }
        best.ok_or_else(|| anyhow!("stress.onnx: слово без гласных"))
    }
}
