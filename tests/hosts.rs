use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};
#[test]
fn desktop_contract() {
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-host-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let docs = base.join("docs");
    let store = base.join("store");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("one.txt"), "unique sample").unwrap();
    havis_search_core::catalog::update(&store, &docs, false).unwrap();
    let expected = havis_search_core::catalog::Catalog::open(&store)
        .unwrap()
        .search("content", "unique")
        .unwrap();
    let embedded = havis_search_core::anchor::AnchorSearch::open(&store).unwrap();
    assert!(embedded.suggest("one", 0).is_err());
    for host in ["arke", "anchor"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_havis-search-core"))
            .args(["host", host])
            .env("HAVIS_DATA", &store)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut ask = |request: Value| {
            writeln!(child.stdin.as_mut().unwrap(), "{request}").unwrap();
            let mut reply = String::new();
            out.read_line(&mut reply).unwrap();
            let response: Value = serde_json::from_str(&reply).unwrap();
            assert_eq!(response["host"], host);
            assert_eq!(response["id"], request["id"]);
            response
        };
        assert_eq!(
            ask(json!({"version":1,"id":1,"method":"capabilities"}))["result"]["readOnly"],
            true
        );
        assert_eq!(
            ask(json!({"version":1,"id":2,"method":"delete"}))["error"],
            "unsupported_method"
        );
        assert_eq!(
            ask(json!({"version":1,"id":3,"method":"search","root":"D:/"}))["error"],
            "invalid_request"
        );
        assert_eq!(
            ask(
                json!({"version":1,"id":4,"method":"search","mode":"content","query":"unique","limit":1})
            )["result"],
            expected
        );
        assert_eq!(
            ask(json!({"version":1,"id":5,"method":"search","limit":1000}))["error"],
            "invalid_limit"
        );
        let status = json!({"version":1,"id":6,"method":"status"});
        assert_eq!(
            ask(status.clone())["result"]["catalogId"]
                .as_str()
                .unwrap()
                .len(),
            32
        );
        let g = ask(status.clone())["result"]["generation"]
            .as_u64()
            .unwrap();
        let fresh = docs.join(format!("{host}.md"));
        fs::write(&fresh, host).unwrap();
        fs::write(store.join("STOP"), "").unwrap();
        assert!(havis_search_core::catalog::update(&store, &docs, false).is_err());
        assert_eq!(ask(status.clone())["result"]["generation"], g);
        fs::remove_file(store.join("STOP")).unwrap();
        havis_search_core::catalog::update(&store, &docs, false).unwrap();
        assert_eq!(ask(status)["result"]["generation"], g + 1);
        let q = json!({"version":1,"id":7,"method":"search","mode":"query","query":format!("ext:md content:{host}")});
        assert_eq!(ask(q)["result"]["total"], 1);
        let hud =
            json!({"version":1,"id":8,"method":"search","mode":"auto","query":host,"limit":8});
        let direct = embedded.suggest(host, 8).unwrap();
        assert_eq!(direct["hits"][0]["path"], format!("{host}.md"));
        assert_eq!(ask(hud)["result"], direct);
        assert_eq!(embedded.status().unwrap().1, g + 1);
        drop(child.stdin.take());
        assert!(child.wait().unwrap().success());
    }
    drop(embedded);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn dotted_filters() {
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-suffix-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let docs = base.join("docs");
    let store = base.join("store");
    fs::create_dir_all(docs.join("folder.jpg")).unwrap();
    for name in [
        "folder.jpg/note.txt",
        "fake.jpg.txt",
        "photo.jpeg",
        "program.EXE",
        "program.exe.txt",
        "memo.doc",
        "memo.docx",
        "vacanta.JPG",
        "clip.mov",
        "pack.tar.gz",
        "custom.xyz123",
        "test.c++",
    ] {
        fs::write(docs.join(name), "reference .jpg .doc .mov .exe").unwrap();
    }
    for i in 0..40 {
        fs::write(docs.join(format!("pic{i}.jpg")), "x").unwrap();
    }
    havis_search_core::catalog::update(&store, &docs, false).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_havis-search-core"))
        .args(["host", "desktop"])
        .env("HAVIS_DATA", &store)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |request: Value| {
        writeln!(child.stdin.as_mut().unwrap(), "{request}").unwrap();
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert!(response["error"].is_null(), "{response}");
        response["result"].clone()
    };
    for (q, n) in [
        (".jpg", 41),
        ("jpg", 41),
        ("MOV", 1),
        (".unknown_extension", 0),
        ("xyz123", 1),
        (".JpG", 41),
        (".jpeg", 1),
        (".exe", 1),
        (".EXE", 1),
        ("exe", 1),
        ("\"exe\"", 4), // Two matching names plus two other text files mentioning .exe.
        (".doc", 1),
        (".mov", 1),
        (".jpg .jpeg", 42),
        (".tar.gz", 1),
        (".xyz123", 1),
        (".c++", 1),
        ("vacanta .jpg", 1),
        (".jpg note", 0),
        ("fake.jpg.txt", 1),
    ] {
        let r = ask(json!({"version":1,"id":1,"method":"browse","mode":"auto","query":q}));
        assert_eq!(r["total"], n, "{q}");
        if q == ".exe" {
            assert_eq!(r["hits"][0]["path"], "program.EXE");
            assert_eq!(r["extensionQuery"], true);
        }
        if q == ".jpg" {
            let more = ask(json!({"version":1,"id":2,"method":"page","offset":32}));
            assert_eq!(more["hits"].as_array().unwrap().len(), 9);
            for page in [r, more] {
                assert!(page["hits"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|h| h["tag"] == "jpg"));
            }
        }
    }
    drop(child.stdin.take());
    child.wait().unwrap();
    fs::remove_dir_all(base).unwrap();
}
