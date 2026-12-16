//! Filex core: the index, the timeline, the wake queue.
//!
//! Nothing here moves, renames or deletes a file unless a caller asks for it
//! in one named function (`ledger::undo_last`, `snapshots::restore`).

pub mod apps;
pub mod backup;
pub mod check;
pub mod clock;
pub mod collections;
pub mod crash;
pub mod db;
pub mod duplicates;
pub mod fallback;
pub mod foreground;
pub mod fsid;
pub mod index;
pub mod inbox;
pub mod ledger;
pub mod mft;
pub mod palette;
pub mod points;
pub mod projects;
pub mod rank;
pub mod rescue;
pub mod sessions;
pub mod snapshots;
pub mod timeline;
pub mod today;
pub mod undo;
pub mod update;
pub mod usn;
pub mod wake;
pub mod watch;
pub mod writer;

pub type Result<T> = anyhow::Result<T>;

/// A gap of more than this ends one session and starts the next.
pub const SESSION_GAP_SECS: i64 = 20 * 60;

/// A thing goes quiet after this many days without an open.
pub const QUIET_DAYS: i64 = 21;

/// Snapshot budget: 2% of the volume, capped at 20 GB.
pub const SNAPSHOT_BUDGET_CAP: i64 = 20 * 1024 * 1024 * 1024;

/// The budget for a volume of `total_bytes`: 2% of it, capped at 20 GB.
/// Split out from the volume query so the rule can be tested without a disk.
pub fn budget_for_volume_bytes(total_bytes: u64) -> i64 {
    let two_percent = (total_bytes as u128 * 2 / 100).min(SNAPSHOT_BUDGET_CAP as u128);
    two_percent as i64
}

#[cfg(windows)]
fn volume_total_bytes(root: &std::path::Path) -> Option<u64> {
    extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
    }
    let text = root.to_string_lossy().replace('/', "\\");
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let mut free = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            &mut total,
            &mut total_free,
        )
    };
    if ok != 0 && total > 0 {
        Some(total)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn volume_total_bytes(_root: &std::path::Path) -> Option<u64> {
    None
}

/// Snapshot budget for the volume that holds `root`: 2% of the volume,
/// capped at 20 GB. If the volume size cannot be read, the cap is the honest
/// fallback rather than an unbounded copy store.
pub fn default_budget(root: &std::path::Path) -> i64 {
    volume_total_bytes(root)
        .map(budget_for_volume_bytes)
        .unwrap_or(SNAPSHOT_BUDGET_CAP)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_snapshot_budget_is_two_percent_capped_at_twenty_gb() {
        let ten_gb = 10u64 * 1024 * 1024 * 1024;
        let two_tb = 2u64 * 1024 * 1024 * 1024 * 1024;
        assert_eq!(budget_for_volume_bytes(ten_gb), 214_748_364);
        assert_eq!(budget_for_volume_bytes(two_tb), SNAPSHOT_BUDGET_CAP);
        assert_eq!(budget_for_volume_bytes(0), 0);
    }
}
