//! Морфологический словарь слов `morph.dict` (порт `morph_dict.cpp`): даёт разбор слова
//! (часть речи, род/число/падеж, одушевлённость, переходность) для нормализатора.

use crate::lexicon::{NounReading, PartOfSpeech, WordForm};
use crate::numerals::{Case, Gender};
use std::path::Path;

const HEADER_SIZE: usize = 24;
const CHECKSUM_SIZE: usize = 4;
const VERSION: u32 = 1;
const TAG_SIZE: usize = 2;
const MAX_LETTERS: usize = 60;

fn read_u32(data: &[u8], pos: usize) -> u32 {
    u32::from(data[pos])
        | (u32::from(data[pos + 1]) << 8)
        | (u32::from(data[pos + 2]) << 16)
        | (u32::from(data[pos + 3]) << 24)
}

fn letter_code(ch: char) -> u8 {
    if ch == '-' {
        return 1;
    }
    let ch = if ch == 'ё' { 'е' } else { ch };
    if ('а'..='е').contains(&ch) {
        return 2 + (ch as u32 - 'а' as u32) as u8;
    }
    if ('ж'..='я').contains(&ch) {
        return 9 + (ch as u32 - 'ж' as u32) as u8;
    }
    0
}

fn compare(left: &[u8], right: &[u8]) -> i32 {
    let n = left.len().min(right.len());
    for i in 0..n {
        if left[i] != right[i] {
            return if left[i] < right[i] { -1 } else { 1 };
        }
    }
    match left.len().cmp(&right.len()) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Greater => 1,
        std::cmp::Ordering::Equal => 0,
    }
}

pub struct MorphDict {
    data: Vec<u8>,
    blocks: usize,
    data_size: usize,
    offsets_at: usize,
    blocks_data_at: usize,
}

impl MorphDict {
    pub fn load(path: &Path) -> Option<Self> {
        let data = std::fs::read(path).ok()?;
        if data.len() < HEADER_SIZE + CHECKSUM_SIZE || &data[0..4] != b"GEMD" {
            return None;
        }
        if read_u32(&data, 4) != VERSION {
            return None;
        }
        let words = read_u32(&data, 8);
        let blocks = read_u32(&data, 12) as usize;
        let block_words = read_u32(&data, 16) as u64;
        let data_size = read_u32(&data, 20) as usize;
        let expected = HEADER_SIZE + 4 * blocks + data_size + CHECKSUM_SIZE;
        if expected != data.len() || block_words == 0 {
            return None;
        }
        if u64::from(words).div_ceil(block_words) != blocks as u64 {
            return None;
        }
        Some(Self {
            data,
            blocks,
            data_size,
            offsets_at: HEADER_SIZE,
            blocks_data_at: HEADER_SIZE + 4 * blocks,
        })
    }

    fn block(&self, index: usize) -> Option<&[u8]> {
        if index >= self.blocks {
            return None;
        }
        let begin = read_u32(&self.data, self.offsets_at + 4 * index) as usize;
        let end = if index + 1 < self.blocks {
            read_u32(&self.data, self.offsets_at + 4 * (index + 1)) as usize
        } else {
            self.data_size
        };
        if begin > end || end > self.data_size {
            return None;
        }
        let start = self.blocks_data_at + begin;
        let stop = self.blocks_data_at + end;
        if stop > self.data.len() {
            return None;
        }
        Some(&self.data[start..stop])
    }

    /// Разбор слова: часть речи, род, число, падеж, одушевлённость.
    pub fn find(&self, word: &str) -> Vec<WordForm> {
        let mut key = [0u8; MAX_LETTERS];
        let mut key_size = 0usize;
        for ch in word.chars() {
            let code = letter_code(ch);
            if code == 0 || key_size == MAX_LETTERS {
                return Vec::new();
            }
            key[key_size] = code;
            key_size += 1;
        }
        // Ищем физически в блоках от last к next: формат файла может ставить блоки не строго по алфавиту.
        let mut low = 0usize;
        let mut high = self.blocks;
        while low < high {
            let middle = low + (high - low) / 2;
            let Some(block) = self.block(middle) else { break };
            if block.len() < 2 || usize::from(block[1]) > block.len() - 2 {
                break;
            }
            let first_size = usize::from(block[1]);
            let first = &block[2..2 + first_size];
            if compare(first, &key[..key_size]) <= 0 {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        let _ = low;
        for block_index in (0..self.blocks).rev() {
            let Some(block) = self.block(block_index) else { continue };
            let mut current = [0u8; MAX_LETTERS];
            let mut pos = 0usize;
            while block.len().saturating_sub(pos) >= 2 {
                let shared = usize::from(block[pos]);
                let rest = usize::from(block[pos + 1]);
                pos += 2;
                if shared + rest > MAX_LETTERS || rest >= block.len() - pos {
                    return Vec::new();
                }
                current[shared..shared + rest].copy_from_slice(&block[pos..pos + rest]);
                let current_size = shared + rest;
                pos += rest;
                let count = usize::from(block[pos]);
                pos += 1;
                if count == 0 || TAG_SIZE * count > block.len() - pos {
                    return Vec::new();
                }
                let order = compare(&current[..current_size], &key[..key_size]);
                if order == 0 {
                    let mut forms = Vec::with_capacity(count);
                    for i in 0..count {
                        let tag = u16::from(block[pos + TAG_SIZE * i])
                            | (u16::from(block[pos + TAG_SIZE * i + 1]) << 8);
                        forms.push(decode_tag(tag));
                    }
                    return forms;
                }
                if order > 0 {
                    break;
                }
                pos += TAG_SIZE * count;
            }
        }
        Vec::new()
    }
}
fn decode_tag(tag: u16) -> WordForm {
    let part = tag & 3;
    let case_code = (tag >> 2) & 7;
    let gender_code = (tag >> 5) & 3;
    let number = (tag >> 7) & 3;
    if part >= 3 || case_code >= 7 || number >= 3 || (tag & 0xE000) != 0 {
        return WordForm::other();
    }
    let part = match part {
        0 => PartOfSpeech::Noun,
        1 => PartOfSpeech::Adjective,
        _ => PartOfSpeech::Verb,
    };
    let gender = match gender_code {
        2 => Gender::Feminine,
        3 => Gender::Neuter,
        _ => Gender::Masculine,
    };
    let reading = NounReading {
        gender,
        plural: number == 2,
        case: Case::from_index(if case_code == 0 { 0 } else { (case_code - 1) as usize }),
        animate: (tag & (1 << 9)) != 0
            && case_code == 4
            && (number == 2 || gender_code == 1),
    };
    let mut form = WordForm {
        part,
        reading,
        indeclinable: (tag & (1 << 10)) != 0,
        plural_only: (tag & (1 << 11)) != 0,
        transitive: (tag & (1 << 12)) != 0,
    };
    if case_code == 0 && form.part == PartOfSpeech::Noun {
        form.part = PartOfSpeech::Other;
    }
    form
}
