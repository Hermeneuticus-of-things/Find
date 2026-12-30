use havis_search_core::catalog::Catalog;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
#[test]
fn lifecycle() {
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let src = base.join("docs");
    let store = base.join("store");
    fs::create_dir_all(&src).unwrap();
    let cmd = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_havis-search-core"));
        c.env("HAVIS_DATA", &store).env_remove("HAVIS_DEMO");
        c
    };
    let run = |args: &[&str]| -> Value {
        let out = cmd().args(args).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let sync = || run(&["index", src.to_str().unwrap()]);
    let query = |q: &str| run(&["search", "content", q]);
    for folder in ["AppData", "cache", "index", "Applications", ".ssh", "Arke"] {
        fs::create_dir(src.join(folder)).unwrap();
        fs::write(src.join(folder).join("blocked.txt"), "excluded").unwrap();
    }
    fs::write(src.join("credentials.txt"), "excluded").unwrap();
    fs::write(src.join("a.txt"), "planet lunar orbit").unwrap();
    let initial = sync();
    assert_eq!(initial["changed"], 1);
    assert_eq!(initial["indexed"], 1);
    assert_eq!(sync()["reused"], 1);
    let first = query("planet");
    let id = &first["hits"][0]["id"];
    assert!(id.is_string());
    assert_eq!(query("excluded")["hits"], json!([]));
    fs::write(src.join("b.md"), "lunar crater").unwrap();
    fs::write(src.join("a.txt"), "satellite lunar orbit").unwrap();
    assert_eq!(sync()["changed"], 2);
    assert_eq!(query("planet")["hits"], json!([]));
    assert_eq!(
        run(&["search", "related", "satellite"])["hits"][1]["path"],
        "b.md"
    );
    fs::rename(src.join("a.txt"), src.join("new.txt")).unwrap();
    fs::remove_file(src.join("b.md")).unwrap();
    let delta = sync();
    assert_eq!(delta["removed"], 1);
    assert_eq!(delta["renamed"], 1);
    assert_eq!(query("crater")["hits"], json!([]));
    let result = query("satellite");
    for (mode, q) in [
        ("names", "new"),
        ("content", "satellite"),
        ("related", "orbit"),
        ("metadata", "txt"),
        ("hybrid", "satellite"),
    ] {
        let output = run(&["search", mode, q]);
        assert_eq!(output["hits"].as_array().unwrap().len(), 1);
        assert_eq!(output["hits"][0]["id"], *id);
    }
    assert_eq!(result["hits"][0]["path"], "new.txt");
    assert_eq!(result["hits"][0]["id"], *id);
    assert_eq!(
        Catalog::open(&store)
            .unwrap()
            .search("content", "satellite")
            .unwrap(),
        result
    );
    let mut child = cmd()
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(),"{}",json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"mode":"content","query":"satellite"}}})).unwrap();
    let reply: Value = serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(reply["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap(),
        result
    );
    assert!(base.starts_with(std::env::current_dir().unwrap().join("fixtures")));
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn typo() {
    let dir = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!("run-typo-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let docs = dir.join("docs");
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("orbit.txt"), "moon").unwrap();
    let store = dir.join("store");
    havis_search_core::catalog::update(&store, &docs, false).unwrap();
    assert_eq!(
        Catalog::open(&store)
            .unwrap()
            .search("fuzzy", "orbot")
            .unwrap()["hits"][0]["path"],
        "orbit.txt"
    );
    fs::remove_dir_all(dir).unwrap();
}
