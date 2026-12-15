//! Filex core: the index, the timeline, the wake queue.
//!
//! Nothing here moves, renames or deletes a file unless a caller asks for it
//! in one named function (`ledger::undo_last`, `snapshots::restore`).

pub mod db;
pub mod fallback;
pub mod fsid;
pub mod index;
pub mod inbox;
pub mod ledger;
pub mod projects;
pub mod rank;
pub mod sessions;
pub mod snapshots;
pub mod timeline;
pub mod usn;
pub mod wake;
pub mod watch;

pub type Result<T> = anyhow::Result<T>;

/// A gap of more than this ends one session and starts the next.
pub const SESSION_GAP_SECS: i64 = 20 * 60;

/// A thing goes quiet after this many days without an open.
pub const QUIET_DAYS: i64 = 21;

/// Snapshot budget: 2% of the volume, capped at 20 GB.
/// v0.1 uses the cap. The 2% rule needs a per-volume size query.
pub fn default_budget(_root: &std::path::Path) -> i64 {
    20 * 1024 * 1024 * 1024
}

/// Where Filex keeps its database, blobs and notes.
pub fn data_dir() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("FILEX_HOME") {
        return std::path::PathBuf::from(p);
    }
    if let Ok(p) = std::env::var("LOCALAPPDATA") {
        return std::path::PathBuf::from(p).join("Filex");
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(home).join(".filex")
}
