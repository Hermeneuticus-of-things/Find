use havis_search_core::catalog::Catalog;
use std::{fs, process::Command};
#[test]
fn restart_binding() {
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!("run-binding-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let docs = base.join("docs");
    let store = base.join("store");
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("one.txt"), "original").unwrap();
    let index = |dir: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_havis-search-core"))
            .env_remove("HAVIS_MODEL")
            .env("HAVIS_DATA", dir)
            .arg("index")
            .arg(&docs)
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(index(&store));
    let open = || Catalog::open(&store).unwrap();
    let id = open().catalog_id().unwrap();
    assert_eq!(id.len(), 32);
    let gen = open().generation().unwrap();
    fs::rename(&docs, base.join("saved")).unwrap();
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("one.txt"), "foreign").unwrap();
    assert!(!index(&store));
    assert!(open().search("content", "original").is_err());
    assert_eq!(gen, open().generation().unwrap());
    fs::rename(&docs, base.join("replaced")).unwrap();
    fs::rename(base.join("saved"), &docs).unwrap();
    assert!(index(&store));
    assert_eq!(open().catalog_id().unwrap(), id);
    assert_eq!(open().generation().unwrap(), gen + 1);
    assert_eq!(
        open().search("content", "original").unwrap()["hits"][0]["path"],
        "one.txt"
    );
    let other = base.join("other");
    assert!(index(&other));
    assert_ne!(Catalog::open(&other).unwrap().catalog_id().unwrap(), id);
    fs::remove_dir_all(base).unwrap();
}
