use filex_core::{db, index, projects, rank, sessions, snapshots, timeline, wake};
use rusqlite::params;
use std::path::Path;

fn setup() -> (tempfile::TempDir, rusqlite::Connection, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let conn = db::open_memory().unwrap();
    let data = dir.path().join("data");
    (dir, conn, data)
}

#[test]
fn scan_finds_projects_and_search_finds_text() {
    let (dir, mut conn, data) = setup();
    let root = dir.path().join("work");
    let proj = root.join("demo");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(proj.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    std::fs::write(proj.join("notes.md"), "the timeline remembers everything").unwrap();

    let report = index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    assert_eq!(report.added, 2);
    assert_eq!(
        db::live_count(&conn).unwrap(),
        2,
        "the scan leaves the cached live count exact"
    );

    let found = projects::all(&conn).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "demo");
    assert_eq!(found[0].marker.as_deref(), Some("Cargo.toml"));

    let hits = timeline::search(&conn, "remembers", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].path.ends_with("notes.md"));
}

#[test]
fn rename_is_seen_as_a_move() {
    let (dir, mut conn, data) = setup();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("alpha.txt"), "one").unwrap();

    let first = index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    assert_eq!(first.added, 1);

    std::fs::rename(root.join("alpha.txt"), root.join("beta.txt")).unwrap();
    let second = index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    assert_eq!(second.moved, 1, "a rename must be a move, not new + gone");
    assert_eq!(second.added, 0);
    assert_eq!(second.missing, 0);
}

#[test]
fn changed_file_keeps_a_snapshot_and_restores() {
    let (dir, mut conn, data) = setup();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("draft.md");
    std::fs::write(&file, "version one").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    std::fs::write(&file, "version two is longer").unwrap();
    let report = index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    assert_eq!(report.changed, 1);

    let list = snapshots::list(&conn, None, 10).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].blob_hash.as_deref().map(|h| h.len()), Some(64));

    let out = dir.path().join("restored.md");
    snapshots::restore(&conn, &data, list[0].id, &out).unwrap();
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "version two is longer"
    );
}

#[test]
fn sessions_split_on_a_twenty_minute_gap() {
    let (_dir, mut conn, _data) = setup();
    for (ts, kind) in [
        (1_000i64, "write"),
        (1_600, "write"),
        (1_000 + 2_000, "write"),
    ] {
        conn.execute(
            "INSERT INTO events(ts, kind, source) VALUES (?1, ?2, 'test')",
            params![ts, kind],
        )
        .unwrap();
    }
    let count = sessions::rebuild(&mut conn, 1_200).unwrap();
    assert_eq!(
        count, 2,
        "gap of 400s joins, gap of 400s joins; 1600->3000 is 1400 > 1200"
    );
}

#[test]
fn wake_finds_quiet_work_and_takes_an_answer() {
    let (_dir, conn, _data) = setup();
    let now = db::now();
    conn.execute(
        "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen)
         VALUES ('f1', '/x/old.md', 10, 0, 0, 0)",
        [],
    )
    .unwrap();
    let file_id = conn.last_insert_rowid();
    let month = 30 * 86_400;
    for offset in [0i64, 1, 2] {
        conn.execute(
            "INSERT INTO events(ts, kind, source, file_id) VALUES (?1, 'open', 'test', ?2)",
            params![now - 40 * 86_400 + offset, file_id],
        )
        .unwrap();
    }

    let added = wake::enroll(&conn, now).unwrap();
    assert_eq!(added, 1);

    let cards = wake::queue(&conn, wake::WEEKLY_CARDS).unwrap();
    assert_eq!(cards.len(), 1);

    wake::answer(&conn, cards[0].id, wake::Answer::Snooze, now).unwrap();
    assert!(wake::queue(&conn, 5).unwrap().is_empty());
    let state: String = conn
        .query_row("SELECT state FROM wake WHERE id = ?1", [cards[0].id], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(state, "snoozed");
    let _ = month;
}

#[test]
fn rank_prefers_the_recent_and_the_pinned() {
    let (_dir, conn, _data) = setup();
    let now = db::now();
    conn.execute(
        "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen)
         VALUES ('old', '/x/old.md', 10, 0, 0, ?1)",
        params![now - 60 * 86_400],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen)
         VALUES ('new', '/x/new.md', 10, 0, 0, ?1)",
        params![now],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen, pinned)
         VALUES ('pin', '/x/pin.md', 10, 0, 0, ?1, 1)",
        params![now - 60 * 86_400],
    )
    .unwrap();

    rank::rescore(&conn, now).unwrap();
    let top = rank::top_files(&conn, 3).unwrap();
    let path_of = |id: i64| -> String {
        conn.query_row("SELECT path FROM files WHERE id = ?1", [id], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(path_of(top[0].id), "/x/pin.md");
    assert_eq!(path_of(top[1].id), "/x/new.md");
    assert_eq!(path_of(top[2].id), "/x/old.md");
}

#[test]
fn rank_keeps_missing_file_rank_score_and_project_best() {
    let (_dir, conn, _data) = setup();
    let now = db::now();
    let old = now - 60 * 86_400;
    conn.execute(
        "INSERT INTO projects(name, root, created_at) VALUES ('demo', '/x', ?1)",
        params![old],
    )
    .unwrap();
    let project = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen, project_id)
         VALUES ('live', '/x/live.md', 10, 0, 0, ?1, ?2)",
        params![now, project],
    )
    .unwrap();
    let live = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen, project_id, missing)
         VALUES ('gone', '/x/gone.md', 10, 0, 0, ?1, ?2, 1)",
        params![old, project],
    )
    .unwrap();
    let gone = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO events(ts, kind, source, project_id) VALUES (?1, 'write', 'test', ?2)",
        params![old, project],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO rank(target_kind, target_id, score, updated_at)
         VALUES ('file', ?1, 0.1, ?2)",
        params![live, old],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO rank(target_kind, target_id, score, updated_at)
         VALUES ('file', ?1, 0.9, ?2)",
        params![gone, old],
    )
    .unwrap();

    let written = rank::rescore(&conn, now).unwrap();
    assert_eq!(written, 2, "one live file and one project row");

    let live_score: f64 = conn
        .query_row("SELECT score FROM files WHERE id = ?1", [live], |r| {
            r.get(0)
        })
        .unwrap();
    let live_rank: f64 = conn
        .query_row(
            "SELECT score FROM rank WHERE target_kind = 'file' AND target_id = ?1",
            [live],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(live_score, live_rank);
    assert!(
        live_rank > 0.4 && live_rank < 0.6,
        "live recency score, got {live_rank}"
    );

    let gone_score: f64 = conn
        .query_row("SELECT score FROM files WHERE id = ?1", [gone], |r| {
            r.get(0)
        })
        .unwrap();
    let gone_rank: f64 = conn
        .query_row(
            "SELECT score FROM rank WHERE target_kind = 'file' AND target_id = ?1",
            [gone],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        gone_score, 0.9,
        "missing file keeps its old rank score copy"
    );
    assert_eq!(gone_rank, 0.9, "missing file rank row is not rewritten");

    let project_score: f64 = conn
        .query_row(
            "SELECT score FROM rank WHERE target_kind = 'project' AND target_id = ?1",
            [project],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        (project_score - 0.9).abs() < 1e-12,
        "project best must use the stale missing-file score, got {project_score}"
    );
    let project_copy: f64 = conn
        .query_row("SELECT score FROM projects WHERE id = ?1", [project], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        project_copy, project_score,
        "the projects table keeps the same project score"
    );
}

#[test]
fn checkpoint_keeps_one_copy_per_content() {
    let (dir, conn, data) = setup();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let a = root.join("a.md");
    let b = root.join("b.md");
    std::fs::write(&a, "same bytes").unwrap();
    std::fs::write(&b, "same bytes").unwrap();

    conn.execute(
        "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen)
         VALUES ('a', ?1, 10, 0, 0, 0)",
        params![a.to_string_lossy()],
    )
    .unwrap();
    let id = conn.last_insert_rowid();

    snapshots::checkpoint(&conn, &data, id, &a, 10, "test").unwrap();
    snapshots::checkpoint(&conn, &data, id, &b, 10, "test").unwrap();

    let blobs: i64 = conn
        .query_row("SELECT COUNT(*) FROM blobs", [], |r| r.get(0))
        .unwrap();
    let snaps: i64 = conn
        .query_row("SELECT COUNT(*) FROM snapshots", [], |r| r.get(0))
        .unwrap();
    assert_eq!(blobs, 1, "same content is stored once");
    assert_eq!(snaps, 2);

    assert!(Path::new(&snapshots::blob_dir(&data)).exists());
}
