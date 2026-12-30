//! Window-local result snapshot. No caller-supplied paths or SQL.
use super::{readable, validate_source, verify_binding, Catalog, R};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
struct Row {
    id: String,
    path: String,
    name: String,
    ext: String,
    bytes: u64,
    modified: i64,
    source: usize,
}
#[derive(Default)]
pub struct Listing {
    rows: Vec<Row>,
    sources: Vec<(PathBuf, String)>,
    term: String,
    preview: bool,
    extension_query: bool,
}
impl Listing {
    pub fn extension_query(db: &Catalog, text: &str) -> R<bool> {
        if text.is_empty()
            || !text
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '+' | '-'))
        {
            return Ok(false);
        }
        Ok(db.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM files WHERE tag=?1)",
            [text.to_lowercase()],
            |r| r.get(0),
        )?)
    }
    pub fn collect(
        &mut self,
        db: &Catalog,
        drive: &str,
        q: &str,
        mode: &str,
        ext: &str,
        after: i64,
    ) -> R<()> {
        let label: String =
            db.0.query_row("SELECT root FROM source", [], |r| r.get(0))?;
        let root = validate_source(Path::new(&label))?;
        let binding = verify_binding(&db.0, &root)?;
        if !drive.is_empty() && validate_source(Path::new(&format!("{drive}:\\")))? != root {
            return Err("wrong drive".into());
        }
        let source = self.sources.len();
        self.sources.push((root, drive.to_owned()));
        // A standalone dotted token filters the final filename, never the body or a folder.
        let (suffixes, words): (Vec<_>, Vec<_>) = q.split_whitespace().partition(|word| {
            word.strip_prefix('.').is_some_and(|tail| {
                tail.split('.').all(|part| {
                    !part.is_empty()
                        && part
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '+'))
                })
            })
        });
        if q.len() > 512 || suffixes.len() + words.len() > 32 {
            return Err("invalid query".into());
        }
        self.extension_query = !suffixes.is_empty() || !ext.is_empty();
        let remainder;
        let q = if suffixes.is_empty() {
            q
        } else {
            remainder = words.join(" ");
            &remainder
        };
        let mode = if q.is_empty() && !suffixes.is_empty() {
            "names"
        } else {
            mode
        };
        let q = q
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(q);
        self.term = q.to_owned();
        self.preview = mode == "preview";
        let mut args = vec![];
        let mut clauses = vec!["d.modified>=?1".to_string()];
        let terms: Vec<_> = if mode == "preview" {
            vec![q]
        } else {
            q.split_whitespace().collect()
        };
        if terms.len() > 32 || q.len() > 512 || ext.len() > 256 || q.contains('\0') {
            return Err("invalid query".into());
        }
        let names_only: bool =
            db.0.query_row("SELECT names_only FROM policy WHERE slot=1", [], |r| {
                r.get(0)
            })?;
        if names_only && mode == "preview" {
            return Ok(());
        }
        for term in terms {
            let n = args.len() + 2;
            let lower = term.to_lowercase().replace('\\', "/");
            let predicate = match mode {
                "names" => format!("instr(f.folded,?{n})"),
                "auto" if names_only => format!("instr(f.folded,?{n})"),
                "auto" => format!("(instr(f.folded,?{n}) OR instr(f.body,?{}))", n + 1),
                "preview" => format!("instr(f.body,?{n})"),
                _ => return Err("invalid scope".into()),
            };
            if mode != "preview" {
                args.push(lower)
            }
            if mode == "preview" || (mode == "auto" && !names_only) {
                args.push(term.to_string())
            }
            clauses.push(predicate);
        }
        if !suffixes.is_empty() {
            let mut filters = Vec::new();
            for suffix in suffixes {
                let n = args.len() + 2;
                if suffix[1..].contains('.') {
                    filters.push(format!("substr(f.folded,-length(?{n}))=?{n}"));
                    args.push(suffix.to_lowercase());
                } else {
                    filters.push(format!("f.tag=?{n}"));
                    args.push(suffix[1..].to_lowercase());
                }
            }
            clauses.push(format!("({})", filters.join(" OR ")));
        }
        if !ext.is_empty() {
            args.push(format!(",{},", ext.to_lowercase()));
            clauses.push(format!("instr(?{},','||f.tag||',')", args.len() + 1))
        }
        let mut stmt=db.0.prepare(&format!("SELECT f.id,f.path,f.tag,d.bytes,d.modified FROM files f JOIN details d ON d.id=f.id WHERE {}",clauses.join(" AND ")))?;
        let mut params: Vec<&dyn rusqlite::ToSql> = vec![&after];
        params.extend(args.iter().map(|x| x as &dyn rusqlite::ToSql));
        let mut result = stmt.query(&*params)?;
        while let Some(r) = result.next()? {
            let path: String = r.get(1)?;
            let name = path.rsplit('/').next().unwrap_or("").to_lowercase();
            self.rows.push(Row {
                id: r.get(0)?,
                path,
                name,
                ext: r.get(2)?,
                bytes: r.get(3)?,
                modified: r.get(4)?,
                source,
            });
        }
        if db.catalog_id()? != binding {
            return Err("changed".into());
        }
        Ok(())
    }
    pub fn sort(&mut self, key: &str) {
        self.rows.sort_unstable_by(|a, b| {
            let cmp = match key.trim_start_matches('-') {
                "size" => a.bytes.cmp(&b.bytes),
                "mtime" => a.modified.cmp(&b.modified),
                "ext" => a.ext.cmp(&b.ext),
                "path" => a.source.cmp(&b.source).then_with(|| a.path.cmp(&b.path)),
                _ => a.name.cmp(&b.name),
            }
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.source.cmp(&b.source))
            .then_with(|| a.path.cmp(&b.path));
            if key.starts_with('-') {
                cmp.reverse()
            } else {
                cmp
            }
        })
    }
    pub fn page(&self, offset: usize, db: Option<&Catalog>, base: Option<&Path>) -> R<Value> {
        let mut hits = vec![];
        for r in self.rows.iter().skip(offset).take(32) {
            let (root, drive) = &self.sources[r.source];
            let mut hit =
                json!({"id":r.id,"path":r.path,"tag":r.ext,"size":r.bytes,"modified":r.modified});
            if !readable(root, &hit).unwrap_or(false) {
                hits.push(Value::Null);
                continue;
            }
            if self.preview {
                let owned;
                let catalog = if let Some(c) = db {
                    c
                } else {
                    owned = Catalog::open(&base.ok_or("no store")?.join(drive))?;
                    &owned
                };
                verify_binding(&catalog.0, root)?;
                let Ok((body, stamp)) = catalog.0.query_row(
                    "SELECT body,stamp FROM files WHERE id=? AND path=?",
                    [&r.id, &r.path],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                ) else {
                    hits.push(Value::Null);
                    continue;
                };
                let Ok(m) = std::fs::metadata(root.join(&r.path)) else {
                    hits.push(Value::Null);
                    continue;
                };
                if stamp.contains(&format!(":{}:{}:{:?}:", m.len(), r.ext, m.modified()?)) {
                    hit["snippets"] = super::snippets(&body, &self.term)
                }
            }
            if !drive.is_empty() {
                hit["path"] = format!("{drive}:/{}", r.path).into()
            }
            hits.push(hit)
        }
        Ok(
            json!({"extensionQuery":self.extension_query,"total":self.rows.len(),"offset":offset,"hits":hits,"ready":self.sources.len()}),
        )
    }
}
