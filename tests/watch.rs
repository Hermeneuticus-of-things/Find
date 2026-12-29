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
