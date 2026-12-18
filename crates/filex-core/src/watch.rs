//! The live watcher: journal records become rows, events and a moving cursor.
//!
//! W1 read the journal. This module decides what a record means, gives it a
//! path, and writes the file row, the event and the cursor in one transaction.
//! A crash between two reads can then never skip a change: the stored cursor
//! moves only with the rows it belongs to.
//!
//! Two limits are named, never hidden:
//!
//! - Without admin, Windows sends no names. A live file is named by its number,
//!   a known file from the index, and a deleted one from the folder cache.
//! - A journal that wrapped or was recreated has lost records. The watched
//!   folders are walked again and the ledger gets one `gap` line. No guess.

use crate::db::now;
use crate::fallback;
use crate::fsid;
use crate::index;
use crate::projects;
use crate::usn::{self, Cursor, FileRef, JournalData, Record};
use anyhow::{bail, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{HashMap, VecDeque};
use std::path::Path;

/// The pending-change ring. One file can change many times in one read, and
/// the ledger gets one line per file per read, from this fixed space.
const RING: usize = 8192;

/// A folder. Journal records for folders move the cache and the rows under
/// them, not a file row of their own.
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

// -------------------------------------------------------------- the meaning ---

/// What a record asks the path cache to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    /// The newest path: a create, a write, or the new name of a rename.
    New,
    /// The name before a rename. Never ask the file itself: it already moved.
    Old,
    /// The file is gone. The index holds the last path we saw.
    Gone,
}

/// One file, after a burst is folded down to one change.
#[derive(Clone, Debug)]
struct Change {
    fid: FileRef,
    parent: FileRef,
    old_parent: Option<FileRef>,
    name: String,
    old_name: Option<String>,
    attributes: u32,
    reason: u32,
    ts: i64,
}

impl Change {
    fn from_record(record: &Record) -> Self {
        let old = record.reason & usn::REASON_RENAME_OLD_NAME != 0;
        Self {
            fid: record.fid,
            parent: record.parent,
            old_parent: if old { Some(record.parent) } else { None },
            name: if old {
                String::new()
            } else {
                record.name.clone()
            },
            old_name: if old { Some(record.name.clone()) } else { None },
            attributes: record.attributes,
            reason: record.reason,
            ts: record.ts,
        }
    }

    fn merge(&mut self, record: &Record) {
        let old = record.reason & usn::REASON_RENAME_OLD_NAME != 0;
        if old {
            self.old_name = Some(record.name.clone());
            self.old_parent = Some(record.parent);
        } else {
            self.name = record.name.clone();
            self.parent = record.parent;
        }
        self.attributes |= record.attributes;
        self.reason |= record.reason;
        self.ts = record.ts;
    }
}

/// One line per file per read, from a fixed space. A file that changes ten
/// times in one read is one change, not ten. When the ring is full the oldest
/// change goes out at once, so memory never grows with the burst.
#[derive(Default)]
struct Ring {
    pending: HashMap<FileRef, Change>,
    order: VecDeque<FileRef>,
}

impl Ring {
    fn new() -> Self {
        Self {
            pending: HashMap::with_capacity(256),
            order: VecDeque::with_capacity(RING),
        }
    }

    /// Adds one record. Returns a change that had to go out now.
    fn push(&mut self, record: &Record) -> Option<Change> {
        if let Some(change) = self.pending.get_mut(&record.fid) {
            change.merge(record);
            return None;
        }
        let evicted = if self.pending.len() >= RING {
            let oldest = self.order.pop_front()?;
            self.pending.remove(&oldest)
        } else {
            None
        };
        self.order.push_back(record.fid);
        self.pending.insert(record.fid, Change::from_record(record));
        evicted
    }

    fn drain(&mut self) -> Vec<Change> {
        let mut out = Vec::with_capacity(self.pending.len());
        for fid in self.order.drain(..) {
            if let Some(change) = self.pending.remove(&fid) {
                out.push(change);
            }
        }
        out
    }
}

/// Folder numbers to paths, kept for one batch of reads.
///
/// This is the only name source for a deleted file, and for any file when the
/// journal is read without admin. A folder that moves or goes away is dropped.
#[derive(Default)]
pub struct PathCache {
    dirs: HashMap<FileRef, Option<String>>,
}

impl PathCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn dir(
        &mut self,
        fid: FileRef,
        lookup: &mut dyn FnMut(&FileRef) -> Option<String>,
    ) -> Option<String> {
        if let Some(found) = self.dirs.get(&fid) {
            return found.clone();
        }
        let found = lookup(&fid);
        self.dirs.insert(fid, found.clone());
        found
    }

    fn forget(&mut self, fid: FileRef) {
        self.dirs.remove(&fid);
    }

    fn forget_under(&mut self, dir: &str) {
        let mut prefix = dir.trim_end_matches('\\').to_lowercase();
        if prefix.is_empty() {
            self.dirs.clear();
            return;
        }
        prefix.push('\\');
        self.dirs.retain(|_, path| match path {
            Some(path) => !path.to_lowercase().starts_with(&prefix),
            None => true,
        });
    }
}

// ---------------------------------------------------------------- the place ---

/// The folders Filex watches, from `meta`. New changes are kept only inside
/// them, plus any file the index already knows: that is how a file that moved
/// out of a watched folder still gets its line.
struct Scope {
    roots: Vec<String>,
    exclude: Vec<String>,
}

impl Scope {
    fn load(conn: &Connection) -> Result<Self> {
        let mut roots: Vec<String> = index::roots(conn)?
            .iter()
            .map(|root| root.to_string_lossy().to_string())
            .collect();
        roots.sort_by_key(|root| std::cmp::Reverse(root.len()));
        Ok(Self {
            roots,
            exclude: index::exclusions(conn)?,
        })
    }

    fn root_of(&self, path: &str) -> Option<&str> {
        let lower = path.to_lowercase();
        self.roots
            .iter()
            .find(|root| {
                let root = root.to_lowercase();
                lower == root
                    || (lower.starts_with(&root)
                        && lower.as_bytes().get(root.len()) == Some(&b'\\'))
            })
            .map(String::as_str)
    }

    fn holds(&self, path: &str) -> bool {
        self.root_of(path).is_some()
    }

    /// The same folders the scan leaves out, below the root. The root itself
    /// is not checked: a temp folder may start with a dot.
    fn skip(&self, path: &str) -> bool {
        if index::excluded(path, &self.exclude) {
            return true;
        }
        let Some(root) = self.root_of(path) else {
            return false;
        };
        let rest = path.get(root.len()..).unwrap_or("");
        rest.split('\\')
            .any(|part| !part.is_empty() && (part.starts_with('.') || index::skip_dir(part)))
    }
}

/// Project roots, so a new file lands on its project without a query each.
struct Catalogue {
    roots: Vec<(String, i64)>,
}

impl Catalogue {
    fn load(conn: &Connection) -> Result<Self> {
        let mut roots: Vec<(String, i64)> = projects::all(conn)?
            .into_iter()
            .map(|project| (project.root.to_string_lossy().to_lowercase(), project.id))
            .collect();
        roots.sort_by_key(|(root, _)| std::cmp::Reverse(root.len()));
        Ok(Self { roots })
    }

    fn id_of(&self, path: &str) -> Option<i64> {
        let lower = path.to_lowercase();
        self.roots
            .iter()
            .find(|(root, _)| {
                lower.starts_with(root) && lower.as_bytes().get(root.len()) == Some(&b'\\')
            })
            .map(|(_, id)| *id)
    }
}

struct Row {
    id: i64,
    path: String,
    size: i64,
    missing: i64,
}

fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('\\') {
        format!("{dir}{name}")
    } else {
        format!("{dir}\\{name}")
    }
}

fn parent_of(path: &str) -> &str {
    match path.rfind('\\') {
        Some(at) => &path[..at],
        None => "",
    }
}

fn index_path(conn: &Connection, fid_text: &str) -> Option<String> {
    conn.query_row(
        "SELECT path FROM files WHERE fid = ?1 ORDER BY missing ASC, last_seen DESC LIMIT 1",
        [fid_text],
        |row| row.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn row_of(conn: &Connection, fid_text: &str, path: &str) -> Result<Option<Row>> {
    let by_fid = conn
        .query_row(
            "SELECT id, path, size, missing FROM files WHERE fid = ?1
             ORDER BY missing ASC, last_seen DESC LIMIT 1",
            [fid_text],
            |row| {
                Ok(Row {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    size: row.get(2)?,
                    missing: row.get(3)?,
                })
            },
        )
        .optional()?;
    if by_fid.is_some() {
        return Ok(by_fid);
    }
    Ok(conn
        .query_row(
            "SELECT id, path, size, missing FROM files WHERE path = ?1",
            [path],
            |row| {
                Ok(Row {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    size: row.get(2)?,
                    missing: row.get(3)?,
                })
            },
        )
        .optional()?)
}

/// Cheapest source first for the name a record needs.
fn locate(
    conn: &Connection,
    cache: &mut PathCache,
    lookup: &mut dyn FnMut(&FileRef) -> Option<String>,
    fid: FileRef,
    fid_text: &str,
    parent: FileRef,
    name: &str,
    ask: Ask,
) -> Option<String> {
    let named = if name.is_empty() {
        None
    } else {
        cache.dir(parent, lookup).map(|dir| join(&dir, name))
    };
    match ask {
        Ask::Gone => index_path(conn, fid_text).or(named),
        Ask::Old => named.or_else(|| index_path(conn, fid_text)),
        Ask::New => named
            .or_else(|| lookup(&fid))
            .or_else(|| index_path(conn, fid_text)),
    }
}

/// The one kind the ledger shows for a change, from the bits it carries.
fn kind_of(reason: u32, from: Option<&str>, to: &str) -> &'static str {
    if reason & usn::REASON_FILE_DELETE != 0 {
        return "delete";
    }
    if reason & (usn::REASON_RENAME_OLD_NAME | usn::REASON_RENAME_NEW_NAME) != 0 {
        return match from {
            Some(old) if !parent_of(old).eq_ignore_ascii_case(parent_of(to)) => "move",
            _ => "rename",
        };
    }
    if reason & usn::REASON_FILE_CREATE != 0 {
        return "create";
    }
    if reason
        & (usn::REASON_DATA_OVERWRITE
            | usn::REASON_DATA_EXTEND
            | usn::REASON_DATA_TRUNCATION
            | usn::REASON_BASIC_INFO_CHANGE
            | 0x0020_0000)
        != 0
    {
        return "write";
    }
    "other"
}

fn file_facts(path: &str) -> Option<(i64, i64)> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_secs() as i64)
        .unwrap_or(0);
    Some((meta.len() as i64, mtime))
}

/// A folder moved: the rows below it move with it. One scan of the table, and
/// the search rows get the new path too, so a search still finds the file.
fn rewrite_under(conn: &Connection, old: &str, new: &str) -> Result<usize> {
    if old.is_empty() || old.eq_ignore_ascii_case(new) {
        return Ok(0);
    }
    // `new` plus the old path from the separator on, so the child keeps it.
    let from = old.len() as i64 + 1;
    let rows = conn.execute(
        "UPDATE files SET path = ?1 || substr(path, ?2)
         WHERE substr(path, 1, ?2 - 1) = ?3",
        params![new, from, old],
    )?;
    conn.execute(
        "UPDATE files_fts SET path = ?1 || substr(path, ?2)
         WHERE substr(path, 1, ?2 - 1) = ?3",
        params![new, from, old],
    )?;
    Ok(rows)
}

/// A folder moved without a name for where it was. Walk the new folder and put
/// every known file back under its real path. A file number survives the move,
/// so the row is found and fixed. Nothing is written to disk.
fn repair_under(conn: &Connection, dir: &str) -> Result<usize> {
    let mut fixed = 0usize;
    let walk = walkdir::WalkDir::new(dir)
        .max_depth(24)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || !(entry.file_type().is_dir()
                    && entry
                        .file_name()
                        .to_str()
                        .map(|name| name.starts_with('.') || index::skip_dir(name))
                        .unwrap_or(false))
        })
        .filter_map(|entry| entry.ok());
    for entry in walk {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path().to_string_lossy().to_string();
        let Some(fid) = fsid::file_id(entry.path()) else {
            continue;
        };
        let was_missing: i64 = conn.query_row(
            "SELECT COUNT(*) FROM files
             WHERE fid = ?1 AND path <> ?2 AND missing <> 0",
            params![&fid, &path],
            |row| row.get(0),
        )?;
        let updated = conn.execute(
            "UPDATE files SET path = ?1, missing = 0, last_seen = ?2
             WHERE fid = ?3 AND path <> ?1",
            params![&path, now(), &fid],
        )?;
        if updated == 0 {
            continue;
        }
        if was_missing > 0 {
            crate::db::adjust_live(conn, was_missing)?;
        }
        fixed += 1;
        let id: Option<i64> = conn
            .query_row("SELECT id FROM files WHERE path = ?1", [&path], |row| {
                row.get(0)
            })
            .optional()?;
        if let Some(id) = id {
            conn.execute(
                "UPDATE files_fts SET path = ?1 WHERE rowid = ?2",
                params![&path, id],
            )?;
        }
    }
    Ok(fixed)
}

// ------------------------------------------------------------------- result ---

/// What one batch of records did. Counts are the truth the CLI prints.
#[derive(Clone, Debug, Default)]
pub struct Applied {
    pub records: usize,
    pub changes: usize,
    pub created: usize,
    pub updated: usize,
    pub deleted: usize,
    pub ignored: usize,
    pub outside: usize,
    pub unresolved: usize,
    pub events: usize,
    pub next_usn: i64,
    pub lines: Vec<(String, String)>,
}

impl Applied {
    fn add(&mut self, other: &Applied) {
        self.records += other.records;
        self.changes += other.changes;
        self.created += other.created;
        self.updated += other.updated;
        self.deleted += other.deleted;
        self.ignored += other.ignored;
        self.outside += other.outside;
        self.unresolved += other.unresolved;
        self.events += other.events;
        self.next_usn = other.next_usn;
        let room = 32usize.saturating_sub(self.lines.len());
        self.lines.extend(other.lines.iter().take(room).cloned());
    }
}

// --------------------------------------------------------------- the writing ---

/// One record in the ledger, one row in the index, one cursor move.
fn apply_change(
    conn: &Connection,
    scope: &Scope,
    catalogue: &Catalogue,
    cache: &mut PathCache,
    lookup: &mut dyn FnMut(&FileRef) -> Option<String>,
    serial: u32,
    source: &str,
    change: &Change,
    stats: &mut Applied,
) -> Result<()> {
    stats.changes += 1;
    let fid_text = change.fid.fid(serial);
    let renaming = change.reason & (usn::REASON_RENAME_OLD_NAME | usn::REASON_RENAME_NEW_NAME) != 0;
    let deleting = change.reason & usn::REASON_FILE_DELETE != 0;

    let to = locate(
        conn,
        cache,
        lookup,
        change.fid,
        &fid_text,
        change.parent,
        &change.name,
        if deleting { Ask::Gone } else { Ask::New },
    );
    let from = if renaming {
        match &change.old_name {
            Some(name) if !name.is_empty() => locate(
                conn,
                cache,
                lookup,
                change.fid,
                &fid_text,
                change.old_parent.unwrap_or(change.parent),
                name,
                Ask::Old,
            ),
            _ => index_path(conn, &fid_text),
        }
    } else {
        None
    };

    // A folder is not a file row. A move takes its children with it.
    if change.attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        // The journal writes an old name and then a new one. The new one is
        // where the rename is done, so only it repairs rows and writes a line.
        if renaming && change.reason & usn::REASON_RENAME_NEW_NAME == 0 {
            cache.forget(change.fid);
            stats.ignored += 1;
            return Ok(());
        }
        let ts = if change.ts > 0 { change.ts } else { now() };
        // A folder is gone: its rows go with it. The journal reports the
        // folder, not each child, so the rows below it are marked here.
        if deleting {
            if let Some(path) = to.as_deref() {
                if scope.holds(path) && !scope.skip(path) {
                    let prefix = format!("{}\\", path.trim_end_matches('\\'));
                    let hidden = conn.execute(
                        "UPDATE files SET missing = 1
                         WHERE missing = 0 AND lower(substr(path, 1, ?1)) = lower(?2)",
                        params![prefix.chars().count() as i64, &prefix],
                    )?;
                    crate::db::adjust_live(conn, -(hidden as i64))?;
                    index::add_event(
                        conn,
                        ts,
                        "delete",
                        source,
                        None,
                        catalogue.id_of(path),
                        path,
                        None,
                    )?;
                    stats.events += 1;
                    let line = ("delete".to_string(), path.to_string());
                    stats.lines.push(line);
                    if stats.lines.len() > 32 {
                        stats.lines.remove(0);
                    }
                }
            }
            if let Some(path) = to.as_deref() {
                cache.forget_under(path);
            }
            cache.forget(change.fid);
            stats.ignored += 1;
            return Ok(());
        }
        // One folder move is one line, even when the journal says it twice.
        let fresh = match (renaming, to.as_deref()) {
            (true, Some(new)) => conn
                .query_row(
                    "SELECT 1 FROM events WHERE kind = 'move' AND source = 'journal'
                     AND path = ?1 AND ts >= ?2 LIMIT 1",
                    params![new, ts.saturating_sub(10)],
                    |_| Ok(()),
                )
                .optional()?
                .is_none(),
            _ => true,
        };
        if fresh && renaming {
            match (from.as_deref(), to.as_deref()) {
                (Some(old), Some(new)) => {
                    rewrite_under(conn, old, new)?;
                }
                // Without admin there is no old name to cut. Each child is
                // still known by its number, so walk the new folder and fix
                // every row below it. One line says the folder moved.
                (None, Some(new)) => {
                    repair_under(conn, new)?;
                }
                _ => {}
            }
        }
        if let Some(path) = from.as_deref().or(to.as_deref()) {
            cache.forget_under(path);
        }
        cache.forget(change.fid);
        if fresh && renaming {
            if let Some(new) = to.as_deref() {
                if scope.holds(new) && !scope.skip(new) {
                    index::add_event(
                        conn,
                        ts,
                        "move",
                        source,
                        None,
                        catalogue.id_of(new),
                        new,
                        from.as_deref(),
                    )?;
                    stats.events += 1;
                    let line = ("move".to_string(), new.to_string());
                    stats.lines.push(line);
                    if stats.lines.len() > 32 {
                        stats.lines.remove(0);
                    }
                }
            }
        }
        stats.ignored += 1;
        return Ok(());
    }
    if renaming {
        cache.forget(change.fid);
        if let Some(old) = from.as_deref() {
            cache.forget_under(old);
        }
    }

    let Some(path) = to else {
        // No name for the file. If its folder is outside the watched folders,
        // the change was never ours to record.
        if let Some(dir) = cache.dir(change.parent, lookup) {
            if !scope.holds(&dir) {
                stats.outside += 1;
                return Ok(());
            }
        }
        stats.unresolved += 1;
        return Ok(());
    };
    let known = row_of(conn, &fid_text, &path)?;
    let in_scope = scope.holds(&path)
        || from.as_deref().map(|old| scope.holds(old)).unwrap_or(false)
        || known.is_some();
    if !in_scope {
        stats.outside += 1;
        return Ok(());
    }
    if scope.skip(&path) {
        stats.ignored += 1;
        return Ok(());
    }

    let mut kind = kind_of(change.reason, from.as_deref(), &path);
    if kind == "other" {
        stats.ignored += 1;
        return Ok(());
    }
    // The journal sends the create bit again on the record that closes the
    // file. One file was created, so the second line is a write.
    if kind == "create" {
        if let Some(row) = &known {
            if row.missing == 0 {
                kind = "write";
            }
        }
    }

    // A V4 record carries no time. The change is real, so it gets the clock.
    let ts = if change.ts > 0 { change.ts } else { now() };
    let project = catalogue.id_of(&path);
    let mut file_id = known.as_ref().map(|row| row.id);
    let mut event_path = path.clone();
    let mut from_path = from.clone();
    if renaming && from_path.is_none() {
        from_path = known.as_ref().map(|row| row.path.clone());
    }
    if renaming {
        if let Some(old) = from_path.as_deref() {
            if old.eq_ignore_ascii_case(&path) {
                // The new name already reached the row in an earlier read.
                stats.ignored += 1;
                return Ok(());
            }
        }
    }

    if kind == "delete" {
        if let Some(row) = &known {
            conn.execute(
                "UPDATE files SET missing = 1, last_seen = ?1 WHERE id = ?2",
                params![now(), row.id],
            )?;
            if row.missing == 0 {
                crate::db::adjust_live(conn, -1)?;
            }
            event_path = row.path.clone();
        }
        index::add_event(
            conn,
            ts,
            "delete",
            source,
            file_id,
            project,
            &event_path,
            None,
        )?;
        stats.deleted += 1;
        stats.events += 1;
        let line = ("delete".to_string(), event_path);
        stats.lines.push(line);
        if stats.lines.len() > 32 {
            stats.lines.remove(0);
        }
        return Ok(());
    }

    let facts = file_facts(&path);
    if facts.is_none() && known.is_none() {
        // Gone before we looked, and no row to keep. A delete record follows.
        stats.ignored += 1;
        return Ok(());
    }
    let (size, mtime) = match facts {
        Some((size, mtime)) => (size, mtime),
        None => (known.as_ref().map(|row| row.size).unwrap_or(0), ts),
    };
    let ext = Path::new(&path)
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    match &known {
        Some(row) => {
            conn.execute(
                "UPDATE files SET path = ?1, fid = ?2, size = ?3, mtime = ?4, ext = ?5,
                 project_id = ?6, missing = 0, last_seen = ?7 WHERE id = ?8",
                params![&path, &fid_text, size, mtime, &ext, project, now(), row.id],
            )?;
            if row.missing != 0 {
                crate::db::adjust_live(conn, 1)?;
            }
            stats.updated += 1;
        }
        None => {
            let id: i64 = conn.query_row(
                "INSERT INTO files(fid, path, size, mtime, ext, project_id,
                                   first_seen, last_seen, missing)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, 0) RETURNING id",
                params![&fid_text, &path, size, mtime, &ext, project, now()],
                |row| row.get(0),
            )?;
            crate::db::adjust_live(conn, 1)?;
            file_id = Some(id);
            stats.created += 1;
        }
    }

    if let Some(id) = file_id {
        let body = if index::is_text(&ext) {
            index::read_body(Path::new(&path))
        } else {
            None
        };
        index::index_fts(conn, id, &path, body.as_deref().unwrap_or(""))?;
    }

    index::add_event(
        conn,
        ts,
        kind,
        source,
        file_id,
        project,
        &event_path,
        from_path.as_deref(),
    )?;
    stats.events += 1;
    let line = (kind.to_string(), path.clone());
    stats.lines.push(line);
    if stats.lines.len() > 32 {
        stats.lines.remove(0);
    }
    Ok(())
}

/// Applies one read of records. The cursor moves in the same transaction, so a
/// crash can only lose a read that was never stored, never a change that was.
#[allow(clippy::too_many_arguments)]
pub fn apply_batch(
    conn: &mut Connection,
    volume: char,
    serial: u32,
    cursor: Cursor,
    records: &[Record],
    lookup: &mut dyn FnMut(&FileRef) -> Option<String>,
    cache: &mut PathCache,
) -> Result<Applied> {
    apply_batch_inner(
        conn, volume, serial, cursor, records, lookup, cache, true, "journal",
    )
}

/// Applies changes from a fallback watcher. It writes rows and lines, and it
/// leaves the journal cursor alone: those changes did not come from the journal.
pub fn apply_fallback(
    conn: &mut Connection,
    volume: char,
    serial: u32,
    records: &[Record],
    lookup: &mut dyn FnMut(&FileRef) -> Option<String>,
) -> Result<Applied> {
    // The old name of a rename names a path that is already gone, so it has
    // no file number to match a row. The new name carries the real number and
    // the row still holds the old path: that pair is the one rename line.
    let kept: Vec<Record> = records
        .iter()
        .filter(|record| record.reason & usn::REASON_RENAME_OLD_NAME == 0)
        .cloned()
        .collect();
    apply_batch_inner(
        conn,
        volume,
        serial,
        Cursor {
            journal_id: 0,
            next_usn: 0,
        },
        &kept,
        lookup,
        &mut PathCache::new(),
        false,
        "fallback",
    )
}

#[allow(clippy::too_many_arguments)]
fn apply_batch_inner(
    conn: &mut Connection,
    volume: char,
    serial: u32,
    cursor: Cursor,
    records: &[Record],
    lookup: &mut dyn FnMut(&FileRef) -> Option<String>,
    cache: &mut PathCache,
    save: bool,
    source: &str,
) -> Result<Applied> {
    let tx = conn.transaction()?;
    let scope = Scope::load(&tx)?;
    let catalogue = Catalogue::load(&tx)?;
    let mut stats = Applied {
        next_usn: cursor.next_usn,
        ..Default::default()
    };
    let mut ring = Ring::new();

    for record in records {
        stats.records += 1;
        if let Some(change) = ring.push(record) {
            apply_change(
                &tx, &scope, &catalogue, cache, lookup, serial, source, &change, &mut stats,
            )?;
        }
    }
    for change in ring.drain() {
        apply_change(
            &tx, &scope, &catalogue, cache, lookup, serial, source, &change, &mut stats,
        )?;
    }

    // One line per five minutes, not one per read: a name-less volume would
    // otherwise drown the ledger. The count keeps what the lines leave out.
    if stats.unresolved > 0 {
        let at: i64 = crate::db::get_meta(&tx, "unresolved.at")?
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        let count: i64 = crate::db::get_meta(&tx, "unresolved.count")?
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
            + stats.unresolved as i64;
        let clock = now();
        if clock.saturating_sub(at) >= 300 {
            let text = if source == "fallback" {
                format!("{count} change(s) had no folder to build a path from")
            } else {
                format!("{count} change(s) had no name: Windows sends file numbers, not names, without admin")
            };
            index::add_event(&tx, clock, "unresolved", source, None, None, &text, None)?;
            crate::db::set_meta(&tx, "unresolved.at", &clock.to_string())?;
            crate::db::set_meta(&tx, "unresolved.count", "0")?;
        } else {
            crate::db::set_meta(&tx, "unresolved.count", &count.to_string())?;
        }
    }
    if save {
        usn::save_cursor(&tx, volume, cursor.journal_id, cursor.next_usn)?;
    }
    tx.commit()?;
    Ok(stats)
}

/// Applies one read of records, with a fresh folder cache.
#[allow(clippy::too_many_arguments)]
pub fn apply(
    conn: &mut Connection,
    volume: char,
    serial: u32,
    cursor: Cursor,
    records: &[Record],
    lookup: &mut dyn FnMut(&FileRef) -> Option<String>,
) -> Result<Applied> {
    apply_batch(
        conn,
        volume,
        serial,
        cursor,
        records,
        lookup,
        &mut PathCache::new(),
    )
}

// ------------------------------------------------------------- start of a run ---

/// A journal is a ring. When records are gone, the answer is a walk, named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    Wrapped,
    Recreated,
    Backwards,
    LongAbsence,
}

impl Gap {
    pub fn text(&self) -> &'static str {
        match self {
            Gap::Wrapped => "the journal wrapped and its oldest records are gone",
            Gap::Recreated => "the journal was recreated and the stored place means nothing",
            Gap::Backwards => "the stored place is past the end of the journal",
            Gap::LongAbsence => {
                "the app was closed for more than three days; walked every watched folder"
            }
        }
    }
}

/// A stored cursor older than this is a long absence: walk all watched folders
/// even when the journal still holds the records.
pub const LONG_ABSENCE_SECS: i64 = 3 * 86_400;

/// Where a run starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The stored place is still in the journal. Read forward from it.
    Forward { from: i64 },
    /// Records are gone. Walk the folders, then read forward from the end.
    Rescan { why: Gap, from: i64 },
    /// Nothing stored. Watch from now; a scan covers the past.
    Fresh { from: i64 },
}

/// The whole decision, in one place, so a test can make it without a disk.
pub fn choose(stored: Option<Cursor>, data: &JournalData) -> Start {
    let end = data.next_usn;
    let Some(stored) = stored else {
        return Start::Fresh { from: end };
    };
    if stored.journal_id != data.id {
        return Start::Rescan {
            why: Gap::Recreated,
            from: end,
        };
    }
    if stored.next_usn < data.first_usn {
        return Start::Rescan {
            why: Gap::Wrapped,
            from: end,
        };
    }
    if stored.next_usn > end {
        return Start::Rescan {
            why: Gap::Backwards,
            from: end,
        };
    }
    Start::Forward {
        from: stored.next_usn,
    }
}

/// Decides where catch-up starts, including the long-absence path. A stored
/// cursor older than `LONG_ABSENCE_SECS` becomes a named walk of every watched
/// folder, even when the journal is still readable.
pub fn plan_catch_up(
    stored: Option<Cursor>,
    data: &JournalData,
    checked_at: Option<i64>,
    now: i64,
) -> (Start, bool) {
    let start = choose(stored, data);
    if let (Some(_), Start::Forward { .. }) = (stored, start) {
        if let Some(at) = checked_at {
            if now.saturating_sub(at) >= LONG_ABSENCE_SECS {
                return (
                    Start::Rescan {
                        why: Gap::LongAbsence,
                        from: data.next_usn,
                    },
                    true,
                );
            }
        }
    }
    (start, false)
}

fn checked_at(conn: &Connection, volume: char) -> Option<i64> {
    let key = format!("journal.{}.checked_at", volume.to_ascii_lowercase());
    crate::db::get_meta(conn, &key).ok().flatten()?.parse().ok()
}

/// True when the journal on the root's volume can be read. A network share,
/// a non-NTFS disk, or a volume with no readable journal returns false and
/// needs the fallback watcher.
pub fn has_journal(root: &Path) -> bool {
    let Some(volume) = volume_of(root) else {
        return false;
    };
    usn::Reader::open(volume).is_ok()
}

/// The drive letter of a path, when it has one. A UNC path has none.
fn volume_of(root: &Path) -> Option<char> {
    let path = index::plain(root);
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some((bytes[0] as char).to_ascii_uppercase())
    } else {
        None
    }
}

/// The branches queued for a targeted rescan, from `meta`.
pub fn dirty(conn: &Connection) -> Result<Vec<std::path::PathBuf>> {
    let Some(text) = crate::db::get_meta(conn, "rescan.queue")? else {
        return Ok(Vec::new());
    };
    let list: Vec<String> = serde_json::from_str(&text).unwrap_or_default();
    Ok(list.into_iter().map(std::path::PathBuf::from).collect())
}

fn save_dirty(conn: &Connection, list: &[std::path::PathBuf]) -> Result<()> {
    let text: Vec<String> = list
        .iter()
        .map(|path| index::plain(path).to_string_lossy().to_string())
        .collect();
    crate::db::set_meta(conn, "rescan.queue", &serde_json::to_string(&text)?)?;
    Ok(())
}

/// Marks one branch dirty for a targeted rescan. A queued parent already
/// covers a child, and a new parent replaces the children below it.
pub fn mark_dirty(conn: &Connection, path: &Path) -> Result<()> {
    let path = index::plain(path);
    let text = path.to_string_lossy().to_string();
    let lower = text.to_lowercase();
    let child_prefix = if lower.ends_with('\\') {
        lower.clone()
    } else {
        format!("{lower}\\")
    };
    let mut list = dirty(conn)?;
    let covered = list.iter().any(|known| {
        let known = known.to_string_lossy().to_lowercase();
        known == lower || lower.starts_with(&format!("{known}\\"))
    });
    if covered {
        return Ok(());
    }
    list.retain(|known| {
        let known = known.to_string_lossy().to_lowercase();
        known != lower && !known.starts_with(&child_prefix)
    });
    list.push(path);
    save_dirty(conn, &list)
}

/// What a targeted rescan walked.
#[derive(Clone, Debug, Default)]
pub struct Rescanned {
    pub queued: usize,
    pub walked: usize,
    pub files: usize,
    pub gone: usize,
}

/// Walks only the queued branches, never every root. A branch leaves the
/// queue only after its scan succeeds, so a crash or error keeps it queued.
pub fn rescan_dirty(conn: &mut Connection, data_dir: &Path) -> Result<Rescanned> {
    let queued = dirty(conn)?;
    let mut out = Rescanned {
        queued: queued.len(),
        ..Default::default()
    };
    let mut remaining = queued;
    while !remaining.is_empty() {
        let path = remaining[0].clone();
        if path.exists() {
            let report = index::rescan_branch(conn, &path, data_dir)?;
            out.walked += 1;
            out.files += report.scanned;
        } else {
            out.gone += 1;
        }
        remaining.remove(0);
        save_dirty(conn, &remaining)?;
    }
    Ok(out)
}

/// A fallback buffer overflow is a lost change, so it is never silent: the
/// `gap` line comes first, then the queued folder is walked again.
fn note_overflow(conn: &mut Connection, data_dir: &Path, root: &Path) -> Result<()> {
    mark_dirty(conn, root)?;
    index::add_event(
        conn,
        now(),
        "gap",
        "fallback",
        None,
        None,
        "fallback watch buffer overflowed: some changes may be missing; the folder is queued for a rescan",
        None,
    )?;
    rescan_dirty(conn, data_dir).map(|_| ())
}

/// Walks every watched folder, then says in the ledger that a gap happened.
/// It never moves or deletes a file: a scan only reads and upserts.
pub fn mark_gap(
    conn: &mut Connection,
    data_dir: &Path,
    volume: char,
    why: Gap,
    journal_id: u64,
    from: i64,
) -> Result<String> {
    let roots = index::roots(conn)?;
    for root in &roots {
        if root.exists() {
            mark_dirty(conn, root)?;
        }
    }
    let walked = rescan_dirty(conn, data_dir)?;
    let gone = roots.len().saturating_sub(walked.walked);

    let heading = match why {
        Gap::LongAbsence => "catch-up: long absence",
        _ => "journal gap",
    };
    let text = if roots.is_empty() {
        format!(
            "{heading} ({}): no watched folders yet, so there is nothing to walk; run `filexd scan <folder>`",
            why.text()
        )
    } else {
        let mut text = format!(
            "{heading} ({}): walked {} of {} folders, {} files seen",
            why.text(),
            walked.walked,
            roots.len(),
            walked.files
        );
        if gone > 0 {
            text.push_str(&format!(", {gone} folder(s) not there"));
        }
        text
    };

    conn.execute(
        "INSERT INTO events(ts, kind, source, path) VALUES (?1, 'gap', 'journal', ?2)",
        params![now(), &text],
    )?;
    usn::save_cursor(conn, volume, journal_id, from)?;
    Ok(text)
}

/// What one fallback watch did.
#[derive(Clone, Debug, Default)]
pub struct Fallbacked {
    pub changes: usize,
    pub overflowed: bool,
    pub applied: Applied,
}

/// Watches one folder with the fallback watcher until `stop` is true. Each
/// change is applied as it arrives, so a create is seen while the file is
/// still there. A buffer overflow writes a `gap` line and walks the folder
/// again. The journal cursor is never touched.
pub fn follow_fallback(
    conn: &mut Connection,
    root: &Path,
    data_dir: &Path,
    stop: &dyn Fn() -> bool,
    mut on_record: impl FnMut(&Record),
    mut on_batch: impl FnMut(&Applied),
) -> Result<Fallbacked> {
    let root = index::plain(root);
    let serial = serial_of(&root);
    let mut dirs = fallback::dirs_under(&root);
    let mut out = Fallbacked::default();
    let mut failure: Option<anyhow::Error> = None;
    let failed = std::cell::Cell::new(false);
    let stop_all = || stop() || failed.get();

    let watching = fallback::watch_until(&root, &stop_all, &mut |signal| {
        if failure.is_some() {
            return;
        }
        match signal {
            fallback::Signal::Overflow => {
                out.overflowed = true;
                if let Err(error) = note_overflow(conn, data_dir, &root) {
                    failure = Some(error);
                    failed.set(true);
                }
            }
            fallback::Signal::Change(record) => {
                on_record(&record);
                let mut record = record;
                // A folder must carry the directory bit, or a deleted folder
                // would look like a file row. New folders go into the map so
                // files inside them still get a path.
                if let Some(parent) = dirs.get(&record.parent).cloned() {
                    let full = format!("{}\\{}", parent.trim_end_matches('\\'), record.name);
                    let live = std::fs::metadata(&full)
                        .map(|m| m.is_dir())
                        .unwrap_or(false);
                    let known = dirs.values().any(|path| path.eq_ignore_ascii_case(&full));
                    if live || known {
                        record.attributes |= FILE_ATTRIBUTE_DIRECTORY;
                        if live {
                            let key = fallback::path_ref(Path::new(&full));
                            dirs.insert(record.fid, full.clone());
                            dirs.insert(key, full);
                        } else {
                            dirs.retain(|_, path| !path.eq_ignore_ascii_case(&full));
                        }
                    }
                }
                let mut lookup = |fid: &FileRef| -> Option<String> { dirs.get(fid).cloned() };
                let volume = volume_of(&root).unwrap_or('C');
                let one = [record];
                match apply_fallback(conn, volume, serial, &one, &mut lookup) {
                    Ok(applied) => {
                        out.applied.add(&applied);
                        on_batch(&applied);
                    }
                    Err(error) => {
                        failure = Some(error);
                        failed.set(true);
                    }
                }
            }
        }
    });

    if let Some(error) = failure {
        return Err(error);
    }
    let watching = watching?;
    out.changes = watching.changes;
    out.overflowed |= watching.overflowed;
    Ok(out)
}

/// The volume serial for a root's files, in the same hex text `fsid` writes.
fn serial_of(root: &Path) -> u32 {
    fsid::file_id(root)
        .and_then(|id| id.split_once(':').map(|(serial, _)| serial.to_string()))
        .and_then(|serial| u32::from_str_radix(&serial, 16).ok())
        .unwrap_or(0)
}

/// What the start of a run did.
#[derive(Clone, Debug)]
pub struct CatchUp {
    pub start: Start,
    pub gap: Option<String>,
    pub applied: Applied,
    pub long_absence: bool,
}

/// Reads from the stored place to the end, once. This is the catch-up after
/// the app was closed, and the first thing a live watch does. Every path
/// that is not a plain forward read leaves a named ledger line: a journal gap
/// (wrapped, recreated or backwards) or a long absence walks every root; a
/// normal stored-USN catch-up leaves a `catchup` line when it applies records.
pub fn catch_up(
    conn: &mut Connection,
    data_dir: &Path,
    reader: &mut usn::Reader,
    volume: char,
) -> Result<CatchUp> {
    let data = reader.refresh()?;
    let stored = usn::load_cursor(conn, volume)?;
    let now = crate::db::now();
    let (start, long_absence) = plan_catch_up(stored, &data, checked_at(conn, volume), now);
    let serial = reader.serial();
    let mut gap = None;

    let applied = match start {
        Start::Fresh { from } => {
            usn::save_cursor(conn, volume, data.id, from)?;
            Applied {
                next_usn: from,
                ..Default::default()
            }
        }
        Start::Rescan { why, from } => {
            gap = Some(mark_gap(conn, data_dir, volume, why, data.id, from)?);
            Applied {
                next_usn: from,
                ..Default::default()
            }
        }
        Start::Forward { from } => {
            let applied = apply_from(conn, reader, volume, serial, from, data.next_usn, |_| {})?;
            if applied.records > 0 || applied.events > 0 {
                let text = format!(
                    "catch-up: stored USN, read forward from {from}; {} records, {} events, cursor at {}",
                    applied.records, applied.events, applied.next_usn
                );
                conn.execute(
                    "INSERT INTO events(ts, kind, source, path) VALUES (?1, 'catchup', 'journal', ?2)",
                    params![now, &text],
                )?;
            }
            applied
        }
    };

    Ok(CatchUp {
        start,
        gap,
        applied,
        long_absence,
    })
}

/// Reads and applies every record from `from` to `until`. One batch, one
/// transaction, one cursor move.
#[allow(clippy::too_many_arguments)]
pub fn apply_from(
    conn: &mut Connection,
    reader: &mut usn::Reader,
    volume: char,
    serial: u32,
    from: i64,
    until: i64,
    mut on_batch: impl FnMut(&Applied),
) -> Result<Applied> {
    let mut total = Applied {
        next_usn: from,
        ..Default::default()
    };
    let mut cache = PathCache::new();
    let mut at = from;

    while at < until {
        let mut records: Vec<Record> = Vec::new();
        let chunk = reader.chunk(at, 0, |view| records.push(view.owned()))?;
        let Some(chunk) = chunk else { break };
        if chunk.records == 0 {
            bail!("the journal gave an unreadable record at {at}; the cursor stays there");
        }
        // After a record we cannot read, the only safe place is its end.
        let next = if chunk.skipped > 0 {
            chunk.last_usn
        } else {
            chunk.next_usn
        };
        if next <= at {
            break;
        }
        let cursor = Cursor {
            journal_id: reader.data().id,
            next_usn: next,
        };
        let applied = {
            let mut lookup = |fid: &FileRef| reader.journal().path_of(fid);
            apply_batch(
                conn,
                volume,
                serial,
                cursor,
                &records,
                &mut lookup,
                &mut cache,
            )?
        };
        total.add(&applied);
        on_batch(&applied);
        at = next;
        if chunk.skipped > 0 {
            bail!("the journal gave a record we cannot read at {at}; the cursor stays before it");
        }
    }

    Ok(total)
}

/// One watcher per machine. Two processes reading one cursor would write the
/// same change twice. The lock is the open file itself: it closes when the
/// process ends, so a crash never leaves a stale lock to clear by hand.
pub fn claim(dir: &Path) -> Option<std::fs::File> {
    std::fs::create_dir_all(dir).ok()?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    let file = options.open(dir.join("watch.lock")).ok()?;
    let _ = file.set_len(0);
    {
        use std::io::Write;
        let _ = (&file).write_all(std::process::id().to_string().as_bytes());
    }
    Some(file)
}

/// True when a watcher holds the claim lock for `dir`. A live watcher, in this
/// process or another one, holds the lock file open with no sharing, so a
/// second open fails. When the open succeeds there is no watcher.
pub fn is_running(dir: &Path) -> bool {
    let path = dir.join("watch.lock");
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).truncate(false).share_mode(0);
        match options.open(&path) {
            Ok(_) => false,
            Err(error) => {
                // A missing file means no watcher has ever claimed the folder.
                error.kind() != std::io::ErrorKind::NotFound
            }
        }
    }
    #[cfg(not(windows))]
    {
        if !path.exists() {
            return false;
        }
        match std::fs::OpenOptions::new().write(true).open(&path) {
            Ok(file) => match file.try_lock() {
                Ok(()) => {
                    let _ = file.unlock();
                    false
                }
                Err(_) => true,
            },
            Err(_) => true,
        }
    }
}

/// What a live run saw.
#[derive(Clone, Debug, Default)]
pub struct Followed {
    pub batches: u64,
    pub records: u64,
    pub events: u64,
    pub gaps: u64,
    pub last_gap: Option<String>,
}

/// The live loop. It waits on the journal, not on a timer, so an idle Filex
/// costs no CPU and a change lands in the ledger in a few milliseconds.
#[allow(clippy::too_many_arguments)]
pub fn follow(
    conn: &mut Connection,
    data_dir: &Path,
    reader: &mut usn::Reader,
    volume: char,
    wait_ms: u32,
    stop: &dyn Fn() -> bool,
    mut on_batch: impl FnMut(&Applied),
) -> Result<Followed> {
    let serial = reader.serial();
    let mut out = Followed::default();
    let mut cache = PathCache::new();

    while !stop() {
        let data = reader.refresh()?;
        let stored = usn::load_cursor(conn, volume)?.unwrap_or(Cursor {
            journal_id: data.id,
            next_usn: data.next_usn,
        });

        match choose(Some(stored), &data) {
            Start::Rescan { why, from } => {
                out.last_gap = Some(mark_gap(conn, data_dir, volume, why, data.id, from)?);
                out.gaps += 1;
            }
            Start::Fresh { from } => {
                usn::save_cursor(conn, volume, data.id, from)?;
            }
            Start::Forward { from } => {
                let mut records: Vec<Record> = Vec::new();
                let chunk = reader.chunk(from, wait_ms, |view| records.push(view.owned()))?;
                let Some(chunk) = chunk else { continue };
                if chunk.records == 0 {
                    bail!(
                        "the journal gave an unreadable record at {from}; the cursor stays there"
                    );
                }
                let next = if chunk.skipped > 0 {
                    chunk.last_usn
                } else {
                    chunk.next_usn
                };
                if next <= from {
                    bail!("the journal gave a record we cannot read at {from}; the cursor stays there");
                }
                let cursor = Cursor {
                    journal_id: data.id,
                    next_usn: next,
                };
                let applied = {
                    let mut lookup = |fid: &FileRef| reader.journal().path_of(fid);
                    apply_batch(
                        conn,
                        volume,
                        serial,
                        cursor,
                        &records,
                        &mut lookup,
                        &mut cache,
                    )?
                };
                out.batches += 1;
                out.records += applied.records as u64;
                out.events += applied.events as u64;
                on_batch(&applied);
                if chunk.skipped > 0 {
                    bail!("the journal gave a record we cannot read at {next}; the cursor stays before it");
                }
            }
        }
    }

    Ok(out)
}
