use serde_json::{json, Value};
use std::collections::BTreeMap;

#[cfg(windows)]
pub const DATA_ROOT: &str = "D:/Havis/Search";
#[cfg(not(windows))]
pub const DATA_ROOT: &str = "./.havis-search";

#[derive(Default)]
pub struct Index(BTreeMap<String, (String, String, [f64; 2])>);

// Only virtual paths. Never use this filter as filesystem authorization.
fn allowed(path: &str) -> bool {
    !path.contains([':', '\\'])
        && path.split('/').all(|part| {
            let s = part.to_lowercase();
            !s.is_empty()
                && !s.starts_with('.')
                && !s.ends_with([' ', '.'])
                && ![
                    "appdata",
                    "index",
                    "cache",
                    "havis",
                    "secrets",
                    "password",
                    "credential",
                    "id_rsa",
                    "id_ed25519",
                ]
                .iter()
                .any(|bad| s.contains(bad))
                && ![".pem", ".key", ".pfx", ".kdbx", ".p12"]
                    .iter()
                    .any(|bad| s.ends_with(bad))
        })
}
impl Index {
    fn insert(&mut self, path: &str, text: &str, ocr: &str, tag: &str, v: [f64; 2]) {
        if allowed(path) {
            self.0.insert(
                path.into(),
                (
                    if text.trim().is_empty() { ocr } else { text }.into(),
                    tag.into(),
                    v,
                ),
            );
        }
    }
    pub fn demo() -> Self {
        let mut i = Self::default();
        i.insert(
            "sky/orbit.txt",
            include_str!("../fixtures/orbit.txt"),
            "",
            "note",
            [1., 0.],
        );
        i.insert("sky/moon.png", "", "Blue lunar beacon", "scan", [0.8, 0.6]);
        i.insert("garden/rose.txt", "Red petals", "", "note", [0., 1.]);
        i
    }
    pub fn search(&self, mode: &str, q: &str) -> Result<Value, &'static str> {
        if q.trim().is_empty() || q.len() > 512 {
            return Err("expected 1..512 bytes");
        }
        let query = q.to_lowercase();
        let axis = match mode {
            "semantic" => match query.as_str() {
                "space" | "cosmos" => 0,
                "flower" | "plant" => 1,
                _ => return Err("demo supports space, cosmos, flower, plant"),
            },
            "names" | "content" | "metadata" | "all" => 0,
            _ => return Err("unknown mode"),
        };
        let mut hits = vec![];
        for (path, (body, tag, v)) in &self.0 {
            let score = match mode {
                "semantic" => v[axis], // dot product with a unit basis vector
                "names" if path.to_lowercase().contains(&query) => 1.,
                "content" if body.contains(q) => 1.,
                "metadata" if tag == &query => 1.,
                "all"
                    if path.to_lowercase().contains(&query)
                        || body.contains(q)
                        || tag == &query =>
                {
                    1.
                }
                _ => continue,
            };
            if score > 0. {
                hits.push((score, json!({"path":path,"tag":tag,"score":score})));
            }
        }
        hits.sort_by(|a, b| b.0.total_cmp(&a.0));
        Ok(
            json!({"version":1,"dataset":"synthetic","hits":hits.into_iter().take(50).map(|x|x.1).collect::<Vec<_>>()}),
        )
    }
}
#[test]
fn exclusions() {
    for p in [
        "AppData/x",
        "a/.env",
        "b/credentials.json",
        "cache/x",
        "index/y",
        "../x",
        "C:/x",
        "a/b.pem",
        "a/.ssh/x",
    ] {
        assert!(!allowed(p));
    }
}
#[test]
fn native_wins() {
    let mut i = Index::default();
    for _ in 0..2 {
        i.insert("a.txt", "native", "ignored", "note", [1., 0.]);
    }
    assert_eq!(
        i.search("content", "native").unwrap()["hits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(i.search("content", "ignored").unwrap()["hits"], json!([]));
}
pub mod anchor;
pub mod catalog;
pub mod extract;
pub mod journal;
mod metadata;
mod model;
pub mod query;
#[cfg(test)]
mod share;
pub mod watch;
