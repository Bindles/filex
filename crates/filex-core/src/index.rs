//! The scan: walks a root, upserts files, keeps identity, writes events.

use crate::db::{self, now};
use crate::fsid;
use crate::{projects, snapshots};
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::Read;
use std::path::Path;

pub struct Report {
    pub scanned: usize,
    pub added: usize,
    pub changed: usize,
    pub moved: usize,
    pub missing: usize,
}

/// Extensions whose text we put into the search index.
const TEXT_EXT: &[&str] = &[
    "md", "txt", "rs", "toml", "json", "js", "ts", "html", "css", "py", "sql", "yml", "yaml", "sh",
    "ps1", "csv",
];

const BODY_LIMIT: u64 = 32 * 1024;

pub(crate) fn skip_dir(name: &str) -> bool {
    matches!(
        name,
        "node_modules"
            | "target"
            | "dist"
            | ".git"
            | "AppData"
            | "$RECYCLE.BIN"
            | "System Volume Information"
    )
}

const HASH_LIMIT: u64 = 64 * 1024 * 1024;
const HEAD_BYTES: usize = 64 * 1024;
const STREAM_THRESHOLD: u64 = 1024 * 1024;

/// What one open of a file gives: its stable id, its content hash and, for a
/// text file, the first 32 KB of text. The scan opens each new or changed file
/// once for all three, not once per value. Files up to 1 MB are read in one
/// buffer; larger files stream the hash with a 64 KB buffer, so eight workers
/// hold a few megabytes each, not 64 MB each.
struct OpenedFile {
    fid: Option<String>,
    hash: Option<String>,
    body: Option<String>,
    /// Agent content signature from the same bytes; avoids a second open.
    writer: Option<String>,
}

fn open_with_content(path: &Path, size: u64, want_body: bool) -> OpenedFile {
    let Ok(mut file) = std::fs::File::open(path) else {
        return OpenedFile {
            fid: None,
            hash: None,
            body: None,
            writer: None,
        };
    };
    let fid = fsid::file_id_of(&file);
    if size > HASH_LIMIT {
        let mut head = Vec::with_capacity(HEAD_BYTES);
        let ok = (&mut file)
            .take(HEAD_BYTES as u64)
            .read_to_end(&mut head)
            .is_ok();
        let writer = if ok {
            crate::writer::signature_of_bytes(&head)
        } else {
            None
        };
        let body = if want_body && ok {
            let end = head.len().min(BODY_LIMIT as usize);
            Some(String::from_utf8_lossy(&head[..end]).to_string())
        } else {
            None
        };
        return OpenedFile {
            fid,
            hash: None,
            body,
            writer,
        };
    }

    // Read a bounded prefix: small files finish here in one pass.
    let mut prefix = Vec::with_capacity((size as usize).min(64 * 1024));
    if (&mut file)
        .take(STREAM_THRESHOLD + 1)
        .read_to_end(&mut prefix)
        .is_err()
    {
        return OpenedFile {
            fid,
            hash: None,
            body: None,
            writer: None,
        };
    }
    let head_end = prefix.len().min(HEAD_BYTES);
    let writer = crate::writer::signature_of_bytes(&prefix[..head_end]);
    let body = if want_body {
        let end = prefix.len().min(BODY_LIMIT as usize);
        Some(String::from_utf8_lossy(&prefix[..end]).to_string())
    } else {
        None
    };
    let mut hasher = Sha256::new();
    hasher.update(&prefix);
    let mut total = prefix.len() as u64;
    if total > STREAM_THRESHOLD {
        let mut buf = [0u8; 64 * 1024];
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    total += n as u64;
                    if total > HASH_LIMIT {
                        return OpenedFile {
                            fid,
                            hash: None,
                            body,
                            writer,
                        };
                    }
                    hasher.update(&buf[..n]);
                }
                Err(_) => {
                    return OpenedFile {
                        fid,
                        hash: None,
                        body,
                        writer,
                    };
                }
            }
        }
    }
    OpenedFile {
        fid,
        hash: Some(format!("{:x}", hasher.finalize())),
        body,
        writer,
    }
}

pub(crate) fn read_body(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.by_ref().take(BODY_LIMIT).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).to_string())
}

/// The search table is keyed by file id, so one row is one file. A lookup by
/// path would scan the whole table, which is far too slow at 100,000 files.
/// Adds a search row for a file id that has none yet.
pub(crate) fn insert_fts(conn: &Connection, file_id: i64, path: &str, body: &str) -> Result<()> {
    conn.prepare_cached("INSERT INTO files_fts(rowid, path, body) VALUES (?1, ?2, ?3)")?
        .execute(params![file_id, path, body])?;
    Ok(())
}

pub(crate) fn delete_fts(conn: &Connection, file_id: i64) -> Result<()> {
    conn.prepare_cached("DELETE FROM files_fts WHERE rowid = ?1")?
        .execute(params![file_id])?;
    Ok(())
}

pub(crate) fn index_fts(conn: &Connection, file_id: i64, path: &str, body: &str) -> Result<()> {
    delete_fts(conn, file_id)?;
    insert_fts(conn, file_id, path, body)
}

pub(crate) fn is_text(ext: &str) -> bool {
    TEXT_EXT.contains(&ext)
}

pub(crate) fn add_event(
    conn: &Connection,
    ts: i64,
    kind: &str,
    source: &str,
    file_id: Option<i64>,
    project_id: Option<i64>,
    path: &str,
    from_path: Option<&str>,
) -> Result<()> {
    // Attribution: the live foreground process when there is one, else a
    // content signature, else `unknown`. Only change lines carry a writer.
    let writer = if matches!(kind, "write" | "move" | "rename" | "create" | "delete") {
        let process = crate::foreground::current_process();
        Some(crate::writer::attribute(
            Some(Path::new(path)),
            process.as_deref(),
        ))
    } else {
        None
    };
    add_event_with(
        conn, ts, kind, source, file_id, project_id, path, from_path, writer,
    )?;
    db::touch_project(conn, project_id, ts)?;
    Ok(())
}

/// Writes an event with the writer already decided. The scan uses the content
/// it read for the hash and text, so it does not reopen the file for a marker.
/// This does not move `projects.last_alive`: call `db::touch_project` (or pass
/// the project id to `add_event`) in the same transaction.
pub(crate) fn add_event_with(
    conn: &Connection,
    ts: i64,
    kind: &str,
    source: &str,
    file_id: Option<i64>,
    project_id: Option<i64>,
    path: &str,
    from_path: Option<&str>,
    writer: Option<String>,
) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO events(ts, kind, source, file_id, project_id, path, from_path, writer)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?
    .execute(params![
        ts, kind, source, file_id, project_id, path, from_path, writer
    ])?;
    Ok(())
}

/// One separator on Windows, so a scan of `C:/x` and a scan of `C:\x` are the
/// same scan. Without this the path strings differ, and a scan reports every
/// file as moved when only the slashes changed.
///
/// The drive letter is upper case for the same reason: the journal writes
/// `C:\x`, and `c:\x` would be a second row for one file.
pub(crate) fn plain(path: &Path) -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy().replace('/', "\\");
        let mut chars: Vec<char> = text.chars().collect();
        if chars.len() >= 2 && chars[0].is_ascii_lowercase() && chars[1] == ':' {
            chars[0] = chars[0].to_ascii_uppercase();
        }
        std::path::PathBuf::from(chars.into_iter().collect::<String>())
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

/// The folders a scan has covered. The watcher keeps changes inside them.
/// `filexd roots` and the window read this list; `filexd exclude` holds the skip patterns.
pub fn roots(conn: &Connection) -> Result<Vec<std::path::PathBuf>> {
    let Some(text) = db::get_meta(conn, "scan.roots")? else {
        return Ok(Vec::new());
    };
    let list: Vec<String> = serde_json::from_str(&text).unwrap_or_default();
    Ok(list.into_iter().map(std::path::PathBuf::from).collect())
}

/// Adds a folder to the watched list, once. Case does not make two folders.
pub fn remember_root(conn: &Connection, root: &Path) -> Result<()> {
    let text = plain(root).to_string_lossy().to_string();
    let mut list: Vec<String> = roots(conn)?
        .into_iter()
        .map(|root| root.to_string_lossy().to_string())
        .collect();
    if list.iter().any(|known| known.eq_ignore_ascii_case(&text)) {
        return Ok(());
    }
    list.push(text);
    db::set_meta(conn, "scan.roots", &serde_json::to_string(&list)?)?;
    Ok(())
}

/// Removes a folder from the watched list. Returns true when it was there.
pub fn forget_root(conn: &Connection, root: &Path) -> Result<bool> {
    let text = plain(root).to_string_lossy().to_string();
    let mut list: Vec<String> = roots(conn)?
        .into_iter()
        .map(|root| root.to_string_lossy().to_string())
        .collect();
    let before = list.len();
    list.retain(|known| !known.eq_ignore_ascii_case(&text));
    if list.len() == before {
        return Ok(false);
    }
    db::set_meta(conn, "scan.roots", &serde_json::to_string(&list)?)?;
    Ok(true)
}

/// The patterns a scan and the watcher leave out. A pattern is a folder name,
/// a path prefix, or a name with `*` wildcards. Case does not matter.
pub fn exclusions(conn: &Connection) -> Result<Vec<String>> {
    let Some(text) = db::get_meta(conn, "scan.exclude")? else {
        return Ok(Vec::new());
    };
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

/// Adds one exclusion pattern, once.
pub fn exclude(conn: &Connection, pattern: &str) -> Result<()> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Ok(());
    }
    let mut list = exclusions(conn)?;
    if list.iter().any(|known| known.eq_ignore_ascii_case(pattern)) {
        return Ok(());
    }
    list.push(pattern.to_string());
    db::set_meta(conn, "scan.exclude", &serde_json::to_string(&list)?)?;
    Ok(())
}

/// Removes one exclusion pattern. Returns true when it was there.
pub fn unexclude(conn: &Connection, pattern: &str) -> Result<bool> {
    let pattern = pattern.trim();
    let mut list = exclusions(conn)?;
    let before = list.len();
    list.retain(|known| !known.eq_ignore_ascii_case(pattern));
    if list.len() == before {
        return Ok(false);
    }
    db::set_meta(conn, "scan.exclude", &serde_json::to_string(&list)?)?;
    Ok(true)
}

/// True when `path` matches one of the patterns. A pattern with no `*` matches
/// a whole path, a path below it, or one of its folders by name.
pub fn excluded(path: &str, patterns: &[String]) -> bool {
    if patterns.is_empty() {
        return false;
    }
    let path = path.replace('/', "\\").to_lowercase();
    patterns.iter().any(|pattern| {
        let pattern = pattern.replace('/', "\\").to_lowercase();
        if pattern.is_empty() {
            return false;
        }
        if pattern.contains('*') {
            if pattern.contains('\\') {
                return glob(&path, &pattern);
            }
            // A bare name pattern matches one folder or file name, not a
            // substring: `*.log` must not catch a folder called `app.logs`.
            return path.split('\\').any(|part| glob(part, &pattern));
        }
        path == pattern
            || path.starts_with(&format!("{pattern}\\"))
            || path.split('\\').any(|part| part == pattern)
    })
}

/// `*` matches any run of characters; every other character is itself.
fn glob(text: &str, pattern: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let pattern: Vec<char> = pattern.chars().collect();
    let (mut ti, mut pi, mut star, mut mark) = (0usize, 0usize, None, 0usize);
    while ti < text.len() {
        if pi < pattern.len() && pattern[pi] == text[ti] {
            ti += 1;
            pi += 1;
        } else if pi < pattern.len() && pattern[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(at) = star {
            pi = at + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < pattern.len() && pattern[pi] == '*' {
        pi += 1;
    }
    pi == pattern.len()
}

/// Fills the search table again from the files themselves, in pages, so a big
/// index costs no more memory. Runs only after a rebuilt search table.
fn refill_search(conn: &Connection) -> Result<()> {
    let mut last = 0i64;
    loop {
        let page: Vec<(i64, String, Option<String>)> = {
            let mut stmt = conn.prepare(
                "SELECT id, path, ext FROM files WHERE missing = 0 AND id > ?1
                 ORDER BY id LIMIT 1000",
            )?;
            let rows = stmt.query_map(params![last], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if page.is_empty() {
            return Ok(());
        }
        for (id, path, ext) in page {
            last = id;
            if TEXT_EXT.contains(&ext.unwrap_or_default().as_str()) {
                if let Some(body) = read_body(Path::new(&path)) {
                    insert_fts(conn, id, &path, &body)?;
                }
            }
        }
    }
}

/// Scans `root`, then writes the new state. Files are never changed on disk.
pub fn scan(conn: &mut Connection, root: &Path, data_dir: &Path, budget: i64) -> Result<Report> {
    scan_with(conn, root, data_dir, budget, true)
}

/// A targeted rescan of one branch: the same walk, without adding the branch
/// to the watched roots.
pub(crate) fn rescan_branch(conn: &mut Connection, root: &Path, data_dir: &Path) -> Result<Report> {
    let budget = crate::default_budget(root);
    scan_with(conn, root, data_dir, budget, false)
}

/// One file the walk, or the MFT fast path, has found and measured.
pub(crate) struct ScannedFile {
    pub path: String,
    pub size: i64,
    pub mtime: i64,
    /// Known by the MFT fast path; the plain walk leaves it empty and the scan
    /// reads it from the same open handle as the content.
    pub fid: Option<String>,
}

fn scan_with(
    conn: &mut Connection,
    root: &Path,
    data_dir: &Path,
    budget: i64,
    remember: bool,
) -> Result<Report> {
    let plain_root = plain(root);
    let root = plain_root.as_path();
    // Read once: the walk must not query for every folder it meets.
    let patterns = exclusions(conn)?;

    let entries = walkdir::WalkDir::new(root)
        .max_depth(12)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() > 0 && excluded(&e.path().to_string_lossy(), &patterns) {
                return false;
            }
            e.depth() == 0
                || !(e.file_type().is_dir()
                    && e.file_name()
                        .to_str()
                        .map(|n| n.starts_with('.') || skip_dir(n))
                        .unwrap_or(false))
        })
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|entry| {
            let path = entry.path();
            let meta = entry.metadata().ok()?;
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            Some(ScannedFile {
                path: path.to_string_lossy().to_string(),
                size: meta.len() as i64,
                mtime,
                fid: None,
            })
        });

    scan_files(conn, root, data_dir, budget, remember, entries)
}

/// A changed or new file that needs one open for id, hash and text.
struct Pending {
    path: String,
    size: i64,
    mtime: i64,
    fid_hint: Option<String>,
    project_id: Option<i64>,
    ext: String,
    want_body: bool,
    existing: Option<(i64, Option<String>)>,
}

/// The shared scan body: a list of found files becomes rows, events, search
/// rows and copies. The plain walk and the MFT fast path both end here, so
/// they cannot drift apart.
pub(crate) fn scan_files<I>(
    conn: &mut Connection,
    root: &Path,
    data_dir: &Path,
    budget: i64,
    remember: bool,
    entries: I,
) -> Result<Report>
where
    I: IntoIterator<Item = ScannedFile>,
{
    let plain_root = plain(root);
    let root = plain_root.as_path();
    // A folder that is not there (offline share, removed drive, typo) must not
    // scan as an empty folder: that would mark every indexed file below it
    // missing. Say so and change nothing.
    if !root.is_dir() {
        anyhow::bail!("folder not found: {}", root.display());
    }
    projects::resolve(conn, root, 4)?;
    let patterns = exclusions(conn)?;

    let ts = now();
    let mut report = Report {
        scanned: 0,
        added: 0,
        changed: 0,
        moved: 0,
        missing: 0,
    };
    let mut seen: HashSet<String> = HashSet::new();
    // Projects with a new event in this scan; their cached last-alive moves to
    // this scan's ts once, not once per file.
    let mut touched_projects: HashSet<i64> = HashSet::new();

    // Project lookup: one map from root (lower case, no trailing slash) to id.
    // Testing every project against every file is quadratic: 20,000 projects ×
    // 1,000,000 files. Walking up the file's parents costs a few map lookups.
    let roots: std::collections::HashMap<String, (usize, i64)> = {
        let mut map: std::collections::HashMap<String, (usize, i64)> =
            std::collections::HashMap::new();
        for p in projects::all(conn)? {
            let full = p.root.to_string_lossy().to_lowercase();
            let root = if full.len() > 3 {
                full.trim_end_matches('\\').trim_end_matches('/')
            } else {
                full.as_str()
            };
            let len = root.len();
            map.entry(root.to_string())
                .and_modify(|(best, id)| {
                    if len > *best {
                        *best = len;
                        *id = p.id;
                    }
                })
                .or_insert((len, p.id));
        }
        map
    };
    let project_of = |path_lower: &str| -> Option<i64> {
        let mut at = path_lower.len();
        loop {
            let cut = path_lower[..at].rfind(|c| c == '\\' || c == '/')?;
            if cut == 0 {
                return None;
            }
            let dir = &path_lower[..cut];
            if let Some((_, id)) = roots.get(dir) {
                return Some(*id);
            }
            if cut <= 2 {
                return None;
            }
            at = cut;
        }
    };

    let tx = conn.transaction()?;
    // Set when the search table was rebuilt: every file needs its text again,
    // wherever it lives, not just under this root. One pass, one time.
    let refill = db::get_meta(&tx, "fts_dirty")?.as_deref() == Some("1");
    if refill {
        refill_search(&tx)?;
    }

    // Each chunk of files is handled in two steps: unchanged rows are updated
    // at once; new and changed files open and hash on worker threads, then
    // write rows on this thread. SQLite stays single-threaded and memory stays
    // bounded to one chunk.
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 8);
    let mut entries = entries.into_iter();
    loop {
        // Cap each chunk by file count and by stored text size: at most 8 MB
        // of bodies (or 8,192 files) waits in memory for the write pass.
        let mut chunk: Vec<ScannedFile> = Vec::new();
        let mut body_bytes: u64 = 0;
        while let Some(entry) = entries.next() {
            body_bytes += entry.size.clamp(0, BODY_LIMIT as i64) as u64;
            chunk.push(entry);
            if chunk.len() >= 8192 || body_bytes >= 8 * 1024 * 1024 {
                break;
            }
        }
        if chunk.is_empty() {
            break;
        }
        let mut pending: Vec<Pending> = Vec::with_capacity(chunk.len());
        for entry in chunk {
            let path_str = entry.path;
            let size = entry.size;
            let mtime = entry.mtime;
            let fid_hint = entry.fid;
            let path = Path::new(&path_str);
            if excluded(&path_str, &patterns) {
                continue;
            }
            let lower = path_str.to_lowercase();
            let project_id = project_of(&lower);
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();

            report.scanned += 1;
            seen.insert(path_str.clone());

            let existing: Option<(i64, i64, i64, Option<String>)> = tx
                .prepare_cached("SELECT id, size, mtime, hash FROM files WHERE path = ?1")?
                .query_row(params![path_str], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })
                .optional()?;

            if let Some((id, old_size, old_mtime, old_hash)) = existing {
                if old_size == size && old_mtime == mtime {
                    // Unchanged: no file open, no hash, no text read. The row
                    // keeps its stored file id; a file deleted and recreated in
                    // the same second with the same size keeps the old id.
                    if let Some(fid) = &fid_hint {
                        tx.prepare_cached(
                            "UPDATE files SET last_seen = ?1, missing = 0, fid = ?2 WHERE id = ?3",
                        )?
                        .execute(params![ts, fid, id])?;
                    } else {
                        tx.prepare_cached(
                            "UPDATE files SET last_seen = ?1, missing = 0 WHERE id = ?2",
                        )?
                        .execute(params![ts, id])?;
                    }
                    continue;
                }
                pending.push(Pending {
                    path: path_str,
                    size,
                    mtime,
                    fid_hint,
                    project_id,
                    want_body: TEXT_EXT.contains(&ext.as_str()),
                    ext,
                    existing: Some((id, old_hash)),
                });
                continue;
            }

            pending.push(Pending {
                path: path_str,
                size,
                mtime,
                fid_hint,
                project_id,
                want_body: TEXT_EXT.contains(&ext.as_str()),
                ext,
                existing: None,
            });
        }

        // One open per file for id, hash and text, across worker threads.
        let mut opened: Vec<Option<OpenedFile>> = (0..pending.len()).map(|_| None).collect();
        if threads <= 1 || pending.len() <= 1 {
            for (item, slot) in pending.iter().zip(opened.iter_mut()) {
                *slot = Some(open_with_content(
                    Path::new(&item.path),
                    item.size as u64,
                    item.want_body,
                ));
            }
        } else {
            let per = pending.len().div_ceil(threads);
            std::thread::scope(|scope| {
                for (items, slots) in pending.chunks(per).zip(opened.chunks_mut(per)) {
                    scope.spawn(move || {
                        for (item, slot) in items.iter().zip(slots.iter_mut()) {
                            *slot = Some(open_with_content(
                                Path::new(&item.path),
                                item.size as u64,
                                item.want_body,
                            ));
                        }
                    });
                }
            });
        }

        let process = crate::foreground::current_process();
        for (item, slot) in pending.into_iter().zip(opened) {
            let Some(opened) = slot else { continue };
            let path = Path::new(&item.path);
            let size = item.size;
            let mtime = item.mtime;
            let want_body = item.want_body;
            let ext = item.ext;
            let project_id = item.project_id;
            let fid_hint = item.fid_hint;

            if let Some((id, old_hash)) = item.existing {
                let new_hash = opened.hash;
                if new_hash.is_some() && new_hash == old_hash {
                    tx.prepare_cached(
                        "UPDATE files SET mtime = ?1, last_seen = ?2, missing = 0 WHERE id = ?3",
                    )?
                    .execute(params![mtime, ts, id])?;
                    continue;
                }
                let fid = fid_hint
                    .or(opened.fid)
                    .unwrap_or_else(|| fsid::fallback_id(path));
                // A real change: keep a copy of the bytes as they are now.
                snapshots::checkpoint_with_budget(&tx, data_dir, id, path, size, "change", budget)?;
                tx.prepare_cached(
                    "UPDATE files SET size = ?1, mtime = ?2, hash = ?3, last_seen = ?4,
                     missing = 0, ext = ?5, fid = ?6, project_id = ?7 WHERE id = ?8",
                )?
                .execute(params![size, mtime, new_hash, ts, ext, fid, project_id, id])?;
                if want_body {
                    if let Some(body) = opened.body {
                        index_fts(&tx, id, &item.path, &body)?;
                    }
                } else {
                    // No longer a text file: drop its old search row.
                    delete_fts(&tx, id)?;
                }
                let writer = Some(crate::writer::attribute_with(
                    process.as_deref(),
                    opened.writer,
                ));
                add_event_with(
                    &tx,
                    ts,
                    "write",
                    "scan",
                    Some(id),
                    project_id,
                    &item.path,
                    None,
                    writer,
                )?;
                if let Some(pid) = project_id {
                    touched_projects.insert(pid);
                }
                report.changed += 1;
                continue;
            }

            // A known file number at a new path is a move.
            let fid = fid_hint
                .or(opened.fid)
                .unwrap_or_else(|| fsid::fallback_id(path));
            let moved_from: Option<(i64, String)> = tx
                .prepare_cached("SELECT id, path FROM files WHERE fid = ?1 LIMIT 1")?
                .query_row(params![fid], |row| Ok((row.get(0)?, row.get(1)?)))
                .optional()?;

            if let Some((id, old_path)) = moved_from {
                tx.prepare_cached(
                    "UPDATE files SET path = ?1, size = ?2, mtime = ?3, last_seen = ?4,
                     missing = 0, ext = ?5, project_id = ?6, fid = ?7 WHERE id = ?8",
                )?
                .execute(params![
                    item.path, size, mtime, ts, ext, project_id, fid, id
                ])?;
                if want_body {
                    // The old path's search row must point at the new path even
                    // when the file cannot be read.
                    let body = opened.body.unwrap_or_default();
                    index_fts(&tx, id, &item.path, &body)?;
                } else {
                    // No longer a text file: drop its old search row.
                    delete_fts(&tx, id)?;
                }
                let writer = Some(crate::writer::attribute_with(
                    process.as_deref(),
                    opened.writer,
                ));
                add_event_with(
                    &tx,
                    ts,
                    "move",
                    "scan",
                    Some(id),
                    project_id,
                    &item.path,
                    Some(&old_path),
                    writer,
                )?;
                if let Some(pid) = project_id {
                    touched_projects.insert(pid);
                }
                report.moved += 1;
                continue;
            }

            tx.prepare_cached(
                "INSERT INTO files(fid, path, size, mtime, ext, hash, project_id,
                                   first_seen, last_seen, missing)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, 0)",
            )?
            .execute(params![
                fid,
                item.path,
                size,
                mtime,
                ext,
                opened.hash,
                project_id,
                ts
            ])?;
            let id = tx.last_insert_rowid();
            if want_body {
                if let Some(body) = opened.body {
                    insert_fts(&tx, id, &item.path, &body)?;
                }
            }
            let writer = Some(crate::writer::attribute_with(
                process.as_deref(),
                opened.writer,
            ));
            add_event_with(
                &tx,
                ts,
                "write",
                "scan",
                Some(id),
                project_id,
                &item.path,
                None,
                writer,
            )?;
            if let Some(pid) = project_id {
                touched_projects.insert(pid);
            }
            report.added += 1;
        }
    }

    for project_id in touched_projects {
        db::touch_project(&tx, Some(project_id), ts)?;
    }

    // Anything under the root that the walk did not see has gone.
    let root_str = root.to_string_lossy().to_lowercase();
    let root_with_sep = if root_str.ends_with('\\') {
        root_str.clone()
    } else {
        format!("{root_str}\\")
    };
    let known: Vec<(i64, String)> = {
        let mut stmt = tx.prepare("SELECT id, path FROM files WHERE missing = 0")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (id, path) in known {
        let lower = path.to_lowercase();
        let under = lower == root_str || lower.starts_with(&root_with_sep);
        if !under || seen.contains(&path) {
            continue;
        }
        tx.prepare_cached("UPDATE files SET missing = 1 WHERE id = ?1")?
            .execute(params![id])?;
        add_event(&tx, ts, "missing", "scan", Some(id), None, &path, None)?;
        report.missing += 1;
    }

    // A scan is the one writer that can make the cached live count exact
    // again; the walk already paid for the file table, so count it here.
    db::recount_live(&tx)?;
    db::set_meta(&tx, "last_scan", &ts.to_string())?;
    if remember {
        remember_root(&tx, root)?;
    }
    if refill {
        db::set_meta(&tx, "fts_dirty", "0")?;
    }
    tx.commit()?;

    snapshots::prune(conn, data_dir, budget)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline;

    #[test]
    fn the_search_row_follows_the_file_id() {
        let conn = db::open_memory().unwrap();
        conn.execute(
            "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen)
             VALUES ('v:1', 'C:/a.md', 1, 0, 0, 0)",
            [],
        )
        .unwrap();
        let id = conn.last_insert_rowid();

        index_fts(&conn, id, "C:/a.md", "alpha beta").unwrap();
        assert_eq!(timeline::search(&conn, "alpha", 10).unwrap().len(), 1);

        // The same file, new bytes: one row, not two.
        index_fts(&conn, id, "C:/a.md", "gamma").unwrap();
        assert_eq!(timeline::search(&conn, "alpha", 10).unwrap().len(), 0);
        assert_eq!(timeline::search(&conn, "gamma", 10).unwrap().len(), 1);
    }
}
