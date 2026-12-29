use std::{
    io::Write,
    process::{Command, Stdio},
};
#[test]
fn five_interface_languages_same_search() {
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let docs = base.join("docs");
    let store = base.join("store");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(docs.join("sample.txt"), "東京").unwrap();
    havis_search_core::catalog::update(&store, &docs, false).unwrap();
    for (lang, empty) in [
        ("ro", "Niciun rezultat."),
        ("en", "No results."),
        ("fr", "Aucun résultat."),
        ("de", "Keine Ergebnisse."),
        ("es", "Sin resultados."),
    ] {
        let mut c = Command::new(env!("CARGO_BIN_EXE_havis-search-core"))
            .args(["ui", lang])
            .env("HAVIS_DATA", &store)
            .env_remove("HAVIS_MODEL")
            .env_remove("HAVIS_DEMO")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(c.stdin.take().unwrap(), "東京\nunknown\n").unwrap();
        let r = c.wait_with_output().unwrap();
        assert!(r.status.success());
        assert!(String::from_utf8(r.stdout).unwrap().contains("sample.txt"));
        assert!(String::from_utf8(r.stderr).unwrap().contains(empty));
    }
    std::fs::remove_dir_all(base).unwrap();
}
