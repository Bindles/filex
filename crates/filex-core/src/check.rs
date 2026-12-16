//! The nightly check: the disk against the index, and differences reported.
//!
//! It never fixes anything. A file the index missed is named, not added. A row
//! whose file is gone is named, not marked missing. The person decides. The
//! walk runs at the lowest thread priority and leaves one summary line.

use crate::db;
use crate::{index, Result};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct CheckReport {
    pub roots: usize,
    pub scanned: usize,
    pub changed: usize,
    pub on_disk_missing: Vec<String>,
    pub in_index_gone: Vec<String>,
    /// Watched folders that are not there right now (offline share, removed
    /// drive). They are named and left out of the report, not read as empty.
    pub unavailable: Vec<String>,
}

/// Lowers this thread to the lowest priority while the walk runs, then puts
/// it back. On other platforms this is a no-op.
struct LowPriority {
    #[cfg(windows)]
    old: i32,
}

impl LowPriority {
    fn enter() -> Self {
        #[cfg(windows)]
        {
            use std::ffi::c_void;
            extern "system" {
                fn GetCurrentThread() -> *mut c_void;
                fn GetThreadPriority(thread: *mut c_void) -> i32;
                fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
            }
            unsafe {
                let thread = GetCurrentThread();
                let old = GetThreadPriority(thread);
                // THREAD_PRIORITY_LOWEST = -2. If this fails the walk still
                // runs, it just keeps the normal priority.
                let _ = SetThreadPriority(thread, -2);
                Self { old }
            }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }
}

impl Drop for LowPriority {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use std::ffi::c_void;
            extern "system" {
                fn GetCurrentThread() -> *mut c_void;
                fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
            }
            const THREAD_PRIORITY_ERROR_RETURN: i32 = 0x7fff_ffff;
            if self.old != THREAD_PRIORITY_ERROR_RETURN {
                unsafe {
                    let _ = SetThreadPriority(GetCurrentThread(), self.old);
                }
            }
        }
    }
}

/// Walks the roots read-only and compares every file against the live rows.
pub fn diff(conn: &Connection, roots: &[PathBuf]) -> Result<CheckReport> {
    let patterns = index::exclusions(conn)?;
    let mut report = CheckReport {
        roots: roots.len(),
        ..Default::default()
    };

    let live: Vec<(String, i64, i64)> = {
        let mut stmt = conn.prepare("SELECT path, size, mtime FROM files WHERE missing = 0")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let live_lower: std::collections::HashMap<String, (i64, i64)> = live
        .iter()
        .map(|(path, size, mtime)| (path.to_lowercase(), (*size, *mtime)))
        .collect();

    let _low = LowPriority::enter();

    for root in roots {
        let root_plain = index::plain(root);
        if !root_plain.is_dir() {
            // An offline share or a removed drive is not a folder full of
            // deletions. Name the folder and leave its rows alone.
            report
                .unavailable
                .push(root_plain.to_string_lossy().to_string());
            continue;
        }
        for entry in walkdir::WalkDir::new(&root_plain)
            .max_depth(12)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() > 0
                    && index::excluded(&e.path().to_string_lossy(), &patterns)
                {
                    return false;
                }
                e.depth() == 0
                    || !(e.file_type().is_dir()
                        && e.file_name()
                            .to_str()
                            .map(|n| n.starts_with('.') || index::skip_dir(n))
                            .unwrap_or(false))
            })
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path_str = index::plain(entry.path()).to_string_lossy().to_string();
            if index::excluded(&path_str, &patterns) {
                continue;
            }
            report.scanned += 1;
            let Ok(meta) = entry.metadata() else { continue };
            let size = meta.len() as i64;
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            match live_lower.get(&path_str.to_lowercase()) {
                None => report.on_disk_missing.push(path_str),
                Some((known_size, known_mtime)) => {
                    if *known_size != size || *known_mtime != mtime {
                        report.changed += 1;
                    }
                }
            }
            if report.scanned % 512 == 0 {
                std::thread::yield_now();
            }
        }

        let root_str = root_plain.to_string_lossy().to_lowercase();
        let prefix = if root_str.ends_with('\\') {
            root_str.clone()
        } else {
            format!("{root_str}\\")
        };
        for (path, _, _) in &live {
            let lower = path.to_lowercase();
            if (lower == root_str || lower.starts_with(&prefix)) && !Path::new(path).exists() {
                report.in_index_gone.push(path.clone());
            }
        }
    }

    report.on_disk_missing.sort();
    report.on_disk_missing.dedup();
    report.in_index_gone.sort();
    report.in_index_gone.dedup();
    Ok(report)
}

/// Runs the check for the watched roots, stores a summary and writes one
/// ledger line. Nothing is fixed: fixes are the person's call.
pub fn nightly(conn: &Connection, ts: i64) -> Result<CheckReport> {
    let roots = index::roots(conn)?;
    let report = if roots.is_empty() {
        CheckReport::default()
    } else {
        diff(conn, &roots)?
    };
    let text = format!(
        "disk vs index: {} on disk not indexed, {} indexed gone, {} changed, {} folder(s) not available",
        report.on_disk_missing.len(),
        report.in_index_gone.len(),
        report.changed,
        report.unavailable.len()
    );
    let summary = serde_json::json!({
        "ts": ts,
        "roots": report.roots,
        "scanned": report.scanned,
        "on_disk_missing": report.on_disk_missing.len(),
        "in_index_gone": report.in_index_gone.len(),
        "changed": report.changed,
        "unavailable": report.unavailable.len(),
    });
    db::set_meta(conn, "nightly.last_check", &summary.to_string())?;
    conn.execute(
        "INSERT INTO events(ts, kind, source, path) VALUES (?1, 'check', 'nightly', ?2)",
        params![ts, &text],
    )?;
    Ok(report)
}
