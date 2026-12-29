//! Transport-neutral private share lifecycle. No network client or listener.
use crate::catalog::{apply_limited, Catalog};
use same_file::Handle;
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Offline,
    Connecting,
    Online,
    Revoked,
}
pub struct Replica {
    store: PathBuf,
    scope: String,
    state: State,
    lease: Option<Instant>,
    retry: u8,
    epoch: String,
    binding: Option<(PathBuf, Handle, Handle)>,
}
impl Replica {
    pub fn new(store: &Path, scope: &str) -> R<Self> {
        if scope.is_empty()
            || scope.len() > 64
            || !scope
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err("invalid share alias".into());
        }
        Ok(Self {
            store: store.join(format!("share-{scope}")),
            scope: scope.into(),
            state: State::Offline,
            lease: None,
            retry: 0,
            epoch: String::new(),
            binding: None,
        })
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn disconnect(&mut self) -> Duration {
        self.lease = None;
        if self.state != State::Revoked {
            self.state = State::Offline
        }
        self.retry = (self.retry + 1).min(7);
        Duration::from_secs((1u64 << (self.retry - 1)).min(60))
    }
    pub fn revoke(&mut self) {
        self.lease = None;
        self.state = State::Revoked
    }
    // Synthetic mounted folder only. No credentials, ports or remote filesystem access.
    pub fn connect_fixture(&mut self, mount: &Path, scope: &str, lease: Duration) -> R<Value> {
        self.refresh(mount, scope, lease, None, || {})
    }
    fn refresh(
        &mut self,
        mount: &Path,
        scope: &str,
        lease: Duration,
        changes: Option<&std::collections::BTreeSet<PathBuf>>,
        mut hook: impl FnMut(),
    ) -> R<Value> {
        if self.state == State::Revoked || scope != self.scope || lease.is_zero() {
            self.revoke();
            return Err("authorization denied".into());
        }
        let mut deadline = Instant::now() + lease.min(Duration::from_secs(300));
        if changes.is_some() {
            deadline = deadline.min(self.lease.ok_or("missing lease")?);
        }
        let prior = if self.active() {
            State::Online
        } else {
            State::Offline
        };
        self.state = State::Connecting;
        self.lease = None;
        let result = (|| -> R<Value> {
            let root = crate::catalog::validate_source(mount)?;
            let marker = root.join(".share-id");
            let binding = (
                root.clone(),
                Handle::from_path(&root)?,
                Handle::from_path(&marker)?,
            );
            let valid = || Self::valid(&binding, scope) && Instant::now() < deadline;
            if !valid() {
                return Err("mount unavailable".into());
            }
            if changes.is_some()
                && (prior != State::Online || self.binding.as_ref() != Some(&binding))
            {
                return Err("reconcile first".into());
            }
            let stats = apply_limited(
                &self.store,
                &root,
                false,
                changes,
                None,
                None,
                &mut |commit| {
                    if commit {
                        hook()
                    }
                    if !valid() {
                        return Err("scope lost".into());
                    }
                    Ok(())
                },
            )?;
            if changes.is_none() {
                let db = Catalog::open(&self.store)?;
                self.epoch = format!("{}:{}", db.catalog_id()?, db.generation()?);
            }
            self.binding = Some(binding);
            Ok(stats)
        })();
        match result {
            Err(e) => {
                self.disconnect();
                Err(e)
            }
            Ok(stats) => {
                self.state = State::Online;
                self.retry = 0;
                self.lease = Some(deadline);
                Ok(stats)
            }
        }
    }
    fn valid((root, folder, id): &(PathBuf, Handle, Handle), scope: &str) -> bool {
        let marker = root.join(".share-id");
        Handle::from_path(root).is_ok_and(|h| h == *folder)
            && std::fs::symlink_metadata(&marker).is_ok_and(|m| m.is_file() && m.len() <= 64)
            && Handle::from_path(&marker).is_ok_and(|h| h == *id)
            && std::fs::read_to_string(marker).ok().as_deref() == Some(scope)
    }
    fn active(&self) -> bool {
        self.state == State::Online
            && self.lease.is_some_and(|end| Instant::now() < end)
            && self
                .binding
                .as_ref()
                .is_some_and(|b| Self::valid(b, &self.scope))
    }
    pub fn search(&mut self, mode: &str, q: &str) -> R<Value> {
        if !self.active() {
            self.disconnect();
            return Err("scope unavailable".into());
        }
        let mut data = Catalog::open(&self.store)?.search(mode, q)?;
        if !self.active() {
            self.disconnect();
            return Err("scope lost".into());
        }
        data["dataset"] = "share-fixture".into();
        data["scope"] = self.scope.clone().into();
        Ok(data)
    }
}
#[test]
fn offline() {
    use std::fs;
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-share-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let mount = base.join("mount");
    let store = base.join("local");
    fs::create_dir_all(&mount).unwrap();
    fs::write(mount.join(".share-id"), "alpha").unwrap();
    fs::write(mount.join("one.txt"), "atlas").unwrap();
    let mut s = Replica::new(&store, "alpha").unwrap();
    let ttl = Duration::from_secs(10);
    assert!(s.search("names", "one").is_err());
    s.connect_fixture(&mount, "alpha", ttl).unwrap();
    let initial = s.search("content", "atlas").unwrap();
    assert_eq!(initial["scope"], "alpha");
    assert_eq!(initial["dataset"], "share-fixture");
    assert_eq!(s.disconnect().as_secs(), 1);
    assert!(s.search("content", "atlas").is_err());
    assert!(s
        .connect_fixture(&base.join("unavailable"), "alpha", ttl)
        .is_err());
    drop(s);
    let mut s = Replica::new(&store, "alpha").unwrap();
    assert!(s.search("content", "atlas").is_err());
    let detached = base.join("detached");
    fs::rename(&mount, &detached).unwrap();
    fs::create_dir(&mount).unwrap();
    assert!(s.connect_fixture(&mount, "alpha", ttl).is_err());
    fs::write(mount.join(".share-id"), "beta").unwrap();
    assert!(s.connect_fixture(&mount, "alpha", ttl).is_err());
    fs::rename(&mount, base.join("other")).unwrap();
    fs::rename(&detached, &mount).unwrap();
    fs::write(mount.join("two.txt"), "delta").unwrap();
    let stats = s.connect_fixture(&mount, "alpha", ttl).unwrap();
    assert_eq!(stats["changed"], 1);
    assert_eq!(stats["reused"], 1);
    assert_eq!(s.search("content", "atlas").unwrap(), initial);
    s.disconnect();
    fs::rename(mount.join("one.txt"), mount.join("moved.txt")).unwrap();
    fs::remove_file(mount.join("two.txt")).unwrap();
    fs::write(mount.join("fresh.md"), "fresh record").unwrap();
    let batch = s.connect_fixture(&mount, "alpha", ttl).unwrap();
    assert_eq!(batch["renamed"], 1);
    assert_eq!(batch["changed"], 1);
    assert_eq!(batch["removed"], 1);
    assert_eq!(
        s.search("content", "atlas").unwrap()["hits"][0]["id"],
        initial["hits"][0]["id"]
    );
    assert!(s.search("content", "delta").unwrap()["hits"][0].is_null());
    s.disconnect();
    fs::write(mount.join("fresh.md"), "modified after outage").unwrap();
    let stop = s.store.join("STOP");
    fs::write(&stop, "").unwrap();
    assert!(s.connect_fixture(&mount, "alpha", ttl).is_err());
    assert_eq!(s.state(), State::Offline);
    fs::remove_file(stop).unwrap();
    let replay = s.connect_fixture(&mount, "alpha", ttl).unwrap();
    assert_eq!(replay["changed"], 1);
    assert_eq!(replay["reused"], 1);
    s.lease = Some(Instant::now());
    assert!(s.search("content", "atlas").is_err());
    assert!(s.connect_fixture(&mount, "wrong", ttl).is_err());
    assert_eq!(s.state(), State::Revoked);
    assert!(s.connect_fixture(&mount, "alpha", ttl).is_err());
    for _ in 0..10 {
        assert!(s.disconnect().as_secs() <= 60);
    }
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn commit_guard_and_delta() {
    use std::fs;
    let base = std::env::current_dir()
        .unwrap()
        .join("fixtures")
        .join(format!(
            "run-guard-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let mount = base.join("mount");
    let store = base.join("store");
    fs::create_dir_all(&mount).unwrap();
    let root = mount.canonicalize().unwrap();
    let marker = root.join(".share-id");
    fs::write(&marker, "alpha").unwrap();
    for n in 0..16 {
        fs::write(root.join(format!("{n}.txt")), "original").unwrap()
    }
    let ttl = Duration::from_secs(30);
    let mut s = Replica::new(&store, "alpha").unwrap();
    s.connect_fixture(&mount, "alpha", ttl).unwrap();
    let db = Catalog::open(&s.store).unwrap();
    let generation = db.generation().unwrap();
    let file = root.join("0.txt");
    fs::write(&file, "updated").unwrap();
    let changes = [file.clone()].into_iter().collect();
    assert!(s
        .refresh(&mount, "alpha", ttl, Some(&changes), || {
            fs::rename(&marker, root.join(".previous")).unwrap();
            fs::write(&marker, "alpha").unwrap()
        })
        .is_err());
    assert_eq!(db.generation().unwrap(), generation);
    assert_eq!(
        db.search("content", "updated").unwrap()["hits"],
        serde_json::json!([])
    );
    assert!(s.search("content", "original").is_err());
    s.connect_fixture(&mount, "alpha", ttl).unwrap();
    let before = db.generation().unwrap();
    fs::write(&file, "revised").unwrap();
    assert!(s
        .refresh(
            &mount,
            "alpha",
            Duration::from_millis(50),
            Some(&changes),
            || std::thread::sleep(Duration::from_millis(65))
        )
        .is_err());
    assert_eq!(db.generation().unwrap(), before);
    s.connect_fixture(&mount, "alpha", ttl).unwrap();
    fs::write(&file, "final").unwrap();
    let mut session = DeltaSession {
        epoch: s.epoch.clone(),
        key: [7; 32],
        next: 1,
    };
    let frame = br#"["alpha",1,"0.txt"]"#;
    let tag = session.mac(frame).finalize().into_bytes();
    let stable = db.generation().unwrap();
    let oversized = vec![0; 4097];
    let oversized_tag = session.mac(&oversized).finalize().into_bytes();
    assert!(session.receive(&mut s, &oversized, &oversized_tag).is_err());
    let expires = s.lease;
    assert!(session.receive(&mut s, b"bad", &tag).is_err());
    for bad in [
        r#"["beta",1,"0.txt"]"#,
        r#"["alpha",1,"../outside"]"#,
        r#"["alpha",2,"0.txt"]"#,
    ] {
        let signed = session.mac(bad.as_bytes()).finalize().into_bytes();
        assert!(session.receive(&mut s, bad.as_bytes(), &signed).is_err());
    }
    assert_eq!(db.generation().unwrap(), stable);
    let delta = session.receive(&mut s, frame, &tag).unwrap();
    assert!(s.lease <= expires);
    assert!(session.receive(&mut s, frame, &tag).is_err());
    assert_eq!(delta["full"], false);
    assert_eq!(delta["processed"], 1);
    let result = s.search("query", "content:final ext:txt").unwrap();
    let full = s.connect_fixture(&mount, "alpha", ttl).unwrap();
    assert_eq!(full["reused"], 16);
    assert_eq!(result["total"], 1);
    assert_eq!(s.search("query", "content:final ext:txt").unwrap(), result);
    s.disconnect();
    drop(s);
    let mut s = Replica::new(&store, "alpha").unwrap();
    s.connect_fixture(&mount, "alpha", ttl).unwrap();
    let mut fresh = DeltaSession {
        key: [7; 32],
        epoch: s.epoch.clone(),
        next: 1,
    };
    let frozen = db.generation().unwrap();
    let second = br#"["alpha",2,"0.txt"]"#;
    let stale = session.mac(second).finalize().into_bytes();
    assert!(session.receive(&mut s, second, &stale).is_err());
    assert!(fresh.receive(&mut s, frame, &tag).is_err());
    assert_eq!(db.generation().unwrap(), frozen);
    let valid = fresh.mac(frame).finalize().into_bytes();
    fresh.receive(&mut s, frame, &valid).unwrap();
    assert_eq!(db.generation().unwrap(), frozen + 1);
    println!("delta {delta} full {full}");
    drop(s);
    drop(db);
    fs::remove_dir_all(base).unwrap();
}

use hmac::{Hmac, Mac};
struct DeltaSession {
    epoch: String,
    key: [u8; 32],
    next: u64,
}
impl DeltaSession {
    fn mac(&self, bytes: &[u8]) -> Hmac<sha2::Sha256> {
        let mut mac = Hmac::new_from_slice(&self.key).unwrap();
        mac.update(b"havis.fixture.delta.v1\0");
        mac.update(self.epoch.as_bytes());
        mac.update(&[0]);
        mac.update(bytes);
        mac
    }
    fn receive(&mut self, s: &mut Replica, bytes: &[u8], tag: &[u8]) -> R<Value> {
        if self.epoch != s.epoch || bytes.len() > 4096 || !s.active() {
            return Err("session unavailable".into());
        }
        self.mac(bytes)
            .verify_slice(tag)
            .map_err(|_| "unauthenticated")?;
        let (scope, seq, name): (String, u64, String) = serde_json::from_slice(bytes)?;
        if scope != s.scope
            || seq != self.next
            || name.is_empty()
            || name.len() > 240
            || name.starts_with('.')
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err("invalid delta".into());
        }
        let next = seq.checked_add(1).ok_or("session exhausted")?;
        let root = s.binding.as_ref().ok_or("no binding")?.0.clone();
        let paths = [root.join(name)].into_iter().collect();
        let end = s.lease.ok_or("expired")?;
        let result = s.refresh(
            &root,
            &scope,
            end.saturating_duration_since(Instant::now()),
            Some(&paths),
            || {},
        )?;

        self.next = next;
        Ok(result)
    }
}
