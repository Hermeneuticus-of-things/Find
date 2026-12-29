//! Explicit NTFS volume metadata mode. No service, journal creation or privilege changes.
use rusqlite::{params, OptionalExtension, Transaction};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Copy)]
pub(crate) struct Head {
    volume: u64,
    root: u64,
    journal: u64,
    first: u64,
    next: u64,
}
#[derive(Clone)]
pub(crate) struct Item {
    id: u64,
    parent: u64,
    attr: u32,
    name: String,
    reason: u32,
}
pub(crate) trait Feed {
    fn head(&self) -> R<Head>;
    fn directory(&self, _: &Path) -> R<u64> {
        Err("no directory mapping".into())
    }
    fn snapshot(&self) -> R<Vec<Item>>;
    fn changes(&self, from: u64, to: u64, journal: u64) -> R<Vec<Item>>;
}
pub(crate) struct Plan {
    pub paths: Option<BTreeSet<PathBuf>>,
    pub mode: &'static str,
    pub full: bool,
}
fn walk() -> Plan {
    Plan {
        paths: None,
        mode: "walk",
        full: true,
    }
}
fn eligible(i: &Item) -> bool {
    !i.name.contains(['/', '\\', ':', '\0'])
        && crate::catalog::safe(&i.name)
        && i.attr & (0x400 | 0x1000 | 0x40000 | 0x400000) == 0
}
fn mft(tx: &Transaction, root: &Path, h: Head, items: Vec<Item>) -> R<Plan> {
    if items.len() > 65536 {
        return Err("snapshot budget".into());
    }
    if !items.iter().any(|i| i.id == h.root && i.attr & 16 != 0) {
        return Err("missing MFT root".into());
    }
    let mut children: HashMap<u64, Vec<Item>> = HashMap::new();
    for i in items {
        if i.id != h.root && eligible(&i) {
            children.entry(i.parent).or_default().push(i)
        }
    }
    let mut stack = vec![(h.root, PathBuf::new())];
    let mut paths = BTreeSet::new();
    let mut dirs = tx.prepare("INSERT INTO ntfs_dirs VALUES(?,?)")?;
    while let Some((id, rel)) = stack.pop() {
        if rel.components().count() > 128 || rel.as_os_str().len() > 4096 {
            return Err("folder depth".into());
        }
        dirs.execute(params![id.to_string(), rel.to_str().ok_or("UTF8")?])?;
        for i in children.remove(&id).unwrap_or_default() {
            let path = rel.join(i.name);
            if i.attr & 16 != 0 {
                stack.push((i.id, path))
            } else {
                paths.insert(root.join(path));
            }
        }
    }
    Ok(Plan {
        paths: Some(paths),
        mode: "mft",
        full: true,
    })
}
fn delta(tx: &Transaction, root: &Path, items: Vec<Item>) -> R<Plan> {
    if items.len() > 8192 {
        return Err("journal budget".into());
    }
    let mut paths = BTreeSet::new();
    let mut stmt = tx.prepare("SELECT path FROM ntfs_dirs WHERE frn=?")?;
    for i in items {
        let parent: Option<String> = stmt
            .query_row([i.parent.to_string()], |r| r.get(0))
            .optional()?;
        if let Some(parent) = parent {
            if i.attr & 16 != 0 || i.reason & (0x10000 | 0x100000) != 0 {
                return Err("directory/link changed".into());
            }
            if eligible(&i) {
                paths.insert(root.join(parent).join(i.name));
            }
            if paths.len() > 1024 {
                return Err("path budget".into());
            }
        }
    }
    Ok(Plan {
        paths: Some(paths),
        mode: "usn",
        full: false,
    })
}
pub(crate) fn plan(
    tx: &Transaction,
    root: &Path,
    provider: Option<&dyn Feed>,
    policy: &str,
) -> R<Plan> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS ntfs_cursor(scope TEXT PRIMARY KEY,next TEXT);
 CREATE TABLE IF NOT EXISTS ntfs_dirs(frn TEXT PRIMARY KEY,path TEXT);",
    )?;
    let Some(provider) = provider else {
        tx.execute_batch("DELETE FROM ntfs_cursor;DELETE FROM ntfs_dirs;")?;
        return Ok(walk());
    };
    let h = provider.head()?;
    if h.first > h.next {
        return Err("invalid bounds".into());
    }
    let key = format!("{}:{}:{}:{policy}", h.volume, h.root, h.journal);
    let prev: Option<String> = tx
        .query_row("SELECT next FROM ntfs_cursor WHERE scope=?", [&key], |r| {
            r.get(0)
        })
        .optional()?;
    let from = prev
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|v| *v >= h.first && *v <= h.next);
    let incremental = from.and_then(|v| {
        provider
            .changes(v, h.next, h.journal)
            .and_then(|c| delta(tx, root, c))
            .ok()
    });
    let result = if let Some(batch) = incremental {
        batch
    } else {
        tx.execute_batch("DELETE FROM ntfs_dirs")?;
        match provider
            .snapshot()
            .and_then(|items| mft(tx, root, h, items))
        {
            Ok(r) => r,
            Err(_) => {
                tx.execute_batch("DELETE FROM ntfs_dirs")?;
                Plan {
                    mode: "walk-checkpoint",
                    ..walk()
                }
            }
        }
    };
    let end = provider.head()?;
    if end.journal != h.journal
        || end.volume != h.volume
        || end.root != h.root
        || end.first > h.next
        || end.next < h.next
    {
        return Err("journal changed during collection".into());
    }
    tx.execute_batch("DELETE FROM ntfs_cursor")?;
    tx.execute(
        "INSERT INTO ntfs_cursor VALUES(?,?)",
        params![key, h.next.to_string()],
    )?;
    Ok(result)
}
fn u64le(b: &[u8]) -> u64 {
    u64::from_le_bytes(b[..8].try_into().unwrap())
}
fn decode(mut b: &[u8], out: &mut Vec<Item>, limit: usize) -> R<()> {
    while !b.is_empty() {
        if b.len() < 60 || out.len() >= limit {
            return Err("record limit or truncated record".into());
        }
        let size = u32::from_le_bytes(b[..4].try_into()?) as usize;
        if size < 60 || size > b.len() || size % 8 != 0 || b[4..6] != [2, 0] {
            return Err("expected aligned USN V2".into());
        }
        let len = u16::from_le_bytes(b[56..58].try_into()?) as usize;
        let start = u16::from_le_bytes(b[58..60].try_into()?) as usize;
        if start < 60 || len % 2 != 0 || len > 510 || start + len > size {
            return Err("invalid record name".into());
        }
        let name = String::from_utf16(
            &b[start..start + len]
                .chunks_exact(2)
                .map(|a| u16::from_le_bytes([a[0], a[1]]))
                .collect::<Vec<_>>(),
        )?;
        out.push(Item {
            id: u64le(&b[8..]),
            parent: u64le(&b[16..]),
            attr: u32::from_le_bytes(b[52..56].try_into()?),
            reason: u32::from_le_bytes(b[40..44].try_into()?),
            name,
        });
        b = &b[size..];
    }
    Ok(())
}
#[cfg(windows)]
mod windows;
pub fn update(dir: &Path, source: &Path, ocr: bool) -> R<serde_json::Value> {
    let root = crate::catalog::validate_source(source)?;
    #[cfg(windows)]
    if let Ok(feed) = windows::Volume::open(&root) {
        if let Ok(v) = crate::catalog::apply(dir, &root, ocr, None, Some(&feed)) {
            return Ok(v);
        }
    }
    let mut stats = crate::catalog::update(dir, &root, ocr)?;
    stats["backend"] = "walk-fallback".into();
    Ok(stats)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{apply, Catalog};
    use std::fs;
    fn item(id: u64, parent: u64, name: &str, dir: bool) -> Item {
        Item {
            id,
            parent,
            name: name.into(),
            attr: if dir { 16 } else { 0 },
            reason: 0,
        }
    }
    struct Fake {
        head: Head,
        base: Vec<Item>,
        events: Vec<Item>,
        expected: u64,
        limit: bool,
    }
    impl Feed for Fake {
        fn head(&self) -> R<Head> {
            Ok(self.head)
        }
        fn directory(&self, p: &Path) -> R<u64> {
            Ok(if p.ends_with("nested") { 12 } else { 11 })
        }
        fn snapshot(&self) -> R<Vec<Item>> {
            if self.limit {
                Err("page cap".into())
            } else {
                Ok(self.base.clone())
            }
        }
        fn changes(&self, from: u64, _: u64, j: u64) -> R<Vec<Item>> {
            assert_eq!(from, self.expected);
            assert_eq!(j, self.head.journal);
            Ok(self.events.clone())
        }
    }
    #[test]
    fn records() {
        let mut b = [0u8; 72];
        b[..4].copy_from_slice(&72u32.to_le_bytes());
        b[4] = 2;
        b[8] = 91;
        b[16] = 4;
        b[56] = 10;
        b[58] = 60;
        for (i, x) in "ș.txt".encode_utf16().enumerate() {
            b[60 + 2 * i..62 + 2 * i].copy_from_slice(&x.to_le_bytes());
        }
        let mut rows = vec![];
        decode(&b, &mut rows, 1).unwrap();
        assert_eq!(rows[0].name, "ș.txt");
        assert_eq!(rows[0].parent, 4);
        assert!(decode(&b, &mut rows, 1).is_err());
        assert!(decode(&b[..70], &mut vec![], 1).is_err());
        b[4] = 3;
        assert!(decode(&b, &mut vec![], 1).is_err());
        b[4] = 2;
        b[58] = 90;
        assert!(decode(&b, &mut vec![], 1).is_err());
    }
    #[test]
    fn durable() {
        let base = std::env::current_dir()
            .unwrap()
            .join("fixtures")
            .join(format!(
                "run-ntfs-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let root = base.join("docs");
        let store = base.join("store");
        let sub = root.join("nested");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("old.txt"), "first text").unwrap();
        let mut f = Fake {
            head: Head {
                volume: 5,
                root: 11,
                journal: 42,
                first: 10,
                next: 100,
            },
            base: vec![
                item(11, 1, "docs", true),
                item(12, 11, "nested", true),
                item(13, 12, "old.txt", false),
                item(14, 99, "outside.txt", false),
            ],
            events: vec![],
            expected: 100,
            limit: false,
        };
        let run = |feed: &Fake| apply(&store, &root, false, None, Some(feed));
        let initial = run(&f).unwrap();
        assert_eq!(initial["backend"], "mft");
        assert_eq!(initial["changed"], 1);
        let search = |q: &str| {
            Catalog::open(&store).unwrap().search("content", q).unwrap()["hits"][0]["id"].clone()
        };
        let old = search("first");
        assert!(old.is_string());
        fs::rename(sub.join("old.txt"), sub.join("new.txt")).unwrap();
        f.head.next = 110;
        f.base[2].name = "new.txt".into();
        f.events = vec![item(13, 12, "old.txt", false), f.base[2].clone()];
        let d = run(&f).unwrap();
        assert_eq!(d["backend"], "usn");
        assert_eq!(d["renamed"], 1);
        assert_eq!(search("first"), old);
        f.expected = 110;
        f.head.next = 120;
        fs::write(sub.join("new.txt"), "other text").unwrap();
        fs::write(store.join("STOP"), "").unwrap();
        assert!(run(&f).is_err());
        fs::remove_file(store.join("STOP")).unwrap();
        assert_eq!(run(&f).unwrap()["changed"], 1);
        assert_eq!(search("other"), old);
        f.head.next = 150;
        f.head.first = 130;
        assert_eq!(run(&f).unwrap()["backend"], "mft");
        f.head.journal = 43;
        f.head.next = 160;
        assert_eq!(run(&f).unwrap()["backend"], "mft");
        f.expected = 160;
        f.head.next = 170;
        f.events = vec![f.base[2].clone(); 8193];
        f.limit = true;
        assert_eq!(run(&f).unwrap()["backend"], "walk-checkpoint");
        fs::remove_file(sub.join("new.txt")).unwrap();
        f.expected = 170;
        f.head.next = 180;
        f.events.truncate(1);
        let d = run(&f).unwrap();
        assert_eq!(d["backend"], "usn");
        assert_eq!(d["removed"], 1);
        fs::remove_dir_all(&base).unwrap();
    }
}
