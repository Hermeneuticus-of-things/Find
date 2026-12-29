use havis_search_core::catalog::Catalog;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
fn package(path: &Path, parts: &[(&str, &str)]) {
    let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for &(name, xml) in parts {
        w.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(xml.as_bytes()).unwrap();
    }
    w.finish().unwrap();
}
#[test]
fn office() {
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!("run-office-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let docs = base.join("docs");
    let store = base.join("store");
    fs::create_dir(&docs).unwrap();
    let cmd = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_havis-search-core"));
        c.env("HAVIS_DATA", &store).env_remove("HAVIS_MODEL");
        c
    };
    let index = || {
        let r = cmd().arg("index").arg(&docs).output().unwrap();
        assert!(r.status.success(), "{:?}", r.stderr);
        let v: Value = serde_json::from_slice(&r.stdout).unwrap();
        println!("{v}");
        v
    };
    let odf = |ext: &str, text: &str| {
        package(
            &docs.join(format!("book.{ext}")),
            &[(
                "content.xml",
                &format!(
                    r#"<text:p xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">Nord <text:span>{text}</text:span></text:p>"#
                ),
            )],
        )
    };
    for ext in ["odt", "ods", "odp"] {
        odf(ext, "pădure")
    }
    package(
        &docs.join("sheet.xlsx"),
        &[
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row><c t="s"><v>1</v></c><c t="inlineStr"><is><t>orchard</t></is></c><c><f>forbidden</f><v>87942</v></c></row></sheetData></worksheet>"#,
            ),
            (
                "xl/sharedStrings.xml",
                r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>forbidden</t></si><si><t>cobalt</t></si></sst>"#,
            ),
        ],
    );
    package(
        &docs.join("slides.pptx"),
        &[
            (
                "ppt/slides/slide1.xml",
                r#"<a:p xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:t>meteor</a:t><a:t>ite</a:t></a:p>"#,
            ),
            ("ppt/notesSlides/notesSlide1.xml", "forbidden"),
        ],
    );
    package(
        &docs.join("bad.odt"),
        &[(
            "content.xml",
            "<!DOCTYPE x [<!ENTITY a 'forbidden'>]><x>&a;</x>",
        )],
    );
    assert_eq!(index()["failed"], 1);
    let db = Catalog::open(&store).unwrap();
    let search = |q: &str| db.search("content", q).unwrap();
    for word in ["87942", "orchard", "cobalt"] {
        assert_eq!(search(word)["hits"][0]["path"], "sheet.xlsx")
    }
    assert_eq!(search("meteorite")["hits"][0]["path"], "slides.pptx");
    assert!(search("forbidden")["hits"][0].is_null());
    assert_eq!(search("Nord pădure")["hits"].as_array().unwrap().len(), 3);
    let expected = db.search("preview", "cobalt").unwrap();
    assert_eq!(expected["hits"][0]["snippets"][0]["match"], "cobalt");
    let mut host = cmd()
        .args(["host", "anchor"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        host.stdin.take().unwrap(),
        "{}",
        json!({"version":1,"id":1,"method":"search","mode":"preview","query":"cobalt"})
    )
    .unwrap();
    let response: Value = serde_json::from_slice(&host.wait_with_output().unwrap().stdout).unwrap();
    assert_eq!(response["result"], expected);
    assert_eq!(index()["reused"], 6);
    odf("odt", "luminișul");
    assert_eq!(index()["changed"], 1);
    assert_eq!(search("pădure")["hits"].as_array().unwrap().len(), 2);
    assert_eq!(search("luminișul")["hits"][0]["path"], "book.odt");
    let retry = || {
        let o = cmd().arg("retry").arg(&docs).output().unwrap();
        assert!(o.status.success(), "{:?}", o.stderr);
        let stats: Value = serde_json::from_slice(&o.stdout).unwrap();
        println!("retry {stats}");
        stats
    };
    assert_eq!(retry()["failed"], 1);
    let text = format!(
        "{}pădure\n{}pădure\npădure\npădure{}",
        "🍀".repeat(99),
        "ș".repeat(90),
        "夏".repeat(80)
    );
    package(
        &docs.join("bad.odt"),
        &[(
            "content.xml",
            &format!(
                r#"<text:p xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">{text}</text:p>"#
            ),
        )],
    );
    let restored = retry();
    assert_eq!(restored["processed"], 1);
    assert_eq!(restored["failed"], 0);
    assert_eq!(retry()["processed"], 0);
    let out = cmd()
        .args(["search", "preview", "pădure"])
        .output()
        .unwrap();
    let cli: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(cli, db.search("preview", "pădure").unwrap());
    let snippets = &cli["hits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["path"] == "bad.odt")
        .unwrap()["snippets"];
    assert_eq!(snippets.as_array().unwrap().len(), 3);
    assert_eq!(snippets[0]["before"], "🍀".repeat(64));
    assert_eq!(snippets[1]["before"], "ș".repeat(64));
    assert_eq!(snippets[1]["match"], "pădure");
    assert_eq!(
        snippets[1]["line"].as_u64().unwrap(),
        snippets[0]["line"].as_u64().unwrap() + 1
    );
    fs::write(docs.join("sheet.xlsx"), "changed").unwrap();
    let stale = db.search("preview", "cobalt").unwrap();
    assert_eq!(stale["hits"][0]["stale"], true);
    assert!(stale["hits"][0]["snippets"].is_null());
    drop(db);
    fs::remove_dir_all(base).unwrap();
}
