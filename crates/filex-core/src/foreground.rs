//! The foreground window watcher: the active window becomes an `open` event.
//!
//! It reads the foreground window's process name and title, matches the title
//! to a live indexed file, and writes one `open` event with source `foreground`.
//! Ticks are cheap: the same file in the same process is recorded at most once
//! every five minutes, so a two-hour window is a short trail, not a flood.

use crate::db;
use anyhow::Result;
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::{OnceLock, RwLock};

/// The same process on the same file is written again only after this gap.
pub const OPEN_REPEAT_SECS: i64 = 5 * 60;

#[derive(Debug, Clone, PartialEq)]
pub struct Foreground {
    pub process: String,
    pub title: String,
    pub pid: u32,
}

fn process_slot() -> &'static RwLock<Option<String>> {
    static SLOT: OnceLock<RwLock<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| RwLock::new(None))
}

/// Remembers the active process for writer attribution.
pub fn remember_process(name: &str) {
    let name = name.trim().to_lowercase();
    if name.is_empty() {
        return;
    }
    if let Ok(mut slot) = process_slot().write() {
        *slot = Some(name);
    }
}

/// The last process the watcher saw, if any.
pub fn current_process() -> Option<String> {
    process_slot().read().ok().and_then(|slot| slot.clone())
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub type Handle = *mut c_void;

    #[link(name = "user32")]
    extern "system" {
        pub fn GetForegroundWindow() -> Handle;
        pub fn GetWindowTextLengthW(hwnd: Handle) -> i32;
        pub fn GetWindowTextW(hwnd: Handle, buf: *mut u16, len: i32) -> i32;
        pub fn GetWindowThreadProcessId(hwnd: Handle, pid: *mut u32) -> u32;
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        pub fn QueryFullProcessImageNameW(
            handle: Handle,
            flags: u32,
            buf: *mut u16,
            size: *mut u32,
        ) -> i32;
        pub fn CloseHandle(handle: Handle) -> i32;
    }
}

#[cfg(windows)]
fn exe_stem(pid: u32) -> Option<String> {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let handle = win::OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = win::QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
        win::CloseHandle(handle);
        if ok == 0 || size == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..size as usize]);
        Path::new(&path)
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_lowercase())
    }
}

/// The active window right now: process name, window title and pid.
#[cfg(windows)]
pub fn current() -> Option<Foreground> {
    unsafe {
        let hwnd = win::GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let len = win::GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = win::GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return None;
        }
        let title = String::from_utf16_lossy(&buf[..n as usize]);
        let mut pid = 0u32;
        win::GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let process = exe_stem(pid)?;
        Some(Foreground {
            process,
            title,
            pid,
        })
    }
}

#[cfg(not(windows))]
pub fn current() -> Option<Foreground> {
    None
}

/// The words in a title that can name a file.
fn tokens(title: &str) -> Vec<String> {
    let mut list = Vec::new();
    for word in title
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| w.chars().count() >= 3)
        .map(|w| w.to_lowercase())
    {
        if !list.contains(&word) {
            list.push(word);
        }
        if list.len() >= 12 {
            break;
        }
    }
    list
}

/// The live file named in a window title: the longest file stem that appears
/// in the title (three characters or more, not all digits).
pub fn match_title(conn: &Connection, title: &str) -> Result<Option<(i64, String, Option<i64>)>> {
    let title_lower = title.to_lowercase();
    let words = tokens(title);
    if words.is_empty() {
        return Ok(None);
    }

    // After the one-time search table migration the full-text rows come back
    // only on the next full scan. Until then, use the older path scan.
    if crate::db::get_meta(conn, "fts_dirty")?.as_deref() == Some("1") {
        return match_title_like(conn, &title_lower, &words);
    }

    // Only files whose path holds a title word can match. The full-text
    // index finds those path tokens by prefix, so the query does not read
    // every path in a 100,000 row index on each foreground tick. Words are
    // split on '_' because the index tokenizer splits there too.
    let terms: Vec<String> = words
        .iter()
        .flat_map(|word| word.split('_'))
        .filter(|part| !part.is_empty())
        .map(|part| format!("\"{part}\"*"))
        .collect();
    if terms.is_empty() {
        return Ok(None);
    }
    let match_query = terms.join(" OR ");
    let mut stmt = conn.prepare(
        "SELECT f.id, f.path, f.project_id FROM files_fts
         JOIN files f ON f.id = files_fts.rowid
         WHERE files_fts MATCH ?1 AND f.missing = 0
         LIMIT 500",
    )?;
    let rows = stmt.query_map(rusqlite::params![match_query], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<i64>>(2)?,
        ))
    })?;

    let mut best: Option<(usize, i64, String, Option<i64>)> = None;
    for row in rows {
        let (id, path, project_id) = row?;
        let Some(stem) = Path::new(&path).file_stem() else {
            continue;
        };
        let stem = stem.to_string_lossy().to_lowercase();
        let len = stem.chars().count();
        if len < 3 || stem.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if !title_lower.contains(&stem) {
            continue;
        }
        let better = match &best {
            Some((best_len, best_id, _, _)) => len > *best_len || (len == *best_len && id > *best_id),
            None => true,
        };
        if better {
            best = Some((len, id, path, project_id));
        }
    }
    Ok(best.map(|(_, id, path, project_id)| (id, path, project_id)))
}

/// The path-scan title match, used while the full-text table is refilling.
fn match_title_like(
    conn: &Connection,
    title_lower: &str,
    words: &[String],
) -> Result<Option<(i64, String, Option<i64>)>> {
    let mut sql = String::from(
        "SELECT f.id, f.path, f.project_id FROM files f WHERE f.missing = 0 AND (",
    );
    for n in 0..words.len() {
        if n > 0 {
            sql.push_str(" OR ");
        }
        sql.push_str(&format!("lower(f.path) LIKE ?{} ESCAPE '\\'", n + 1));
    }
    sql.push_str(") LIMIT 500");
    let patterns: Vec<String> = words.iter().map(|word| format!("%{}%", like_escape(word))).collect();
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(patterns.iter()), |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<i64>>(2)?,
        ))
    })?;
    let mut best: Option<(usize, i64, String, Option<i64>)> = None;
    for row in rows {
        let (id, path, project_id) = row?;
        let Some(stem) = Path::new(&path).file_stem() else {
            continue;
        };
        let stem = stem.to_string_lossy().to_lowercase();
        let len = stem.chars().count();
        if len < 3 || stem.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if !title_lower.contains(&stem) {
            continue;
        }
        let better = match &best {
            Some((best_len, best_id, _, _)) => len > *best_len || (len == *best_len && id > *best_id),
            None => true,
        };
        if better {
            best = Some((len, id, path, project_id));
        }
    }
    Ok(best.map(|(_, id, path, project_id)| (id, path, project_id)))
}

fn like_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\\' || c == '%' || c == '_' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Records an open for a process and title. Keeps the last write in `meta`
/// so the same process on the same file waits `OPEN_REPEAT_SECS`.
pub fn record(
    conn: &Connection,
    ts: i64,
    process: &str,
    title: &str,
) -> Result<Option<(i64, String)>> {
    let process = process.trim().to_lowercase();
    if process.is_empty() || process == "filex" || title.trim().is_empty() {
        return Ok(None);
    }
    // Every foreground sighting feeds the app table, even when no file matches.
    crate::apps::record(conn, ts, &process, title)?;
    let Some((file_id, path, project_id)) = match_title(conn, title)? else {
        return Ok(None);
    };
    if let Some(last) = db::get_meta(conn, "foreground.last")? {
        let mut parts = last.splitn(3, '|');
        let last_ts: i64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        let last_process = parts.next().unwrap_or("");
        let last_file: i64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        if last_process == process
            && last_file == file_id
            && ts.saturating_sub(last_ts) < OPEN_REPEAT_SECS
        {
            return Ok(None);
        }
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO events(ts, kind, source, file_id, project_id, path, writer)
         VALUES (?1, 'open', 'foreground', ?2, ?3, ?4, ?5)",
        params![ts, file_id, project_id, path, process],
    )?;
    db::touch_project(&tx, project_id, ts)?;
    db::set_meta(&tx, "foreground.last", &format!("{ts}|{process}|{file_id}"))?;
    tx.commit()?;
    Ok(Some((file_id, path)))
}

/// One 15 second tick: read the active window and record an open if it matches.
pub fn tick(conn: &Connection, ts: i64) -> Result<Option<(i64, String)>> {
    let Some(foreground) = current() else {
        return Ok(None);
    };
    remember_process(&foreground.process);
    record(conn, ts, &foreground.process, &foreground.title)
}

/// The watcher loop. It returns when `stop` says so.
pub fn run(conn: &mut Connection, stop: &(dyn Fn() -> bool + Send + Sync), tick_secs: u64) {
    let every = std::time::Duration::from_secs(tick_secs.max(1));
    loop {
        if stop() {
            return;
        }
        let _ = tick(conn, db::now());
        let step = std::time::Duration::from_millis(100);
        let mut waited = std::time::Duration::ZERO;
        while waited < every {
            if stop() {
                return;
            }
            std::thread::sleep(step.min(every - waited));
            waited += step;
        }
    }
}
