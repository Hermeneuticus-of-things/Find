use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Component, Path},
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
pub struct Catalog(Connection);

pub(crate) fn safe(s: &str) -> bool {
    let s = s.to_lowercase();
    !s.starts_with(['.', '~'])
        && !s.ends_with([' ', '.'])
        && !s.contains([':', '\\'])
        && ![
            "system volume information",
            "$recycle.bin",
            "pagefile.sys",
            "swapfile.sys",
            "hiberfil.sys",
            "appdata",
            "cache",
            "credential",
            "password",
            "secret",
            "token",
            "private_key",
            "api_key",
            "id_rsa",
            "id_ed25519",
            "program files",
            "programdata",
            "windowsapps",
            "node_modules",
            "keychain",
            "wallet",
            "keystore",
            "passwd",
            "cookies",
            "login data",
            "auth.json",
            "access_key",
            "apikey",
            "private-key",
            "id_ecdsa",
            "id_dsa",
            "recovery-code",
            "authenticator",
            "sessionstore",
            "oauth",
            "mnemonic",
        ]
        .iter()
        .any(|x| s.contains(x))
        && !matches!(
            s.as_str(),
            "apps"
                | "applications"
                | "opt"
                | "windows"
                | "usr"
                | "etc"
                | "var"
                | "target"
                | "index"
                | "indexes"
                | "indices"
                | "arke"
                | "anchor"
                | "havis"
                | "kensaku"
                | "anything"
                | "everything"
                | "bin"
                | "lib"
                | "system32"
        )
        && ![
            ".key",
            ".pem",
            ".p12",
            ".pfx",
            ".kdbx",
            ".jks",
            ".ppk",
            ".env",
            ".sqlite",
            ".db",
            ".sqlite3",
            ".part",
            ".partial",
            ".tmp",
            ".crdownload",
            ".download",
            ".bak",
            ".gpg",
            ".asc",
            ".ovpn",
            ".p8",
            ".der",
            ".kdb",
            ".keepass",
            ".sqlite3-shm",
            ".sqlite3-wal",
        ]
        .iter()
        .any(|x| s.ends_with(x))
}
fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0
    }
    #[cfg(not(windows))]
    {
        m.is_symlink()
    }
}
fn identity(f: &fs::File) -> R<Option<String>> {
    #[cfg(windows)]
    {
        let i = winapi_util::file::information(f)?;
        Ok((i.number_of_links() == 1)
            .then(|| format!("{}:{}", i.volume_serial_number(), i.file_index())))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = f.metadata()?;
        Ok((m.nlink() == 1).then(|| format!("{}:{}", m.dev(), m.ino())))
    }
}
fn directory_id(root: &Path) -> R<String> {
    let h = same_file::Handle::from_path(root)?;
    #[cfg(windows)]
    {
        let i = winapi_util::file::information(h.as_file())?;
        Ok(format!(
            "win:{}:{}",
            i.volume_serial_number(),
            i.file_index()
        ))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = h.as_file().metadata()?;
        Ok(format!("unix:{}:{}", m.dev(), m.ino()))
    }
}
fn verify_binding(db: &Connection, root: &Path) -> R<String> {
    let (key, id): (String, String) =
        db.query_row("SELECT folder,catalog FROM binding WHERE slot=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    if directory_id(root)? != key {
        return Err("source identity changed".into());
    }
    Ok(id)
}
fn check_root(root: &Path) -> R<()> {
    for p in root.ancestors() {
        if let Some(Component::Normal(name)) = p.components().next_back() {
            if !safe(name.to_str().ok_or("non UTF8 component")?) || link(&fs::symlink_metadata(p)?)
            {
                return Err("excluded folder".into());
            }
        }
    }
    Ok(())
}
pub(crate) fn scopes(root: &Path) -> R<Vec<std::path::PathBuf>> {
    let Some(raw) = std::env::var_os("FIND_INCLUDE") else {
        return Ok(vec![root.to_path_buf()]);
    };
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    for value in raw.to_str().ok_or("scope encoding")?.split('|') {
        let path = Path::new(value);
        if !path.is_absolute() {
            return Err("absolute scope required".into());
        }
        let folder = validate_source(path)?;
        if !folder.starts_with(root) {
            return Err("invalid scope".into());
        }
        if paths.iter().any(|base| folder.starts_with(base)) {
            continue;
        }
        paths.retain(|p| !p.starts_with(&folder));
        paths.push(folder);
    }
    if paths.is_empty() {
        return Err("no selection".into());
    }
    Ok(paths)
}
pub(crate) fn wait_for_resume(dir: &Path, pause: Option<&Path>) -> R<std::time::Duration> {
    let Some(path) = pause else {
        return Ok(std::time::Duration::ZERO);
    };
    if !path.try_exists()? {
        return Ok(std::time::Duration::ZERO);
    }
    let since = std::time::Instant::now();
    if std::env::var("FIND_INDEX_PROGRESS").as_deref() == Ok("1") {
        println!("{}", json!({"paused":true}));
    }
    while path.try_exists()? {
        if dir.join("STOP").try_exists()? {
            return Err("cancelled".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    if std::env::var("FIND_INDEX_PROGRESS").as_deref() == Ok("1") {
        println!("{}", json!({"state":"resumed"}));
    }
    Ok(since.elapsed())
}

pub fn update(dir: &Path, source: &Path, ocr: bool) -> R<Value> {
    sync_batch(dir, source, ocr, None)
}
pub fn validate_source(source: &Path) -> R<std::path::PathBuf> {
    let input = std::path::absolute(source)?;
    if input
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("no parent components".into());
    }
    local(&input)?;

    check_root(&input)?;
    let root = input.canonicalize()?;
    check_root(&root)?;
    if !root.is_dir() || (root.parent().is_none() && (!cfg!(windows) || !source.is_absolute())) {
        return Err("select a local drive or directory".into());
    }
    Ok(root)
}
fn local(p: &Path) -> R<()> {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        let Some(Component::Prefix(prefix)) = p.components().next() else {
            return Err("local drive required".into());
        };
        let (Prefix::Disk(d) | Prefix::VerbatimDisk(d)) = prefix.kind() else {
            return Err("UNC or device path refused".into());
        };
        let drive = [d as u16, 58, 92, 0];
        // GetDriveTypeW reads the terminated drive string for this call only.
        let kind =
            unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(drive.as_ptr()) };
        if !matches!(kind, 2 | 3) {
            return Err("local disk required".into());
        }
    }
    let _ = p;
    Ok(())
}
pub(crate) fn storage(dir: &Path) -> R<()> {
    let abs = std::path::absolute(dir)?;
    local(&abs)?;
    for part in abs
        .join("catalog.sqlite3")
        .ancestors()
        .filter(|p| p.file_name().is_some())
    {
        match fs::symlink_metadata(part) {
            Ok(m) if link(&m) => return Err("storage link rejected".into()),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => (),
        }
    }
    Ok(())
}
pub(crate) fn sync_batch(
    dir: &Path,
    source: &Path,
    ocr: bool,
    dirty: Option<&std::collections::BTreeSet<std::path::PathBuf>>,
) -> R<Value> {
    apply(dir, source, ocr, dirty, None)
}
pub(crate) fn apply(
    dir: &Path,
    source: &Path,
    ocr: bool,
    requested: Option<&std::collections::BTreeSet<std::path::PathBuf>>,
    feed: Option<&dyn crate::journal::Feed>,
) -> R<Value> {
    apply_limited(dir, source, ocr, requested, feed, None, &mut |_| Ok(()))
}
pub fn batch(dir: &Path, source: &Path, ocr: bool, limit: usize) -> R<Value> {
    if !(1..=10000).contains(&limit) {
        return Err("batch size 1..10000".into());
    }
    apply_limited(dir, source, ocr, None, None, Some(limit), &mut |_| Ok(()))
}
pub(crate) fn apply_limited(
    dir: &Path,
    source: &Path,
    ocr: bool,
    requested: Option<&std::collections::BTreeSet<std::path::PathBuf>>,
    feed: Option<&dyn crate::journal::Feed>,
    limit: Option<usize>,
    guard: &mut dyn FnMut(bool) -> R<()>,
) -> R<Value> {
    let root = validate_source(source)?;
    let key = directory_id(&root)?;
    let names_only = match std::env::var_os("HAVIS_NAMES_ONLY") {
        None => false,
        Some(v) if v == "1" => true,
        _ => return Err("expected HAVIS_NAMES_ONLY=1 or unset".into()),
    };
    if names_only && ocr {
        return Err("OCR disabled for names-only".into());
    }
    let ocr_profile = if ocr {
        std::env::var("FIND_OCR").unwrap_or_else(|_| "auto".into())
    } else {
        "off".into()
    };
    if !matches!(
        ocr_profile.as_str(),
        "auto" | "off" | "multi6" | "tess-ron" | "tess-eng"
    ) && (!ocr_profile.starts_with("win-")
        || ocr_profile.len() > 40
        || !ocr_profile
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == 45))
    {
        return Err("invalid OCR profile".into());
    }
    let list = |var: &str| {
        std::env::var(var)
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect::<HashSet<_>>()
    };
    let skip_dirs = list("FIND_SKIP_DIRS");
    let skip_ext = list("FIND_SKIP_EXT");
    let name_dirs = list("FIND_NAME_DIRS");
    let max_mb = std::env::var("FIND_MAX_MB")
        .unwrap_or_else(|_| "8".into())
        .parse::<u64>()?
        .clamp(1, 8);
    let pages = std::env::var("FIND_OCR_PAGES")
        .unwrap_or_else(|_| "4".into())
        .parse::<usize>()?
        .min(4);
    let pictures = std::env::var("FIND_OCR_IMAGES").as_deref() != Ok("0");
    let directory_matches = |p: &Path, items: &HashSet<String>| {
        !items.is_empty()
            && p.strip_prefix(&root).ok().is_some_and(|rel| {
                rel.components()
                    .any(|c| items.contains(&c.as_os_str().to_string_lossy().to_lowercase()))
            })
    };
    let hash = !names_only && std::env::var("HAVIS_HASH").as_deref() == Ok("1");
    storage(dir)?;
    let volume = cfg!(windows) && root.parent().is_none();
    let protected_store = |p: &Path| {
        volume
            && p.components().any(
                |c| matches!(c,Component::Normal(n) if n.eq_ignore_ascii_case(".havis-search")),
            )
    };
    if std::path::absolute(dir)?.starts_with(&root) && !protected_store(dir) {
        return Err("nested store".into());
    }
    fs::create_dir_all(dir)?;
    let mut start = std::time::Instant::now();
    let model = if names_only {
        None
    } else {
        crate::model::Model::configured()?
    };
    let store = dir.canonicalize()?;
    if root.starts_with(&store) || (store.starts_with(&root) && !protected_store(&store)) {
        return Err("storage and input must be separate".into());
    }
    // A volume pass publishes checkpoints. Keep one writer across transaction boundaries.
    let _volume_lock = if volume {
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(store.join("volume.lock"))?;
        lock.try_lock()?;
        Some(lock)
    } else {
        None
    };
    let mut db = Connection::open(store.join("catalog.sqlite3"))?;
    if volume {
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
    }
    db.execute_batch("PRAGMA recursive_triggers=ON;")?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS source(root TEXT PRIMARY KEY);
 CREATE TABLE IF NOT EXISTS details(id TEXT PRIMARY KEY,stamp TEXT NOT NULL,bytes INTEGER,modified INTEGER,digest TEXT);
 CREATE INDEX IF NOT EXISTS digest_idx ON details(digest) WHERE digest IS NOT NULL;
 CREATE TABLE IF NOT EXISTS bookmarks(name TEXT PRIMARY KEY,query TEXT);
 CREATE TABLE IF NOT EXISTS files(id TEXT PRIMARY KEY,path TEXT,folded TEXT,tag TEXT,stamp TEXT,body TEXT);
 CREATE INDEX IF NOT EXISTS tags ON files(tag);
 CREATE INDEX IF NOT EXISTS name_listing ON files(path,folded,id,tag);
 CREATE TABLE IF NOT EXISTS failures(id TEXT UNIQUE,ocr INTEGER NOT NULL);
 CREATE TRIGGER IF NOT EXISTS clear_failure AFTER DELETE ON files BEGIN DELETE FROM failures WHERE id=old.id; END;
 CREATE TEMP TABLE seen(id TEXT PRIMARY KEY);")?;
    if tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 0 {
        tx.execute_batch("CREATE VIRTUAL TABLE grams USING fts5(folded,body,content='files',content_rowid='rowid',tokenize='trigram case_sensitive 1');
 INSERT INTO grams(grams) VALUES('rebuild');
 CREATE TRIGGER add_file AFTER INSERT ON files BEGIN INSERT INTO grams(rowid,folded,body) VALUES(new.rowid,new.folded,new.body); END;
 CREATE TRIGGER drop_file AFTER DELETE ON files BEGIN INSERT INTO grams(grams,rowid,folded,body) VALUES('delete',old.rowid,old.folded,old.body); END;
 CREATE TRIGGER edit_file AFTER UPDATE ON files BEGIN
 INSERT INTO grams(grams,rowid,folded,body) VALUES('delete',old.rowid,old.folded,old.body);
 INSERT INTO grams(rowid,folded,body) VALUES(new.rowid,new.folded,new.body); END;
 PRAGMA user_version=1;")?;
    }
    if tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 1 {
        tx.execute_batch("ALTER TABLE files ADD COLUMN embedding BLOB NOT NULL DEFAULT X''; PRAGMA user_version=2;")?;
    }
    tx.execute_batch("CREATE INDEX IF NOT EXISTS by_path ON files(path);CREATE TEMP TABLE affected(id TEXT PRIMARY KEY);")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS binding(slot INTEGER PRIMARY KEY CHECK(slot=1),folder TEXT NOT NULL,catalog TEXT NOT NULL)")?;
    if tx.query_row("SELECT count(*) FROM source", [], |r| r.get::<_, u64>(0))? == 0 {
        tx.execute(
            "INSERT INTO binding VALUES(1,?,lower(hex(randomblob(16))))",
            [&key],
        )?;
    }
    if verify_binding(&tx, &root).is_err() {
        return Err("unbound or replaced source, use separate storage".into());
    }
    tx.execute_batch("CREATE TABLE IF NOT EXISTS policy(slot INTEGER PRIMARY KEY CHECK(slot=1),names_only INTEGER NOT NULL)")?;
    tx.execute("INSERT OR IGNORE INTO policy SELECT 1,CASE WHEN EXISTS(SELECT 1 FROM source) THEN 0 ELSE ? END",[names_only])?;
    if tx.query_row("SELECT names_only FROM policy WHERE slot=1", [], |r| {
        r.get::<_, bool>(0)
    })? != names_only
    {
        return Err("catalog policy differs, use separate storage".into());
    }
    let label = root.to_str().ok_or("non UTF8 root")?;
    tx.execute(
        "INSERT INTO source SELECT ? WHERE NOT EXISTS (SELECT 1 FROM source)",
        [label],
    )?;
    if tx.query_row("SELECT root FROM source", [], |r| r.get::<_, String>(0))? != label {
        return Err("different source, select separate storage".into());
    }
    let modes = std::env::var("FIND_MODES").unwrap_or_default();
    let plan = crate::journal::plan(
        &tx,
        &root,
        feed,
        &format!(
            "v4-{ocr_profile}-{hash}-{}-{modes}",
            model.map_or(0, |m| m.dim)
        ),
    )?;
    let dirty = requested.or(plan.paths.as_ref());
    let full = requested.is_none() && plan.full;
    let mut reembedded = 0;
    let width = model.map_or(0, |m| m.dim);
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS encoder(slot INTEGER PRIMARY KEY,dim INTEGER NOT NULL)",
    )?;
    let old_width = tx
        .query_row("SELECT dim FROM encoder WHERE slot=1", [], |row| {
            row.get::<_, usize>(0)
        })
        .optional()?;
    if limit.is_some() && old_width.is_some_and(|n| n != width) {
        return Err("use full index to change encoder".into());
    }
    if !full && old_width != Some(width) {
        return Err("encoder changed, full index required".into());
    }
    tx.execute("INSERT OR REPLACE INTO encoder VALUES(1,?)", [width])?;
    let mut failed = 0;
    let (mut changed, mut reused, mut renamed, mut recognized) = (0, 0, 0, 0);
    let allowed = scopes(&root)?;

    let mut rules = Vec::new();
    if !modes.is_empty() {
        let values: Vec<_> = modes.split('|').collect();
        if values.len() != allowed.len() {
            return Err("ambiguous source policy".into());
        }
        for (folder, mode) in allowed.iter().zip(values) {
            if !matches!(mode, "inherit" | "names" | "text") {
                return Err("invalid source policy".into());
            }
            rules.push((folder.clone(), mode));
        }
    }
    let pause = std::env::var_os("FIND_PAUSE_FILE").map(std::path::PathBuf::from);
    let delay = match std::env::var("FIND_POWER").as_deref() {
        Ok("eco") => 16,
        Ok("balanced") => 3,
        _ => 0,
    };
    let mut steps = 0usize;
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    if let Some(changes) = dirty {
        for p in changes {
            if !allowed.iter().any(|base| p.starts_with(base)) {
                continue;
            }
            let rel = p.strip_prefix(&root)?;
            if rel.as_os_str().is_empty() {
                return Err("root changed".into());
            }
            if !rel
                .components()
                .all(|c| matches!(c,Component::Normal(n) if n.to_str().is_some_and(safe)))
            {
                continue;
            }
            if !full && roots.iter().any(|base| p.starts_with(base)) {
                continue;
            }
            let name = rel.to_str().ok_or("invalid name")?.replace('\\', "/");
            if !full {
                tx.execute("INSERT OR IGNORE INTO affected SELECT id FROM files WHERE path=?1 OR (path>=?1||'/' AND path<?1||'0')",[name])?;
            }
            if p.try_exists()? {
                check_root(p)?;
                roots.push(p.clone());
            }
        }
    } else {
        roots = allowed;
    }
    let mut skipped = 0usize;
    macro_rules! accessible {
        ($op:expr) => {
            match $op {
                Ok(v) => v,
                Err(e)
                    if volume
                        && (matches!(
                            e.kind(),
                            std::io::ErrorKind::NotFound
                                | std::io::ErrorKind::PermissionDenied
                                | std::io::ErrorKind::WouldBlock
                        ) || matches!(e.raw_os_error(), Some(32 | 33 | 206 | 362 | 1920))) =>
                {
                    skipped += 1;
                    continue;
                }
                Err(e) => return Err(e.into()),
            }
        };
    }
    let progressive = volume && full && feed.is_none() && limit.is_none();
    let mut published = 0usize;
    let mut checkpoint = std::time::Instant::now();
    let report = std::env::var("FIND_INDEX_PROGRESS").as_deref() == Ok("1");
    let mut tick = std::time::Instant::now();
    let mut visited = 0usize;
    let mut text_files = 0usize;
    let mut extracted = 0usize;
    let mut attempts = 0usize;
    let mut nonempty = 0usize;
    let mut processed = 0usize;
    let mut paused = false;
    if report && full {
        println!(
            "{}",
            json!({"state":"progress","full":true,"visited":0,"elapsed_ms":start.elapsed().as_millis()})
        );
    }
    'scan: for subtree in roots {
        for entry in walkdir::WalkDir::new(subtree)
            .follow_root_links(false)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                e.depth() == 0
                    || (!e.file_type().is_dir() || !directory_matches(e.path(), &skip_dirs))
                        && e.file_name().to_str().is_some_and(safe)
                        && e.metadata().map_or(true, |m| !link(&m))
            })
        {
            if steps % 32 == 0 {
                start += wait_for_resume(dir, pause.as_deref())?;
                if delay > 0 && steps > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(delay));
                }
            }
            steps += 1;
            if report && tick.elapsed().as_secs() >= 1 {
                println!(
                    "{}",
                    json!({"state":"progress","full":full,"visited":visited,"changed":changed,"reused":reused,"extracted":extracted,"text_files":text_files,"attempts":attempts,"ocr":recognized,"nonempty":nonempty,"failed":failed,"skipped":skipped,"elapsed_ms":start.elapsed().as_millis()})
                );
                tick = std::time::Instant::now();
            }
            if limit.is_some()
                && (dir.join("STOP").try_exists()?
                    || (processed > 0 && start.elapsed().as_secs() >= 30)
                    || processed >= limit.unwrap())
            {
                paused = true;
                break 'scan;
            }
            if progressive
                && processed > published
                && (processed - published >= 4096 || checkpoint.elapsed().as_secs() >= 2)
            {
                guard(true)?;
                verify_binding(&tx, &root)?;
                // TEMP seen survives commit. Only prune absent rows at the end of a complete walk.
                tx.execute_batch("CREATE TABLE IF NOT EXISTS revision(slot INTEGER PRIMARY KEY, generation INTEGER); INSERT INTO revision VALUES(1,1) ON CONFLICT(slot) DO UPDATE SET generation=generation+1; COMMIT; BEGIN IMMEDIATE;")?;
                published = processed;
                checkpoint = std::time::Instant::now();
            }
            if dir.join("STOP").try_exists()? || (!progressive && start.elapsed().as_secs() > 1800)
            {
                return Err("scan stopped; transaction rolled back".into());
            }
            guard(false)?;
            let e = match entry {
                Ok(e) => e,
                Err(e)
                    if volume
                        && e.depth() > 0
                        && e.io_error().is_some_and(|io| {
                            matches!(
                                io.kind(),
                                std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied
                            )
                        }) =>
                {
                    skipped += 1;
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            if link(&accessible!(fs::symlink_metadata(e.path()))) {
                continue;
            }
            if plan.mode == "walk-checkpoint" && e.file_type().is_dir() {
                let frn = feed.ok_or("missing volume")?.directory(e.path())?;
                let rel = e.path().strip_prefix(&root)?.to_str().ok_or("UTF8")?;
                tx.execute(
                    "INSERT INTO ntfs_dirs VALUES(?,?)",
                    params![frn.to_string(), rel],
                )?;
            }
            if !e.file_type().is_file() {
                continue;
            }
            let p = e.path();
            if !accessible!(p.canonicalize()).starts_with(&root) {
                return Err("root escape".into());
            }
            if directory_matches(p.parent().unwrap_or(&root), &skip_dirs)
                || skip_ext.contains(
                    &p.extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase(),
                )
            {
                continue;
            }
            let mut file = accessible!(fs::File::open(p));
            if link(&file.metadata()?) {
                return Err("link rejected".into());
            }
            let Some(id) = identity(&file)? else { continue };
            let meta = file.metadata()?;
            let path = p
                .strip_prefix(&root)?
                .to_str()
                .ok_or("non UTF8")?
                .replace('\\', "/");
            let ext = p
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_lowercase();
            let image = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp");
            let mode = if rules.is_empty() {
                "inherit"
            } else {
                rules
                    .iter()
                    .find(|(base, _)| p.starts_with(base))
                    .ok_or("file outside source policy")?
                    .1
            };
            let ocr = ocr && mode == "inherit";
            let pictures = pictures && ocr;
            let metadata_only = names_only
                || mode == "names"
                || directory_matches(p.parent().unwrap_or(&root), &name_dirs)
                || meta.len() > max_mb * 1048576;
            let profile = if ext == "pdf" {
                if ocr {
                    format!("{ocr_profile}-{pages}")
                } else {
                    "off-0".to_owned()
                }
            } else if image && pictures {
                ocr_profile.clone()
            } else {
                "false".to_owned()
            };
            let version = if metadata_only {
                "names1"
            } else if ext == "rs" {
                "rust1"
            } else if crate::extract::office(&ext) {
                "office1"
            } else {
                "v3"
            };
            let stamp = format!(
                "{version}:{}:{}:{ext}:{:?}:{}",
                model.map_or(0, |m| m.dim),
                meta.len(),
                meta.modified()?,
                profile
            );
            tx.execute("INSERT INTO seen VALUES(?)", [&id])?;
            visited += 1;
            let old = tx
                .query_row("SELECT stamp,path FROM files WHERE id=?", [&id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })
                .optional()?;
            let modified =
                crate::metadata::update(&tx, &id, &mut file, &meta, hash && !metadata_only, !full)?;
            if modified || old.as_ref().is_none_or(|(s, n)| s != &stamp || n != &path) {
                processed += 1
            }
            if let Some((prev, name)) = old {
                if name != path {
                    renamed += 1;
                }
                if full
                    && prev.split_once(':').is_some_and(|(v, _)| v == version)
                    && prev != stamp
                    && prev.splitn(3, ':').nth(2) == stamp.splitn(3, ':').nth(2)
                {
                    let body = tx.query_row("SELECT body FROM files WHERE id=?", [&id], |r| {
                        r.get::<_, String>(0)
                    })?;
                    let embedding = model.map(|m| m.encode(&body)).unwrap_or_default();
                    tx.execute(
                        "UPDATE files SET path=?,folded=?,stamp=?,embedding=? WHERE id=?",
                        params![path, path.to_lowercase(), stamp, embedding, id],
                    )?;
                    reembedded += 1;
                    reused += 1;
                    continue;
                }
                if prev == stamp
                    && (full
                        || name != path
                        || (image
                            && !tx.query_row(
                                "SELECT EXISTS(SELECT 1 FROM failures WHERE id=?)",
                                [&id],
                                |r| r.get::<_, bool>(0),
                            )?))
                {
                    if name != path {
                        tx.execute(
                            "UPDATE files SET path=?,folded=? WHERE id=?",
                            params![path, path.to_lowercase(), id],
                        )?;
                    }
                    reused += 1;
                    continue;
                }
            }
            let before_failed = failed;
            let mut body = String::new();
            if !metadata_only {
                if matches!(ext.as_str(), "txt" | "md" | "rst" | "csv" | "rs")
                    && meta.len() <= 2_097_152
                {
                    let mut data = Vec::new();
                    (&mut file).take(2097153).read_to_end(&mut data)?;
                    extracted += 1;
                    match crate::extract::plain(&data) {
                        Ok(text) => body = text,
                        Err(_) => failed += 1,
                    }
                } else if (crate::extract::office(&ext)
                    || matches!(ext.as_str(), "pdf" | "docx" | "zip" | "eml"))
                    && meta.len() <= 8388608
                {
                    let mut data = Vec::new();
                    (&mut file).take(8388609).read_to_end(&mut data)?;
                    extracted += 1;
                    match crate::extract::pages(&ext, data) {
                        Ok(mut parts) => {
                            #[cfg(windows)]
                            if ocr && ext == "pdf" {
                                let mut count = 0;
                                for (i, page) in parts.iter_mut().enumerate() {
                                    if page.trim().is_empty() && count < pages {
                                        count += 1;
                                        attempts += 1;
                                        match recognize(p, Some(i + 1)) {
                                            Ok(t) => {
                                                nonempty += usize::from(!t.trim().is_empty());
                                                *page = t;
                                                recognized += 1
                                            }
                                            Err(_) => failed += 1,
                                        }
                                    }
                                }
                            }
                            if parts.iter().map(|p| p.len() + 1).sum::<usize>() <= 2097152 {
                                body = parts.join("\n")
                            } else {
                                failed += 1
                            }
                        }
                        Err(_) => failed += 1,
                    }
                } else if image && pictures && ocr && meta.len() <= 8388608 {
                    extracted += 1;
                    attempts += 1;
                    match recognize(p, None) {
                        Ok(t) => {
                            nonempty += usize::from(!t.trim().is_empty());
                            body = t;
                            recognized += 1
                        }
                        Err(_) => failed += 1,
                    }
                }
            }
            if meta.len() != file.metadata()?.len()
                || meta.modified()? != file.metadata()?.modified()?
                || identity(&accessible!(fs::File::open(p)))?.as_ref() != Some(&id)
            {
                if volume {
                    skipped += 1;
                    continue;
                }
                return Err("source changed during read".into());
            }
            tx.execute(
                "INSERT OR REPLACE INTO files VALUES(?,?,?,?,?,?,?)",
                params![
                    id,
                    path,
                    path.to_lowercase(),
                    ext,
                    stamp,
                    body,
                    model.as_ref().map(|m| m.encode(&body)).unwrap_or_default()
                ],
            )?;
            text_files += usize::from(!body.trim().is_empty());
            if failed > before_failed {
                tx.execute(
                    "INSERT OR REPLACE INTO failures VALUES(?,?)",
                    params![id, ocr],
                )?;
            }
            changed += 1;
        }
    }
    if paused {
        tx.execute_batch("CREATE TABLE IF NOT EXISTS revision(slot INTEGER PRIMARY KEY, generation INTEGER); INSERT INTO revision VALUES(1,1) ON CONFLICT(slot) DO UPDATE SET generation=generation+1;")?;
        guard(true)?;
        verify_binding(&tx, &root)?;
        tx.commit()?;
        return Ok(
            json!({"backend":"walk","paused":true,"processed":processed,"changed":changed,"reused":reused,"failed":failed,"elapsed_ms":start.elapsed().as_millis()}),
        );
    }
    let removed=tx.execute(if !full{"DELETE FROM files WHERE id IN (SELECT id FROM affected) AND id NOT IN (SELECT id FROM seen)"}else{"DELETE FROM files WHERE id NOT IN (SELECT id FROM seen)"},
        [],
    )?;
    if dir.join("STOP").try_exists()? {
        return Err("cancelled".into());
    }
    tx.execute(
        if full{"DELETE FROM details WHERE id NOT IN (SELECT id FROM files)"}else{"DELETE FROM details WHERE id IN (SELECT id FROM affected) AND id NOT IN (SELECT id FROM files)"},
        [],
    )?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS revision(slot INTEGER PRIMARY KEY, generation INTEGER); INSERT INTO revision VALUES(1,1) ON CONFLICT(slot) DO UPDATE SET generation=generation+1;")?;
    guard(true)?;
    verify_binding(&tx, &root)?;
    let indexed: Option<i64> = if full {
        Some(tx.query_row("SELECT COUNT(*) FROM files", [], |row| row.get(0))?)
    } else {
        None
    };
    let outstanding: i64 = tx.query_row("SELECT COUNT(*) FROM failures", [], |row| row.get(0))?;
    tx.commit()?;
    Ok(
        json!({"paused":false,"indexed":indexed,"outstanding":outstanding,"visited":visited,"attempts":attempts,"nonempty":nonempty,"extracted":extracted,"text_files":text_files,"skipped":skipped,"elapsed_ms":start.elapsed().as_millis(),"processed":processed,"backend":if requested.is_some(){"watch"}else{plan.mode},"full":full,"reembedded":reembedded,"failed":failed,"changed":changed,"reused":reused,"renamed":renamed,"removed":removed,"ocr":recognized}),
    )
}

pub(crate) fn readable(root: &Path, hit: &Value) -> R<bool> {
    let rel = Path::new(hit["path"].as_str().ok_or("no path")?);
    if !rel
        .components()
        .all(|c| matches!(c,Component::Normal(n) if n.to_str().is_some_and(safe)))
    {
        return Ok(false);
    }
    let p = root.join(rel);
    check_root(&p)?;
    if !p.canonicalize()?.starts_with(root) {
        return Ok(false);
    }
    let file = fs::File::open(&p)?;
    Ok(identity(&file)?.is_some_and(|id| hit["id"] == id))
}
fn limited_output(cmd: &mut std::process::Command) -> R<String> {
    use std::process::Stdio;
    wait_limited(
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?,
    )
}
pub(crate) fn wait_limited(mut child: std::process::Child) -> R<String> {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let stdout = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout
            .take(2_097_153)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let t = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let data = reader.join().map_err(|_| "ocr reader failed")??;
            if !status.success() || data.len() > 2_097_152 {
                return Err("OCR failed or exceeded output limit".into());
            }
            return Ok(String::from_utf8(data)?);
        }
        if t.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("OCR deadline".into());
        }
        thread::sleep(Duration::from_millis(40));
    }
}

fn recognize(path: &Path, page: Option<usize>) -> R<String> {
    if std::env::var("FIND_OCR_UNAVAILABLE").as_deref() == Ok("1") {
        return Err("OCR resources unavailable".into());
    }
    #[cfg(windows)]
    if page.is_none() {
        if let Ok(profile) = std::env::var("FIND_OCR") {
            if profile == "multi6" {
                return limited_output(
                    std::process::Command::new(
                        std::env::current_exe()?.with_file_name("FindOcr.exe"),
                    )
                    .arg(path),
                );
            }
            if matches!(profile.as_str(), "tess-ron" | "tess-eng") {
                let dir = Path::new(r"C:\Program Files\Tesseract-OCR");
                return limited_output(
                    std::process::Command::new(dir.join("tesseract.exe"))
                        .current_dir(dir)
                        .env_remove("TESSDATA_PREFIX")
                        .env("OMP_THREAD_LIMIT", "1")
                        .arg(path)
                        .args(["stdout", "-l", &profile[5..], "--tessdata-dir"])
                        .arg(dir.join("tessdata")),
                );
            }
        }
    }
    #[cfg(windows)]
    return limited_output(
        std::process::Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("ocr.ps1"),
            ])
            .env(
                "FIND_OCR_BRIDGE",
                std::env::current_exe()?.with_file_name("FindOcr.exe"),
            )
            .env("HAVIS_IMAGE", path)
            .env(
                "HAVIS_PDF_PAGE",
                page.map(|p| p.to_string()).unwrap_or_default(),
            ),
    );
    #[cfg(unix)]
    return limited_output(
        std::process::Command::new("tesseract")
            .arg(path)
            .arg("stdout"),
    );
}
fn words(s: &str) -> HashSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 2)
        .take(4096)
        .map(str::to_lowercase)
        .collect()
}
pub fn retry(dir: &Path, source: &Path, ocr: bool) -> R<Value> {
    let db = Catalog::open(dir)?;
    let root = validate_source(source)?;
    db.catalog_id()?;
    let label: String =
        db.0.query_row("SELECT root FROM source", [], |r| r.get(0))?;
    if root != Path::new(&label) {
        return Err("wrong source".into());
    }
    let mut stmt=db.0.prepare("SELECT f.id,f.path FROM failures e JOIN files f ON f.id=e.id WHERE e.ocr=? ORDER BY e.rowid LIMIT 16")?;
    let mut paths = std::collections::BTreeSet::new();
    for row in stmt.query_map([ocr], |r| {
        Ok(json!({"id":r.get::<_,String>(0)?,"path":r.get::<_,String>(1)?}))
    })? {
        let hit = row?;
        if !readable(&root, &hit)? {
            return Err("source changed, reconcile first".into());
        }
        paths.insert(root.join(hit["path"].as_str().unwrap()));
    }
    drop(stmt);
    drop(db);
    if paths.is_empty() {
        return Ok(json!({"backend":"retry","processed":0,"failed":0,"changed":0}));
    }
    let mut stats = sync_batch(dir, &root, ocr, Some(&paths))?;
    stats["backend"] = json!("retry");
    Ok(stats)
}

fn snippets(body: &str, q: &str) -> Value {
    let mut matches = Vec::new();
    for (at, _) in body.match_indices(q).take(3) {
        let left = &body[..at];
        let start = left.char_indices().rev().nth(63).map_or(0, |(i, _)| i);
        let right = &body[at + q.len()..];
        let end = right.char_indices().nth(64).map_or(right.len(), |(i, _)| i);
        matches.push(json!({"before":&left[start..],"match":q,"after":&right[..end],"line":left.bytes().filter(|b|*b==b'\n').count()+1}));
    }
    json!(matches)
}
impl Catalog {
    pub fn catalog_id(&self) -> R<String> {
        let label: String = self
            .0
            .query_row("SELECT root FROM source", [], |r| r.get(0))?;
        verify_binding(&self.0, &validate_source(Path::new(&label))?)
    }
    pub fn generation(&self) -> R<u64> {
        Ok(self
            .0
            .query_row("SELECT generation FROM revision WHERE slot=1", [], |r| {
                r.get(0)
            })?)
    }
    pub fn open(dir: &Path) -> R<Self> {
        storage(dir)?;
        let connection = Connection::open_with_flags(
            dir.join("catalog.sqlite3"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        connection.pragma_update(None, "cache_size", -8192)?;
        Ok(Self(connection))
    }
    pub fn search(&self, mode: &str, q: &str) -> R<Value> {
        let start = std::time::Instant::now();
        let result = self.execute(mode, q);
        if std::env::var("HAVIS_METRICS").as_deref() == Ok("1") {
            eprintln!(
                "{}",
                json!({"event":"search","ok":result.is_ok(),"us":start.elapsed().as_micros(),"returned":result.as_ref().ok().and_then(|v|v["hits"].as_array()).map(Vec::len)})
            )
        }
        result
    }
    fn execute(&self, mode: &str, q: &str) -> R<Value> {
        if q.contains(char::from(0)) || q.trim().is_empty() || q.len() > 512 {
            return Err("invalid query".into());
        }
        let label: String = self
            .0
            .query_row("SELECT root FROM source", [], |r| r.get(0))?;
        let root = validate_source(Path::new(&label))?;
        verify_binding(&self.0, &root)?;
        if mode == "auto" {
            // Treat input as literal words. Bind every term, including DSL-looking input.
            let words: Vec<_> = q.split_whitespace().collect();
            if words.len() > 1 && words.len() <= 16 {
                let predicate = (1..=words.len())
                    .map(|i| format!("(instr(folded,?{}) OR instr(body,?{}))", 2 * i - 1, 2 * i))
                    .collect::<Vec<_>>()
                    .join(" AND ");
                let sql = format!(
                    "SELECT id,path,tag FROM files WHERE {predicate} ORDER BY path LIMIT 50"
                );
                let mut stmt = self.0.prepare_cached(&sql)?;
                let args = words.iter().flat_map(|w| [w.to_lowercase(), w.to_string()]);
                let mut rows = stmt.query(rusqlite::params_from_iter(args))?;
                let mut hits = Vec::new();
                while let Some(row) = rows.next()? {
                    let hit = json!({"id":row.get::<_,String>(0)?,"path":row.get::<_,String>(1)?,"tag":row.get::<_,String>(2)?,"score":1.0});
                    if readable(&root, &hit).unwrap_or(false) {
                        hits.push(hit)
                    }
                }
                return Ok(json!({"version":1,"dataset":"local","hits":hits}));
            }

            let mut result = self.execute("names", q)?;
            let hits = result["hits"].as_array_mut().unwrap();
            if hits.len() < 50 {
                let content = self.execute("content", q)?;
                for h in content["hits"].as_array().unwrap() {
                    if !hits.iter().any(|other| other["id"] == h["id"]) {
                        hits.push(h.clone())
                    }
                    if hits.len() == 50 {
                        break;
                    }
                }
            }
            return Ok(result);
        }
        if mode == "preview" {
            let mut result = self.execute("content", q)?;
            let mut stmt = self
                .0
                .prepare("SELECT body,stamp FROM files WHERE id=? AND path=?")?;
            let hits = result["hits"].as_array_mut().unwrap();
            hits.truncate(10);
            for hit in hits {
                let (body, stamp): (String, String) = stmt
                    .query_row(params![hit["id"].as_str(), hit["path"].as_str()], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })?;
                if !readable(&root, hit)? {
                    return Err("unavailable".into());
                }
                let m = fs::metadata(root.join(hit["path"].as_str().unwrap()))?;
                let signature = format!(
                    ":{}:{}:{:?}:",
                    m.len(),
                    hit["tag"].as_str().unwrap(),
                    m.modified()?
                );
                if stamp.contains(&signature) {
                    hit["snippets"] = snippets(&body, q)
                } else {
                    hit["stale"] = json!(true)
                }
            }
            verify_binding(&self.0, &root)?;
            return Ok(result);
        }
        if mode == "query" {
            return crate::query::run(&self.0, &root, q);
        }
        let clause = match mode {
            "names" => "instr(folded,:lower)",
            "content" => "instr(body,:raw)",
            "metadata" => "tag=:lower",
            "all" => "instr(folded,:lower) OR instr(body,:raw) OR tag=:lower",
            "semantic" | "related" => "body<>''",
            "hybrid" | "fuzzy" => "1",
            _ => return Err("unknown mode".into()),
        };
        let sem = mode == "related";
        let query_vec = if matches!(mode, "semantic" | "hybrid") {
            let selected = crate::model::Model::configured()?;
            if let Some(model) = selected {
                let stored = self
                    .0
                    .query_row("SELECT dim FROM encoder WHERE slot=1", [], |r| {
                        r.get::<_, usize>(0)
                    })
                    .optional()?;
                if stored != Some(model.dim) {
                    if mode == "semantic" {
                        return Err("model mismatch, reindex first".into());
                    }
                    None
                } else {
                    Some(model.encode(q))
                }
            } else {
                None
            }
        } else {
            None
        };
        if mode == "semantic" && query_vec.is_none() {
            return Err("set HAVIS_MODEL and reindex first".into());
        }
        let fields = if sem { "body" } else { "''" };
        let limit = if sem || matches!(mode, "fuzzy" | "hybrid" | "semantic") {
            ""
        } else {
            "LIMIT 50"
        };
        let filter = match mode {
            "names" if q.chars().count() >= 3 => Some(("folded", q.to_lowercase())),
            "content" if q.chars().count() >= 3 => Some(("body", q.to_string())),
            _ => None,
        };
        let extra = if filter.is_some() {
            " AND rowid IN (SELECT rowid FROM grams WHERE grams MATCH :pattern)"
        } else {
            ""
        };
        let vector_fields = if matches!(mode, "semantic" | "hybrid") {
            "embedding,instr(body,:raw)"
        } else {
            "X'',0"
        };
        let sql = format!(
            "SELECT id,path,tag,{fields},{vector_fields} FROM files WHERE ({clause}) {extra} ORDER BY path {limit}"
        );
        let mut stmt = self.0.prepare_cached(&sql)?;
        if let Some((field, text)) = filter {
            let position = stmt.parameter_index(":pattern")?.unwrap();
            stmt.raw_bind_parameter(
                position,
                format!("{field}: \"{}\"", text.replace('"', "\"\"")),
            )?;
        }
        for (name, val) in [(":lower", q.to_lowercase()), (":raw", q.to_string())] {
            if let Some(n) = stmt.parameter_index(name)? {
                stmt.raw_bind_parameter(n, val)?
            }
        }
        let mut rows = stmt.raw_query();
        let mut docs = Vec::new();
        let mut hits = Vec::new();
        let lower = q.to_lowercase();
        let mut budget = 0usize;
        let started = std::time::Instant::now();
        let query = words(q);
        let mut context = std::collections::HashMap::new();
        while let Some(r) = rows.next()? {
            if started.elapsed().as_secs() > 10 {
                return Err("query timeout".into());
            }
            if !sem {
                let path: String = r.get(1)?;
                let folded = path.to_lowercase();
                let score = match mode {
                    "fuzzy" => fuzzy_score(&folded, &lower),
                    "hybrid" | "semantic" => {
                        let bonus = if mode != "hybrid" {
                            0.
                        } else if folded.ends_with(&lower) {
                            6.
                        } else if r.get::<_, i64>(5)? > 0 {
                            5.
                        } else if folded.contains(&lower) {
                            3.
                        } else {
                            0.
                        };
                        bonus
                            + if let Some(v) = &query_vec {
                                crate::model::similarity(v, &r.get::<_, Vec<u8>>(4)?)
                            } else {
                                0.
                            }
                    }
                    _ => 1.,
                };
                if score > 0. {
                    hits.push((score,json!({"id":r.get::<_,String>(0)?,"path":path,"tag":r.get::<_,String>(2)?,"score":score})));
                    if hits.len() >= 100 {
                        hits.sort_by(|a, b| b.0.total_cmp(&a.0));
                        hits.truncate(50);
                    }
                }
                continue;
            }
            let body = r.get::<_, String>(3)?;
            budget += body.len();
            if budget > 4_194_304 || docs.len() > 4096 {
                return Err("related mode corpus limit".into());
            }
            let literal = body.contains(q);
            let terms = words(&body);
            if sem && !terms.is_disjoint(&query) {
                for w in &terms {
                    *context.entry(w.clone()).or_insert(0f64) += 1.;
                }
            }
            docs.push((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                terms,
                literal,
            ));
        }
        let norm = context.values().map(|v| v * v).sum::<f64>().sqrt().max(1.);
        for (id, path, tag, terms, _) in docs {
            let dot = terms.iter().filter_map(|w| context.get(w)).sum::<f64>();
            let score = dot / (norm * (terms.len().max(1) as f64).sqrt())
                + if terms.is_disjoint(&query) { 0. } else { 1. };
            if score > 0. {
                hits.push((score, json!({"id":id,"path":path,"tag":tag,"score":score})))
            }
        }
        hits.sort_by(|a, b| b.0.total_cmp(&a.0));
        Ok(
            json!({"version":1,"dataset":"local","hits":hits.into_iter().filter(|x|readable(&root,&x.1).unwrap_or(false)).take(50).map(|x|x.1).collect::<Vec<_>>()}),
        )
    }
}

// Anything, prash-p, MIT. See LICENSE-Anything.txt and FEATURE_MATRIX.md.
fn allowed_distance(chars: usize) -> u8 {
    match chars {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    }
}
fn fuzzy_score(path: &str, q: &str) -> f64 {
    let len = q.chars().count();
    if len > 80 {
        return 0.;
    }
    let max = allowed_distance(len) as usize;
    path.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count().abs_diff(len) <= max)
        .map(|w| strsim::levenshtein(w, q))
        .filter(|d| *d <= max)
        .min()
        .map_or(0., |d| 1. / (1. + d as f64))
}

pub fn recover(dir: &Path) -> R<Value> {
    storage(dir)?;
    let mut db = Connection::open_with_flags(
        dir.join("catalog.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
    )?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let health: String = tx.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if health != "ok" {
        return Err("database damaged, restore a backup".into());
    }
    tx.execute_batch("INSERT INTO grams(grams) VALUES('rebuild'); INSERT INTO grams(grams,rank) VALUES('integrity-check',1); UPDATE revision SET generation=generation+1 WHERE slot=1;")?;
    let generation: u64 =
        tx.query_row("SELECT generation FROM revision WHERE slot=1", [], |r| {
            r.get(0)
        })?;
    tx.commit()?;
    Ok(serde_json::json!({"generation":generation,"fts":"rebuilt","quick_check":health}))
}

#[path = "listing.rs"]
pub mod listing;

#[test]
fn indexing_counters() {
    let dir = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-stats-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let docs = dir.join("docs");
    let store = dir.join("db");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("a.txt"), "one").unwrap();
    fs::write(docs.join("b.txt"), " ").unwrap();
    fs::write(docs.join("c.png"), "placeholder").unwrap();
    fs::write(docs.join("d.txt"), [0, 0, 0, 0, 0]).unwrap();
    let first = update(&store, &docs, false).unwrap();
    assert_eq!(first["visited"], 4);
    assert_eq!(first["extracted"], 3);
    assert_eq!(first["text_files"], 1);
    assert_eq!(first["attempts"], 0);
    assert_eq!(first["outstanding"], 1);
    let next = update(&store, &docs, false).unwrap();
    assert_eq!(next["reused"], 4);
    assert_eq!(next["extracted"], 0);
    assert_eq!(next["outstanding"], 1);
    fs::write(docs.join("d.txt"), "valid text repaired").unwrap();
    let repaired = update(&store, &docs, false).unwrap();
    assert_eq!(repaired["outstanding"], 0);
    assert_eq!(repaired["text_files"], 1);
    fs::remove_dir_all(dir).unwrap();
}
