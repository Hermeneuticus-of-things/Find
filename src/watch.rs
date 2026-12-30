#[cfg(test)]
use crate::catalog::sync_batch;
use crate::catalog::{apply_limited, validate_source};
use notify::{Event, EventKind, RecursiveMode, Watcher};
use std::{
    collections::BTreeSet,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, RecvTimeoutError},
        Arc,
    },
    time::{Duration, Instant},
};
type R<T> = Result<T, Box<dyn std::error::Error>>;

pub fn watch(dir: &Path, source: &Path, ocr: bool) -> R<()> {
    let root = validate_source(source)?;
    let pin = same_file::Handle::from_path(&root)?;
    let scopes = crate::catalog::scopes(&root)?;
    let selected = scopes
        .iter()
        .filter(|path| **path != root)
        .map(|path| Ok((path.as_path(), same_file::Handle::from_path(path)?)))
        .collect::<R<Vec<_>>>()?;
    let bound = || {
        validate_source(&root)
            .and_then(|p| Ok(same_file::Handle::from_path(p)?))
            .is_ok_and(|h| h == pin)
            && scopes_attached(&selected)
    };
    let (tx, rx) = sync_channel::<notify::Result<Event>>(512);
    let missed = Arc::new(AtomicBool::new(false));
    let flag = missed.clone();

    let mut watcher = notify::RecommendedWatcher::new(
        move |event: notify::Result<Event>| {
            if let Ok(e) = &event {
                if !e.need_rescan()
                    && !e.paths.is_empty()
                    && !e.paths.iter().any(|p| {
                        p.components().all(|c| match c {
                            std::path::Component::Normal(n) => {
                                n.to_str().is_some_and(crate::catalog::safe)
                            }
                            _ => true,
                        })
                    })
                {
                    return;
                }
            }
            if tx.try_send(event).is_err() {
                flag.store(true, Ordering::Release);
            }
        },
        notify::Config::default().with_follow_symlinks(false),
    )?;
    for folder in &scopes {
        watcher.watch(folder, RecursiveMode::Recursive)?;
    }
    let mut last = Instant::now();
    let pause = std::env::var_os("FIND_PAUSE_FILE").map(std::path::PathBuf::from);
    let mut pending = true;
    loop {
        if dir.join("STOP").try_exists()? {
            return Ok(());
        }
        crate::catalog::wait_for_resume(dir, pause.as_deref())?;
        if !bound() {
            for folder in &scopes {
                let _ = watcher.unwatch(folder);
            }
            println!("{}", serde_json::json!({"state":"offline"}));
            while !bound() {
                if dir.join("STOP").try_exists()? {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(300));
            }
            for folder in &scopes {
                watcher.watch(folder, RecursiveMode::Recursive)?;
            }
            pending = true;
        }
        let mut paths = BTreeSet::new();
        let mut full = pending || last.elapsed() > Duration::from_secs(900);
        if !full {
            let first = match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(e) => e,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => return Err("watch disconnected".into()),
            };
            std::thread::sleep(Duration::from_millis(140));
            for event in std::iter::once(first).chain(rx.try_iter().take(511)) {
                match event {
                    Ok(e) if e.need_rescan() || e.paths.is_empty() => full = true,
                    Ok(e) if !matches!(e.kind, EventKind::Access(_)) => paths.extend(e.paths),
                    Ok(_) => (),
                    Err(_) => full = true,
                }
            }
            full |= reconcile(&missed, paths.len());
            if !full && paths.is_empty() {
                continue;
            }
        }

        let result = apply_limited(
            dir,
            &root,
            ocr,
            if full { None } else { Some(&paths) },
            None,
            None,
            &mut |commit| {
                // Check the pinned directory every entry. Validate the entire ancestor
                // chain at registration, batch boundaries and before committing.
                if if commit {
                    bound()
                } else {
                    same_file::Handle::from_path(&root).is_ok_and(|h| h == pin)
                } {
                    Ok(())
                } else {
                    Err("source detached".into())
                }
            },
        );
        match result {
            Ok(stats) => {
                if full {
                    last = Instant::now();
                }
                println!("{stats}");
                pending = false
            }
            Err(_) if dir.join("STOP").try_exists()? => return Ok(()),
            Err(_) if !bound() => {
                pending = true;
                continue;
            }
            Err(e) if !full => {
                eprintln!("change batch failed ({e}), reconciling");
                pending = true;
                std::thread::sleep(Duration::from_millis(250))
            }
            Err(e) => return Err(e),
        }
    }
}

// Never widen a missing selection to the volume or accept a replacement at its path.
fn scopes_attached(selected: &[(&Path, same_file::Handle)]) -> bool {
    selected.iter().all(|(path, original)| {
        validate_source(path)
            .and_then(|p| Ok(same_file::Handle::from_path(p)?))
            .is_ok_and(|h| &h == original)
    })
}

fn reconcile(missed: &AtomicBool, count: usize) -> bool {
    missed.swap(false, Ordering::AcqRel) || count > 256
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn missed_event_recovery() {
        let base = std::env::current_dir()
            .unwrap()
            .join("fixtures")
            .join(format!(
                "run-overflow-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let store = base.join("store");
        let docs = base.join("docs");
        fs::create_dir_all(&docs).unwrap();
        let other = base.join("moved");
        let selected = [(docs.as_path(), same_file::Handle::from_path(&docs).unwrap())];
        assert!(scopes_attached(&selected));
        fs::rename(&docs, &other).unwrap();
        assert!(!scopes_attached(&selected));
        fs::create_dir(&docs).unwrap();
        assert!(!scopes_attached(&selected));
        fs::remove_dir(&docs).unwrap();
        fs::rename(&other, &docs).unwrap();
        assert!(scopes_attached(&selected));
        drop(selected);
        fs::write(docs.join("old.txt"), "old").unwrap();
        sync_batch(&store, &docs, false, None).unwrap();
        fs::write(docs.join("lost.txt"), "missed").unwrap();
        let (tx, _rx) = sync_channel(1);
        tx.try_send(1).unwrap();
        let missed = AtomicBool::new(tx.try_send(2).is_err());
        let paths = BTreeSet::new();
        let r = sync_batch(
            &store,
            &docs,
            false,
            if reconcile(&missed, paths.len()) {
                None
            } else {
                Some(&paths)
            },
        )
        .unwrap();
        assert_eq!(r["full"], true);
        assert_eq!(r["changed"], 1);
        assert_eq!(r["reused"], 1);
        assert!(!reconcile(&missed, 0));
        assert!(reconcile(&missed, 257));
        fs::remove_dir_all(base).unwrap();
    }
}
