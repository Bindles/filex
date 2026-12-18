//! filex-bench: the speed guard.
//!
//! It makes its own corpus, so a number means the same thing on any PC.
//! Every measure is one JSON line on stdout. Notes go to stderr, so
//! `filex-bench gate >> bench/results.jsonl` keeps only the numbers.
//!
//! Built: `make`, `scan`, `search`, `watch`, `timeline`, `rank`, `duplicates`, `gate`.
//! `scan --mft` times the NTFS master file table walk (W12).

use anyhow::{bail, Context, Result};
use filex_core::{db, duplicates, index, timeline, usn, watch};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Bump this when the corpus layout changes, so an old corpus is rebuilt.
const CORPUS_VERSION: u64 = 1;

const FOLDERS: [&str; 4] = ["src", "docs", "notes", "assets"];

/// A fixed word list. Every file holds 80 of these words, and every search
/// query uses them, so a query always finds something and always finds it again.
const WORDS: &[&str] = &[
    "alpha", "amber", "anchor", "arc", "atlas", "beam", "birch", "blue", "bolt", "bridge",
    "cabin", "canvas", "cedar", "chalk", "cinder", "circuit", "cloud", "coast", "copper", "coral",
    "crate", "creek", "crown", "delta", "dune", "ember", "engine", "fabric", "fern", "field",
    "flint", "forest", "frost", "garden", "glass", "globe", "grain", "granite", "harbor", "haze",
    "hollow", "ink", "iron", "island", "ivory", "jade", "kernel", "lamp", "lantern", "leaf",
    "ledger", "light", "linen", "maple", "marble", "meadow", "mesa", "mill", "mist", "moss",
    "north", "oak", "ocean", "olive", "opal", "orbit", "paper", "peak", "pine", "plain", "plate",
    "pond", "quartz", "quiet", "rain", "reed", "ridge", "river", "robin", "rock", "rope", "rose",
    "rust", "salt", "sand", "silk", "slate", "snow", "south", "spark", "spring", "steel", "stone",
    "storm", "sun", "tide", "timber", "trail", "valley", "vapor", "vine", "wave", "west",
    "willow", "wind", "wood", "wool", "yard", "zinc", "zone",
];

/// Most of the corpus is text, because search needs text to read. A few kinds
/// that the index treats as binary keep the walk honest.
const EXTENSIONS: &[&str] = &[
    "md", "md", "md", "txt", "txt", "rs", "rs", "json", "py", "log", "png", "bin",
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        help();
        return ExitCode::SUCCESS;
    };
    let rest = &args[1..];

    let result = match command {
        "make" => parse(rest).and_then(|opts| cmd_make(&opts)),
        "scan" => parse(rest).and_then(|opts| cmd_scan(&opts)),
        "search" => parse(rest).and_then(|opts| cmd_search(&opts)),
        "watch" => parse(rest).and_then(|opts| cmd_watch(&opts)),
        "timeline" => parse(rest).and_then(|opts| cmd_timeline(&opts)),
        "rank" => parse(rest).and_then(|opts| cmd_rank(&opts)),
        "duplicates" => parse(rest).and_then(|opts| cmd_duplicates(&opts)),
        "queries" => parse(rest).and_then(|opts| cmd_queries(&opts)),
        "gate" => parse(rest).and_then(|opts| cmd_gate(&opts)),
        "help" | "--help" | "-h" => {
            help();
            Ok(ExitCode::SUCCESS)
        }
        other => {
            eprintln!("unknown command {other}");
            help();
            Ok(ExitCode::from(2))
        }
    };

    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Error: {error:#}");
            ExitCode::from(1)
        }
    }
}

fn help() {
    println!(
        "filex-bench — the speed guard

  make   [--files 100000] [--projects 300]   build the test corpus, once
  scan [--mft]                              time a cold and a warm scan (or the MFT fast path)
  search [--queries 500]                    time the search, p50 and p95, plus six edge queries
  watch [--files 4000]                      write a burst, read it back, time the ledger
  timeline [--pages 200]                    time keyset pages over 100,000 events
  rank                                      time a full rank rescore on the index
  duplicates [--groups 10000]               time the duplicate load for the app view
  queries                                   run the 30-query set in bench/queries.json
  gate                                      measure, compare to the budgets, exit 1 on a miss

  --home <folder>      where the corpus and its index live (default: Filex data folder / bench)
  --budgets <file>     the budget file (default: bench/budgets.toml)

Every measure is one JSON line on stdout, so this keeps a trend:
  filex-bench gate >> bench/results.jsonl"
    );
}

// ---------------------------------------------------------------- options ---

#[derive(Default)]
struct Opts {
    files: Option<usize>,
    projects: Option<usize>,
    queries: Option<usize>,
    pages: Option<usize>,
    groups: Option<usize>,
    mft: bool,
    home: Option<PathBuf>,
    budgets: Option<PathBuf>,
    seen: Vec<String>,
}

fn parse(args: &[String]) -> Result<Opts> {
    let mut opts = Opts::default();
    let mut at = 0;
    while at < args.len() {
        let flag = args[at].as_str();
        if flag == "--mft" {
            opts.mft = true;
            opts.seen.push(flag.to_string());
            at += 1;
            continue;
        }
        let value = args
            .get(at + 1)
            .with_context(|| format!("{flag} needs a value"))?;
        match flag {
            "--files" => {
                opts.files = Some(
                    value
                        .parse()
                        .with_context(|| format!("--files {value}: not a number"))?,
                )
            }
            "--projects" => {
                opts.projects = Some(
                    value
                        .parse()
                        .with_context(|| format!("--projects {value}: not a number"))?,
                )
            }
            "--queries" => {
                opts.queries = Some(
                    value
                        .parse()
                        .with_context(|| format!("--queries {value}: not a number"))?,
                )
            }
            "--groups" => {
                opts.groups = Some(
                    value
                        .parse()
                        .with_context(|| format!("--groups {value}: not a number"))?,
                )
            }
            "--pages" => {
                opts.pages = Some(
                    value
                        .parse()
                        .with_context(|| format!("--pages {value}: not a number"))?,
                )
            }
            "--home" => opts.home = Some(PathBuf::from(value)),
            "--budgets" => opts.budgets = Some(PathBuf::from(value)),
            other => bail!("unknown option {other}"),
        }
        opts.seen.push(flag.to_string());
        at += 2;
    }
    Ok(opts)
}

impl Opts {
    fn only(&self, allowed: &[&str]) -> Result<()> {
        for flag in &self.seen {
            if !allowed.contains(&flag.as_str()) {
                bail!("{flag} is not an option of this command");
            }
        }
        Ok(())
    }

    fn home(&self) -> PathBuf {
        self.home.clone().unwrap_or_else(|| {
            std::env::var("FILEX_BENCH_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| filex_core::data_dir().join("bench"))
        })
    }

    fn budget_file(&self) -> PathBuf {
        if let Some(path) = &self.budgets {
            return path.clone();
        }
        let local = PathBuf::from("bench/budgets.toml");
        if local.exists() {
            return local;
        }
        // The binary lives in <root>/target/release. Try the root it came from.
        if let Some(root) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .and_then(|release| release.parent().map(Path::to_path_buf))
            .and_then(|target| target.parent().map(Path::to_path_buf))
        {
            let candidate = root.join("bench/budgets.toml");
            if candidate.exists() {
                return candidate;
            }
        }
        local
    }
}

// ----------------------------------------------------------------- corpus ---

/// A small deterministic generator, so the corpus is the same on every run.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[(self.next() % list.len() as u64) as usize]
    }
}

fn body(index: u64) -> Vec<u8> {
    let mut rng = Rng::new(index.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xB3A1_5EED);
    let mut text = String::with_capacity(900);
    for line in 0..10 {
        text.push_str(&format!("line {line:02} "));
        for _ in 0..8 {
            text.push_str(rng.pick(WORDS));
            text.push(' ');
        }
        text.push('\n');
    }
    text.into_bytes()
}

fn project_dir(project: usize) -> String {
    format!("project-{project:04}")
}

fn manifest_file(home: &Path) -> PathBuf {
    home.join("corpus.json")
}

fn manifest_matches(home: &Path, files: usize, projects: usize) -> bool {
    let Ok(text) = std::fs::read_to_string(manifest_file(home)) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    value["version"].as_u64() == Some(CORPUS_VERSION)
        && value["files"].as_u64() == Some(files as u64)
        && value["projects"].as_u64() == Some(projects as u64)
}

fn build_corpus(root: &Path, files: usize, projects: usize) -> Result<()> {
    std::fs::create_dir_all(root).context("make the corpus folder")?;

    // One marker per project, so project detection has something real to find.
    for project in 0..projects {
        std::fs::create_dir_all(root.join(project_dir(project)).join(".git"))
            .context("make a project marker")?;
    }

    let per_project = files.div_ceil(projects);
    // Fixed times in the past: the corpus must look the same on every run.
    let time_base = 1_760_000_000u64;
    let mut index = 0u64;

    for project in 0..projects {
        for inside in 0..per_project {
            if index >= files as u64 {
                break;
            }
            let folder = FOLDERS[inside % FOLDERS.len()];
            let extension = EXTENSIONS[index as usize % EXTENSIONS.len()];
            let dir = root.join(project_dir(project)).join(folder);
            std::fs::create_dir_all(&dir)?;

            let path = dir.join(format!("file-{index:06}.{extension}"));
            let mut file = std::fs::File::create(&path)
                .with_context(|| format!("create {}", path.display()))?;
            // One in nineteen is empty, because an empty file is a real case.
            if index % 19 != 0 {
                file.write_all(&body(index))?;
            }
            file.set_modified(UNIX_EPOCH + Duration::from_secs(time_base + index % 86_400))
                .context("set a fixed file time")?;

            index += 1;
            if index % 10_000 == 0 {
                eprintln!("  {index} files");
            }
        }
    }
    Ok(())
}

fn cmd_make(opts: &Opts) -> Result<ExitCode> {
    opts.only(&["--files", "--projects", "--home"])?;
    let files = opts.files.unwrap_or(100_000);
    let projects = opts.projects.unwrap_or(300);
    if files == 0 || projects == 0 {
        bail!("--files and --projects must be at least 1");
    }
    let home = opts.home();
    std::fs::create_dir_all(&home).context("make the bench folder")?;
    let root = home.join("corpus");

    if root.exists() && manifest_matches(&home, files, projects) {
        eprintln!("corpus is ready: {files} files in {projects} projects");
        eprintln!("  {}", root.display());
        return Ok(ExitCode::SUCCESS);
    }

    if root.exists() {
        eprintln!("removing the old corpus at {}", root.display());
        std::fs::remove_dir_all(&root).context("remove the old corpus")?;
    }

    eprintln!("building {files} files in {projects} projects at {}", root.display());
    let started = Instant::now();
    build_corpus(&root, files, projects)?;
    std::fs::write(
        manifest_file(&home),
        json!({
            "version": CORPUS_VERSION,
            "files": files,
            "projects": projects,
        })
        .to_string(),
    )?;

    println!(
        "corpus {} files, {} projects, {:.1} s at {}",
        files,
        projects,
        started.elapsed().as_secs_f64(),
        root.display()
    );
    Ok(ExitCode::SUCCESS)
}

// ------------------------------------------------------------------- scan ---

struct ScanResult {
    report: index::Report,
    ms: f64,
}

fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn remove_index(path: &Path) -> Result<()> {
    for suffix in ["", "-wal", "-shm"] {
        let file = if suffix.is_empty() {
            path.to_path_buf()
        } else {
            sidecar(path, suffix)
        };
        match std::fs::remove_file(&file) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error).with_context(|| format!("remove {}", file.display()))
            }
        }
    }
    Ok(())
}

fn scan_once(db_file: &Path, home: &Path, root: &Path) -> Result<ScanResult> {
    let mut conn = db::open(db_file)?;
    let started = Instant::now();
    let report = index::scan(
        &mut conn,
        root,
        &home.join("data"),
        filex_core::default_budget(root),
    )?;
    Ok(ScanResult {
        report,
        ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}

fn scan_json(measure: &str, scan: &ScanResult) -> serde_json::Value {
    json!({
        "measure": measure,
        "files": scan.report.scanned,
        "ms": round(scan.ms, 1),
        "seconds": round(scan.ms / 1000.0, 2),
        "added": scan.report.added,
        "changed": scan.report.changed,
        "moved": scan.report.moved,
        "missing": scan.report.missing,
    })
}

fn cmd_scan(opts: &Opts) -> Result<ExitCode> {
    opts.only(&["--home", "--mft"])?;
    let home = opts.home();
    let root = home.join("corpus");
    if !root.exists() {
        bail!(
            "no corpus at {}: run `filex-bench make` first",
            root.display()
        );
    }
    if opts.mft {
        return cmd_scan_mft(&home, &root);
    }
    let db_file = home.join("scan.db");

    eprintln!("cold: empty index, page cache not flushed");
    remove_index(&db_file)?;
    let cold = scan_once(&db_file, &home, &root)?;
    println!("{}", scan_json("scan_cold", &cold));
    eprintln!(
        "  {} files in {:.1} s ({} new)",
        cold.report.scanned,
        cold.ms / 1000.0,
        cold.report.added
    );

    let warm = scan_once(&db_file, &home, &root)?;
    println!("{}", scan_json("scan_warm", &warm));
    eprintln!(
        "  {} files in {:.1} s ({} changed)",
        warm.report.scanned,
        warm.ms / 1000.0,
        warm.report.changed
    );

    Ok(ExitCode::SUCCESS)
}

/// Times the MFT fast path on the same corpus, cold and warm.
fn cmd_scan_mft(home: &Path, root: &Path) -> Result<ExitCode> {
    let Some(volume) = volume_of(root) else {
        bail!(
            "{} has no drive letter, so the MFT fast path cannot be used",
            root.display()
        );
    };
    let db_file = home.join("scan.db");
    let data_dir = home.join("data");
    let budget = filex_core::default_budget(root);

    // Check first: an unavailable MFT must not remove the existing index.
    if !filex_core::mft::available(volume) {
        eprintln!(
            "the MFT fast path is not available on {volume} (needs a readable NTFS volume and Administrator rights; the plain walk still works)"
        );
        return Ok(ExitCode::from(2));
    }

    remove_index(&db_file)?;
    let mut conn = db::open(&db_file)?;

    eprintln!("cold: empty index, MFT walk on {volume}:");
    let started = Instant::now();
    let cold = filex_core::mft::scan_mft(&mut conn, root, &data_dir, budget)?;
    let cold_ms = started.elapsed().as_secs_f64() * 1000.0;
    let cold = ScanResult {
        report: cold,
        ms: cold_ms,
    };
    println!("{}", scan_json("scan_mft_cold", &cold));
    eprintln!(
        "  {} files in {:.1} s ({} new)",
        cold.report.scanned,
        cold.ms / 1000.0,
        cold.report.added
    );

    let started = Instant::now();
    let warm = filex_core::mft::scan_mft(&mut conn, root, &data_dir, budget)?;
    let warm_ms = started.elapsed().as_secs_f64() * 1000.0;
    let warm = ScanResult {
        report: warm,
        ms: warm_ms,
    };
    println!("{}", scan_json("scan_mft_warm", &warm));
    eprintln!(
        "  {} files in {:.1} s ({} changed)",
        warm.report.scanned,
        warm.ms / 1000.0,
        warm.report.changed
    );
    Ok(ExitCode::SUCCESS)
}

// ------------------------------------------------------------------- rank ---

fn cmd_rank(opts: &Opts) -> Result<ExitCode> {
    opts.only(&["--files", "--home"])?;
    let home = opts.home();
    let db_file = home.join("scan.db");
    if !db_file.exists() {
        bail!("no index: run `filex-bench scan` first");
    }
    let conn = db::open(&db_file)?;
    let files: i64 = conn.query_row("SELECT COUNT(*) FROM files WHERE missing = 0", [], |row| {
        row.get(0)
    })?;
    // One warm pass, then measure one real rescore.
    let ts = db::now();
    filex_core::rank::rescore(&conn, ts)?;
    let started = Instant::now();
    let written = filex_core::rank::rescore(&conn, ts)?;
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    println!(
        "{}",
        json!({
            "measure": "rank",
            "files": files,
            "written": written,
            "ms": round(ms, 1),
        })
    );
    eprintln!("rank rescore over {files} files: {ms:.1} ms ({written} rows)");
    Ok(ExitCode::SUCCESS)
}

// ----------------------------------------------------------------- search ---

struct SearchResult {
    files: i64,
    queries: usize,
    times: Vec<f64>,
    hits: usize,
    /// (label, query, median ms over 5 runs, hits): one fixed query per edge
    /// class that the random word queries do not cover.
    edge: Vec<(&'static str, &'static str, f64, usize)>,
}

/// Fixed queries for the paths the dense word queries miss: sparse path-only,
/// medium prefix, zero matches, an underscore phrase, and non-ASCII zero and
/// dense (the dense non-ASCII one takes the exact FTS5 fallback at 1M).
const EDGE_QUERIES: [(&str, &str); 6] = [
    ("sparse_path", "000123"),
    ("medium_prefix", "004"),
    ("zero", "zzznope"),
    ("underscore_phrase", "flint_cloud"),
    ("nonascii_zero", "café"),
    ("nonascii_dense", "alphá"),
];

fn query(rng: &mut Rng) -> String {
    let first = *rng.pick(WORDS);
    if rng.next() % 3 == 0 {
        let second = *rng.pick(WORDS);
        format!("{first} {second}")
    } else {
        first.to_string()
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

fn measure_search(db_file: &Path, queries: usize) -> Result<SearchResult> {
    if !db_file.exists() {
        bail!("no index: run `filex-bench scan` first");
    }
    let conn = db::open(db_file)?;
    let files: i64 = conn.query_row("SELECT COUNT(*) FROM files WHERE missing = 0", [], |row| {
        row.get(0)
    })?;
    if files == 0 {
        bail!("the index is empty: run `filex-bench scan` first");
    }

    let mut rng = Rng::new(0x5EED_1234_ABCD);
    for _ in 0..20 {
        timeline::search(&conn, &query(&mut rng), 50)?;
    }

    let mut times = Vec::with_capacity(queries);
    let mut hits = 0usize;
    for _ in 0..queries {
        let text = query(&mut rng);
        let started = Instant::now();
        let found = timeline::search(&conn, &text, 50)?;
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        hits += found.len();
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    // Edge queries: one warm run, then the median of five timed runs.
    let mut edge = Vec::with_capacity(EDGE_QUERIES.len());
    for (label, text) in EDGE_QUERIES {
        let _ = timeline::search(&conn, text, 50)?;
        let mut runs = Vec::with_capacity(5);
        let mut found = 0usize;
        for _ in 0..5 {
            let started = Instant::now();
            found = timeline::search(&conn, text, 50)?.len();
            runs.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        runs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        edge.push((label, text, runs[2], found));
    }

    Ok(SearchResult {
        files,
        queries,
        times,
        hits,
        edge,
    })
}

fn search_json(search: &SearchResult) -> serde_json::Value {
    let mut edge = serde_json::Map::new();
    for (label, text, ms, hits) in &search.edge {
        edge.insert(
            (*label).to_string(),
            json!({"query": text, "ms": round(*ms, 2), "hits": hits}),
        );
    }
    json!({
        "measure": "search",
        "files": search.files,
        "queries": search.queries,
        "p50_ms": round(percentile(&search.times, 50.0), 2),
        "p95_ms": round(percentile(&search.times, 95.0), 2),
        "p99_ms": round(percentile(&search.times, 99.0), 2),
        "max_ms": round(*search.times.last().unwrap_or(&0.0), 2),
        "hits_avg": round(search.hits as f64 / search.queries.max(1) as f64, 1),
        "edge": serde_json::Value::Object(edge),
    })
}

fn cmd_search(opts: &Opts) -> Result<ExitCode> {
    opts.only(&["--queries", "--home"])?;
    let queries = opts.queries.unwrap_or(500).max(1);
    let home = opts.home();
    let search = measure_search(&home.join("scan.db"), queries)?;
    println!("{}", search_json(&search));
    eprintln!(
        "{} queries over {} files: p50 {:.2} ms, p95 {:.2} ms, {:.1} hits each",
        search.queries,
        search.files,
        percentile(&search.times, 50.0),
        percentile(&search.times, 95.0),
        search.hits as f64 / search.queries as f64
    );
    for (label, text, ms, hits) in &search.edge {
        eprintln!("  edge {label} ({text:?}): {ms:.2} ms, {hits} hits");
    }
    Ok(ExitCode::SUCCESS)
}

// ----------------------------------------------------------------- queries ---

/// Runs the 30-query set in `bench/queries.json`. A result is sensible when
/// the first hit shows the expected word in its path or snippet.
fn cmd_queries(opts: &Opts) -> Result<ExitCode> {
    opts.only(&["--home"])?;
    let home = opts.home();
    let db_file = home.join("scan.db");
    if !db_file.exists() {
        bail!("no index: run `filex-bench scan` first");
    }
    let conn = db::open(&db_file)?;
    let text = std::fs::read_to_string("bench/queries.json").context("read bench/queries.json")?;
    let list: Vec<serde_json::Value> = serde_json::from_str(&text)?;
    let mut sensible = 0usize;
    let mut failures: Vec<String> = Vec::new();
    let mut times: Vec<f64> = Vec::new();
    for item in &list {
        let q = item["query"].as_str().unwrap_or("");
        let expect = item["expect"].as_str().unwrap_or("").to_lowercase();
        let started = Instant::now();
        let hits = timeline::search(&conn, q, 50)?;
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        let ok = hits
            .first()
            .map(|h| {
                h.path.to_lowercase().contains(&expect)
                    || h.snippet.to_lowercase().contains(&expect)
            })
            .unwrap_or(false);
        if ok {
            sensible += 1;
        } else {
            failures.push(q.to_string());
        }
    }
    let total = list.len();
    times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p95 = percentile(&times, 95.0);
    println!(
        "{}",
        json!({
            "measure": "queries",
            "queries": total,
            "sensible": sensible,
            "p95_ms": round(p95, 2),
            "failures": failures,
        })
    );
    eprintln!("{sensible} of {total} queries gave a sensible first result; p95 {p95:.2} ms");
    Ok(if sensible == total {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

// ------------------------------------------------------------------- watch ---

struct WatchResult {
    files: usize,
    events: usize,
    lost: usize,
    deleted: usize,
    delete_lost: usize,
    burst_ms: f64,
    drain_ms: f64,
    ledger_ms: f64,
}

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

fn watch_json(watch: &WatchResult) -> serde_json::Value {
    json!({
        "measure": "watch",
        "files": watch.files,
        "events": watch.events,
        "lost": watch.lost,
        "deleted": watch.deleted,
        "delete_lost": watch.delete_lost,
        "burst_ms": round(watch.burst_ms, 1),
        "drain_ms": round(watch.drain_ms, 1),
        "to_ledger_ms": round(watch.ledger_ms, 1),
    })
}

/// Writes a burst of files, reads the journal back, and checks that every file
/// in the burst has a line. Then deletes one in eight and checks the rows.
fn measure_watch(home: &Path, files: usize) -> Result<WatchResult> {
    let burst = home.join("burst");
    if burst.exists() {
        std::fs::remove_dir_all(&burst)
            .with_context(|| format!("clear {}", burst.display()))?;
    }
    std::fs::create_dir_all(&burst).context("make the burst folder")?;

    let db_file = home.join("watch.db");
    remove_index(&db_file)?;
    let data_dir = home.join("data");
    let mut conn = db::open(&db_file)?;
    // A scan of the burst folder puts it in `meta`, and that list is the scope
    // the watcher keeps changes inside. An empty folder is the whole cost.
    index::scan(
        &mut conn,
        &burst,
        &data_dir,
        filex_core::default_budget(&burst),
    )?;

    let volume = volume_of(home).with_context(|| {
        format!(
            "{} has no drive letter, so the change journal cannot be read",
            home.display()
        )
    })?;
    let mut reader = usn::Reader::open(volume)?;
    let serial = reader.serial();
    let mut at = reader.refresh()?.next_usn;

    let mut dirs = Vec::with_capacity(40);
    for number in 0..40 {
        let dir = burst.join(format!("d{number:02}"));
        std::fs::create_dir_all(&dir)?;
        dirs.push(dir);
    }

    let started = Instant::now();
    let mut paths = Vec::with_capacity(files);
    for file in 0..files {
        let path = dirs[file % dirs.len()].join(format!("f-{file:05}.txt"));
        std::fs::write(&path, b"burst line\n")
            .with_context(|| format!("write {}", path.display()))?;
        paths.push(path);
    }
    let burst_ms = started.elapsed().as_secs_f64() * 1000.0;

    let until = reader.refresh()?.next_usn;
    let drain = Instant::now();
    let applied = watch::apply_from(
        &mut conn,
        &mut reader,
        volume,
        serial,
        at,
        until,
        |_| {},
    )?;
    let drain_ms = drain.elapsed().as_secs_f64() * 1000.0;
    at = until;

    // Every path in the burst needs a ledger line, not just a row.
    let mut seen: HashSet<String> = HashSet::new();
    {
        let mut stmt = conn
            .prepare("SELECT path FROM events WHERE source = 'journal' AND path IS NOT NULL")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            seen.insert(row?.to_lowercase());
        }
    }
    let lost = paths
        .iter()
        .filter(|path| !seen.contains(&path.to_string_lossy().to_lowercase()))
        .count();

    let mut removed = Vec::new();
    for (number, path) in paths.iter().enumerate() {
        if number % 8 == 0 {
            std::fs::remove_file(path)
                .with_context(|| format!("remove {}", path.display()))?;
            removed.push(path.clone());
        }
    }

    let until = reader.refresh()?.next_usn;
    let deleted = watch::apply_from(
        &mut conn,
        &mut reader,
        volume,
        serial,
        at,
        until,
        |_| {},
    )?;
    at = until;

    let mut gone: HashMap<String, i64> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT path, missing FROM files")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        for row in rows {
            let (path, missing) = row?;
            gone.insert(path.to_lowercase(), missing);
        }
    }
    let delete_lost = removed
        .iter()
        .filter(|path| {
            gone.get(&path.to_string_lossy().to_lowercase())
                .map(|missing| *missing == 0)
                .unwrap_or(true)
        })
        .count();

    // One file, from the write to its ledger line, as a person feels it.
    let probe = burst.join("probe.txt");
    let started = Instant::now();
    std::fs::write(&probe, b"probe\n").context("write the probe")?;
    let mut ledger_ms = -1.0f64;
    while started.elapsed() < Duration::from_secs(2) {
        let end = reader.refresh()?.next_usn;
        if end > at {
            let _ = watch::apply_from(
                &mut conn,
                &mut reader,
                volume,
                serial,
                at,
                end,
                |_| {},
            )?;
            at = end;
        }
        let last: Option<String> = conn
            .query_row(
                "SELECT path FROM events WHERE source = 'journal' ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .ok();
        if last
            .map(|path| path.to_lowercase().ends_with("probe.txt"))
            .unwrap_or(false)
        {
            ledger_ms = started.elapsed().as_secs_f64() * 1000.0;
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    Ok(WatchResult {
        files,
        events: applied.events + deleted.events,
        lost,
        deleted: removed.len(),
        delete_lost,
        burst_ms,
        drain_ms,
        ledger_ms,
    })
}

fn cmd_watch(opts: &Opts) -> Result<ExitCode> {
    opts.only(&["--files", "--home"])?;
    let files = opts.files.unwrap_or(4_000).max(16);
    let home = opts.home();
    std::fs::create_dir_all(&home).context("make the bench folder")?;
    let watch = measure_watch(&home, files)?;
    println!("{}", watch_json(&watch));
    eprintln!(
        "{} files in {:.0} ms; {} events, {} lost; {} deletes, {} lost; one change to the ledger in {:.1} ms",
        watch.files,
        watch.burst_ms,
        watch.events,
        watch.lost,
        watch.deleted,
        watch.delete_lost,
        watch.ledger_ms
    );
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------- timeline ---

const TIMELINE_EVENTS: usize = 100_000;
const TIMELINE_PAGE: usize = 200;

/// The timeline index: 100,000 events in 2,000 sessions and 50 projects,
/// built once under the bench home. The same data on every run.
fn timeline_db(home: &Path) -> Result<PathBuf> {
    let db_file = home.join("timeline.db");
    if db_file.exists() {
        if let Ok(conn) = db::open(&db_file) {
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
                .unwrap_or(0);
            if count as usize >= TIMELINE_EVENTS {
                return Ok(db_file);
            }
        }
    }
    remove_index(&db_file)?;
    let mut conn = db::open(&db_file)?;
    eprintln!("building {} timeline events at {}", TIMELINE_EVENTS, db_file.display());
    let base: i64 = 1_760_000_000;
    let projects = 50usize;
    let sessions = 2_000usize;
    let per_session = TIMELINE_EVENTS / sessions;
    let spacing: i64 = 2_600; // starts every 43 minutes, 50 events a minute apart
    let kinds = ["write", "write", "write", "move", "rename", "delete", "open"];
    let writers = [Some("code"), Some("code"), Some("agent"), Some("script"), None];

    {
        let tx = conn.transaction()?;
        for project in 0..projects {
            tx.execute(
                "INSERT INTO projects(id, name, root, marker, confidence, created_at)
                 VALUES (?1, ?2, ?3, '.git', 1.0, ?4)",
                (
                    project as i64 + 1,
                    format!("project-{project:04}"),
                    format!("C:\\work\\project-{project:04}"),
                    base,
                ),
            )?;
        }
        {
        let mut insert_session = tx.prepare(
            "INSERT INTO sessions(id, start, end, project_id, label, confidence)
             VALUES (?1, ?2, ?3, ?4, ?5, 1.0)",
        )?;
        let mut insert_event = tx.prepare(
            "INSERT INTO events(ts, kind, source, project_id, path, from_path, session_id, writer)
             VALUES (?1, ?2, 'journal', ?3, ?4, ?5, ?6, ?7)",
        )?;
        for session in 0..sessions {
            let project = session % projects;
            let start = base + session as i64 * spacing;
            let end = start + (per_session as i64 - 1) * 60;
            insert_session.execute((
                session as i64 + 1,
                start,
                end,
                project as i64 + 1,
                format!("project-{project:04}"),
            ))?;
            for inside in 0..per_session {
                let n = session * per_session + inside;
                let ts = start + inside as i64 * 60;
                let kind = kinds[n % kinds.len()];
                let path = format!(
                    "C:\\work\\project-{project:04}\\src\\file-{:06}.rs",
                    n % 20_000
                );
                let from_path: Option<String> = if kind == "move" || kind == "rename" {
                    Some(format!(
                        "C:\\work\\project-{project:04}\\src\\old-{:06}.rs",
                        n % 20_000
                    ))
                } else {
                    None
                };
                insert_event.execute((
                    ts,
                    kind,
                    project as i64 + 1,
                    path,
                    from_path,
                    session as i64 + 1,
                    writers[n % writers.len()],
                ))?;
            }
        }
        }
        tx.commit()?;
    }
    Ok(db_file)
}

struct TimelineResult {
    events: usize,
    pages: usize,
    page_size: usize,
    rows: usize,
    duplicates: usize,
    times: Vec<f64>,
}

/// Reads pages of the Timeline with the keyset cursor, newest first. No row
/// may appear twice, and every page is timed on its own.
fn measure_timeline(home: &Path, pages: usize) -> Result<TimelineResult> {
    let db_file = timeline_db(home)?;
    let conn = db::open(&db_file)?;
    let events = timeline::counts(&conn)?.3 as usize;

    // Warm the page cache and the statement cache before timing.
    let _ = timeline::events_page(&conn, TIMELINE_PAGE, None)?;

    let mut cursor: Option<timeline::EventCursor> = None;
    let mut times = Vec::with_capacity(pages);
    let mut rows = 0usize;
    let mut duplicates = 0usize;
    let mut seen: HashSet<i64> = HashSet::new();
    let mut ran = 0usize;

    for _ in 0..pages {
        let started = Instant::now();
        let page = timeline::events_page(&conn, TIMELINE_PAGE, cursor.as_ref())?;
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        if page.rows.is_empty() {
            break;
        }
        ran += 1;
        for row in &page.rows {
            rows += 1;
            if !seen.insert(row.id) {
                duplicates += 1;
            }
        }
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    Ok(TimelineResult {
        events,
        pages: ran,
        page_size: TIMELINE_PAGE,
        rows,
        duplicates,
        times,
    })
}

fn timeline_json(timeline: &TimelineResult) -> serde_json::Value {
    json!({
        "measure": "timeline",
        "events": timeline.events,
        "pages": timeline.pages,
        "page_size": timeline.page_size,
        "rows": timeline.rows,
        "duplicates": timeline.duplicates,
        "p50_ms": round(percentile(&timeline.times, 50.0), 3),
        "p95_ms": round(percentile(&timeline.times, 95.0), 3),
        "max_ms": round(*timeline.times.last().unwrap_or(&0.0), 3),
    })
}

fn cmd_timeline(opts: &Opts) -> Result<ExitCode> {
    opts.only(&["--pages", "--home"])?;
    let pages = opts.pages.unwrap_or(200).max(1);
    let home = opts.home();
    std::fs::create_dir_all(&home).context("make the bench folder")?;
    let timeline = measure_timeline(&home, pages)?;
    println!("{}", timeline_json(&timeline));
    eprintln!(
        "{} events, {} pages of {}: p50 {:.3} ms, p95 {:.3} ms, max {:.3} ms, {} rows, {} duplicates",
        timeline.events,
        timeline.pages,
        timeline.page_size,
        percentile(&timeline.times, 50.0),
        percentile(&timeline.times, 95.0),
        timeline.times.last().copied().unwrap_or(0.0),
        timeline.rows,
        timeline.duplicates
    );
    Ok(ExitCode::SUCCESS)
}

fn cmd_duplicates(opts: &Opts) -> Result<ExitCode> {
    opts.only(&["--groups", "--home"])?;
    let want = opts.groups.unwrap_or(10_000).max(1);
    let home = opts.home();
    let db_file = home.join("scan.db");
    let conn = db::open(&db_file)
        .with_context(|| format!("open {} (make a corpus first)", db_file.display()))?;
    let started = Instant::now();
    let totals = duplicates::totals(&conn)?;
    let groups = duplicates::groups_with(&conn, want, 8)?;
    let rows = duplicates::view_rows(&groups, 8);
    let load_ms = started.elapsed().as_secs_f64() * 1000.0;
    let shown_files: usize = groups.iter().map(|group| group.files.len().min(8)).sum();
    println!(
        "{}",
        json!({
            "measure": "duplicates",
            "groups": groups.len(),
            "total_groups": totals.0,
            "files_shown": shown_files,
            "total_files": totals.1,
            "rows": rows.len(),
            "load_ms": round(load_ms, 2),
        })
    );
    eprintln!(
        "{} of {} groups, {} of {} files, {} flat rows in {:.2} ms (query plus shared row builder)",
        groups.len(), totals.0, shown_files, totals.1, rows.len(), load_ms
    );
    Ok(ExitCode::SUCCESS)
}

// ----------------------------------------------------------------- budgets ---

struct Budgets {
    path: PathBuf,
    values: HashMap<String, f64>,
}

impl Budgets {
    fn need(&self, key: &str) -> Result<f64> {
        self.values
            .get(key)
            .copied()
            .with_context(|| format!("{} has no `{key}`", self.path.display()))
    }
}

/// A small reader for the budget file. It is flat on purpose: sections and
/// numbers. A line it cannot read is an error, so the file cannot drift.
fn load_budgets(path: &Path) -> Result<Budgets> {
    let text = std::fs::read_to_string(path).with_context(|| {
        format!(
            "read {} (run from the project root, or pass --budgets)",
            path.display()
        )
    })?;
    let mut values = HashMap::new();
    let mut section = String::new();

    for (number, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            bail!("{}:{}: expected `key = value`", path.display(), number + 1);
        };
        let (key, value) = (key.trim(), value.trim());
        if value.starts_with('"') {
            continue; // text, such as the machine name
        }
        let parsed: f64 = value.parse().with_context(|| {
            format!("{}:{}: `{value}` is not a number", path.display(), number + 1)
        })?;
        values.insert(format!("{section}.{key}"), parsed);
    }

    Ok(Budgets {
        path: path.to_path_buf(),
        values,
    })
}

// -------------------------------------------------------------------- gate ---

struct Check {
    name: String,
    value: f64,
    budget: f64,
    unit: &'static str,
    at_least: bool,
}

impl Check {
    fn at_most(name: &str, value: f64, budget: f64, unit: &'static str) -> Self {
        Self {
            name: name.to_string(),
            value,
            budget,
            unit,
            at_least: false,
        }
    }

    fn at_least(name: &str, value: f64, budget: f64, unit: &'static str) -> Self {
        Self {
            name: name.to_string(),
            value,
            budget,
            unit,
            at_least: true,
        }
    }

    fn passed(&self) -> bool {
        if self.at_least {
            self.value >= self.budget
        } else {
            self.value <= self.budget
        }
    }

    fn line(&self) -> String {
        format!(
            "  {:<14} {:>10} {:<2}  budget {:>10} {:<2}  {}",
            self.name,
            number(self.value),
            self.unit,
            number(self.budget),
            self.unit,
            if self.passed() { "pass" } else { "FAIL" }
        )
    }
}

fn number(value: f64) -> String {
    if (value - value.round()).abs() < 0.05 {
        format!("{:.0}", value)
    } else {
        format!("{:.1}", value)
    }
}

fn round(value: f64, places: u32) -> f64 {
    let scale = 10f64.powi(places as i32);
    (value * scale).round() / scale
}

fn binary_mb() -> Option<f64> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join("Filex.exe");
    let bytes = std::fs::metadata(path).ok()?.len();
    Some(bytes as f64 / (1024.0 * 1024.0))
}

fn cmd_gate(opts: &Opts) -> Result<ExitCode> {
    opts.only(&["--home", "--budgets"])?;
    let home = opts.home();
    let root = home.join("corpus");
    if !root.exists() {
        bail!(
            "no corpus at {}: run `filex-bench make` first",
            root.display()
        );
    }
    let budgets = load_budgets(&opts.budget_file())?;
    let db_file = home.join("scan.db");

    // Read every key and the binary before spending time on numbers. A gate
    // that measures first and then finds a missing budget has wasted the run.
    let max_scan_seconds = budgets.need("scan.seconds")?;
    let want_files = budgets.need("scan.files")?;
    let max_p50 = budgets.need("search.p50_ms")?;
    let max_p95 = budgets.need("search.p95_ms")?;
    let min_hits = budgets.need("search.hits_per_query")?;
    let max_binary = budgets.need("build.binary_mb")?;
    let burst = budgets.need("watch.burst_files")? as usize;
    let max_lost = budgets.need("watch.lost_events")?;
    let max_ledger = budgets.need("watch.change_to_ledger_ms")?;
    let max_page = budgets.need("timeline.page_ms")?;
    let binary = binary_mb().context(
        "Filex.exe is not next to filex-bench, so the binary budget cannot be checked: run `cargo build --release`",
    )?;

    eprintln!("budgets from {}", budgets.path.display());

    remove_index(&db_file)?;
    let cold = scan_once(&db_file, &home, &root)?;
    println!("{}", scan_json("scan_cold", &cold));

    let warm = scan_once(&db_file, &home, &root)?;
    println!("{}", scan_json("scan_warm", &warm));

    let search = measure_search(&db_file, 500)?;
    println!("{}", search_json(&search));

    let watch = measure_watch(&home, burst)?;
    println!("{}", watch_json(&watch));

    let timeline = measure_timeline(&home, 100)?;
    println!("{}", timeline_json(&timeline));

    let hits_each = search.hits as f64 / search.queries.max(1) as f64;
    let checks = vec![
        Check::at_most("scan cold", cold.ms / 1000.0, max_scan_seconds, "s"),
        Check::at_least("scan files", cold.report.scanned as f64, want_files, ""),
        // Seeing the files is not the same as writing them down.
        Check::at_least("scan added", cold.report.added as f64, want_files, ""),
        Check::at_most("search p50", percentile(&search.times, 50.0), max_p50, "ms"),
        Check::at_most("search p95", percentile(&search.times, 95.0), max_p95, "ms"),
        // A search that finds nothing must not pass on speed alone.
        Check::at_least("search hits", hits_each, min_hits, ""),
        Check::at_most("binary", binary, max_binary, "MB"),
        // A copy that loses one file is a broken promise.
        Check::at_most("watch lost", watch.lost as f64, max_lost, ""),
        Check::at_most("watch deleted", watch.delete_lost as f64, max_lost, ""),
        Check::at_most("watch ledger", watch.ledger_ms, max_ledger, "ms"),
        // A page of the Timeline must fit inside one frame of a scroll.
        Check::at_most("timeline page", percentile(&timeline.times, 95.0), max_page, "ms"),
        // A keyset page that repeats a row is a broken page.
        Check::at_most("timeline dupes", timeline.duplicates as f64, 0.0, ""),
    ];
    println!("{}", json!({"measure": "binary", "mb": round(binary, 2)}));

    let failed = checks.iter().filter(|check| !check.passed()).count();
    for check in &checks {
        eprintln!("{}", check.line());
    }
    eprintln!(
        "  {} checks, {} failed",
        checks.len(),
        failed
    );
    eprintln!("  not measured here: start and memory (W4 spike in PERF.md), scroll fps (app, W7 in PERF.md), journal (filexd times it), cpu");

    println!(
        "{}",
        json!({
            "measure": "gate",
            "checks": checks.len(),
            "failed": failed,
            "ok": failed == 0,
        })
    );

    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}
