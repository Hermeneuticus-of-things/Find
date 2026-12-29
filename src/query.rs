//! Restricted search grammar. User text never becomes SQL.
use regex::RegexBuilder;
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    path::Path,
    time::Instant,
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
struct Record<'a> {
    path: &'a str,
    body: &'a str,
    tag: &'a str,
    size: i64,
    mtime: i64,
    hash: &'a str,
    duplicates: bool,
}
type Test = Box<dyn Fn(&Record) -> bool>;
fn split(input: &str) -> R<Vec<String>> {
    let mut result = vec![];
    let mut quoted = false;
    let mut buf = String::new();
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'"') {
            chars.next();
            buf.push('"');
            continue;
        }
        if c == '"' {
            quoted = !quoted;
            continue;
        }
        if !quoted && (c.is_whitespace() || matches!(c, '(' | ')' | '|')) {
            if !buf.is_empty() {
                result.push(std::mem::take(&mut buf))
            }
            if !c.is_whitespace() {
                result.push(c.to_string())
            }
        } else {
            buf.push(c)
        }
    }
    if quoted {
        return Err("unclosed quote".into());
    }
    if !buf.is_empty() {
        result.push(buf)
    }
    if result.len() > 96 {
        return Err("token budget".into());
    }
    Ok(result)
}
fn atom(s: &str) -> R<Test> {
    let (field, val) = s.split_once(':').unwrap_or(("any", s));
    if val.is_empty() {
        return Err("empty filter".into());
    }
    let low = val.to_lowercase();
    let exact = val.to_owned();
    Ok(match field {
        "any" => Box::new(move |r| r.path.to_lowercase().contains(&low) || r.body.contains(&exact)),
        "name" => Box::new(move |r| {
            r.path
                .rsplit('/')
                .next()
                .unwrap()
                .to_lowercase()
                .contains(&low)
        }),
        "path" => Box::new(move |r| r.path.to_lowercase().contains(&low)),
        "in" => {
            let scope = format!("{}/", low.trim_end_matches('/'));
            Box::new(move |r| r.path.to_lowercase().starts_with(&scope))
        }
        "content" => Box::new(move |r| r.body.contains(&exact)),
        "ext" => Box::new(move |r| low.split(',').any(|v| v == r.tag)),
        "hash" if low.len() >= 8 && low.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Box::new(move |r| r.hash.starts_with(&low))
        }
        "dupe" if val == "true" => Box::new(|r| r.duplicates),
        "re" | "textre" | "glob" => {
            let text = field == "textre";
            let pat = if field == "glob" {
                format!(
                    "(?i)^{}$",
                    regex::escape(val).replace(r"\*", ".*").replace(r"\?", ".")
                )
            } else {
                exact
            };
            let re = RegexBuilder::new(&pat)
                .size_limit(512 * 1024)
                .dfa_size_limit(256 * 1024)
                .nest_limit(24)
                .build()?;
            Box::new(move |r| re.is_match(if text { r.body } else { r.path }))
        }
        "size" | "mtime" => {
            let time = field == "mtime";
            let op = [">=", "<=", ">", "<", "="]
                .into_iter()
                .find(|p| val.starts_with(p))
                .unwrap_or("");
            let v = &low[op.len()..];
            let (n, mul) = if !time && v.ends_with("kb") {
                (&v[..v.len() - 2], 1024)
            } else if !time && v.ends_with("mb") {
                (&v[..v.len() - 2], 1048576)
            } else {
                (v, 1)
            };
            let n = n.parse::<i64>()?.checked_mul(mul).ok_or("range")?;
            Box::new(move |r| {
                let a = if time { r.mtime } else { r.size };
                match op {
                    ">" => a > n,
                    "<" => a < n,
                    ">=" => a >= n,
                    "<=" => a <= n,
                    _ => a == n,
                }
            })
        }
        _ => return Err("unsupported filter".into()),
    })
}
struct Parser<'a> {
    tokens: VecDeque<String>,
    db: &'a Connection,
    budget: usize,
    dupe: bool,
    body: bool,
    patterns: usize,
    sort: String,
    group: String,
}
impl Parser<'_> {
    fn expr(&mut self, prec: u8, depth: usize) -> R<Test> {
        if depth > 16 || self.budget == 0 {
            return Err("expression budget".into());
        }
        self.budget -= 1;
        let token = self.tokens.pop_front().ok_or("missing operand")?;
        let mut lhs: Test = match token.as_str() {
            "(" => {
                let sub = self.expr(1, depth + 1)?;
                if self.tokens.pop_front().as_deref() != Some(")") {
                    return Err("missing )".into());
                }
                sub
            }
            "NOT" | "!" => {
                let sub = self.expr(3, depth + 1)?;
                Box::new(move |r| !sub(r))
            }
            "AND" | "OR" | "|" | ")" => return Err("missing operand".into()),
            name if name.starts_with('@') => {
                let source: String = self.db.query_row(
                    "SELECT query FROM bookmarks WHERE name=?",
                    [&name[1..]],
                    |r| r.get(0),
                )?;
                let outer = std::mem::replace(&mut self.tokens, split(&source)?.into());
                let expr = self.expr(1, depth + 1)?;
                if !self.tokens.is_empty() {
                    return Err("invalid bookmark".into());
                }
                self.tokens = outer;
                expr
            }
            _ => {
                self.dupe |= token == "dupe:true";
                let field = token.split_once(':').map_or("any", |x| x.0);
                self.body |= matches!(field, "any" | "content" | "textre");
                if matches!(field, "textre" | "re" | "glob") {
                    self.patterns += 1;
                    if self.patterns > 8 {
                        return Err("pattern budget".into());
                    }
                }
                atom(&token)?
            }
        };
        while let Some(next) = self.tokens.front() {
            if next == ")" {
                break;
            }
            let level = if next == "OR" || next == "|" { 1 } else { 2 };
            if level < prec {
                break;
            }
            if level == 1 || next == "AND" {
                self.tokens.pop_front();
            }
            let rhs = self.expr(level + 1, depth + 1)?;
            lhs = if level == 1 {
                Box::new(move |r| lhs(r) || rhs(r))
            } else {
                Box::new(move |r| lhs(r) && rhs(r))
            };
        }
        Ok(lhs)
    }
}
fn compile<'a>(db: &'a Connection, q: &str) -> R<(Parser<'a>, Test)> {
    let mut parser = Parser {
        tokens: VecDeque::new(),
        db,
        budget: 96,
        dupe: false,
        body: false,
        patterns: 0,
        sort: "path".into(),
        group: String::new(),
    };
    for t in split(q)? {
        if let Some(sort) = t.strip_prefix("sort:") {
            parser.sort = sort.into()
        } else if let Some(group) = t.strip_prefix("group:") {
            parser.group = group.into()
        } else {
            parser.tokens.push_back(t)
        }
    }
    if !matches!(parser.group.as_str(), "" | "ext" | "folder" | "hash") {
        return Err("invalid group".into());
    }
    if !matches!(
        parser.sort.trim_start_matches('-'),
        "path" | "size" | "mtime" | "ext"
    ) {
        return Err("invalid sort".into());
    }
    let predicate = parser.expr(1, 0)?;
    if !parser.tokens.is_empty() {
        return Err("extra operand".into());
    }
    Ok((parser, predicate))
}
pub fn bookmarks(dir: &Path, name: Option<&str>, q: Option<&str>) -> R<Value> {
    crate::catalog::storage(dir)?;
    let db = Connection::open_with_flags(
        dir.join("catalog.sqlite3"),
        if name.is_some() {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        },
    )?;
    if let Some(n) = name {
        if n.len() > 40
            || n.is_empty()
            || !n
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("invalid name".into());
        }
        if let Some(s) = q {
            if s.len() > 512
                || s.contains('\0')
                || split(s)?.iter().any(|t| {
                    t.starts_with('@') || t.starts_with("sort:") || t.starts_with("group:")
                })
            {
                return Err("save predicates only, without nested macros".into());
            }
            let _ = compile(&db, s)?;
            db.execute("INSERT INTO bookmarks VALUES(?,?) ON CONFLICT(name) DO UPDATE SET query=excluded.query",[n,s])?;
        } else {
            db.execute("DELETE FROM bookmarks WHERE name=?", [n])?;
        }
    }
    let mut stmt = db.prepare("SELECT name FROM bookmarks ORDER BY name")?;
    let names = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"bookmarks":names}))
}
pub(crate) fn run(db: &Connection, root: &Path, q: &str) -> R<Value> {
    let (opts, pred) = compile(db, q)?;
    let field = match opts.sort.trim_start_matches('-') {
        "size" => "d.bytes",
        "mtime" => "d.modified",
        "ext" => "f.tag",
        _ => "f.path",
    };
    let direction = if opts.sort.starts_with('-') {
        "DESC"
    } else {
        "ASC"
    };
    let body_field = if opts.body { "f.body" } else { "''" };
    let mut stmt=db.prepare(&format!("SELECT f.id,f.path,f.tag,{body_field},d.bytes,d.modified,coalesce(d.digest,'') FROM files f JOIN details d ON f.id=d.id ORDER BY {field} {direction}, f.path"))?;
    let mut rows = stmt.query([])?;
    let mut hits = vec![];
    let mut groups = BTreeMap::<String, u32>::new();
    let mut total = 0;
    let started = Instant::now();
    let mut by_hash=db.prepare("SELECT f.path,f.id FROM details d JOIN files f ON f.id=d.id WHERE d.digest=? AND f.id<>? LIMIT 64")?;
    while let Some(row) = rows.next()? {
        if started.elapsed().as_secs() >= 5 {
            return Err("query deadline".into());
        }
        let id: String = row.get(0)?;
        let path: String = row.get(1)?;
        let tag: String = row.get(2)?;
        let body: String = row.get(3)?;
        let size = row.get(4)?;
        let mtime = row.get(5)?;
        let hash: String = row.get(6)?;
        let duplicates = if !opts.dupe || hash.is_empty() {
            false
        } else {
            let mut other = by_hash.query([&hash, &id])?;
            let mut found = false;
            while let Some(x) = other.next()? {
                if crate::catalog::readable(
                    root,
                    &json!({"path":x.get::<_,String>(0)?,"id":x.get::<_,String>(1)?}),
                )
                .unwrap_or(false)
                {
                    found = true;
                    break;
                }
            }
            found
        };
        if !pred(&Record {
            path: &path,
            tag: &tag,
            body: &body,
            size,
            mtime,
            hash: &hash,
            duplicates,
        }) {
            continue;
        }
        let mut item =
            json!({"id":id,"path":path,"tag":tag,"size":size,"modified":mtime,"score":1.});
        if !crate::catalog::readable(root, &item).unwrap_or(false) {
            continue;
        }
        if !hash.is_empty() {
            item["sha256"] = hash.clone().into()
        }
        if !opts.group.is_empty() {
            let k = match opts.group.as_str() {
                "ext" => tag,
                "hash" => hash,
                _ => path.rsplit_once('/').map_or("", |x| x.0).into(),
            };
            if groups.len() >= 256 && !groups.contains_key(&k) {
                return Err("group budget".into());
            }
            *groups.entry(k).or_default() += 1;
        }
        total += 1;
        if hits.len() < 50 {
            hits.push(item)
        }
    }
    Ok(json!({"version":1,"dataset":"local","hits":hits,"total":total,"groups":groups}))
}
