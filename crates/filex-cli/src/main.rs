//! filexd: the small command line that drives the core.
//!
//! It is the same code the app uses. Every command works today.

use anyhow::{Context, Result};
use filex_core::{
    apps, backup, check, clock, collections, crash, db, duplicates, index, inbox, ledger, mft,
    palette, points, projects, rank, rescue, sessions, snapshots, timeline, today, undo, update,
    usn, wake, watch, Result as FResult,
};
use rusqlite::{Connection, OptionalExtension};
use std::path::{Path, PathBuf};

fn db_path() -> PathBuf {
    if let Ok(p) = std::env::var("FILEX_DB") {
        return PathBuf::from(p);
    }
    filex_core::data_dir().join("filex.db")
}

fn open() -> Result<Connection> {
    db::open(&db_path())
}

fn when(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| ts.to_string())
}

/// The volume to read: `--volume D`, else the drive Windows runs from.
fn journal_volume(rest: &[String]) -> char {
    let mut at = 0;
    while at < rest.len() {
        if rest[at] == "--volume" {
            if let Some(letter) = rest.get(at + 1).and_then(|value| value.chars().next()) {
                return letter.to_ascii_uppercase();
            }
        }
        if let Some(value) = rest[at].strip_prefix("--volume=") {
            if let Some(letter) = value.chars().next() {
                return letter.to_ascii_uppercase();
            }
        }
        at += 1;
    }
    std::env::var("SystemDrive")
        .ok()
        .and_then(|drive| drive.chars().next())
        .unwrap_or('C')
        .to_ascii_uppercase()
}

fn number_after(rest: &[String], flag: &str) -> Option<usize> {
    rest.iter()
        .position(|arg| arg == flag)
        .and_then(|at| rest.get(at + 1))
        .and_then(|value| value.parse().ok())
}

/// Drops the highlight markers from an FTS snippet and folds it to one line.
fn plain_snippet(text: &str) -> String {
    text.replace("<mark>", "")
        .replace("</mark>", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn report_walk(walk: &usn::Walk, started: std::time::Instant) {
    let seconds = started.elapsed().as_secs_f64().max(0.000_001);
    let megabytes = walk.bytes as f64 / (1024.0 * 1024.0);
    println!(
        "read {} records, {:.1} MB in {:.1} ms ({:.0} records/s, {:.0} MB/s), {} skipped",
        walk.records,
        megabytes,
        seconds * 1000.0,
        walk.records as f64 / seconds,
        megabytes / seconds,
        walk.skipped
    );
}

/// A path for a change, cheapest source first: the index, then the file
/// number, then the parent directory and the name in the record.
fn resolve_path(
    conn: &Connection,
    reader: &usn::Reader,
    record: &usn::Record,
    parents: &mut std::collections::HashMap<usn::FileRef, Option<String>>,
) -> Option<String> {
    let fid = record.fid.fid(reader.serial());
    let known: Option<String> = conn
        .query_row(
            "SELECT path FROM files WHERE fid = ?1 AND missing = 0 LIMIT 1",
            [&fid],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    if known.is_some() {
        return known;
    }
    if let Some(path) = reader.journal().path_of(&record.fid) {
        return Some(path);
    }
    if !record.name.is_empty() {
        let parent = parents
            .entry(record.parent)
            .or_insert_with(|| reader.journal().path_of(&record.parent))
            .clone();
        if let Some(parent) = parent {
            return Some(format!("{}\\{}", parent.trim_end_matches('\\'), record.name));
        }
    }
    None
}

fn refresh_all(conn: &mut Connection) -> FResult<()> {
    sessions::rebuild_default(conn)?;
    let ts = db::now();
    wake::enroll(conn, ts)?;
    rank::rescore(conn, ts)?;
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        // One clean line, no Rust debug dump and no backtrace.
        eprintln!("filexd: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest = &args[1..];
    let data = filex_core::data_dir();
    crash::install_hook(data.clone());
    let mut conn = open()?;

    match command {
        "scan" => {
            let fast = rest.iter().any(|arg| arg == "--mft");
            let root = rest
                .iter()
                .find(|arg| arg.as_str() != "--mft")
                .map(PathBuf::from)
                .context("usage: filexd scan <folder> [--mft]")?;
            let budget = filex_core::default_budget(&root);
            let report = if fast {
                let volume = volume_of(&root)
                    .context("the MFT fast path needs a folder on a drive letter")?;
                let report = mft::scan_mft(&mut conn, &root, &data, budget)?;
                refresh_all(&mut conn)?;
                println!(
                    "scanned {} files: {} new, {} changed, {} moved, {} gone (MFT fast path on {volume}:)",
                    report.scanned, report.added, report.changed, report.moved, report.missing
                );
                return Ok(());
            } else {
                index::scan(&mut conn, &root, &data, budget)?
            };
            refresh_all(&mut conn)?;
            println!(
                "scanned {} files: {} new, {} changed, {} moved, {} gone",
                report.scanned, report.added, report.changed, report.moved, report.missing
            );
        }

        "check" => {
            let report = check::nightly(&conn, db::now())?;
            println!(
                "checked {} watched folders{}: {} files on disk, {} changed, {} on disk not indexed, {} indexed gone",
                report.roots,
                if report.unavailable.is_empty() {
                    String::new()
                } else {
                    format!(" ({} not available)", report.unavailable.len())
                },
                report.scanned,
                report.changed,
                report.on_disk_missing.len(),
                report.in_index_gone.len()
            );
            if !report.unavailable.is_empty() {
                println!("watched folders not available (left out of this check):");
                for root in &report.unavailable {
                    println!("  {root}");
                }
            }
            if !report.on_disk_missing.is_empty() {
                println!("on disk, not in the index:");
                for path in report.on_disk_missing.iter().take(10) {
                    println!("  {path}");
                }
            }
            if !report.in_index_gone.is_empty() {
                println!("in the index, gone from disk:");
                for path in report.in_index_gone.iter().take(10) {
                    println!("  {path}");
                }
            }
            println!("this report fixes nothing; it only says what differs.");
        }

        "crash-probe" => {
            let phase = rest
                .first()
                .context("usage: filexd crash-probe <scan|write|checkpoint> <dir>")?;
            let dir = rest
                .get(1)
                .map(PathBuf::from)
                .context("usage: filexd crash-probe <scan|write|checkpoint> <dir>")?;
            return crash_probe(&mut conn, phase, &dir);
        }

        "journal" => {
            let volume = journal_volume(rest);
            let tail = if rest.iter().any(|arg| arg == "--tail") {
                match number_after(rest, "--tail") {
                    Some(want) => Some(want.clamp(1, 1_000_000)),
                    None => anyhow::bail!("usage: filexd journal --tail N"),
                }
            } else {
                None
            };
            let mut reader = usn::Reader::open(volume)?;
            let data = *reader.data();
            let access = if reader.privileged() {
                "read: names come back"
            } else {
                "no admin: Windows strips names, file numbers remain"
            };

            if let Some(want) = tail {
                let records = reader.last_records(want.max(1))?;
                if records.is_empty() {
                    println!("the journal on {volume}: is empty");
                }
                let mut parents = std::collections::HashMap::new();
                let mut named = 0usize;
                let mut located = 0usize;
                for record in &records {
                    if !record.name.is_empty() {
                        named += 1;
                    }
                    let path = resolve_path(&conn, &reader, record, &mut parents);
                    if path.is_some() {
                        located += 1;
                    }
                    let label = path.unwrap_or_else(|| {
                        if record.name.is_empty() {
                            format!("(no path) file {}", record.fid.hex())
                        } else {
                            format!("{} (in directory {})", record.name, record.parent.hex())
                        }
                    });
                    println!(
                        "{}  {:<7} {}  [{}]",
                        when(record.ts),
                        record.kind(),
                        label,
                        record.reasons()
                    );
                }
                println!(
                    "-- {} records, {named} with a name, {located} with a path; {volume}:, {access}",
                    records.len()
                );
            } else if rest.iter().any(|arg| arg == "--all" || arg == "--read") {
                let all = rest.iter().any(|arg| arg == "--all");
                let start = if all {
                    data.first_usn
                } else {
                    match usn::load_cursor(&conn, volume)? {
                        Some(cursor) if cursor.journal_id != data.id => {
                            println!(
                                "the journal was recreated ({:#x} -> {:#x}); the stored place is gone, so this reads from the first record",
                                cursor.journal_id, data.id
                            );
                            data.first_usn
                        }
                        Some(cursor) if cursor.next_usn < data.first_usn => {
                            println!(
                                "the journal wrapped: records below {} are gone, so this reads what remains",
                                data.first_usn
                            );
                            data.first_usn
                        }
                        Some(cursor) if cursor.next_usn > data.next_usn => {
                            println!(
                                "the stored place {} is past the end of the journal ({}); starting at the end",
                                cursor.next_usn, data.next_usn
                            );
                            data.next_usn
                        }
                        Some(cursor) => cursor.next_usn,
                        None => data.next_usn,
                    }
                };
                let started = std::time::Instant::now();
                let walk = reader.walk(start, |_| {})?;
                report_walk(&walk, started);
                if all {
                    println!("cursor unchanged: --all only reads, it does not catch up");
                } else {
                    usn::save_cursor(&conn, volume, data.id, walk.end_usn)?;
                    if walk.skipped > 0 {
                        println!(
                            "stopped before {}: the cursor stays there, so the next read tries again",
                            walk.end_usn
                        );
                    }
                    println!("cursor at {}", walk.end_usn);
                }
            } else {
                println!(
                    "{volume}: journal {:#x}  versions {}..{}",
                    data.id, data.min_major, data.max_major
                );
                println!(
                    "  first usn {}   next usn {}   size {:.1} MB",
                    data.first_usn,
                    data.next_usn,
                    data.megabytes()
                );
                println!("  access    {access}");
                match usn::load_cursor(&conn, volume)? {
                    Some(cursor) if cursor.journal_id == data.id => {
                        println!("  stored    next usn {} (id matches)", cursor.next_usn);
                    }
                    Some(cursor) => {
                        println!(
                            "  stored    journal {:#x}, which is gone; a new cursor starts at the end",
                            cursor.journal_id
                        );
                        usn::save_cursor(&conn, volume, data.id, data.next_usn)?;
                    }
                    None => {
                        println!("  stored    nothing yet; a new cursor starts at the end");
                        usn::save_cursor(&conn, volume, data.id, data.next_usn)?;
                    }
                }
                println!(
                    "  --tail N  show the last N changes\n  \
                     --read    catch up from the stored cursor\n  \
                     --all     read the whole journal and time it (the cursor stays)"
                );
            }
        }

        "catchup" => {
            let volume = journal_volume(rest);
            let _lock = watch::claim(&data)
                .context("another Filex watcher is running; stop it first")?;
            let mut reader = usn::Reader::open(volume)?;
            let started = std::time::Instant::now();
            let up = watch::catch_up(&mut conn, &data, &mut reader, volume)?;
            match up.start {
                watch::Start::Forward { from } => println!("read forward from {from}"),
                watch::Start::Fresh { from } => println!(
                    "first run on {volume}: new changes start at {from}; a scan covers the past"
                ),
                watch::Start::Rescan { .. } => {}
            }
            if up.long_absence {
                println!("long absence: walked all watched folders");
            }
            if let Some(gap) = &up.gap {
                println!("{gap}");
            }
            println!(
                "{} records -> {} events: {} new, {} changed, {} gone; {} outside the watched folders, {} unnamed; {:.1} ms; cursor at {}",
                up.applied.records,
                up.applied.events,
                up.applied.created,
                up.applied.updated,
                up.applied.deleted,
                up.applied.outside,
                up.applied.unresolved,
                started.elapsed().as_secs_f64() * 1000.0,
                up.applied.next_usn
            );
        }

        "watch" => {
            let volume = journal_volume(rest);
            let once = rest.iter().any(|arg| arg == "--once");
            let verbose = rest.iter().any(|arg| arg == "--verbose");
            let seconds = number_after(rest, "--seconds");
            let wait = number_after(rest, "--wait").unwrap_or(100).clamp(1, 5_000) as u32;

            // A folder the journal cannot cover: a network share, a non-NTFS
            // disk, or a volume with no readable journal.
            if let Some(at) = rest.iter().position(|arg| arg == "--fallback") {
                let folder = rest
                    .get(at + 1)
                    .map(PathBuf::from)
                    .context("usage: filexd watch --fallback <folder> [--seconds N]")?;
                if !folder.is_dir() {
                    anyhow::bail!("folder not found: {}", folder.display());
                }
                let seconds = number_after(rest, "--seconds").unwrap_or(10).max(1) as u64;
                index::remember_root(&conn, &folder)?;
                let end = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
                let stop = move || std::time::Instant::now() >= end;
                let run = watch::follow_fallback(
                    &mut conn,
                    &folder,
                    &data,
                    &stop,
                    |record| println!("{:<7} {}", record.kind(), record.name),
                    |_| {},
                )?;
                if run.overflowed {
                    println!("gap: the fallback buffer overflowed, some changes may be missing");
                }
                println!("{} changes -> {} events", run.changes, run.applied.events);
                return Ok(());
            }

            // The journal watcher holds one lock per machine. The fallback
            // above does not need it: it never reads or moves the journal cursor.
            let _lock = watch::claim(&data)
                .context("another Filex watcher is running; stop it first")?;
            let mut reader = usn::Reader::open(volume)?;
            let up = watch::catch_up(&mut conn, &data, &mut reader, volume)?;
            if up.long_absence {
                println!("long absence: walked all watched folders");
            }
            if let Some(gap) = &up.gap {
                println!("{gap}");
            }
            println!(
                "watch {volume}: {} records caught up, cursor at {}",
                up.applied.records, up.applied.next_usn
            );
            if !once {
                let end = seconds.map(|seconds| {
                    std::time::Instant::now() + std::time::Duration::from_secs(seconds as u64)
                });
                let stop = move || end.map(|at| std::time::Instant::now() >= at).unwrap_or(false);
                let mut printed = std::time::Instant::now();
                let mut totals = [0usize; 5];
                let followed = watch::follow(
                    &mut conn,
                    &data,
                    &mut reader,
                    volume,
                    wait,
                    &stop,
                    |applied| {
                        totals[0] += applied.records;
                        totals[1] += applied.events;
                        totals[2] += applied.created;
                        totals[3] += applied.updated;
                        totals[4] += applied.deleted;
                        if verbose {
                            for (kind, path) in &applied.lines {
                                println!("  {kind:<7} {path}");
                            }
                        } else if printed.elapsed() >= std::time::Duration::from_secs(1) {
                            println!(
                                "{} records -> {} events  +{} new  ~{} changed  -{} gone",
                                totals[0], totals[1], totals[2], totals[3], totals[4]
                            );
                            printed = std::time::Instant::now();
                        }
                    },
                )?;
                if let Some(gap) = &followed.last_gap {
                    println!("{gap}");
                }
                println!(
                    "stopped: {} batches, {} records -> {} events, {} gaps named",
                    followed.batches, totals[0], totals[1], followed.gaps
                );
            }
        }

        "rescan" => {
            let queued: Vec<PathBuf> = match rest.first() {
                Some(folder) => vec![PathBuf::from(folder)],
                None => watch::dirty(&conn)?,
            };
            for folder in &queued {
                watch::mark_dirty(&conn, folder)?;
            }
            if queued.is_empty() {
                println!("nothing queued for a rescan");
            } else {
                let done = watch::rescan_dirty(&mut conn, &data)?;
                println!(
                    "rescanned {} of {} queued folders: {} files seen, {} folder(s) not there",
                    done.walked, done.queued, done.files, done.gone
                );
            }
        }

        "roots" => match rest.first().map(String::as_str) {
            None => {
                let list = index::roots(&conn)?;
                if list.is_empty() {
                    println!("no watched folders; add one: filexd roots add <folder>");
                }
                for root in list {
                    println!("{}", root.display());
                }
            }
            Some("add") => {
                let folder = rest
                    .get(1)
                    .map(PathBuf::from)
                    .context("usage: filexd roots add <folder>")?;
                if !folder.is_dir() {
                    anyhow::bail!("folder not found: {}", folder.display());
                }
                index::remember_root(&conn, &folder)?;
                println!("watching {}", folder.display());
            }
            Some("remove") => {
                let folder = rest
                    .get(1)
                    .map(PathBuf::from)
                    .context("usage: filexd roots remove <folder>")?;
                if index::forget_root(&conn, &folder)? {
                    println!("removed {}", folder.display());
                } else {
                    println!("not watched: {}", folder.display());
                }
            }
            Some(other) => {
                anyhow::bail!("unknown roots command {other}; use: filexd roots [add|remove] <folder>")
            }
        },

        "exclude" => match rest.first().map(String::as_str) {
            None => {
                let list = index::exclusions(&conn)?;
                if list.is_empty() {
                    println!("no exclusions");
                }
                for pattern in list {
                    println!("{pattern}");
                }
            }
            Some("add") => {
                let pattern = rest
                    .get(1)
                    .context("usage: filexd exclude add <pattern>")?;
                index::exclude(&conn, pattern)?;
                println!("excluding {pattern}");
            }
            Some("remove") => {
                let pattern = rest
                    .get(1)
                    .context("usage: filexd exclude remove <pattern>")?;
                if index::unexclude(&conn, pattern)? {
                    println!("no longer excluding {pattern}");
                } else {
                    println!("not excluded: {pattern}");
                }
            }
            Some(other) => {
                anyhow::bail!("unknown exclude command {other}; use: filexd exclude [add|remove] <pattern>")
            }
        },

        "projects" => {
            for project in projects::all(&conn)? {
                println!("{:>4}  {:<24} {}", project.id, project.name, project.root.display());
            }
        }

        "apps" => {
            let ts = db::now();
            let list = if rest.iter().any(|arg| arg == "--unused") {
                apps::unused(&conn, ts)?
            } else {
                apps::list(&conn, 30)?
            };
            if list.is_empty() {
                println!("no apps seen yet");
            }
            for app in list {
                println!(
                    "{:<20} last run {}  runs {}  first {}",
                    app.name,
                    when(app.last_run),
                    app.runs,
                    when(app.first_run)
                );
            }
        }

        "collections" => match rest.first().map(String::as_str) {
            None => {
                let list = collections::list(&conn)?;
                if list.is_empty() {
                    println!("no collections yet; add one: filexd collections add <name> <query>");
                }
                for collection in list {
                    println!("{:<20} {}", collection.name, collection.query);
                }
            }
            Some("add") => {
                let name = rest.get(1).context("usage: filexd collections add <name> <query>")?;
                let query = rest.get(2..).unwrap_or(&[]).join(" ");
                collections::add(&conn, name, &query, None, db::now())?;
                println!("collection {name}: live set for {query:?}");
            }
            Some("show") => {
                let name = rest.get(1).context("usage: filexd collections show <name>")?;
                let hits = collections::resolve(&conn, name, 50)?;
                if hits.is_empty() {
                    println!("no files match {name} now");
                }
                for hit in hits {
                    println!("{:.2}  {}", hit.score, hit.path);
                }
            }
            Some("remove") => {
                let name = rest.get(1).context("usage: filexd collections remove <name>")?;
                if collections::remove(&conn, name)? {
                    println!("removed {name}");
                } else {
                    println!("no collection named {name}");
                }
            }
            Some(other) => anyhow::bail!("unknown collections command {other}; use: list, add, show, remove"),
        },

        "duplicates" => {
            let limit: usize = rest.first().and_then(|n| n.parse().ok()).unwrap_or(20);
            let (group_count, file_count) = duplicates::totals(&conn)?;
            println!("{group_count} duplicate groups, {file_count} files; shown, never merged");
            for group in duplicates::groups(&conn, limit)? {
                let short = &group.hash[..group.hash.len().min(12)];
                println!("{} bytes, {} copies, hash {}...", group.size, group.total, short);
                for file in group.files {
                    println!("  {}", file.path);
                }
            }
        },

        "crash-note" => {
            if rest.iter().any(|arg| arg == "--clear") {
                if crash::clear(&data) {
                    println!("crash note cleared");
                } else {
                    println!("no crash note");
                }
            } else {
                match crash::read(&data) {
                    Some(note) => println!("{note}"),
                    None => println!("no crash note"),
                }
            }
        }

        "update" => {
            let manifest_path = rest
                .iter()
                .position(|arg| arg == "--manifest")
                .and_then(|at| rest.get(at + 1))
                .context("usage: filexd update --manifest <file> --payload <file>")?;
            let payload_path = rest
                .iter()
                .position(|arg| arg == "--payload")
                .and_then(|at| rest.get(at + 1))
                .context("usage: filexd update --manifest <file> --payload <file>")?;
            let text = std::fs::read_to_string(manifest_path)
                .with_context(|| format!("read {manifest_path}"))?;
            let manifest = update::parse_manifest(&text)?;
            let result = update::check(&manifest, Path::new(payload_path))?;
            println!("version {}: {}", result.version, result.message);
            if !manifest.notes.is_empty() {
                println!("notes: {}", manifest.notes);
            }
            println!("source: {}", manifest.url);
            if !result.hash_ok {
                anyhow::bail!("update payload does not match the manifest");
            }
        }

        "export" => {
            let dest = rest.first().context("usage: filexd export <file>")?;
            let bytes = backup::export(&conn, Path::new(dest))?;
            println!("exported the whole index to {dest} ({bytes} bytes)");
        }

        "import" => {
            let src = rest.first().context("usage: filexd import <file>")?;
            drop(conn);
            backup::import(Path::new(src), &db_path())?;
            println!("imported {src}; the old index is kept beside it as .before-import");
        }

        "setup" => {
            let folder = rest.first().context("usage: filexd setup <folder>")?;
            let path = PathBuf::from(folder);
            if !path.is_dir() {
                anyhow::bail!("folder not found: {}", path.display());
            }
            index::remember_root(&conn, &path)?;
            println!("watching {}", path.display());
            println!("we never move your files.");
            println!("excluded by default: node_modules, target, dist, .git, AppData, $RECYCLE.BIN");
            println!("change exclusions with: filexd exclude add <pattern>");
            let report = index::scan(&mut conn, &path, &data, 4)?;
            println!(
                "scanned {} files: {} new, {} changed, {} moved, {} gone",
                report.scanned, report.added, report.changed, report.moved, report.missing
            );
        }

        "timeline" => {
            let limit: usize = rest.first().and_then(|n| n.parse().ok()).unwrap_or(15);
            for session in sessions::recent(&conn, limit)? {
                println!(
                    "{}  {:<22} {:>3} files  {:>3} events  [id {}]",
                    when(session.start),
                    session.label,
                    session.files,
                    session.events,
                    session.id
                );
            }
        }

        "resume" => {
            let id: Option<i64> = rest.first().and_then(|n| n.parse().ok());
            let point = match id {
                Some(id) => points::get(&conn, id)?,
                None => points::last(&conn)?,
            };
            match point {
                None => println!("no pause points yet"),
                Some(point) => {
                    println!("{}  {}", when(point.ts), point.label);
                    if let Some(project) = &point.project {
                        if project != &point.label {
                            println!("  project: {project}");
                        }
                    }
                    if let Some(note) = &point.note {
                        println!("  note: {note}");
                    }
                    for file in &point.files {
                        println!("  {file}");
                    }
                }
            }
        }

        "search" => {
            let query = rest.join(" ");
            let page = timeline::search_page(&conn, &query, 20, None)?;
            if page.hits.is_empty() {
                println!("no match for {query:?}");
            }
            for hit in page.hits {
                println!("{:.2}  {}", hit.score, hit.path);
                if !hit.why.is_empty() {
                    println!("      why: {}", hit.why);
                }
                let snippet = plain_snippet(&hit.snippet);
                if !snippet.is_empty() {
                    println!("      {snippet}");
                }
            }
        }

        "palette" => {
            let words = rest.join(" ");
            let groups = palette::query(&conn, &words, 8)?;
            if !groups.files.is_empty() {
                println!("files:");
                for hit in &groups.files {
                    match &hit.project {
                        Some(project) if !project.is_empty() => {
                            println!("  {}  [{project}]", hit.path)
                        }
                        _ => println!("  {}", hit.path),
                    }
                    let snippet = plain_snippet(&hit.snippet);
                    if !snippet.is_empty() {
                        println!("      {snippet}");
                    }
                }
            }
            if !groups.projects.is_empty() {
                println!("projects:");
                for project in &groups.projects {
                    println!("  {}  {}", project.name, project.root);
                }
            }
            if !groups.notes.is_empty() {
                println!("notes:");
                for note in &groups.notes {
                    println!("  {}  {}", when(note.ts), note.text);
                }
            }
            if !groups.actions.is_empty() {
                println!("actions:");
                for action in &groups.actions {
                    println!("  {}", action.label);
                }
            }
            if groups.files.is_empty()
                && groups.projects.is_empty()
                && groups.notes.is_empty()
                && groups.actions.is_empty()
            {
                println!("nothing matches");
            }
        }

        "note" => {
            let text = rest.join(" ");
            anyhow::ensure!(!text.trim().is_empty(), "usage: filexd note <one line>");
            let path = inbox::capture(&conn, &data, &text, None)?;
            println!("saved in {}", path.display());
        }

        "notes" => {
            for (ts, text) in inbox::recent(&conn, 20)? {
                println!("{}  {}", when(ts), text);
            }
        }

        "wake" => {
            if rest.iter().any(|arg| arg == "--history") {
                let history = wake::history(&conn, 50)?;
                if history.is_empty() {
                    println!("no wake decisions yet");
                }
                for card in history {
                    println!(
                        "{}  {:<8}  snoozes {}  {}",
                        card.decided_at.map(when).unwrap_or_else(|| "-".into()),
                        card.state,
                        card.snoozes,
                        card.path
                    );
                }
                return Ok(());
            }
            let limit: usize = rest.first().and_then(|n| n.parse().ok()).unwrap_or(wake::WEEKLY_CARDS);
            let cards = wake::queue(&conn, limit)?;
            if cards.is_empty() {
                println!("nothing went quiet. good.");
            }
            for card in cards {
                println!(
                    "[{}]   last open {}   {}\n       {}",
                    card.id,
                    when(card.last_open),
                    card.project.unwrap_or_else(|| "loose".into()),
                    card.path.display()
                );
            }
        }

        "today" => {
            let view = today::snapshot(&conn, db::now())?;
            println!("continue:");
            if view.continue_cards.is_empty() {
                println!("  nothing yet");
            }
            for card in &view.continue_cards {
                println!(
                    "  {:<22} {:<5.2}  last alive {}  {}",
                    card.name,
                    card.score,
                    when(card.last_alive),
                    card.root
                );
            }
            println!("alive:");
            if view.alive.is_empty() {
                println!("  nothing alive this week");
            }
            for card in &view.alive {
                println!("  {:<22} last alive {}", card.name, when(card.last_alive));
            }
            if view.alive_more > 0 {
                println!("  ... and {} more projects", view.alive_more);
            }
            println!("changed today:");
            if view.changed_today.is_empty() {
                println!("  no changes in the last day");
            }
            for file in &view.changed_today {
                println!(
                    "  {}  {:<7} {:<16} {}",
                    when(file.ts),
                    file.kind,
                    file.project.as_deref().unwrap_or("loose"),
                    file.path
                );
            }
            println!("wake:");
            if view.wake.is_empty() {
                println!("  nothing waiting");
            }
            for card in &view.wake {
                println!("  [{}]  {}", card.id, card.path.display());
            }
            println!("apps:");
            if view.apps.is_empty() {
                println!("  no apps seen yet");
            }
            for app in &view.apps {
                println!("  {:<20} last run {}  runs {}", app.name, when(app.last_run), app.runs);
            }
        }

        "rescue" => {
            let report = rescue::report(&conn, db::now())?;
            println!("missing:");
            if report.missing.is_empty() {
                println!("  nothing missing");
            }
            for file in &report.missing {
                println!(
                    "  {}  {:<8} {:<16} {}",
                    when(file.last_seen),
                    file.kind,
                    file.project.as_deref().unwrap_or("loose"),
                    file.path
                );
            }
            println!("no copy marks:");
            if report.no_copy.is_empty() {
                println!("  none");
            }
            for mark in &report.no_copy {
                println!("  {}  {:<8} {}", when(mark.ts), mark.kind, mark.path);
            }
            println!("next five cards (default answer: let go):");
            if report.next_cards.is_empty() {
                println!("  nothing waiting");
            }
            for card in &report.next_cards {
                println!("  [{}]  {}", card.id, card.path.display());
            }
        }

        "answer" => {
            let id: i64 = rest
                .first()
                .and_then(|n| n.parse().ok())
                .context("usage: filexd answer <card id> keep|snooze|drop")?;
            let answer = rest
                .get(1)
                .and_then(|a| wake::Answer::parse(a))
                .context("answer must be keep, snooze or drop")?;
            println!("{}", wake::answer(&conn, id, answer, db::now())?);
        }

        "rank" => {
            let ts = db::now();
            rank::rescore(&conn, ts)?;
            println!("top projects:");
            for item in rank::top_projects(&conn, 6)? {
                let name: String = conn
                    .query_row("SELECT name FROM projects WHERE id = ?1", [item.id], |r| r.get(0))
                    .unwrap_or_else(|_| item.id.to_string());
                println!("  {:.2}  {}", item.score, name);
            }
            println!("top files:");
            for item in rank::top_files(&conn, 8)? {
                let path: String = conn
                    .query_row("SELECT path FROM files WHERE id = ?1", [item.id], |r| r.get(0))
                    .unwrap_or_default();
                println!("  {:.2}  {}", item.score, path);
            }
        }

        "pause" => {
            let words = rest.join(" ");
            let intent = if words.trim().is_empty() {
                None
            } else {
                Some(words.trim().to_string())
            };
            let point = points::pause(&mut conn, db::now(), intent.as_deref())?;
            println!("paused: {} at {}", point.label, when(point.ts));
            if let Some(note) = &point.note {
                println!("  {note}");
            }
        }

        "points" => {
            let list = points::list(&conn, 10)?;
            if list.is_empty() {
                println!("no pause points yet");
            }
            for point in list {
                println!(
                    "[{}]  {}  {}  {} files  {}",
                    point.id,
                    when(point.ts),
                    point.label,
                    point.files.len(),
                    point.note.as_deref().unwrap_or("")
                );
            }
        }

        "undo" => match undo::undo_last(&mut conn, &data)? {
            Some(outcome) => println!("{}", outcome.message),
            None => println!("nothing to undo"),
        },

        "clock" => {
            if rest.iter().any(|arg| arg == "--once") {
                let ts = number_after(rest, "--now")
                    .map(|value| value as i64)
                    .unwrap_or_else(db::now);
                let jobs = clock::run_due_with(&conn, &data, ts)?;
                if jobs.is_empty() {
                    println!("nothing due");
                } else {
                    println!("ran: {}", jobs.join(", "));
                }
            } else {
                println!("clock running: rank hourly, wake weekly, nightly check and prune nightly");
                let _handle = clock::spawn(db_path(), 60);
                loop {
                    std::thread::park();
                }
            }
        }

        "log" => {
            for entry in ledger::recent(&conn, 20)? {
                println!(
                    "{}  {:<8} {:<6} {}",
                    when(entry.ts),
                    entry.kind,
                    entry.source,
                    entry.path.or(entry.from_path).unwrap_or_default()
                );
            }
        }

        "snapshots" => {
            let file_id: Option<i64> = rest.first().and_then(|n| n.parse().ok());
            for snap in snapshots::list(&conn, file_id, 20)? {
                println!(
                    "[{}]  {}  {}  {}",
                    snap.id,
                    when(snap.ts),
                    snap.blob_hash.unwrap_or_else(|| "no copy".into()),
                    snap.path
                );
            }
        }

        "restore" => {
            let preview_only = rest.iter().any(|arg| arg == "--preview");
            let args: Vec<&String> = rest.iter().filter(|arg| arg.as_str() != "--preview").collect();
            let id: i64 = args
                .first()
                .and_then(|n| n.parse().ok())
                .context("usage: filexd restore [--preview] <snapshot id> <path>")?;
            let dest = args
                .get(1)
                .map(PathBuf::from)
                .context("give a destination path")?;
            let preview = snapshots::preview(&conn, &data, id, &dest)?;
            println!("{}", preview.summary());
            if preview_only {
                return Ok(());
            }
            let bytes = snapshots::restore(&conn, &data, id, &dest)?;
            println!("wrote {bytes} bytes to {}", dest.display());
        }

        "stats" => {
            let (files, projects, sessions, events) = timeline::counts(&conn)?;
            println!("database: {}", db_path().display());
            println!("data dir: {}", data.display());
            println!("files: {files}, projects: {projects}, sessions: {sessions}, events: {events}");
        }

        "where" => {
            println!("db:   {}", db_path().display());
            println!("data: {}", data.display());
        }

        _ => {
            println!(
                "filexd — Filex command line\n\
                 \n\
                 scan <folder> [--mft]    index a folder (--mft uses the MFT fast path)\n\
                 rescan [folder]          walk queued or named dirty branches\n\
                 check                    nightly disk-versus-index walk (reports only)\n\
                 journal [--tail N]       the NTFS change journal\n\
                 journal --read           catch up from the stored cursor\n\
                 journal --all            read the whole journal and time it (the cursor stays)\n\
                 catchup                  catch up from the stored cursor, a gap or long absence walks the folders\n\
                 watch [--once] [--verbose] [--seconds N] [--wait MS]\n\
                                          live: journal changes become rows and ledger lines\n\
                 watch --fallback <folder> [--seconds N]\n\
                                          watch a folder without the journal\n\
                 roots [add|remove <folder>]\n\
                                          the folders the watcher keeps\n\
                 exclude [add|remove <pattern>]\n\
                                          names a scan and the watcher skip\n\
                 setup <folder>           first-run: watch a folder, show the promise and exclusions\n\
                 projects                 list projects\n\
                 apps [--unused]          programs seen by the foreground watcher\n\
                 collections [add|show|remove]\n\
                                          saved live searches; never a copy\n\
                 duplicates [n]           files with the same content hash; never merged\n\
                 timeline [n]             recent sessions\n\
                 resume [point id]        what was open at a pause point\n\
                 search <words>           search text and names\n\
                 palette <words>          grouped files, projects, notes, actions\n\
                 note <one line>          save an idea now\n\
                 notes                    recent notes\n\
                 wake [n]                 cards that went quiet\n\
                 wake --history           past wake decisions\n\
                 answer <id> keep|snooze|drop\n\
                 today                    continue, alive, changed today, wake\n\
                 rescue                   missing files, no copy marks, next cards\n\
                 rank                     show the ranking\n\
                 pause [one line]         save this moment and one line of intent\n\
                 points                   saved moments\n\
                 undo                     undo the last ledger line\n\
                 crash-note [--clear]     local crash note; no network\n\
                 update --manifest <file> --payload <file>\n\
                                          opt-in check: hash and signature, no download\n\
                 export <file>            whole index in one file\n\
                 import <file>            restore an exported index\n\
                 clock [--once] [--now TS]\n\
                                          periodic jobs: rank hourly, wake weekly, check and prune nightly\n\
                 log                      what happened lately\n\
                 snapshots [file id]      saved copies\n\
                 restore [--preview] <id> <path>\n\
                                          show what comes back, then put a copy back\n\
                 stats                    counts\n\
                 where                    paths"
            );
        }
    }

    Ok(())
}

#[allow(dead_code)]
fn exists(path: &Path) -> bool {
    path.exists()
}

/// The drive letter of a folder, for the volume-level calls.
fn volume_of(path: &Path) -> Option<char> {
    let text = path.to_string_lossy();
    let mut chars = text.chars();
    let first = chars.next()?;
    if chars.next() == Some(':') && first.is_ascii_alphabetic() {
        Some(first.to_ascii_uppercase())
    } else {
        None
    }
}

/// Writes in a loop until the parent test kills this process. Used only by the
/// crash test: a real kill in the middle of a scan, a write or a checkpoint.
fn crash_probe(conn: &mut Connection, phase: &str, dir: &Path) -> Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let data = filex_core::data_dir();
    let budget = filex_core::default_budget(dir);
    let limit: usize = std::env::var("FILEX_CRASH_LIMIT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(usize::MAX);
    let mut ready = false;
    for round in 0..limit {
        match phase {
            "scan" => {
                for i in 0..6 {
                    let extra = dir.join(format!("s-{i}.txt"));
                    let _ = std::fs::write(
                        &extra,
                        format!("round {round} file {i} {}\n", "x".repeat((round + i) % 41)),
                    );
                }
                let _ = index::scan(conn, dir, &data, budget);
                if round % 3 == 0 {
                    let _ = std::fs::remove_file(dir.join(format!("s-{}.txt", round % 6)));
                }
            }
            "checkpoint" => {
                for i in 0..12 {
                    let file = dir.join(format!("c-{i}.txt"));
                    let _ = std::fs::write(
                        &file,
                        format!(
                            "round {round} file {i} {}\n",
                            "y".repeat((round * 3 + i) % 53)
                        ),
                    );
                }
                let _ = index::scan(conn, dir, &data, budget);
            }
            "write" => {
                let tx = conn.transaction()?;
                for i in 0..100 {
                    tx.execute(
                        "INSERT INTO events(ts, kind, source, path) VALUES (?1, 'write', 'crash', ?2)",
                        rusqlite::params![
                            db::now(),
                            dir.join(format!("w-{round}-{i}.txt")).to_string_lossy()
                        ],
                    )?;
                }
                tx.commit()?;
            }
            other => anyhow::bail!(
                "unknown crash-probe phase {other}; use scan, write or checkpoint"
            ),
        }
        if !ready {
            ready = true;
            println!("ready");
            let _ = std::io::stdout().flush();
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    Ok(())
}
