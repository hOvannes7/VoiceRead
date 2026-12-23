//! Вывод звука через rodio: готовый буфер (CLI) и потоковый источник для GUI.

use anyhow::{anyhow, Result};
use rodio::{buffer::SamplesBuffer, ChannelCount, DeviceSinkBuilder, MixerDeviceSink, Player, SampleRate, Source};
use std::num::NonZero;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Потоковый источник: берёт куски PCM из канала по мере готовности синтеза.
/// Пока синтез идёт и очередь пуста, отдаёт тишину, чтобы плеер не заканчивался между кусками.
struct StreamSource {
    rx: Receiver<Vec<f32>>,
    current: std::vec::IntoIter<f32>,
    sample_rate: SampleRate,
    played: Arc<AtomicU64>,
}

impl Iterator for StreamSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        loop {
            if let Some(s) = self.current.next() {
                self.played.fetch_add(1, Ordering::Relaxed);
                return Some(s);
            }
            match self.rx.try_recv() {
                Ok(chunk) => self.current = chunk.into_iter(),
                Err(TryRecvError::Empty) => return Some(0.0),
                Err(TryRecvError::Disconnected) => return None,
            }
        }
    }
}

impl Source for StreamSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        NonZero::new(1).unwrap()
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

struct StreamHandle {
    /// Канал в источник; None — синтез закончен, новых кусков не будет.
    tx: Option<Sender<Vec<f32>>>,
    played: Arc<AtomicU64>,
    sample_rate: u32,
}

pub struct AudioOut {
    _sink: MixerDeviceSink,
    player: Player,
    stream: Mutex<Option<StreamHandle>>,
}

impl AudioOut {
    pub fn new() -> Result<Self> {
        let mut sink = DeviceSinkBuilder::open_default_sink().map_err(|e| anyhow!("не открылся аудиовыход: {e}"))?;
        sink.log_on_drop(false);
        let player = Player::connect_new(sink.mixer());
        Ok(Self { _sink: sink, player, stream: Mutex::new(None) })
    }

    /// Обычное воспроизведение готового PCM (CLI).
    pub fn play(&self, pcm: &[f32], sample_rate: u32) {
        self.stop();
        let source = SamplesBuffer::new(
            NonZero::new(1u16).unwrap(),
            NonZero::new(sample_rate.max(1)).unwrap(),
            pcm.to_vec(),
        );
        self.player.append(source);
    }

    /// Начинает потоковое воспроизведение: куски добавляются через `push_chunk`,
    /// конец потока — `finish_stream` (или `stop`).
    pub fn start_stream(&self, sample_rate: u32) {
        self.stop();
        let rate = NonZero::new(sample_rate.max(1)).unwrap();
        let (tx, rx) = mpsc::channel::<Vec<f32>>();
        let played = Arc::new(AtomicU64::new(0));
        let source = StreamSource {
            rx,
            current: Vec::new().into_iter(),
            sample_rate: rate,
            played: played.clone(),
        };
        *self.stream.lock().unwrap_or_else(|p| p.into_inner()) =
            Some(StreamHandle { tx: Some(tx), played, sample_rate: rate.get() });
        self.player.append(source);
    }

    /// Добавляет очередной кусок PCM в поток.
    pub fn push_chunk(&self, pcm: &[f32]) -> bool {
        let guard = self.stream.lock().unwrap_or_else(|p| p.into_inner());
        let Some(handle) = guard.as_ref() else { return false };
        let Some(tx) = handle.tx.as_ref() else { return false };
        tx.send(pcm.to_vec()).is_ok()
    }

    /// Сообщает, что новых кусков не будет: источник доиграет очередь и закончится.
    pub fn finish_stream(&self) {
        let mut guard = self.stream.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(handle) = guard.as_mut() {
            handle.tx.take();
        }
    }

    pub fn stop(&self) {
        self.stream.lock().unwrap_or_else(|p| p.into_inner()).take();
        self.player.stop();
    }

    /// Сколько звука уже отдано (слышно чуть позже — на величину буфера).
    pub fn position(&self) -> Duration {
        if let Some(handle) = self.stream.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
            let samples = handle.played.load(Ordering::Relaxed);
            return Duration::from_secs_f64(samples as f64 / handle.sample_rate as f64);
        }
        self.player.get_pos()
    }

    pub fn is_finished(&self) -> bool {
        self.player.empty()
    }

    pub fn wait(&self) {
        self.player.sleep_until_end();
    }
}
