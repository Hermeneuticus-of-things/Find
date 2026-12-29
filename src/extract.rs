//! Limited readers. Compound formats are parsed in a disposable process.
use serde_json::{json, Value};
use std::io::{Cursor, Read, Write};
type R<T> = Result<T, Box<dyn std::error::Error>>;
const MIB: usize = 1024 * 1024;
pub(crate) fn plain(bytes: &[u8]) -> R<String> {
    let text = if bytes.starts_with(&[255, 254]) || bytes.starts_with(&[254, 255]) {
        if bytes.len() % 2 != 0 {
            return Err("unaligned UTF16".into());
        }
        let words = bytes[2..]
            .chunks_exact(2)
            .map(|p| {
                if bytes[0] == 255 {
                    u16::from_le_bytes([p[0], p[1]])
                } else {
                    u16::from_be_bytes([p[0], p[1]])
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&words)?
    } else {
        std::str::from_utf8(bytes)?
            .trim_start_matches('\u{feff}')
            .to_owned()
    };
    if text.contains('\0') || text.len() > 2 * MIB {
        return Err("binary or oversized".into());
    }
    Ok(text)
}
pub(crate) fn office(kind: &str) -> bool {
    matches!(kind, "xlsx" | "pptx" | "odt" | "ods" | "odp")
}
fn numbered(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix)
        .and_then(|s| s.strip_suffix(".xml"))
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
}
fn office_text(
    doc: &roxmltree::Document,
    kind: &str,
    table: bool,
    shared: &mut Vec<String>,
    out: &mut String,
) -> R<()> {
    const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
    const DRAW: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
    const XL: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    for n in doc.descendants() {
        if n.ancestors().nth(64).is_some() {
            return Err("office XML depth".into());
        }
        let tag = n.tag_name();
        match kind {
            "xlsx" if tag.namespace() == Some(XL) => {
                if table && tag.name() == "si" {
                    if !n.parent().is_some_and(|p| p.has_tag_name((XL, "sst"))) {
                        return Err("invalid shared string".into());
                    }
                    shared.push(
                        n.descendants()
                            .filter(|e| e.has_tag_name((XL, "t")))
                            .filter_map(|e| e.text())
                            .collect(),
                    );
                }
                if !table && tag.name() == "c" {
                    let value = n
                        .children()
                        .find(|e| e.has_tag_name((XL, "v")))
                        .and_then(|v| v.text())
                        .unwrap_or("");
                    match n.attribute("t") {
                        Some("s") => out.push_str(
                            shared
                                .get(value.parse::<usize>()?)
                                .ok_or("bad string reference")?,
                        ),
                        Some("inlineStr") => {
                            for t in n.descendants().filter(|e| e.has_tag_name((XL, "t"))) {
                                out.push_str(t.text().unwrap_or(""))
                            }
                        }
                        _ => out.push_str(value),
                    }
                    out.push('\n')
                }
            }
            "pptx" if tag.namespace() == Some(DRAW) => match tag.name() {
                "p" | "br" => out.push('\n'),
                "t" => out.push_str(n.text().unwrap_or("")),
                _ => (),
            },
            "odt" | "ods" | "odp" => {
                if n.is_text()
                    && n.ancestors()
                        .any(|e| e.has_tag_name((TEXT, "p")) || e.has_tag_name((TEXT, "h")))
                {
                    out.push_str(n.text().unwrap_or(""))
                }
                if tag.namespace() == Some(TEXT) {
                    match tag.name() {
                        "p" | "h" | "line-break" => out.push('\n'),
                        "s" => out.push(' '),
                        "tab" => out.push('\t'),
                        _ => (),
                    }
                }
            }
            _ => (),
        }
        if out.len() > MIB {
            return Err("office text budget".into());
        }
    }
    Ok(())
}
fn archive(bytes: &[u8], kind: &str) -> R<String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    if zip.len() > 256 {
        return Err("entry count".into());
    }
    let mut total = 0u64;
    let mut result = String::new();
    let mut main = false;
    let mut shared = Vec::new();
    let mut indices: Vec<_> = (0..zip.len()).collect();
    if kind == "xlsx" {
        if let Some(i) = zip.index_for_name("xl/sharedStrings.xml") {
            indices[..=i].rotate_right(1);
        }
    }
    for index in indices {
        let mut f = zip.by_index(index)?;
        if f.encrypted()
            || f.is_symlink()
            || f.enclosed_name().is_none()
            || f.name().contains(['\\', ':', '\0'])
            || f.name().split('/').any(|p| p == "..")
        {
            return Err("unsafe archive entry".into());
        }
        if f.is_dir() {
            continue;
        }
        total = total.checked_add(f.size()).ok_or("size")?;
        if total > 32 * 1024 * 1024 || f.size() > f.compressed_size().saturating_mul(100) {
            return Err("archive budget".into());
        }
        if kind == "zip" {
            if f.name().split('/').all(crate::catalog::safe) && f.name().len() < 512 {
                result.push_str(f.name());
                result.push('\n');
            }
            continue;
        }

        let table = kind == "xlsx" && f.name() == "xl/sharedStrings.xml";
        let selected = match kind {
            "xlsx" => table || numbered(f.name(), "xl/worksheets/sheet"),
            "pptx" => numbered(f.name(), "ppt/slides/slide"),
            "docx" => f.name() == "word/document.xml",
            _ => f.name() == "content.xml",
        };
        if !selected {
            continue;
        }
        if f.size() > 2 * MIB as u64 {
            return Err("invalid part".into());
        }
        main |= !table;
        let mut xml = String::new();
        (&mut f)
            .take((2 * MIB + 1) as u64)
            .read_to_string(&mut xml)?;
        if xml.len() > 2 * MIB {
            return Err("xml limit".into());
        }
        let doc = roxmltree::Document::parse_with_options(
            &xml,
            roxmltree::ParsingOptions {
                allow_dtd: false,
                nodes_limit: 100000,
                ..Default::default()
            },
        )?;
        if office(kind) {
            office_text(&doc, kind, table, &mut shared, &mut result)?;
            continue;
        }
        for el in doc.descendants().filter(|n| n.is_element()) {
            if !matches!(
                el.tag_name().namespace(),
                Some(
                    "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
                        | "http://purl.oclc.org/ooxml/wordprocessingml/main"
                )
            ) {
                continue;
            }
            match el.tag_name().name() {
                "t" => result.push_str(el.text().unwrap_or_default()),
                "tab" => result.push('\t'),
                "p" | "br" | "cr" => result.push('\n'),
                _ => (),
            }
            if result.len() > MIB {
                return Err("extracted text limit".into());
            }
        }
    }
    if kind != "zip" && !main {
        return Err("missing main part".into());
    }
    Ok(result)
}
fn mail(bytes: &[u8]) -> R<String> {
    let msg = mail_parser::MessageParser::default()
        .parse(bytes)
        .ok_or("invalid mail")?;
    if msg.parts.len() > 128 {
        return Err("MIME part limit".into());
    }
    let mut text = String::new();
    for field in [
        msg.subject(),
        msg.date().map(|d| d.to_rfc3339()).as_deref(),
        msg.from().and_then(|a| a.first()).and_then(|a| a.address()),
    ]
    .into_iter()
    .flatten()
    {
        text.push_str(field);
        text.push('\n');
    }
    if let Some(body) = msg.body_text(0) {
        text.push_str(&body)
    }
    Ok(text)
}
fn parse(kind: &str, bytes: &[u8]) -> R<Value> {
    let mut pages = Vec::<String>::new();
    if kind == "pdf" {
        let pdf = lopdf::Document::load_mem(bytes)?;
        if pdf.is_encrypted() {
            return Err("encrypted".into());
        }
        let map = pdf.get_pages();
        if map.is_empty() || map.len() > 64 || pdf.objects.len() > 50000 {
            return Err("pdf limit".into());
        }
        let mut used = 0;
        for num in map.keys() {
            let text = pdf.extract_text(&[*num]).unwrap_or_default();
            used += text.len();
            if used > MIB {
                return Err("pdf text limit".into());
            }
            pages.push(text);
        }
    } else {
        pages.push(match kind {
            k if office(k) || matches!(k, "docx" | "zip") => archive(bytes, k)?,
            "eml" => mail(bytes)?,
            _ => return Err("wrong parser".into()),
        })
    }
    Ok(json!(pages))
}
#[cfg(windows)]
fn memory_guard() -> R<()> {
    use windows_sys::Win32::System::{JobObjects::*, Threading::GetCurrentProcess};
    // This one-shot parser process owns the job for its entire short lifetime.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        info.ProcessMemoryLimit = 192 * MIB;
        if job.is_null()
            || SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                std::mem::size_of_val(&info) as u32,
            ) == 0
            || AssignProcessToJobObject(job, GetCurrentProcess()) == 0
        {
            return Err("parser memory guard unavailable".into());
        }
    }
    Ok(())
}
pub fn worker(kind: &str) -> R<()> {
    #[cfg(windows)]
    memory_guard()?;
    let mut data = vec![];
    std::io::stdin()
        .take((8 * MIB + 1) as u64)
        .read_to_end(&mut data)?;
    if data.len() > 8 * MIB {
        return Err("parser input limit".into());
    }
    let response = parse(kind, &data)?.to_string();
    if response.len() > 2 * MIB {
        return Err("parser output limit".into());
    }
    std::io::stdout().write_all(response.as_bytes())?;
    Ok(())
}
pub(crate) fn pages(kind: &str, bytes: Vec<u8>) -> R<Vec<String>> {
    use std::process::{Command, Stdio};
    let exe = std::env::current_exe()?;
    if exe.file_stem().and_then(|s| s.to_str()) != Some("havis-search-core") {
        return Err("requires Havis executable".into());
    }
    let mut child = Command::new(exe)
        .args(["parse-stdin", kind])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let sender = std::thread::spawn(move || input.write_all(&bytes));
    let out = crate::catalog::wait_limited(child)?;
    sender.join().map_err(|_| "parser input")??;
    Ok(serde_json::from_str(&out)?)
}
