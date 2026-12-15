//! filexd: the small command line that drives the core.
//!
//! It is the same code the app uses. Every command works today.

use anyhow::{Context, Result};
use filex_core::{
    db, fallback, index, inbox, ledger, projects, rank, sessions, snapshots, timeline, usn, wake,
    watch, Result as FResult,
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

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest = &args[1..];
    let mut conn = open()?;
    let data = filex_core::data_dir();

    match command {
        "scan" => {
            let root = rest
                .first()
                .map(PathBuf::from)
                .context("usage: filexd scan <folder>")?;
            let budget = filex_core::default_budget(&root);
            let report = index::scan(&mut conn, &root, &data, budget)?;
            refresh_all(&mut conn)?;
            println!(
                "scanned {} files: {} new, {} changed, {} moved, {} gone",
                report.scanned, report.added, report.changed, report.moved, report.missing
            );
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
                let seconds = number_after(rest, "--seconds").unwrap_or(10).max(1) as u64;
                let serial = usn::Reader::open(volume)
                    .map(|reader| reader.serial())
                    .unwrap_or(0);
                index::remember_root(&conn, &folder)?;
                // Folder numbers by path. New folders are added as they are
                // created, so a file inside one still gets its path.
                let mut dirs = fallback::dirs_under(&folder);
                let mut events = 0usize;
                let mut failure: Option<anyhow::Error> = None;
                // Apply each change as it arrives, the way the live loop does:
                // a create must be seen while the file is still there.
                let mut on = |record: usn::Record| {
                    println!("{:<7} {}", record.kind(), record.name);
                    let mut record = record;
                    if let Some(parent) = dirs.get(&record.parent).cloned() {
                        let full = format!("{}\\{}", parent.trim_end_matches('\\'), record.name);
                        let live = std::fs::metadata(&full).map(|m| m.is_dir()).unwrap_or(false);
                        let known = dirs.values().any(|path| path.eq_ignore_ascii_case(&full));
                        if live || known {
                            // A folder is not a file row. The apply path takes
                            // it from here: no file line for a folder delete.
                            record.attributes |= 0x10;
                            if live {
                                let key = fallback::path_ref(Path::new(&full));
                                dirs.insert(record.fid, full.clone());
                                dirs.insert(key, full);
                            } else {
                                dirs.retain(|_, path| !path.eq_ignore_ascii_case(&full));
                            }
                        }
                    }
                    let mut lookup = |fid: &usn::FileRef| -> Option<String> { dirs.get(fid).cloned() };
                    let one = [record];
                    match watch::apply_fallback(&mut conn, volume, serial, &one, &mut lookup) {
                        Ok(applied) => events += applied.events,
                        Err(error) => {
                            if failure.is_none() {
                                failure = Some(error);
                            }
                        }
                    }
                };
                let seen = fallback::watch(&folder, seconds, &mut on)?;
                if let Some(error) = failure {
                    return Err(error);
                }
                if seen.overflowed {
                    // The law: a lost change is never silent.
                    conn.execute(
                        "INSERT INTO events(ts, kind, source, path) VALUES (?1, 'gap', 'fallback', ?2)",
                        rusqlite::params![
                            db::now(),
                            "fallback watch buffer overflowed: some changes may be missing"
                        ],
                    )?;
                    println!("gap: the fallback buffer overflowed, some changes may be missing");
                }
                println!("{} changes -> {events} events", seen.changes);
                return Ok(());
            }

            // The journal watcher holds one lock per machine. The fallback
            // above does not need it: it never reads or moves the journal cursor.
            let _lock = watch::claim(&data)
                .context("another Filex watcher is running; stop it first")?;
            let mut reader = usn::Reader::open(volume)?;
            let up = watch::catch_up(&mut conn, &data, &mut reader, volume)?;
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
            let session_id = match id {
                Some(id) => id,
                None => sessions::recent(&conn, 1)?
                    .first()
                    .map(|s| s.id)
                    .context("no sessions yet")?,
            };
            let payload = sessions::resume_payload(&conn, session_id)?;
            println!("{}", serde_json::to_string_pretty(&payload)?);
        }

        "search" => {
            let query = rest.join(" ");
            let mut hits = timeline::search(&conn, &query, 20)?;
            hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
            if hits.is_empty() {
                println!("no match for {query:?}");
            }
            for hit in hits {
                println!("{:.2}  {}", hit.score, hit.path);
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
            sessions::rebuild_default(&mut conn)?;
            let last = sessions::recent(&conn, 1)?.into_iter().next().context("nothing to pause")?;
            let payload = sessions::resume_payload(&conn, last.id)?;
            conn.execute(
                "INSERT INTO resume_points(ts, session_id, project_id, payload) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![db::now(), last.id, last.project_id, serde_json::to_string(&payload)?],
            )?;
            println!("paused: {} at {}", last.label, when(last.start));
        }

        "points" => {
            let mut stmt = conn.prepare(
                "SELECT id, ts, payload FROM resume_points ORDER BY ts DESC LIMIT 10",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
            })?;
            for row in rows {
                let (id, ts, payload) = row?;
                let value: serde_json::Value = serde_json::from_str(&payload).unwrap_or_default();
                let count = value["files"].as_array().map(|a| a.len()).unwrap_or(0);
                println!("[{id}]  {}  {count} files", when(ts));
            }
        }

        "undo" => match ledger::undo_last(&mut conn, 10)? {
            Some(message) => println!("{message}"),
            None => println!("nothing to undo"),
        },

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
            let id: i64 = rest
                .first()
                .and_then(|n| n.parse().ok())
                .context("usage: filexd restore <snapshot id> <path>")?;
            let dest = rest.get(1).map(PathBuf::from).context("give a destination path")?;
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
                 scan <folder>            index a folder\n\
                 journal [--tail N]       the NTFS change journal\n\
                 journal --read           catch up from the stored cursor\n\
                 journal --all            read the whole journal and time it (the cursor stays)\n\
                 catchup                  catch up from the stored cursor, a gap walks the folders\n\
                 watch [--once] [--verbose] [--seconds N] [--wait MS]\n\
                                          live: journal changes become rows and ledger lines\n\
                 watch --fallback <folder> [--seconds N]\n\
                                          watch a folder without the journal\n\
                 roots [add|remove <folder>]\n\
                                          the folders the watcher keeps\n\
                 exclude [add|remove <pattern>]\n\
                                          names a scan and the watcher skip\n\
                 projects                 list projects\n\
                 timeline [n]             recent sessions\n\
                 resume [session id]      what was open then\n\
                 search <words>           search text and names\n\
                 note <one line>          save an idea now\n\
                 notes                    recent notes\n\
                 wake [n]                 cards that went quiet\n\
                 answer <id> keep|snooze|drop\n\
                 rank                     show the ranking\n\
                 pause                    save this moment\n\
                 points                   saved moments\n\
                 undo                     move the last moved file back\n\
                 log                      what happened lately\n\
                 snapshots [file id]      saved copies\n\
                 restore <id> <path>      put a copy back\n\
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
