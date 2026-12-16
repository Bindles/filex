//! Backup and export: the whole index in one file, and the way back.
//!
//! Export writes a clean SQLite copy with `VACUUM INTO`. Import checks that
//! the file is a healthy Filex index before it replaces the current one.

use anyhow::{bail, Context, Result};
use rusqlite::Connection;
use std::path::Path;

/// Writes the whole index to one file. The file must not exist yet.
pub fn export(conn: &Connection, dest: &Path) -> Result<u64> {
    if dest.exists() {
        bail!("{} already exists; choose a new file name", dest.display());
    }
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let text = dest.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{text}'"))
        .with_context(|| format!("export to {}", dest.display()))?;
    Ok(std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0))
}

/// Opens an exported file and checks that it is a healthy Filex index.
pub fn verify(src: &Path) -> Result<()> {
    let conn = Connection::open_with_flags(src, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("open {}", src.display()))?;
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if integrity != "ok" {
        bail!("backup failed its integrity check: {integrity}");
    }
    let tables: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('files', 'events', 'projects')",
        [],
        |r| r.get(0),
    )?;
    if tables < 3 {
        bail!("{} is not a Filex index", src.display());
    }
    Ok(())
}

/// Replaces `db_path` with an exported file. The old database is kept beside
/// it as `<name>.before-import` so the way back is never lost. The copy goes
/// to a temp file first; the old index is touched only after the copy checks
/// out, so a failed import leaves the current index as it was.
pub fn import(src: &Path, db_path: &Path) -> Result<()> {
    verify(src)?;
    let src_abs = std::fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
    let db_abs = std::fs::canonicalize(db_path).unwrap_or_else(|_| db_path.to_path_buf());
    if src_abs == db_abs {
        bail!("cannot import the current index over itself");
    }
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = db_path.with_extension("db.importing");
    std::fs::copy(src, &tmp).with_context(|| format!("copy {} to a temp file", src.display()))?;
    verify(&tmp)?;
    if db_path.exists() {
        let backup = db_path.with_extension("db.before-import");
        std::fs::copy(db_path, &backup)
            .with_context(|| format!("keep old index at {}", backup.display()))?;
    }
    for suffix in ["-wal", "-shm"] {
        let side = format!("{}{}", db_path.display(), suffix);
        let _ = std::fs::remove_file(side);
    }
    if db_path.exists() {
        std::fs::remove_file(db_path)
            .with_context(|| format!("replace {}", db_path.display()))?;
    }
    std::fs::rename(&tmp, db_path)
        .with_context(|| format!("move the imported index into {}", db_path.display()))?;
    Ok(())
}
