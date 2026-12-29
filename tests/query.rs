use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
#[test]
fn desktop_search() {
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-query-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let docs = base.join("docs");
    let store = base.join("store");
    fs::create_dir_all(docs.join("old")).unwrap();
    for (name, body) in [
        ("alpha.txt", "blue orbit"),
        ("alpha-copy.txt", "blue orbit"),
        ("old/draft.md", "draft"),
        ("beta.md", "Zăpadă la munte 東京"),
        ("other.txt", "red"),
    ] {
        fs::write(docs.join(name), body).unwrap();
    }
    let cmd = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_havis-search-core"));
        c.env("HAVIS_DATA", &store)
            .env_remove("HAVIS_MODEL")
            .env_remove("HAVIS_DEMO")
            .env("HAVIS_HASH", "1");
        c
    };
    let run = |args: &[&str]| {
        let r = cmd().args(args).output().unwrap();
        assert!(
            r.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&r.stderr)
        );
        serde_json::from_slice::<Value>(&r.stdout).unwrap()
    };
    let batch = || run(&["batch", docs.to_str().unwrap(), "2"]);
    let first = batch();
    assert_eq!(first["processed"], 2);
    assert_eq!(first["paused"], true);
    fs::write(store.join("STOP"), "").unwrap();
    assert_eq!(batch()["processed"], 0);
    fs::remove_file(store.join("STOP")).unwrap();
    assert_eq!(batch()["changed"], 2);
    let end = batch();
    assert_eq!(end["changed"], 1);
    assert_eq!(end["paused"], false);
    let auto = |s: &str| run(&["search", "auto", s]);
    assert_eq!(auto("draft")["hits"].as_array().unwrap().len(), 1);
    assert_eq!(auto("orbit alpha")["hits"].as_array().unwrap().len(), 2);
    assert_eq!(auto("orbit copy")["hits"][0]["path"], "alpha-copy.txt");
    assert_eq!(auto("alpha OR")["hits"].as_array().unwrap().len(), 0);
    let search = |s: &str| run(&["search", "query", s]);
    let r =
        search(r#"(ext:txt AND content:"blue orbit" OR ext:md) NOT in:old sort:-size group:ext"#);
    assert_eq!(r["total"], 3);
    assert_eq!(r["groups"], json!({"md":1,"txt":2}));
    assert_eq!(r["hits"][0]["path"], "beta.md");
    assert_eq!(
        search(r#"re:"^alpha(-copy)?\.txt$" size:10 mtime:>0"#)["total"],
        2
    );
    assert_eq!(
        search(r#"textre:"(?i)zăpadă\s+la" OR content:東京"#)["total"],
        1
    );
    assert_eq!(search("glob:old/*.md")["total"], 1);
    assert_eq!(search("name:beta OR name:other AND ext:md")["total"], 1);
    assert_eq!(search("NOT (ext:md OR size:>5)")["total"], 1);
    let d = search("dupe:true group:hash");
    assert_eq!(d["total"], 2);
    let hash = d["hits"][0]["sha256"].as_str().unwrap();
    assert_eq!(hash.len(), 64);
    assert_eq!(d["groups"][hash], 2);
    assert_eq!(search(&format!("hash:{}", &hash[..10]))["total"], 2);
    run(&["bookmark", "live", "ext:md NOT in:old"]);
    assert_eq!(run(&["bookmarks"])["bookmarks"], json!(["live"]));
    assert_eq!(search("@live OR name:other")["total"], 2);
    run(&["forget", "live"]);
    for bad in [
        "@live",
        "(",
        "re:[",
        "a AND",
        "a OR OR b",
        "size:>ZZ",
        "ext:md sort:random",
        "a)",
        "\"abc",
        "( ( ( ( ( ( ( ( ( ( ( ( ( ( ( ( ( ( a",
    ] {
        assert!(
            !cmd()
                .args(["search", "query", bad])
                .output()
                .unwrap()
                .status
                .success(),
            "{bad}"
        );
    }
    let pipe = |args: &[&str], input: &str| {
        let mut c = cmd()
            .args(args)
            .env("HAVIS_METRICS", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let r = c.wait_with_output().unwrap();
        assert!(r.status.success());
        (
            String::from_utf8(r.stdout).unwrap(),
            String::from_utf8(r.stderr).unwrap(),
        )
    };
    let m=pipe(&["mcp"],"{\"jsonrpc\":\"2.0\",\"method\":\"tools/call\",\"id\":1,\"params\":{\"name\":\"search\",\"arguments\":{\"mode\":\"query\",\"query\":\"dupe:true\"}}}\n");
    let msg: Value = serde_json::from_str(&m.0).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(msg["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()["total"],
        2
    );
    assert!(!m.1.contains("dupe:true"));
    assert!(m.1.contains("\"us\""));
    let (out, err) = pipe(
        &["ui", "ro"],
        "private-query\n:history\n:history on\n?name:beta\n:history\n:clear\n:history off\n\n",
    );
    assert!(!err.contains("private-query"));
    assert!(err.contains("?name:beta"));
    assert!(out.contains("beta.md"));
    assert!(!pipe(&["ui", "ro"], ":history\n\n").1.contains("?name:beta"));
    fs::remove_file(docs.join("alpha-copy.txt")).unwrap();
    assert_eq!(search("dupe:true")["total"], 0);
    assert_eq!(batch()["removed"], 1);
    fs::remove_dir_all(base).unwrap();
}
