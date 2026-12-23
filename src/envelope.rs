//! Огибающая громкости синтезированной речи — из неё рисуется волна на кнопке.

/// Сколько столбиков уровня хранится для волны (как в VoiceType).
pub const LEVEL_BARS: usize = 14;

/// Шаг огибающей и ширина окна RMS, секунды.
const HOP_SEC: f32 = 0.040;
const WINDOW_SEC: f32 = 0.030;

pub struct Envelope {
    /// Уровни 0..1, по одному на каждые `HOP_SEC` звука.
    levels: Vec<f32>,
}

impl Envelope {
    /// RMS по окнам, нормированный на 95-й перцентиль этой фразы: тихий и громкий
    /// синтез выглядят одинаково выразительно, паузы остаются нулями.
    pub fn from_pcm(pcm: &[f32], sample_rate: u32) -> Envelope {
        let hop = ((sample_rate as f32 * HOP_SEC) as usize).max(1);
        let window = ((sample_rate as f32 * WINDOW_SEC) as usize).max(1);
        let rms: Vec<f32> = (0..pcm.len())
            .step_by(hop)
            .map(|start| {
                let chunk = &pcm[start..(start + window).min(pcm.len())];
                (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt()
            })
            .collect();
        Envelope { levels: normalize_rms(&rms) }
    }

    /// Уровень в момент `sec` от начала звука (между отсчётами — линейно), вне звука — 0.
    fn at(&self, sec: f32) -> f32 {
        if sec < 0.0 {
            return 0.0;
        }
        let pos = sec / HOP_SEC;
        let i = pos as usize;
        let get = |i: usize| self.levels.get(i).copied().unwrap_or(0.0);
        get(i) + (get(i + 1) - get(i)) * pos.fract()
    }

    /// Последние `LEVEL_BARS` уровней к моменту `sec`; самый новый — последний.
    pub fn recent(&self, sec: f32) -> [f32; LEVEL_BARS] {
        std::array::from_fn(|i| self.at(sec - (LEVEL_BARS - 1 - i) as f32 * HOP_SEC))
    }
}

/// Нормировка сырых RMS в 0..1 на 95-й перцентиль: тихий и громкий синтез
/// выглядят одинаково выразительно, паузы остаются нулями.
fn normalize_rms(rms: &[f32]) -> Vec<f32> {
    let mut sorted = rms.to_vec();
    sorted.sort_by(f32::total_cmp);
    let peak = sorted.get(sorted.len().saturating_sub(1) * 95 / 100).copied().unwrap_or(0.0);
    if peak < 1e-4 {
        return vec![0.0; rms.len()];
    }
    let floor = peak * 0.04; // всё тише — пауза
    rms.iter()
        .map(|&v| ((v - floor) / (peak - floor)).clamp(0.0, 1.0).powf(0.8))
        .collect()
}

fn rms_of(chunk: &[f32]) -> f32 {
    (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt()
}

/// Огибающая для потокового синтеза: куски PCM можно добавлять по мере готовности,
/// шаг сетки (HOP_SEC) сохраняется на границах кусков.
pub struct StreamEnvelope {
    sample_rate: u32,
    tail: Vec<f32>,
    rms: Vec<f32>,
    levels: Vec<f32>,
}

impl StreamEnvelope {
    pub fn new(sample_rate: u32) -> StreamEnvelope {
        StreamEnvelope { sample_rate: sample_rate.max(1), tail: Vec::new(), rms: Vec::new(), levels: Vec::new() }
    }

    /// Добавляет очередной кусок синтезированного звука.
    pub fn push_pcm(&mut self, pcm: &[f32]) {
        if pcm.is_empty() {
            return;
        }
        let hop = ((self.sample_rate as f32 * HOP_SEC) as usize).max(1);
        let window = ((self.sample_rate as f32 * WINDOW_SEC) as usize).max(1);
        self.tail.extend_from_slice(pcm);
        let mut pos = 0;
        while self.tail.len() - pos >= hop {
            let chunk = &self.tail[pos..(pos + window).min(self.tail.len())];
            self.rms.push(rms_of(chunk));
            pos += hop;
        }
        if pos > 0 {
            self.tail.drain(..pos);
            self.levels = normalize_rms(&self.rms);
        }
    }

    /// Завершает поток: добавляет хвостовое неполное окно, если оно есть.
    pub fn finish(&mut self) {
        if self.tail.is_empty() {
            return;
        }
        let window = ((self.sample_rate as f32 * WINDOW_SEC) as usize).max(1);
        let chunk = &self.tail[..window.min(self.tail.len())];
        self.rms.push(rms_of(chunk));
        self.tail.clear();
        self.levels = normalize_rms(&self.rms);
    }

    fn at(&self, sec: f32) -> f32 {
        if sec < 0.0 {
            return 0.0;
        }
        let pos = sec / HOP_SEC;
        let i = pos as usize;
        let get = |i: usize| self.levels.get(i).copied().unwrap_or(0.0);
        get(i) + (get(i + 1) - get(i)) * pos.fract()
    }

    /// Последние `LEVEL_BARS` уровней к моменту `sec`; самый новый — последний.
    pub fn recent(&self, sec: f32) -> [f32; LEVEL_BARS] {
        std::array::from_fn(|i| self.at(sec - (LEVEL_BARS - 1 - i) as f32 * HOP_SEC))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 24_000;

    /// Полсекунды тона заданной громкости.
    fn tone(amp: f32) -> Vec<f32> {
        (0..RATE / 2).map(|i| amp * (i as f32 * 0.06).sin()).collect()
    }

    #[test]
    fn follows_loudness_and_pauses() {
        let pcm = [tone(0.5), vec![0.0; RATE as usize / 2], tone(0.1)].concat();
        let e = Envelope::from_pcm(&pcm, RATE);
        assert!(e.at(0.2) > 0.9);
        assert_eq!(e.at(0.7), 0.0);
        assert!(e.at(1.2) > 0.1 && e.at(1.2) < 0.4);
        assert_eq!(e.at(5.0), 0.0);
    }

    #[test]
    fn quiet_voice_is_as_expressive_as_loud() {
        let quiet = Envelope::from_pcm(&tone(0.02), RATE).at(0.2);
        let loud = Envelope::from_pcm(&tone(0.9), RATE).at(0.2);
        assert!((quiet - loud).abs() < 0.01 && loud > 0.9);
    }

    #[test]
    fn newest_level_is_last() {
        let e = Envelope::from_pcm(&tone(0.5), RATE);
        let start = e.recent(0.0);
        assert!(start[LEVEL_BARS - 1] > 0.9);
        assert_eq!(start[0], 0.0);
    }

    #[test]
    fn empty_and_silent_input() {
        assert_eq!(Envelope::from_pcm(&[], RATE).recent(0.0), [0.0; LEVEL_BARS]);
        assert_eq!(Envelope::from_pcm(&[0.0; 4800], RATE).recent(0.1), [0.0; LEVEL_BARS]);
    }

    #[test]
    fn stream_envelope_matches_whole() {
        let pcm = [tone(0.5), vec![0.0; RATE as usize / 2], tone(0.1)].concat();
        let whole = Envelope::from_pcm(&pcm, RATE);
        let mut se = StreamEnvelope::new(RATE);
        for part in pcm.chunks(7777) {
            se.push_pcm(part);
        }
        se.finish();
        for t in [0.0, 0.2, 0.7, 1.2, 1.49] {
            assert!((se.at(t) - whole.at(t)).abs() < 1e-6, "t={t}");
        }
        assert_eq!(se.recent(1.2), whole.recent(1.2));
        assert_eq!(StreamEnvelope::new(RATE).recent(0.0), [0.0; LEVEL_BARS]);
    }
}
