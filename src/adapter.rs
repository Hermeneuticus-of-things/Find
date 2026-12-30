//! Dedicated local JSONL contract for both desktop hosts.
use havis_search_core::catalog::Catalog;
use serde_json::{json, Value};
use std::io::{BufRead, Read, Write};
fn volumes(
    base: &std::path::Path,
    letters: &str,
    mode: &str,
    q: &str,
    limit: usize,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut hits = Vec::new();
    let mut ready = 0;
    // A leading D: or C:|E: narrows a HUD search without rebuilding anything.
    let mut selected = letters.to_owned();
    let mut scoped = false;
    let mut q = q.trim();
    if matches!(mode, "auto" | "names" | "preview" | "content") {
        let first = q.split_whitespace().next().unwrap_or_default();
        let drives = first.trim_start_matches('!');
        if !drives.is_empty()
            && drives
                .split('|')
                .all(|v| v.len() == 2 && v.as_bytes()[0].is_ascii_alphabetic() && v.ends_with(':'))
        {
            scoped = true;
            let scope = drives.to_ascii_uppercase();
            selected.retain(|d| scope.contains(d) != first.starts_with('!'));
            q = q[first.len()..].trim_start();
        }
    }
    let (mode, q) = if q.is_empty() && scoped {
        ("query", "size:>=0 sort:path")
    } else {
        (mode, q)
    };
    for drive in selected.chars() {
        let Ok(db) = Catalog::open(&base.join(drive.to_string())) else {
            continue;
        };
        if db.catalog_id().is_err() {
            continue;
        }
        let mut result = db.search(mode, q)?;
        ready += 1;
        for mut hit in result["hits"]
            .take()
            .as_array_mut()
            .ok_or("invalid hits")?
            .drain(..)
        {
            let path = hit["path"].as_str().ok_or("invalid path")?;
            hit["path"] = format!("{drive}:/{}", path).into();
            hits.push(hit);
        }
    }
    let sort = q
        .split_whitespace()
        .last()
        .filter(|_| mode == "query")
        .and_then(|s| s.strip_prefix("sort:"))
        .unwrap_or("");
    hits.sort_by(|a, b| {
        let cmp = match sort.trim_start_matches('-') {
            "path" => a["path"].as_str().cmp(&b["path"].as_str()),
            "ext" => a["tag"].as_str().cmp(&b["tag"].as_str()),
            "size" => a["size"].as_u64().cmp(&b["size"].as_u64()),
            "mtime" => a["modified"].as_i64().cmp(&b["modified"].as_i64()),
            _ => b["score"]
                .as_f64()
                .unwrap_or_default()
                .total_cmp(&a["score"].as_f64().unwrap_or_default()),
        };
        if sort.starts_with('-') {
            cmp.reverse()
        } else {
            cmp
        }
    });
    hits.truncate(limit);
    Ok(json!({"version":1,"hits":hits,"ready":ready,"volumes":selected.len()}))
}
pub fn serve(
    db: Option<&Catalog>,
    host: &str,
    scope: Option<(&std::path::Path, &str)>,
) -> std::io::Result<()> {
    exchange(
        db,
        host,
        scope,
        std::io::stdin().lock(),
        std::io::stdout().lock(),
    )
}
fn valid_listing(r: &Value) -> bool {
    let page = r["method"] == "page";
    let Some(obj) = r.as_object() else {
        return false;
    };
    if obj.keys().any(|k| {
        !matches!(k.as_str(), "id" | "version" | "method" | "offset")
            && (page || !matches!(k.as_str(), "query" | "sort" | "mode" | "ext" | "since"))
    }) {
        return false;
    }
    if !r
        .get("offset")
        .map_or(!page, |v| v.as_u64().is_some_and(|x| x <= i32::MAX as u64))
    {
        return false;
    }
    if page {
        return true;
    }
    let Some(q) = r["query"].as_str() else {
        return false;
    };
    if q.len() > 512
        || q.contains('\0')
        || !matches!(r["mode"].as_str(), Some("names" | "preview" | "auto"))
        || (r["mode"] != "preview" && q.split_whitespace().count() > 32)
    {
        return false;
    }
    if let Some(ext) = r.get("ext") {
        let Some(e) = ext.as_str() else { return false };
        if e.len() > 256
            || (!e.is_empty()
                && e.split(',').any(|part| {
                    part.is_empty()
                        || !part
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
                }))
        {
            return false;
        }
    }
    if let Some(sort) = r.get("sort") {
        let Some(k) = sort.as_str() else { return false };
        if !matches!(
            k.strip_prefix('-').unwrap_or(k),
            "name" | "path" | "size" | "mtime" | "ext"
        ) {
            return false;
        }
    }
    r.get("since")
        .map_or(true, |v| v.as_i64().is_some_and(|n| n >= 0))
}
fn exchange(
    db: Option<&Catalog>,
    host: &str,
    scope: Option<(&std::path::Path, &str)>,
    mut input: impl BufRead,
    mut output: impl Write,
) -> std::io::Result<()> {
    let mut listing: Option<havis_search_core::catalog::listing::Listing> = None;
    loop {
        let mut frame = Vec::new();
        if input.by_ref().take(8193).read_until(b'\n', &mut frame)? == 0 {
            break;
        }
        if frame.len() > 8192 {
            writeln!(
                output,
                "{}",
                json!({"version":1,"id":null,"error":"frame_limit"})
            )?;
            break;
        }
        let r: Value = serde_json::from_slice(&frame).unwrap_or_default();
        let id = r["id"].as_u64();
        let mut reply = json!({"version":1,"id":id,"host":host});
        if host == "desktop"
            && r["version"] == 1
            && id.is_some()
            && (r["method"] == "browse" || r["method"] == "page")
        {
            let result = (|| -> Result<Value, Box<dyn std::error::Error>> {
                if r["method"] == "browse" {
                    listing = None;
                }
                if !valid_listing(&r) {
                    return Err("invalid listing".into());
                }
                if r["method"] == "browse" {
                    let q = r["query"].as_str().ok_or("query")?;
                    let mode = r["mode"].as_str().ok_or("scope")?;
                    let ext = r["ext"].as_str().unwrap_or("");
                    let since = r["since"].as_i64().unwrap_or(0);
                    let mut next = havis_search_core::catalog::listing::Listing::default();
                    if let Some((base, letters)) = scope {
                        let mut selected = letters.to_owned();

                        let mut q = q.trim();
                        if matches!(mode, "auto" | "names" | "preview" | "content") {
                            let first = q.split_whitespace().next().unwrap_or_default();
                            let drives = first.trim_start_matches('!');
                            if !drives.is_empty()
                                && drives.split('|').all(|v| {
                                    v.len() == 2
                                        && v.as_bytes()[0].is_ascii_alphabetic()
                                        && v.ends_with(':')
                                })
                            {
                                let scope = drives.to_ascii_uppercase();
                                selected.retain(|d| scope.contains(d) != first.starts_with('!'));
                                q = q[first.len()..].trim_start();
                            }
                        }

                        let mut catalogs = vec![];
                        let mut bare = false;
                        for d in selected.chars() {
                            let label = d.to_string();
                            if let Ok(c) = Catalog::open(&base.join(&label)) {
                                if c.catalog_id().is_ok() {
                                    bare=bare || havis_search_core::catalog::listing::Listing::extension_query(&c,q)?;
                                    catalogs.push((label, c));
                                }
                            }
                        }
                        let expanded = if bare { format!(".{q}") } else { q.to_owned() };
                        for (label, c) in catalogs {
                            next.collect(&c, &label, &expanded, mode, ext, since)?;
                        }
                    } else {
                        let c = db.ok_or("no catalog")?;
                        let q = q.trim();
                        let expanded =
                            if havis_search_core::catalog::listing::Listing::extension_query(c, q)?
                            {
                                format!(".{q}")
                            } else {
                                q.to_owned()
                            };
                        next.collect(c, "", &expanded, mode, ext, since)?
                    }
                    next.sort(r["sort"].as_str().unwrap_or("name"));
                    listing = Some(next);
                }
                listing.as_ref().ok_or("no listing")?.page(
                    r["offset"].as_u64().unwrap_or_default() as usize,
                    db,
                    scope.map(|s| s.0),
                )
            })();
            match result {
                Ok(v) => reply["result"] = v,
                Err(_) => reply["error"] = "listing_failed".into(),
            }
        } else if r["version"] != 1
            || id.is_none()
            || !r.as_object().is_some_and(|obj| {
                obj.keys().all(|k| {
                    matches!(
                        k.as_str(),
                        "version" | "id" | "method" | "mode" | "query" | "limit"
                    )
                })
            })
        {
            reply["error"] = "invalid_request".into()
        } else {
            match r["method"].as_str() {
                Some("status") => match db
                    .map(|db| db.catalog_id().and_then(|id| Ok((id, db.generation()?))))
                {
                    Some(Ok((id, g))) => reply["result"] = json!({"generation":g,"catalogId":id}),
                    None => reply["result"] = json!({"volumes":scope.map(|(_,v)|v)}),
                    _ => reply["error"] = "index_unavailable".into(),
                },
                Some("capabilities") => {
                    reply["result"] = json!({"readOnly":true,"maxHits":50,"modes":["auto","query","names","content","preview","metadata","semantic","hybrid","related","fuzzy","all"]})
                }
                Some("search") => {
                    let limit = r.get("limit").map_or(Some(50), Value::as_u64).unwrap_or(0);
                    if !(1..=50).contains(&limit) {
                        reply["error"] = "invalid_limit".into()
                    } else {
                        let mode = r["mode"].as_str().unwrap_or_default();
                        let q = r["query"].as_str().unwrap_or_default();
                        let result = match (db, scope) {
                            (_, Some((base, labels))) => {
                                volumes(base, labels, mode, q, limit as usize)
                            }
                            (Some(db), _) if mode == "auto" => {
                                havis_search_core::anchor::suggestions(db, q, limit as usize)
                            }
                            (Some(db), _) => db.search(mode, q),
                            _ => Err("missing catalog".into()),
                        };
                        match result {
                            Ok(mut v) => {
                                v["hits"].as_array_mut().unwrap().truncate(limit as usize);
                                reply["result"] = v
                            }
                            Err(_) => reply["error"] = "search_failed".into(),
                        }
                    }
                }
                _ => reply["error"] = "unsupported_method".into(),
            }
        }
        writeln!(output, "{reply}")?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod resilience {
    use super::*;
    fn ask(data: &[u8]) -> Vec<Value> {
        let mut out = Vec::new();
        exchange(
            None,
            "desktop",
            Some((std::path::Path::new("."), "")),
            data,
            &mut out,
        )
        .unwrap();
        out.lines()
            .map(|s| serde_json::from_str(&s.unwrap()).unwrap())
            .collect()
    }
    #[test]
    fn invalid_filters() {
        let mut data = String::new();
        for (key, value) in [
            ("root", json!("Y:/")),
            ("ext", json!(false)),
            ("ext", json!(",,")),
            ("ext", json!("*.txt")),
            ("sort", json!("--size")),
            ("since", json!(-1)),
            ("since", json!("yesterday")),
            ("offset", json!(-1)),
            ("mode", json!("garbage")),
            ("query", json!("a".repeat(513))),
            ("query", json!("a\u{0}b")),
            ("query", json!("a ".repeat(33))),
        ] {
            let mut req = json!({"id":1,"version":1,"method":"browse","mode":"names","query":""});
            req[key] = value;
            data += &format!("{req}\n");
        }
        let replies = ask(data.as_bytes());
        assert_eq!(
            replies.iter().filter(|v| v.get("error").is_some()).count(),
            12
        );
    }
    #[test]
    fn recovery() {
        let mut data = Vec::new();
        for _ in 0..250 {
            data.extend_from_slice(b"\xff\n{\n[]\n{\"id\":1,\"version\":1,\"method\":\"delete\"}\n{\"id\":2,\"version\":1,\"method\":\"capabilities\"}\n");
        }
        let replies = ask(&data);
        assert_eq!(replies.len(), 1250);
        for block in replies.chunks_exact(5) {
            assert!(block[..4].iter().all(|v| v.get("error").is_some()));
            assert_eq!(block[4]["result"]["readOnly"], true);
        }
        assert_eq!(ask(&vec![b'a'; 8193])[0]["error"], "frame_limit");
    }
    #[test]
    fn valid_pages() {
        let mut data = String::new();
        for mode in ["names", "preview", "auto"] {
            for sort in [
                "name", "path", "mtime", "size", "ext", "-name", "-path", "-mtime", "-size", "-ext",
            ] {
                let req = json!({"id":1,"version":1,"method":"browse","mode":mode,"sort":sort,"query":"șță 你好","ext":"pdf,txt","since":0});
                data += &format!("{req}\n");
                data += "{\"id\":2,\"version\":1,\"method\":\"page\",\"offset\":32}\n";
            }
        }
        let replies = ask(data.as_bytes());
        assert_eq!(replies.len(), 60);
        assert!(replies.iter().all(|v| v.get("result").is_some()));
    }
    #[test]
    fn stale_page() {
        let replies=ask(b"{\"id\":1,\"version\":1,\"method\":\"page\",\"offset\":-1}\n{\"id\":2,\"version\":1,\"method\":\"page\",\"offset\":0}\n");
        assert!(replies.iter().all(|v| v.get("error").is_some()));
    }
}
