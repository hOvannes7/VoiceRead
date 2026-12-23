//! Бинарный словарь ударений GEWD из пакета GigaEdge-Models.
//!
//! Формат (из `stress_dict.h`):
//!   заголовок 24 байта: "GEWD", version=1, words, blocks, block_words, data_size (u32 LE)
//!   blocks x u32 — смещения блоков в данных блоков
//!   данные блоков: [shared u8][rest u8][rest кодов букв][метки: байты с битом 0x80 «есть продолжение»,
//!                   младшие 7 бит — номер помеченной буквы 0..126]
//!   u32 Adler-32 (не проверяем)

use anyhow::{anyhow, Result};
use std::path::Path;

pub const MAX_LETTERS: usize = 127;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Marks(pub u128);

impl Marks {
    pub fn test(&self, i: usize) -> bool {
        i < MAX_LETTERS && (self.0 >> i) & 1 == 1
    }
    fn set(&mut self, i: usize) {
        if i < MAX_LETTERS {
            self.0 |= 1u128 << i;
        }
    }
    pub fn size(&self) -> usize {
        MAX_LETTERS
    }
}

pub struct StressDict {
    data: Vec<u8>,
    blocks: usize,
    data_size: usize,
    blocks_offset: usize,
}

fn letter_code(ch: char) -> u8 {
    match ch {
        '-' => 1,
        'ё' => 8,
        'а'..='е' => 2 + (ch as u32 - 'а' as u32) as u8,
        'ж'..='я' => 9 + (ch as u32 - 'ж' as u32) as u8,
        _ => 0,
    }
}

fn read_u32(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
}

fn compare(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    a.cmp(b)
}

impl StressDict {
    pub fn load(path: &Path) -> Result<Self> {
        let data = std::fs::read(path).map_err(|e| anyhow!("{}: {e}", path.display()))?;
        let fail = |msg: &str| anyhow!("словарь {}: {msg}", path.display());
        if data.len() < 28 {
            return Err(fail("файл обрезан"));
        }
        if &data[0..4] != b"GEWD" {
            return Err(fail("не словарь GEWD"));
        }
        let version = read_u32(&data, 4);
        if version != 1 {
            return Err(fail(&format!("неподдерживаемая версия {version}")));
        }
        let words = read_u32(&data, 8) as usize;
        let blocks = read_u32(&data, 12) as usize;
        let block_words = read_u32(&data, 16) as usize;
        let data_size = read_u32(&data, 20) as usize;
        let expected = 24 + 4 * blocks + data_size + 4;
        if expected != data.len() {
            return Err(fail(&format!(
                "файл повреждён: {} байт, заголовок описывает {expected}",
                data.len()
            )));
        }
        if block_words == 0 || words.div_ceil(block_words) != blocks {
            return Err(fail("заголовок повреждён"));
        }
        let blocks_offset = 24;
        Ok(Self {
            data,
            blocks,
            data_size,
            blocks_offset,
        })
    }

    fn block(&self, index: usize) -> Option<(&[u8], usize, usize)> {
        let begin = read_u32(&self.data, self.blocks_offset + 4 * index) as usize;
        let end = if index + 1 < self.blocks {
            read_u32(&self.data, self.blocks_offset + 4 * (index + 1)) as usize
        } else {
            self.data_size
        };
        if begin > end || end > self.data_size {
            return None;
        }
        let base = self.blocks_offset + 4 * self.blocks;
        Some((&self.data, base + begin, base + end))
    }

    /// Помеченные буквы слова (нижний регистр, русские буквы и дефис).
    pub fn find(&self, word: &str) -> Option<Marks> {
        let mut key = [0u8; MAX_LETTERS];
        let mut key_len = 0usize;
        for ch in word.chars() {
            let code = letter_code(ch);
            if code == 0 || key_len == MAX_LETTERS {
                return None;
            }
            key[key_len] = code;
            key_len += 1;
        }
        if key_len == 0 {
            return None;
        }
        // последний блок, первый код которого не больше ключа
        let mut low = 0usize;
        let mut high = self.blocks;
        while low < high {
            let mid = low + (high - low) / 2;
            let (data, begin, end) = self.block(mid)?;
            let size = end - begin;
            if size < 2 || data[begin + 1] as usize > size - 2 {
                return None;
            }
            let rest = data[begin + 1] as usize;
            if compare(&data[begin + 2..begin + 2 + rest], &key[..key_len]) != std::cmp::Ordering::Greater {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        if low == 0 {
            return None;
        }
        let (data, begin, end) = self.block(low - 1)?;
        let mut current = [0u8; MAX_LETTERS];
        let mut current_len = 0usize;
        let mut pos = begin;
        while end - pos >= 2 {
            let shared = data[pos] as usize;
            let rest = data[pos + 1] as usize;
            pos += 2;
            if shared > current_len || shared + rest > MAX_LETTERS || rest > end - pos {
                return None;
            }
            current[shared..shared + rest].copy_from_slice(&data[pos..pos + rest]);
            current_len = shared + rest;
            pos += rest;
            let mut marks = Marks::default();
            loop {
                if pos >= end {
                    return None;
                }
                let byte = data[pos];
                pos += 1;
                marks.set((byte & 0x7F) as usize);
                if byte & 0x80 == 0 {
                    break;
                }
            }
            match compare(&current[..current_len], &key[..key_len]) {
                std::cmp::Ordering::Equal => return Some(marks),
                std::cmp::Ordering::Greater => break,
                std::cmp::Ordering::Less => {}
            }
        }
        None
    }
}
