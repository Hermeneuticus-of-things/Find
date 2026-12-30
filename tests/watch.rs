use havis_search_core::catalog::{update, Catalog};
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
#[test]
fn watcher() {
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-watch-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let docs = base.join("docs");
    let store = base.join("store");
    fs::create_dir_all(&docs).unwrap();
    for i in 0..128 {
        fs::write(
            docs.join(format!("item{i:03}.txt")),
            format!("synthetic sentence {i}"),
        )
        .unwrap();
    }
    fs::write(docs.join("partial.crdownload"), "excluded").unwrap();
    fs::write(docs.join("private.key"), "excluded").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_havis-search-core"))
        .env_remove("HAVIS_MODEL")
        .env("HAVIS_DATA", &store)
        .arg("watch")
        .arg(&docs)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    struct Guard(std::process::Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let stdout = child.stdout.take().unwrap();
    let mut guard = Guard(child);
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx
                .send(serde_json::from_str::<Value>(&line).unwrap())
                .is_err()
            {
                break;
            }
        }
    });
    let next = || {
        rx.recv_timeout(Duration::from_secs(8))
            .expect("watch timeout")
    };
    let initial = next();
    println!("initial {initial}");
    assert_eq!(initial["changed"], 128);
    let db = Catalog::open(&store).unwrap();
    let mut timings = Vec::new();
    for _ in 0..100 {
        let t = Instant::now();
        assert_eq!(
            db.search("names", "item057").unwrap()["hits"][0]["path"],
            "item057.txt"
        );
        timings.push(t.elapsed().as_micros());
    }
    timings.sort();
    println!(
        "128 records 100 warm names p50={}us p95={}us",
        timings[49], timings[94]
    );
    let wait = |term: &str, found: bool| {
        for _ in 0..8 {
            let d = next();
            println!("delta {d}");
            assert_eq!(d["full"], false);
            assert!(d["reused"].as_i64().unwrap() < 3);
            if db.search("content", term).unwrap()["hits"][0]["id"].is_string() == found {
                return;
            }
        }
        panic!("event missing")
    };
    let p = docs.join("live.txt");
    fs::write(&p, "first message").unwrap();
    wait("first message", true);
    fs::write(&p, "second message").unwrap();
    wait("second message", true);
    let id = db.search("content", "second").unwrap()["hits"][0]["id"].clone();
    let renamed = docs.join("moved.txt");
    fs::rename(p, &renamed).unwrap();
    for _ in 0..6 {
        let d = next();
        println!("rename {d}");
        assert_eq!(d["full"], false);
        if db.search("names", "moved").unwrap()["hits"][0]["id"] == id {
            break;
        }
    }
    assert_eq!(db.search("names", "moved").unwrap()["hits"][0]["id"], id);
    fs::remove_file(renamed).unwrap();
    wait("second message", false);
    let parked = base.join("parked");
    fs::rename(&docs, &parked).unwrap();
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("foreign.txt"), "foreign").unwrap();
    assert!((0..8).any(|_| next()["state"] == "offline"));
    let frozen = db.generation().unwrap();
    thread::sleep(Duration::from_millis(650));
    assert_eq!(db.generation().unwrap(), frozen);
    fs::write(parked.join("returned.txt"), "rejoined").unwrap();
    fs::rename(&docs, base.join("foreign")).unwrap();
    fs::rename(&parked, &docs).unwrap();
    assert_eq!(next()["full"], true);
    assert_eq!(
        db.search("content", "rejoined").unwrap()["hits"][0]["path"],
        "returned.txt"
    );
    fs::write(store.join("STOP"), "").unwrap();
    for _ in 0..30 {
        if guard.0.try_wait().unwrap().is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(100))
    }
    assert!(guard.0.try_wait().unwrap().unwrap().success());
    fs::write(docs.join("after.txt"), "resume").unwrap();
    assert!(update(&store, &docs, false).is_err());
    assert!(db.search("content", "resume").unwrap()["hits"][0].is_null());
    fs::remove_file(store.join("STOP")).unwrap();
    assert_eq!(update(&store, &docs, false).unwrap()["changed"], 1);
    assert_eq!(
        db.search("content", "resume").unwrap()["hits"][0]["path"],
        "after.txt"
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(docs.join("after.txt"))
            .unwrap();
        assert!(db.search("content", "resume").unwrap()["hits"][0].is_null());
        drop(lock);
    }
    fs::remove_file(docs.join("after.txt")).unwrap();
    assert!(db.search("content", "resume").unwrap()["hits"][0].is_null());
    drop(db);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn selected_folder_reconnect() {
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-scope-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let root = base.join("root");
    let store = base.join("store");
    let docs = root.join("docs");
    let parked = base.join("parked");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("old.txt"), "old").unwrap();
    fs::write(root.join("outside.txt"), "outside").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_havis-search-core"))
        .env_remove("HAVIS_MODEL")
        .env("HAVIS_DATA", &store)
        .env("FIND_INCLUDE", &docs)
        .env("FIND_INDEX_PROGRESS", "1")
        .arg("watch")
        .arg(&root)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    struct Stop(std::process::Child);
    impl Drop for Stop {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let output = child.stdout.take().unwrap();
    let worker = Stop(child);
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if tx
                .send(serde_json::from_str::<Value>(&line).unwrap())
                .is_err()
            {
                break;
            }
        }
    });
    let next = || {
        rx.recv_timeout(Duration::from_secs(8))
            .expect("scope timeout")
    };
    assert_eq!(next()["state"], "progress");
    assert!((0..8).any(|_| next()["indexed"] == 1));
    fs::rename(&docs, &parked).unwrap();
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("alien.txt"), "replacement").unwrap();
    assert!((0..8).any(|_| next()["state"] == "offline"));
    assert!(matches!(
        rx.recv_timeout(Duration::from_millis(700)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    fs::write(parked.join("new.txt"), "reconnected").unwrap();
    fs::rename(&docs, base.join("foreign")).unwrap();
    fs::rename(&parked, &docs).unwrap();
    assert!((0..8).any(|_| next()["indexed"] == 2));
    let db = Catalog::open(&store).unwrap();
    assert!(db.search("names", "new.txt").unwrap()["hits"][0]["id"].is_string());
    for name in ["outside.txt", "alien.txt"] {
        assert!(db.search("names", name).unwrap()["hits"]
            .as_array()
            .unwrap()
            .is_empty());
    }
    drop(db);
    drop(worker);
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn pause_and_scope_profiles() {
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-policy-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let root = base.join("root");
    let store = base.join("store");
    let pause = base.join("pause");
    let a = root.join("a");
    let b = root.join("b");
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    fs::write(a.join("one.txt"), "secretword").unwrap();
    fs::write(b.join("two.txt"), "visibleword").unwrap();
    fs::write(b.join("fake.png"), "invalid image").unwrap();
    fs::write(&pause, "").unwrap();
    let make = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_havis-search-core"));
        cmd.env_remove("HAVIS_MODEL")
            .env_remove("HAVIS_NAMES_ONLY")
            .env("HAVIS_DATA", &store)
            .env("FIND_PAUSE_FILE", &pause)
            .env("FIND_INDEX_PROGRESS", "1")
            .env("FIND_INCLUDE", format!("{}|{}", a.display(), b.display()))
            .env("FIND_MODES", "names|text")
            .env("FIND_POWER", "eco")
            .args(["index"])
            .arg(&root)
            .arg("--ocr");
        cmd
    };
    let mut child = make().stdout(Stdio::piped()).spawn().unwrap();
    thread::sleep(Duration::from_millis(450));
    let held = child.try_wait().unwrap().is_none();
    fs::remove_file(&pause).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(held && output.status.success());
    let events: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(events.iter().any(|e| e["paused"] == true));
    assert!(events.iter().any(|e| e["state"] == "resumed"));
    assert_eq!(events.last().unwrap()["attempts"], 0);
    let db = Catalog::open(&store).unwrap();
    let count = |mode, q| {
        db.search(mode, q).unwrap()["hits"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(count("names", "one.txt"), 1);
    assert_eq!(count("content", "secretword"), 0);
    assert_eq!(count("content", "visibleword"), 1);
    drop(db);
    for mode in ["names", "wrong|text"] {
        assert!(!make()
            .env("FIND_MODES", mode)
            .output()
            .unwrap()
            .status
            .success());
    }
    for profile in ["balanced", "fast"] {
        assert!(make()
            .env("FIND_POWER", profile)
            .output()
            .unwrap()
            .status
            .success());
    }
    fs::remove_dir_all(base).unwrap();
}
