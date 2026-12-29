use rusqlite::{params, OptionalExtension, Transaction};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek};
type R<T> = Result<T, Box<dyn std::error::Error>>;
pub(crate) fn update(
    tx: &Transaction,
    id: &str,
    file: &mut std::fs::File,
    meta: &std::fs::Metadata,
    hash: bool,
    dirty: bool,
) -> R<bool> {
    let size = meta.len();
    let time = meta
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let stamp = format!("{}:{}", size, time.as_nanos());
    let enabled = hash && size <= 8 * 1024 * 1024;
    if !dirty
        && tx
            .query_row(
                "SELECT 1 FROM details WHERE id=? AND stamp=? AND (digest IS NOT NULL)=?",
                params![id, stamp, enabled],
                |_| Ok(()),
            )
            .optional()?
            .is_some()
    {
        return Ok(false);
    }
    let digest = if enabled {
        let mut state = Sha256::new();
        let n = std::io::copy(&mut file.take(size + 1), &mut state)?;
        file.rewind()?;
        if n != size || file.metadata()?.modified()? != meta.modified()? {
            return Err("hash source changed".into());
        }
        Some(format!("{:x}", state.finalize()))
    } else {
        None
    };
    tx.execute(
        "INSERT OR REPLACE INTO details VALUES(?,?,?,?,?)",
        params![id, stamp, size, time.as_secs(), digest],
    )?;
    Ok(true)
}
