mod adapter;
mod ui;
use havis_search_core::Index;
use serde_json::{json, Value};
use std::io::{self, BufRead};

fn rpc(index: &Engine, r: Value) -> Option<Value> {
    let id = r.get("id")?;
    let p = &r["params"];
    let result = match r["method"].as_str() {
        Some("initialize") => {
            json!({"protocolVersion":"2025-06-18","serverInfo":{"name":"havis-search-core","version":"0.1.0"},"capabilities":{"tools":{}}})
        }
        Some("ping") => json!({}),
        Some("tools/list") => {
            json!({"tools":[{"name":"search","description":"Read the selected catalog. Metadata matches extensions.","annotations":{"readOnlyHint":true},"inputSchema":{"type":"object","properties":{"mode":{"enum":["query","names","content","metadata","semantic","related","all","hybrid","fuzzy"],"type":"string"},"query":{"type":"string"}},"required":["mode","query"]}}]})
        }
        Some("tools/call") if p["name"] == "search" => {
            let a = &p["arguments"];
            let answer = index.search(
                a["mode"]
                    .as_str()
                    .filter(|m| *m != "preview")
                    .unwrap_or_default(),
                a["query"].as_str().unwrap_or_default(),
            );
            json!({"isError":answer.is_err(),"content":[{"type":"text","text":match answer{Ok(v)=>v.to_string(),Err(e)=>e.to_string()}}]})
        }
        _ => {
            return Some(
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown method or tool"}}),
            )
        }
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
use havis_search_core::catalog::{update, Catalog};
use std::path::{Path, PathBuf};
enum Engine {
    Demo(Index),
    Local(Catalog),
}
impl Engine {
    fn search(&self, m: &str, q: &str) -> Result<Value, String> {
        match self {
            Self::Demo(i) => i.search(m, q).map_err(String::from),
            Self::Local(i) => i.search(m, q).map_err(|e| e.to_string()),
        }
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    if let [cmd, kind] = args.as_slice() {
        if cmd == "parse-stdin" {
            return havis_search_core::extract::worker(kind);
        }
    }
    let dir = std::env::var_os("HAVIS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(havis_search_core::DATA_ROOT));
    if args.first().is_some_and(|s| s == "retry") {
        if args.len() != 2 && !(args.len() == 3 && args[2] == "--ocr") {
            return Err("retry FOLDER [--ocr]".into());
        }
        println!(
            "{}",
            havis_search_core::catalog::retry(&dir, Path::new(&args[1]), args.len() == 3)?
        );
        return Ok(());
    }
    if args.len() == 2 && args[0] == "check-root" {
        let p = havis_search_core::catalog::validate_source(Path::new(&args[1]))?;
        println!("{}", json!({"valid":true,"volume":p.parent().is_none()}));
        return Ok(());
    }
    if args == ["recover"] {
        println!("{}", havis_search_core::catalog::recover(&dir)?);
        return Ok(());
    }
    if args.first().is_some_and(|c| c == "ntfs") {
        if !(args.len() == 3 || args.len() == 4 && args[3] == "--ocr")
            || args[2] != "--volume-metadata"
        {
            return Err("ntfs FOLDER --volume-metadata [--ocr]".into());
        }
        println!(
            "{}",
            havis_search_core::journal::update(&dir, Path::new(&args[1]), args.len() == 4)?
        );
        return Ok(());
    }
    if args.first().is_some_and(|c| c == "index" || c == "watch") {
        if args.len() != 2 && !(args.len() == 3 && args[2] == "--ocr") {
            return Err("index FOLDER [--ocr]".into());
        }
        if args[0] == "watch" {
            return havis_search_core::watch::watch(&dir, Path::new(&args[1]), args.len() == 3);
        }
        println!("{}", update(&dir, Path::new(&args[1]), args.len() == 3)?);
        return Ok(());
    }
    if let [cmd, host] = args.as_slice() {
        if cmd == "host" && matches!(host.as_str(), "arke" | "anchor" | "desktop") {
            if std::env::var_os("HAVIS_DATA").is_none() || !dir.is_absolute() {
                return Err("explicit absolute HAVIS_DATA required".into());
            }
            if let Ok(labels) = std::env::var("FIND_VOLUMES") {
                if labels.is_empty()
                    || labels.len() > 26
                    || !labels.bytes().all(|b| b.is_ascii_uppercase())
                {
                    return Err("invalid volume list".into());
                }
                adapter::serve(None, host, Some((&dir, &labels)))?;
            } else {
                adapter::serve(Some(&Catalog::open(&dir)?), host, None)?;
            }
            return Ok(());
        }
    }
    match args.as_slice() {
        [cmd] if cmd == "bookmarks" => {
            println!("{}", havis_search_core::query::bookmarks(&dir, None, None)?);
            return Ok(());
        }
        [cmd, name, q] if cmd == "bookmark" => {
            println!(
                "{}",
                havis_search_core::query::bookmarks(&dir, Some(name), Some(q))?
            );
            return Ok(());
        }
        [cmd, name] if cmd == "forget" => {
            println!(
                "{}",
                havis_search_core::query::bookmarks(&dir, Some(name), None)?
            );
            return Ok(());
        }
        [cmd, folder, n, rest @ ..] if cmd == "batch" => {
            if !rest.is_empty() && rest != ["--ocr"] {
                return Err("batch FOLDER LIMIT [--ocr]".into());
            }
            println!(
                "{}",
                havis_search_core::catalog::batch(
                    &dir,
                    Path::new(folder),
                    !rest.is_empty(),
                    n.parse()?
                )?
            );
            return Ok(());
        }
        _ => (),
    }
    let interactive = args.first().is_some_and(|s| s == "ui");
    let lang = if interactive && args.len() == 2 {
        args.pop().unwrap()
    } else if interactive {
        std::env::var("HAVIS_UI_LANG").unwrap_or_else(|_| "ro".into())
    } else {
        "ro".into()
    };
    let Some(copy) = ui::select(&lang) else {
        eprintln!("ui [ro|en|fr|de|es]");
        std::process::exit(2)
    };
    let index = if std::env::var_os("HAVIS_DEMO").is_some() {
        Engine::Demo(Index::demo())
    } else {
        match Catalog::open(&dir) {
            Ok(db) => Engine::Local(db),
            Err(_) if interactive => {
                eprintln!("{}", copy.unavailable);
                std::process::exit(1)
            }
            Err(e) => return Err(e),
        }
    };
    match args.as_slice() {
        [cmd] if cmd == "ui" || cmd == "arke" => {
            let mut session = ui::Session::new(&lang);
            let ui = cmd == "ui";
            if ui {
                session.header(&copy);
            }
            for line in io::stdin().lock().lines() {
                let line = line?;
                if ui {
                    if line.trim().is_empty() {
                        break;
                    }
                    if line.len() > 512 {
                        eprintln!("{}", copy.long);
                        continue;
                    }
                    if session.command(&line) {
                        continue;
                    }
                    let t = std::time::Instant::now();
                    let (mode, q) = line
                        .strip_prefix('?')
                        .map_or(("hybrid", line.as_str()), |q| ("query", q));
                    match index.search(mode, q) {
                        Ok(v) => {
                            eprintln!(
                                "{} · {} · {:.2} ms",
                                mode,
                                v["total"]
                                    .as_u64()
                                    .unwrap_or(v["hits"].as_array().unwrap().len() as u64),
                                t.elapsed().as_secs_f64() * 1000.
                            );
                            if let Some(groups) = v["groups"].as_object() {
                                for (k, n) in groups {
                                    eprintln!("{k:?}   {n}")
                                }
                            }
                            if v["hits"].as_array().unwrap().is_empty() {
                                eprintln!("{}", copy.none)
                            }
                            for hit in v["hits"].as_array().unwrap() {
                                println!("{:.3}  {}", hit["score"].as_f64().unwrap(), hit["path"])
                            }
                        }
                        Err(_) => eprintln!("{}", copy.error),
                    }
                } else {
                    let v: Value = serde_json::from_str(&line).unwrap_or_default();
                    let reply = if v["version"] == 1 {
                        index
                            .search(
                                v["mode"].as_str().unwrap_or(""),
                                v["query"].as_str().unwrap_or(""),
                            )
                            .unwrap_or_else(|e| json!({"error":e}))
                    } else {
                        json!({"error":"expected version 1"})
                    };
                    println!("{reply}");
                }
            }
        }
        [cmd] if cmd == "mcp" => {
            for line in io::stdin().lock().lines().map_while(Result::ok) {
                match serde_json::from_str(&line) {
                    Ok(r) => {
                        if let Some(v) = rpc(&index, r) {
                            println!("{v}")
                        }
                    }
                    Err(_) => println!(
                        "{}",
                        json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}})
                    ),
                }
            }
        }
        [cmd, m, q] if cmd == "search" => match index.search(m, q) {
            Ok(v) => println!("{v}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(2)
            }
        },
        _ => {
            eprintln!(
                "havis-search-core search <query|names|content|preview|metadata|semantic|all|hybrid|fuzzy> <query> OR mcp"
            );
            std::process::exit(2)
        }
    }
    Ok(())
}
