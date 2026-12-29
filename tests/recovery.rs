use havis_search_core::catalog::{update, Catalog};
use rusqlite::Connection;
use std::{fs, process::Command, thread, time::Duration};
#[test]
fn interrupted() {
    let child = std::env::var("HAVIS_CRASH_FIXTURE")
        .ok()
        .map(|v| v.parse::<u32>().unwrap());
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-crash-{}",
            child.unwrap_or_else(std::process::id)
        ));
    let store = base.join("store");
    let file = store.join("catalog.sqlite3");
    let ready = base.join("ready");
    if child.is_some() {
        let db = Connection::open(&file).unwrap();
        db.execute_batch("PRAGMA cache_size=5; PRAGMA synchronous=FULL; BEGIN IMMEDIATE; UPDATE files SET body='uncommitted'; UPDATE revision SET generation=999; CREATE TABLE spill AS SELECT zeroblob(262144);").unwrap();
        fs::write(ready, "ready").unwrap();
        thread::sleep(Duration::from_secs(15));
        drop(db);
        return;
    }
    fs::create_dir(&base).unwrap();
    let docs = base.join("docs");
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("kept.txt"), "retained").unwrap();
    update(&store, &docs, false).unwrap();
    let before = Catalog::open(&store).unwrap().generation().unwrap();
    let mut writer = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "interrupted"])
        .env("HAVIS_CRASH_FIXTURE", std::process::id().to_string())
        .spawn()
        .unwrap();
    for _ in 0..200 {
        if ready.exists() {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    writer.kill().unwrap();
    writer.wait().unwrap();
    assert!(
        ready.exists()
            && file
                .with_extension("sqlite3-journal")
                .metadata()
                .unwrap()
                .len()
                > 512
    );
    let repair = || {
        let status = Command::new(env!("CARGO_BIN_EXE_havis-search-core"))
            .env("HAVIS_DATA", &store)
            .arg("recover")
            .status()
            .unwrap();
        assert!(status.success())
    };
    repair();
    let db = Catalog::open(&store).unwrap();
    assert_eq!(db.generation().unwrap(), before + 1);
    assert_eq!(
        db.search("content", "retained").unwrap()["hits"][0]["path"],
        "kept.txt"
    );
    assert!(db.search("content", "uncommitted").unwrap()["hits"][0].is_null());
    Connection::open(&file)
        .unwrap()
        .execute_batch("INSERT INTO grams(grams) VALUES('delete-all')")
        .unwrap();
    assert!(db.search("content", "retained").unwrap()["hits"][0].is_null());
    repair();
    assert_eq!(
        db.search("content", "retained").unwrap()["hits"][0]["path"],
        "kept.txt"
    );
    drop(db);
    fs::remove_dir_all(base).unwrap();
}
