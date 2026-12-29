use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, path::Path};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
type R<T> = Result<T, Box<dyn std::error::Error>>;
pub struct Model {
    pub dim: usize,
    vocab: HashMap<String, usize>,
    table: Vec<u8>,
}
fn checked(p: &Path, size: u64, expected: &str) -> R<Vec<u8>> {
    if fs::symlink_metadata(p)?.len() != size {
        return Err("unexpected model length".into());
    }
    let data = fs::read(p)?;
    if format!("{:x}", Sha256::digest(&data)) != expected {
        return Err("unexpected model digest".into());
    }
    Ok(data)
}
impl Model {
    pub fn configured() -> R<Option<&'static Self>> {
        let Some(dir) = std::env::var_os("HAVIS_MODEL") else {
            return Ok(None);
        };
        static MODEL: std::sync::OnceLock<Model> = std::sync::OnceLock::new();
        if let Some(model) = MODEL.get() {
            return Ok(Some(model));
        }
        let dir = Path::new(&dir);
        let multi = fs::symlink_metadata(dir.join("tokenizer.json"))?.len() == 1715270;
        let t = if multi {
            checked(
                &dir.join("tokenizer.json"),
                1715270,
                "88d69c30a2a4395cf169631e47f3c4fbb95d300650028d541ec531ed18eb0ff1",
            )?
        } else {
            checked(
                &dir.join("tokenizer.json"),
                683666,
                "e67e803f624fb4d67dea1c730d06e1067e1b14d830e2c2202569e3ef0f70bb50",
            )?
        };
        let mut tok: serde_json::Value = serde_json::from_slice(&t)?;
        let vocab = serde_json::from_value(tok["model"]["vocab"].take())?;
        let table = if multi {
            checked(
                &dir.join("model.safetensors"),
                13552600,
                "73e3c5e5496b5ddf9070238139b701839d763a479ab8023ec25bc951f780b6fc",
            )?
        } else {
            checked(
                &dir.join("model.safetensors"),
                7559256,
                "f95ffde02ad06f63ae38eb9d400038cd5ccaf8411ec3cb650c6025113f96cbb8",
            )?
        };
        Ok(Some(MODEL.get_or_init(|| Self {
            vocab,
            table,
            dim: if multi { 128 } else { 64 },
        })))
    }
    // Both pinned files have 88-byte prefixes.
    pub fn encode(&self, text: &str) -> Vec<u8> {
        let mut out = vec![0f32; self.dim];
        let mut tokens = 0;
        let clean = text
            .chars()
            .take(32768)
            .collect::<String>()
            .to_lowercase()
            .nfd()
            .filter(|c| !is_combining_mark(*c))
            .collect::<String>();
        'words: for word in clean
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty() && w.len() <= 100)
            .take(4096)
        {
            let mut rest = word;
            while !rest.is_empty() {
                let mut matched = false;
                for (j, ch) in rest.char_indices().rev() {
                    let end = j + ch.len_utf8();
                    let part = &rest[..end];
                    let key = if rest.len() == word.len() {
                        part.to_string()
                    } else {
                        format!("##{part}")
                    };
                    if let Some(&id) = self.vocab.get(&key) {
                        if self.dim == 128 {
                            if tokens >= 512 {
                                break 'words;
                            }
                            tokens += 1;
                            let start = 88 + id * 128;
                            for (x, &b) in out.iter_mut().zip(&self.table[start..start + 128]) {
                                *x += b as i8 as f32;
                            }
                        } else {
                            let start = 88 + id * 256;
                            for (x, b) in out
                                .iter_mut()
                                .zip(self.table[start..start + 256].chunks_exact(4))
                            {
                                *x += f32::from_le_bytes(b.try_into().unwrap());
                            }
                        }
                        rest = &rest[end..];
                        matched = true;
                        break;
                    }
                }
                if !matched {
                    break;
                }
            }
        }
        let norm = out.iter().map(|v| v * v).sum::<f32>().sqrt();
        if norm <= f32::EPSILON {
            return vec![];
        }
        out.into_iter()
            .flat_map(|x| (x / norm).to_le_bytes())
            .collect()
    }
}
pub fn similarity(a: &[u8], b: &[u8]) -> f64 {
    if !matches!(a.len(), 256 | 512) || a.len() != b.len() {
        return 0.;
    }
    let score = a
        .chunks_exact(4)
        .zip(b.chunks_exact(4))
        .map(|(x, y)| {
            f32::from_le_bytes(x.try_into().unwrap()) * f32::from_le_bytes(y.try_into().unwrap())
        })
        .sum::<f32>();
    if score >= 0.25 {
        score as f64
    } else {
        0.
    }
}
