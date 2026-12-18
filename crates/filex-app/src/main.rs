//! Filex: the window.
//!
//! Lean rules this file follows:
//! - No IPC and no JSON. The UI reads SQLite rows straight into the view.
//! - The rows for a screen are read before the frame, never inside a frame.
//! - Text is `SharedString`, so the per-frame clone is a pointer copy.
//! - `uniform_list` draws only the rows that are on screen.
//!
//! W5: tray Pause and Resume, the Resume screen, the clock thread.
//! W6: Ctrl+K palette with grouped results and keyset pages, Undo and Ctrl+Z.
//! W7: resizable sidebar (`gpui-panes`), Timeline screen with keyset pages,
//!     scroll frame counter.
//! W8: Projects screen, Inbox capture line (Ctrl+Shift+Space), watcher banner.
//! W9: Today bands (Continue, Alive, Changed today) with the Wake strip,
//!     and the Rescue screen with the full Wake review and history.
//! W10: the foreground watcher thread, estimated session marks, writer labels.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use filex_core::{
    collections, db, duplicates, foreground, inbox, index, palette, points, projects, rescue,
    sessions, timeline, today, undo, wake, watch,
};
use gpui::{
    div, prelude::*, px, rgb, rgba, size, uniform_list, AnyElement, App, Bounds, Context, Entity,
    FontWeight, GraphicalEnvironment, Keystroke, PathPromptOptions, QuitMode, SharedString,
    UniformListScrollHandle, Window, WindowBounds, WindowOptions, WindowingRequest,
};
use gpui_panes::{Pane, MOTION_MS};
use gpui_platform::application;
use rusqlite::Connection;
use std::sync::OnceLock;

mod shell;

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

thread_local! {
    /// The current window's view, so a tray Pause can update its top bar.
    static VIEW: RefCell<Option<Entity<Filex>>> = const { RefCell::new(None) };
}

fn process_start() -> Instant {
    *PROCESS_START.get_or_init(Instant::now)
}

/// Pastel accents, as in DESIGN.md section 14.
const ACCENTS: [u32; 5] = [0xf7b267, 0xb9a7e8, 0x8fd6b4, 0x9ec5e8, 0xf2a7c3];

const BG: u32 = 0x0b0b0e;
const FG: u32 = 0xe8e8ee;
const DIM: u32 = 0x7a7a88;
const MUTED: u32 = 0x9a9aa8;
const LINE: u32 = 0x1d1d24;
const CARD: u32 = 0x15151b;
const ORANGE: u32 = 0xffb27a;

const SIDEBAR_DEFAULT: f32 = 190.0;
const SIDEBAR_MIN: f32 = 140.0;
const SIDEBAR_MAX: f32 = 340.0;
const SIDEBAR_COLLAPSED: f32 = 44.0;
const TIMELINE_PAGE: usize = 400;
const DUPLICATE_GROUPS_LIMIT: usize = 10_000;
const DUPLICATE_PATHS_PER_GROUP: usize = 8;
const DUPLICATE_ROW_H: f32 = 26.0;
const DUPLICATE_LIST_MAX_ROWS: usize = 15;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Today,
    Timeline,
    Projects,
    Search,
    Rescue,
    Inbox,
    Resume,
}

impl Screen {
    fn title(self) -> &'static str {
        match self {
            Screen::Today => "Today",
            Screen::Timeline => "Timeline",
            Screen::Projects => "Projects",
            Screen::Search => "Search",
            Screen::Rescue => "Rescue",
            Screen::Inbox => "Inbox",
            Screen::Resume => "Resume",
        }
    }
}

#[derive(Clone)]
#[allow(dead_code)]
struct Row {
    path: SharedString,
    project: SharedString,
    when: SharedString,
    accent: u32,
}

struct PointView {
    when: SharedString,
    label: SharedString,
    note: Option<SharedString>,
    files: Vec<SharedString>,
}

#[derive(Clone)]
struct FileRowUI {
    path: SharedString,
    project: SharedString,
    accent: u32,
    when: SharedString,
    snippet: SharedString,
    why: SharedString,
}

#[derive(Clone)]
struct ProjectRowUI {
    name: SharedString,
    root: SharedString,
}

#[derive(Clone)]
struct NoteRowUI {
    when: SharedString,
    text: SharedString,
}

#[derive(Clone)]
struct ActionRowUI {
    label: SharedString,
    key: SharedString,
}

#[derive(Clone, Debug, PartialEq)]
enum DuplicateRowUI {
    Head { text: SharedString },
    Path { text: SharedString },
    More { text: SharedString },
}

/// Flatten duplicate groups into rows for the virtual list. The text and
/// row rules live in core so the bench measures the same builder.
fn duplicate_view_rows(groups: &[duplicates::DuplicateGroup]) -> Vec<DuplicateRowUI> {
    duplicates::view_rows(groups, DUPLICATE_PATHS_PER_GROUP)
        .into_iter()
        .map(|row| match row.kind {
            duplicates::DuplicateRowKind::Head => DuplicateRowUI::Head {
                text: SharedString::from(row.text),
            },
            duplicates::DuplicateRowKind::Path => DuplicateRowUI::Path {
                text: SharedString::from(row.text),
            },
            duplicates::DuplicateRowKind::More => DuplicateRowUI::More {
                text: SharedString::from(row.text),
            },
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Item {
    File(usize),
    More,
    Project(usize),
    Note(usize),
    Action(usize),
}

#[derive(Clone)]
struct PaletteState {
    add_root: bool,
    input: String,
    cursor: Option<timeline::SearchCursor>,
    files: Vec<FileRowUI>,
    projects: Vec<ProjectRowUI>,
    notes: Vec<NoteRowUI>,
    actions: Vec<ActionRowUI>,
    items: Vec<Item>,
    selected: usize,
    error: Option<SharedString>,
}

impl PaletteState {
    fn new() -> Self {
        Self {
            add_root: false,
            input: String::new(),
            cursor: None,
            files: Vec::new(),
            projects: Vec::new(),
            notes: Vec::new(),
            actions: Vec::new(),
            items: Vec::new(),
            selected: 0,
            error: None,
        }
    }

    fn rebuild_items(&mut self) {
        let mut items = Vec::new();
        for ix in 0..self.files.len() {
            items.push(Item::File(ix));
        }
        if self.cursor.is_some() {
            items.push(Item::More);
        }
        for ix in 0..self.projects.len() {
            items.push(Item::Project(ix));
        }
        for ix in 0..self.notes.len() {
            items.push(Item::Note(ix));
        }
        for ix in 0..self.actions.len() {
            items.push(Item::Action(ix));
        }
        self.items = items;
        if self.selected >= self.items.len() {
            self.selected = 0;
        }
    }

    fn move_selection(&mut self, delta: isize) {
        if self.items.is_empty() {
            self.selected = 0;
            return;
        }
        let len = self.items.len() as isize;
        let next = (self.selected as isize + delta).rem_euclid(len);
        self.selected = next as usize;
    }
}

/// One row of the flat Timeline list: a day header, a session block or an event line.
#[derive(Clone)]
enum TlRow {
    Day(SharedString),
    Session {
        label: SharedString,
        span: SharedString,
        writer: SharedString,
        session_id: i64,
        accent: u32,
        estimated: bool,
    },
    Event {
        time: SharedString,
        kind: SharedString,
        path: SharedString,
        project: SharedString,
        writer: SharedString,
        accent: u32,
    },
}

#[derive(Clone)]
struct ProjectCardUI {
    id: i64,
    name: SharedString,
    root: SharedString,
    last_alive: SharedString,
    files: usize,
    sessions: usize,
    score: f64,
    accent: u32,
}

#[derive(Clone)]
struct SessionRowUI {
    when: SharedString,
    label: SharedString,
    events: i64,
}

struct ProjectViewUI {
    name: SharedString,
    root: SharedString,
    last_alive: SharedString,
    accent: u32,
    continue_files: Vec<SharedString>,
    sessions: Vec<SessionRowUI>,
    files: Vec<SharedString>,
    notes: Vec<SharedString>,
    majority_writer: Option<SharedString>,
    writers: Vec<SharedString>,
}

#[derive(Clone)]
struct InboxState {
    input: String,
}

#[derive(Clone)]
struct TodayFileUI {
    path: SharedString,
    project: SharedString,
    accent: u32,
    kind: SharedString,
    when: SharedString,
}

#[derive(Clone)]
struct WakeCardUI {
    id: i64,
    path: SharedString,
    project: SharedString,
    accent: u32,
    last_open: SharedString,
    snoozes: i64,
}

#[derive(Clone)]
struct AppRowUI {
    name: SharedString,
    last_run: SharedString,
    runs: i64,
}

struct TodayUI {
    continue_cards: Vec<ProjectCardUI>,
    alive: Vec<ProjectCardUI>,
    alive_more: usize,
    changed: Vec<TodayFileUI>,
    wake: Vec<WakeCardUI>,
    apps: Vec<AppRowUI>,
}

#[derive(Clone)]
struct HistoryRowUI {
    path: SharedString,
    state: SharedString,
    when: SharedString,
    snoozes: i64,
}

#[derive(Clone)]
struct MissingRowUI {
    path: SharedString,
    project: SharedString,
    last_seen: SharedString,
    kind: SharedString,
}

#[derive(Clone)]
struct NoCopyRowUI {
    path: SharedString,
    when: SharedString,
    kind: SharedString,
}

struct RescueUI {
    cards: Vec<WakeCardUI>,
    history: Vec<HistoryRowUI>,
    missing: Vec<MissingRowUI>,
    no_copy: Vec<NoCopyRowUI>,
    answered_this_week: usize,
    remaining: usize,
}

struct Filex {
    screen: Screen,
    rows: Vec<Row>,
    total: i64,
    roots: Vec<SharedString>,
    painted: bool,
    started: Instant,
    warm_started: Option<Instant>,
    conn: Option<Connection>,
    status: Option<SharedString>,
    paused: Option<SharedString>,
    resume: Option<PointView>,
    palette: Option<PaletteState>,
    picking_folder: bool,

    // W7: the resizable sidebar and the Timeline.
    pane: Pane,
    pane_path: std::path::PathBuf,
    pane_shown: f32,
    sidebar_collapsed: bool,
    pane_anim: Option<(f32, f32, Instant)>,
    dragging_divider: bool,
    drag_last_x: Option<f32>,
    timeline_rows: Vec<TlRow>,
    timeline_next: Option<timeline::EventCursor>,
    timeline_last_day: Option<String>,
    timeline_last_session: Option<i64>,
    timeline_loaded: bool,
    timeline_loading: bool,
    timeline_scroll: UniformListScrollHandle,
    timeline_events: usize,
    scroll_last_offset: f32,
    scroll_last_move: Option<Instant>,
    scroll_started: Option<Instant>,
    scroll_last_frame: Option<Instant>,
    scroll_frames: u32,
    scroll_intervals: Vec<f32>,

    // W8: Projects, Inbox, watcher banner.
    projects: Vec<ProjectCardUI>,
    projects_loaded: bool,
    project_open: Option<ProjectViewUI>,
    inbox_overlay: Option<InboxState>,
    inbox_notes: Vec<NoteRowUI>,
    inbox_loaded: bool,
    watcher_off: bool,
    // W23: a visible reason when the index cannot be read, never an empty window.
    db_error: Option<SharedString>,
    rows_ok: bool,

    // W9: Today bands, the Wake strip and the Rescue screen.
    today: Option<TodayUI>,
    rescue: Option<RescueUI>,

    // W14–W17: crash note, keys sheet and the About speed panel.
    crash_note: Option<SharedString>,
    keys_open: bool,
    about_open: bool,
    open_ms: u128,
    about_mb: f64,

    // W15: Collections and Duplicates overlays.
    collections_open: bool,
    collections_rows: Vec<(String, String)>,
    collections_error: Option<SharedString>,
    duplicates_open: bool,
    duplicate_rows: Rc<Vec<DuplicateRowUI>>,
    duplicate_groups_shown: usize,
    duplicate_totals: (usize, usize),
    duplicate_error: Option<SharedString>,
}

fn db_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("FILEX_DB") {
        return std::path::PathBuf::from(p);
    }
    filex_core::data_dir().join("filex.db")
}

fn when(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%d %b %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

fn hhmm(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default()
}

/// The day key (sortable) and the day label shown as a Timeline header.
fn date_label(ts: i64) -> (String, String) {
    match chrono::DateTime::from_timestamp(ts, 0) {
        Some(t) => {
            let local = t.with_timezone(&chrono::Local);
            (
                local.format("%Y-%m-%d").to_string(),
                local.format("%a %d %b").to_string(),
            )
        }
        None => ("unknown".to_string(), "Unknown day".to_string()),
    }
}

fn span_text(start: i64, end: i64) -> String {
    let secs = (end - start).max(0);
    if secs >= 3600 {
        format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("{}m", secs / 60)
    }
}

fn accent_for(name: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in name.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(16777619);
    }
    ACCENTS[(h % ACCENTS.len() as u32) as usize]
}

fn kind_color(kind: &str) -> u32 {
    match kind {
        "write" => 0x9ec5e8,
        "move" | "rename" => 0xf7b267,
        "delete" | "missing" | "no_copy" => 0xf2a7c3,
        "open" => 0x8fd6b4,
        "note" => 0xb9a7e8,
        _ => 0x7a7a88,
    }
}

/// Opens a file with the OS default app. Only called on Enter or a click.
fn open_path(path: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", path])
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

/// One short, plain line for an index error. Never a stack trace or a multi-line dump.
fn one_line_error(text: &str) -> String {
    let line = text.lines().next().unwrap_or("unknown error").trim();
    if line.is_empty() {
        "unknown error".to_string()
    } else {
        line.to_string()
    }
}

fn index_error(error: &anyhow::Error) -> String {
    one_line_error(&format!("{error:#}"))
}

/// The Welcome screen is only for a working, empty index.
fn welcome_shown(roots_empty: bool, total: i64, db_error: Option<&SharedString>) -> bool {
    roots_empty && total == 0 && db_error.is_none()
}

/// The folder picker asks for one folder; use the first path if it returns one.
fn picked_folder(paths: Option<Vec<std::path::PathBuf>>) -> Option<std::path::PathBuf> {
    paths.and_then(|paths| paths.into_iter().next())
}

/// One row read over an open connection. LIMIT keeps the view small and the
/// start flat. The total comes from the cached live count in `meta`. Any
/// error goes back as one plain line, so the window can show it instead of a
/// fake empty state.
fn read_load(conn: &Connection) -> Result<(Vec<Row>, i64, Vec<SharedString>), String> {
    let total: i64 = db::live_count(conn).map_err(|error| index_error(&error))?;
    let roots: Vec<SharedString> = filex_core::index::roots(conn)
        .map_err(|error| index_error(&error))?
        .into_iter()
        .map(|root| SharedString::from(root.to_string_lossy().to_string()))
        .collect();
    let mut stmt = conn
        .prepare(
            "SELECT f.path, COALESCE(p.name, ''), f.last_seen
               FROM files f LEFT JOIN projects p ON p.id = f.project_id
              WHERE f.missing = 0
              ORDER BY f.last_seen DESC
              LIMIT 500",
        )
        .map_err(|error| one_line_error(&error.to_string()))?;
    let mut rows = Vec::new();
    let mapped = stmt
        .query_map([], |r| {
            let path: String = r.get(0)?;
            let project: String = r.get(1)?;
            let seen: i64 = r.get(2)?;
            Ok((path, project, seen))
        })
        .map_err(|error| one_line_error(&error.to_string()))?;
    for item in mapped {
        let (path, project, seen) = item.map_err(|error| one_line_error(&error.to_string()))?;
        rows.push(Row {
            accent: accent_for(&project),
            path: SharedString::from(path),
            project: SharedString::from(project),
            when: SharedString::from(when(seen)),
        });
    }
    Ok((rows, total, roots))
}

/// One row read on its own connection (a screen refresh).
fn load() -> Result<(Vec<Row>, i64, Vec<SharedString>), String> {
    let conn = db::open(&db_path()).map_err(|error| index_error(&error))?;
    read_load(&conn)
}

fn hit_row(hit: timeline::Hit) -> FileRowUI {
    let project = hit.project.unwrap_or_default();
    FileRowUI {
        accent: accent_for(&project),
        path: SharedString::from(hit.path),
        project: SharedString::from(project),
        when: SharedString::from(when(hit.last_seen)),
        snippet: SharedString::from(hit.snippet),
        why: SharedString::from(hit.why),
    }
}

fn card_ui(card: projects::ProjectCard) -> ProjectCardUI {
    ProjectCardUI {
        accent: accent_for(&card.name),
        id: card.id,
        name: SharedString::from(card.name),
        root: SharedString::from(card.root),
        last_alive: SharedString::from(if card.last_alive > 0 {
            when(card.last_alive)
        } else {
            "—".to_string()
        }),
        files: card.files,
        sessions: card.sessions,
        score: card.score,
    }
}

fn wake_card_ui(card: wake::Card) -> WakeCardUI {
    let project = card.project.unwrap_or_default();
    WakeCardUI {
        id: card.id,
        accent: accent_for(&project),
        path: SharedString::from(card.path.to_string_lossy().to_string()),
        project: SharedString::from(project),
        last_open: SharedString::from(if card.last_open > 0 {
            when(card.last_open)
        } else {
            "—".to_string()
        }),
        snoozes: card.snoozes,
    }
}

/// One read for the Today screen over an open connection: three bands and
/// the Wake strip.
fn read_today_snapshot(conn: &Connection) -> Result<TodayUI, String> {
    let snap = today::snapshot(conn, db::now()).map_err(|error| index_error(&error))?;
    Ok(TodayUI {
        continue_cards: snap.continue_cards.into_iter().map(card_ui).collect(),
        alive: snap.alive.into_iter().map(card_ui).collect(),
        alive_more: snap.alive_more,
        changed: snap
            .changed_today
            .into_iter()
            .map(|file| {
                let project = file.project.unwrap_or_default();
                TodayFileUI {
                    accent: accent_for(&project),
                    path: SharedString::from(file.path),
                    project: SharedString::from(project),
                    kind: SharedString::from(file.kind),
                    when: SharedString::from(when(file.ts)),
                }
            })
            .collect(),
        wake: snap.wake.into_iter().map(wake_card_ui).collect(),
        apps: snap
            .apps
            .into_iter()
            .map(|app| AppRowUI {
                name: SharedString::from(app.name),
                last_run: SharedString::from(when(app.last_run)),
                runs: app.runs,
            })
            .collect(),
    })
}

/// One read for the Today screen on its own connection (a refresh).
fn load_today_snapshot() -> Result<TodayUI, String> {
    let conn = db::open(&db_path()).map_err(|error| index_error(&error))?;
    read_today_snapshot(&conn)
}

/// What the first frame needs from the index: the row list, the live total,
/// the roots and, for Today, its snapshot.
struct FirstData {
    loaded: Result<(Vec<Row>, i64, Vec<SharedString>), String>,
    today: Option<Result<TodayUI, String>>,
}

/// Opens the index once and reads the startup data. On a cold start this runs
/// on the loader thread while the platform starts; on a warm open the worker
/// runs it while the GPU session attaches. `load_ms` covers open, schema check
/// and the row read, as before.
fn load_first(want_today: bool) -> FirstData {
    let t = Instant::now();
    let conn = match db::open(&db_path()) {
        Ok(conn) => conn,
        Err(error) => {
            let message = index_error(&error);
            println!("load_ms={}", t.elapsed().as_millis());
            mark("load_worker", t);
            return FirstData {
                loaded: Err(message.clone()),
                today: want_today.then(|| Err(message)),
            };
        }
    };
    let loaded = read_load(&conn);
    println!("load_ms={}", t.elapsed().as_millis());
    mark("load_worker", t);
    let today = if want_today {
        let t = Instant::now();
        let today = read_today_snapshot(&conn);
        mark("today_read", t);
        Some(today)
    } else {
        None
    };
    FirstData { loaded, today }
}

/// One read for the Rescue screen: the Wake review and the rescue report.
fn load_rescue_snapshot() -> Result<RescueUI, String> {
    let conn = db::open(&db_path()).map_err(|error| index_error(&error))?;
    let ts = db::now();
    let review = wake::review(&conn, ts).map_err(|error| index_error(&error))?;
    let report = rescue::report(&conn, ts).map_err(|error| index_error(&error))?;
    Ok(RescueUI {
        cards: review.cards.into_iter().map(wake_card_ui).collect(),
        history: review
            .history
            .into_iter()
            .map(|h| HistoryRowUI {
                path: SharedString::from(h.path),
                state: SharedString::from(h.state),
                when: SharedString::from(h.decided_at.map(when).unwrap_or_default()),
                snoozes: h.snoozes,
            })
            .collect(),
        missing: report
            .missing
            .into_iter()
            .map(|m| MissingRowUI {
                path: SharedString::from(m.path),
                project: SharedString::from(m.project.unwrap_or_default()),
                last_seen: SharedString::from(when(m.last_seen)),
                kind: SharedString::from(m.kind),
            })
            .collect(),
        no_copy: report
            .no_copy
            .into_iter()
            .map(|n| NoCopyRowUI {
                path: SharedString::from(n.path),
                when: SharedString::from(when(n.ts)),
                kind: SharedString::from(n.kind),
            })
            .collect(),
        answered_this_week: review.answered_this_week,
        remaining: review.remaining,
    })
}

/// A writer with no process and no content mark is shown as "unknown".
fn writer_label(writer: Option<&str>) -> String {
    match writer.map(str::trim) {
        None | Some("") | Some("unknown") => "unknown".to_string(),
        Some(other) => other.to_string(),
    }
}

fn writer_color(writer: &str) -> u32 {
    if writer.is_empty() || writer == "unknown" {
        0x5f5f6c
    } else if writer.to_ascii_lowercase().starts_with("agent") {
        0xb9a7e8
    } else {
        0x8a8a98
    }
}

fn section_label(text: &'static str) -> gpui::Div {
    div()
        .mt_2()
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(ORANGE))
        .child(text)
}

fn empty_line(text: &'static str) -> gpui::Div {
    div().text_xs().text_color(rgb(DIM)).child(text)
}

impl Filex {
    /// The only writer of `db_error`. One line on stdout too, so a probe can see it.
    fn set_db_error(&mut self, error: Option<String>) {
        if let Some(message) = &error {
            println!("db_error={message}");
        }
        self.db_error = error.map(SharedString::from);
    }

    fn with_conn<T>(&mut self, f: impl FnOnce(&mut Connection) -> T) -> Option<T> {
        if self.conn.is_none() {
            match db::open(&db_path()) {
                Ok(conn) => {
                    self.conn = Some(conn);
                    self.set_db_error(None);
                }
                Err(error) => {
                    let message = index_error(&error);
                    self.set_db_error(Some(message));
                    return None;
                }
            }
        }
        self.conn.as_mut().map(f)
    }

    /// Puts the rows from `load()` into the view. A failure clears the rows and
    /// shows its reason; it never leaves a fake empty Welcome screen behind.
    fn apply_load(&mut self, loaded: Result<(Vec<Row>, i64, Vec<SharedString>), String>) {
        match loaded {
            Ok((rows, total, roots)) => {
                self.rows = rows;
                self.total = total;
                self.roots = roots;
                self.rows_ok = true;
                self.set_db_error(None);
            }
            Err(error) => {
                self.rows.clear();
                self.total = 0;
                self.roots.clear();
                self.rows_ok = false;
                self.set_db_error(Some(error));
            }
        }
    }

    fn refresh_watcher(&mut self) {
        self.watcher_off = !watch::is_running(&filex_core::data_dir());
    }

    /// A success clears the banner only when the row list was also read cleanly;
    /// a failed row read stays visible.
    fn refresh_today(&mut self) {
        match load_today_snapshot() {
            Ok(today) => {
                self.today = Some(today);
                if self.rows_ok {
                    self.set_db_error(None);
                }
            }
            Err(error) => {
                self.today = None;
                self.set_db_error(Some(error));
            }
        }
    }

    fn load_rescue(&mut self) {
        match load_rescue_snapshot() {
            Ok(rescue) => {
                self.rescue = Some(rescue);
                if self.rows_ok {
                    self.set_db_error(None);
                }
            }
            Err(error) => {
                self.rescue = None;
                self.set_db_error(Some(error));
            }
        }
    }

    /// Keep, Snooze or Let go on one Wake card. Reloads Today and Rescue.
    fn answer_wake(&mut self, id: i64, answer: wake::Answer, cx: &mut Context<Self>) {
        let started = Instant::now();
        let result = self.with_conn(|conn| wake::answer(conn, id, answer, db::now()));
        match result {
            Some(Ok(message)) => {
                println!(
                    "wake_answer_ms={:.1} answer={message}",
                    started.elapsed().as_secs_f64() * 1000.0
                );
                self.status = Some(SharedString::from(message));
            }
            Some(Err(error)) => {
                self.status = Some(SharedString::from(format!("Wake answer failed: {error}")));
            }
            None => {
                self.status = Some(SharedString::from("The index is not open."));
            }
        }
        self.refresh_today();
        if self.screen == Screen::Rescue {
            self.load_rescue();
        }
        cx.notify();
    }

    fn refresh_resume(&mut self) {
        let point = self.with_conn(|conn| points::last(conn));
        self.resume = match point {
            Some(Ok(Some(p))) => Some(PointView {
                when: SharedString::from(when(p.ts)),
                label: SharedString::from(p.label),
                note: p.note.map(SharedString::from),
                files: p.files.into_iter().map(SharedString::from).collect(),
            }),
            Some(Err(error)) => {
                self.status = Some(SharedString::from(format!("Resume failed: {error}")));
                None
            }
            _ => None,
        };
    }

    fn set_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if screen == Screen::Search {
            self.screen = Screen::Search;
            self.open_palette(cx);
            return;
        }
        self.screen = screen;
        match screen {
            Screen::Today => {
                self.apply_load(load());
                self.refresh_today();
            }
            Screen::Timeline => {
                if !self.timeline_loaded {
                    self.load_timeline_first();
                }
            }
            Screen::Projects => {
                if !self.projects_loaded {
                    self.load_projects();
                }
                self.project_open = None;
            }
            Screen::Inbox => {
                if !self.inbox_loaded {
                    self.load_inbox_notes();
                }
            }
            Screen::Resume => self.refresh_resume(),
            Screen::Rescue => self.load_rescue(),
            _ => {}
        }
        self.refresh_watcher();
        cx.notify();
    }

    // ------------------------------------------------------------- W7 pane --

    fn on_mouse_move(&mut self, event: &gpui::MouseMoveEvent, cx: &mut Context<Self>) {
        if !self.dragging_divider {
            return;
        }
        let x = event.position.x.as_f32();
        if let Some(last) = self.drag_last_x {
            let dx = x - last;
            self.drag_last_x = Some(x);
            if dx != 0.0 {
                let width = self.pane.drag_by(dx);
                self.pane_shown = width;
                self.sidebar_collapsed = false;
                cx.notify();
            }
        } else {
            self.drag_last_x = Some(x);
        }
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if !self.dragging_divider {
            return;
        }
        self.dragging_divider = false;
        self.drag_last_x = None;
        match self.pane.save(&self.pane_path) {
            Ok(()) => println!("pane_width={:.0} saved=1", self.pane.width()),
            Err(error) => println!("pane_width={:.0} saved=0 error={error}", self.pane.width()),
        }
        cx.notify();
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.pane_anim.is_some() {
            return;
        }
        self.sidebar_collapsed = !self.sidebar_collapsed;
        let target = if self.sidebar_collapsed {
            SIDEBAR_COLLAPSED
        } else {
            self.pane.width()
        };
        self.pane_anim = Some((self.pane_shown, target, Instant::now()));
        cx.notify();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let done = match this.update(cx, |this, cx| {
                let done = this.tick_sidebar_anim();
                cx.notify();
                done
            }) {
                Ok(done) => done,
                Err(_) => true,
            };
            if done {
                break;
            }
        })
        .detach();
    }

    fn tick_sidebar_anim(&mut self) -> bool {
        let Some((from, to, started)) = self.pane_anim else {
            return true;
        };
        let t = (started.elapsed().as_secs_f32() * 1000.0 / MOTION_MS as f32).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t) * (1.0 - t);
        self.pane_shown = from + (to - from) * eased;
        if t >= 1.0 {
            self.pane_shown = to;
            self.pane_anim = None;
            true
        } else {
            false
        }
    }

    // --------------------------------------------------------- W7 Timeline --

    fn append_timeline(&mut self, rows: Vec<timeline::EventRow>) {
        // Session confidence: 1.0 with real opens, below 1.0 means an estimated length.
        let mut confidence: std::collections::HashMap<i64, f64> = std::collections::HashMap::new();
        let ids: Vec<i64> = rows.iter().filter_map(|ev| ev.session_id).collect();
        if !ids.is_empty() {
            let _ = self.with_conn(|conn| -> anyhow::Result<()> {
                let mut stmt = conn.prepare("SELECT confidence FROM sessions WHERE id = ?1")?;
                for id in ids {
                    if confidence.contains_key(&id) {
                        continue;
                    }
                    if let Ok(value) = stmt.query_row(rusqlite::params![id], |r| r.get::<_, f64>(0))
                    {
                        confidence.insert(id, value);
                    }
                }
                Ok(())
            });
        }
        for ev in rows {
            let (day_key, day_label) = date_label(ev.ts);
            if self.timeline_last_day.as_deref() != Some(day_key.as_str()) {
                self.timeline_rows
                    .push(TlRow::Day(SharedString::from(day_label)));
                self.timeline_last_day = Some(day_key);
                self.timeline_last_session = None;
            }
            if let Some(sid) = ev.session_id {
                if self.timeline_last_session != Some(sid) {
                    let label = ev
                        .session_label
                        .clone()
                        .unwrap_or_else(|| "loose files".to_string());
                    let start = ev.session_start.unwrap_or(ev.ts);
                    let end = ev.session_end.unwrap_or(ev.ts);
                    let estimated = confidence.get(&sid).map(|c| *c < 1.0).unwrap_or(false);
                    let span = format!("{}–{} · {}", hhmm(start), hhmm(end), span_text(start, end));
                    let block_writer = ev.writer.clone().unwrap_or_default();
                    let block_writer = if block_writer == "unknown" {
                        String::new()
                    } else {
                        block_writer
                    };
                    self.timeline_rows.push(TlRow::Session {
                        label: SharedString::from(label),
                        span: SharedString::from(span),
                        writer: SharedString::from(block_writer),
                        session_id: sid,
                        accent: accent_for(ev.project.as_deref().unwrap_or("")),
                        estimated,
                    });
                    self.timeline_last_session = Some(sid);
                }
            } else {
                self.timeline_last_session = None;
            }
            let project = ev.project.clone().unwrap_or_default();
            let path = ev
                .path
                .clone()
                .or_else(|| ev.from_path.clone())
                .unwrap_or_default();
            self.timeline_rows.push(TlRow::Event {
                time: SharedString::from(hhmm(ev.ts)),
                kind: SharedString::from(ev.kind.clone()),
                path: SharedString::from(path),
                project: SharedString::from(project.clone()),
                writer: SharedString::from(writer_label(ev.writer.as_deref())),
                accent: accent_for(&project),
            });
            self.timeline_events += 1;
        }
    }

    fn load_timeline_first(&mut self) {
        let started = Instant::now();
        let page = self.with_conn(|conn| timeline::events_page(conn, TIMELINE_PAGE, None));
        println!(
            "timeline_page_ms={:.1}",
            started.elapsed().as_secs_f64() * 1000.0
        );
        self.timeline_rows.clear();
        self.timeline_last_day = None;
        self.timeline_last_session = None;
        self.timeline_next = None;
        self.timeline_events = 0;
        self.timeline_loaded = true;
        match page {
            Some(Ok(page)) => {
                self.append_timeline(page.rows);
                self.timeline_next = page.next;
            }
            Some(Err(error)) => {
                self.status = Some(SharedString::from(format!("Timeline failed: {error}")));
            }
            None => {}
        }
    }

    fn load_timeline_more(&mut self) {
        let Some(cursor) = self.timeline_next.clone() else {
            self.timeline_loading = false;
            return;
        };
        let started = Instant::now();
        let page = self.with_conn(|conn| timeline::events_page(conn, TIMELINE_PAGE, Some(&cursor)));
        println!(
            "timeline_page_ms={:.1}",
            started.elapsed().as_secs_f64() * 1000.0
        );
        self.timeline_loading = false;
        match page {
            Some(Ok(page)) => {
                self.append_timeline(page.rows);
                self.timeline_next = page.next;
            }
            Some(Err(error)) => {
                self.status = Some(SharedString::from(format!("Timeline failed: {error}")));
            }
            None => {}
        }
    }

    fn open_session_resume(&mut self, session_id: i64, cx: &mut Context<Self>) {
        let result = self.with_conn(|conn| -> anyhow::Result<Option<PointView>> {
            let session: Option<(i64, Option<String>)> = conn
                .query_row(
                    "SELECT start, label FROM sessions WHERE id = ?1",
                    rusqlite::params![session_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok();
            let Some((start, label)) = session else {
                return Ok(None);
            };
            let mut stmt = conn.prepare(
                "SELECT DISTINCT f.path FROM events e
                 JOIN files f ON f.id = e.file_id
                 WHERE e.session_id = ?1 AND f.missing = 0
                 ORDER BY f.mtime DESC LIMIT 25",
            )?;
            let files = stmt
                .query_map(rusqlite::params![session_id], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Some(PointView {
                when: SharedString::from(when(start)),
                label: SharedString::from(label.unwrap_or_else(|| "loose files".into())),
                note: None,
                files: files.into_iter().map(SharedString::from).collect(),
            }))
        });
        match result {
            Some(Ok(Some(view))) => {
                self.resume = Some(view);
                self.screen = Screen::Resume;
                self.status = Some(SharedString::from("Resumed a session from the Timeline."));
            }
            Some(Ok(None)) => {
                self.status = Some(SharedString::from("That session is gone."));
            }
            Some(Err(error)) => {
                self.status = Some(SharedString::from(format!("Resume failed: {error}")));
            }
            None => {}
        }
        cx.notify();
    }

    /// Counts frames while the Timeline scroll offset is moving. Idle cost:
    /// one clock read per render. Logs `scroll_fps=` when a scroll burst ends.
    fn note_scroll_frame(&mut self) {
        let now = Instant::now();
        let offset = f32::from(self.timeline_scroll.0.borrow().base_handle.offset().y);
        if (offset - self.scroll_last_offset).abs() > 0.5 {
            self.scroll_last_offset = offset;
            self.scroll_last_move = Some(now);
            if self.scroll_started.is_none() {
                self.scroll_started = Some(now);
                self.scroll_last_frame = None;
                self.scroll_frames = 0;
                self.scroll_intervals.clear();
            }
        }
        let active = self
            .scroll_last_move
            .map(|t| now.duration_since(t) <= Duration::from_millis(500))
            .unwrap_or(false);
        let Some(started) = self.scroll_started else {
            return;
        };
        if active {
            if let Some(last) = self.scroll_last_frame {
                let dt = now.duration_since(last).as_secs_f32() * 1000.0;
                if dt > 0.0 {
                    self.scroll_intervals.push(dt);
                }
            }
            self.scroll_last_frame = Some(now);
            self.scroll_frames += 1;
            if now.duration_since(started) >= Duration::from_millis(500) && self.scroll_frames >= 10
            {
                self.flush_scroll_stats(now.duration_since(started).as_secs_f32());
            }
        } else if self.scroll_frames > 0 {
            self.flush_scroll_stats(now.duration_since(started).as_secs_f32());
        }
    }

    fn flush_scroll_stats(&mut self, elapsed_s: f32) {
        let frames = self.scroll_frames.max(1);
        let fps = frames as f32 / elapsed_s.max(0.001);
        let mut sorted = self.scroll_intervals.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p95 = if sorted.is_empty() {
            0.0
        } else {
            sorted[((sorted.len() - 1) as f32 * 0.95).round() as usize]
        };
        println!("scroll_fps={fps:.1} scroll_frames={frames} scroll_frame_ms_p95={p95:.1}");
        self.scroll_started = None;
        self.scroll_last_frame = None;
        self.scroll_frames = 0;
        self.scroll_intervals.clear();
    }

    // --------------------------------------------------------- W8 Projects --

    fn load_projects(&mut self) {
        self.projects_loaded = true;
        let result = self.with_conn(|conn| projects::cards(conn));
        match result {
            Some(Ok(cards)) => {
                self.projects = cards.into_iter().map(card_ui).collect();
            }
            Some(Err(error)) => {
                self.status = Some(SharedString::from(format!("Projects failed: {error}")));
                self.projects.clear();
            }
            None => self.projects.clear(),
        }
    }

    fn open_project(&mut self, id: i64) {
        let started = Instant::now();
        let result = self.with_conn(|conn| projects::view(conn, id));
        println!(
            "project_view_ms={:.1}",
            started.elapsed().as_secs_f64() * 1000.0
        );
        match result {
            Some(Ok(Some(view))) => {
                self.project_open = Some(ProjectViewUI {
                    accent: accent_for(&view.card.name),
                    name: SharedString::from(view.card.name),
                    root: SharedString::from(view.card.root),
                    last_alive: SharedString::from(if view.card.last_alive > 0 {
                        when(view.card.last_alive)
                    } else {
                        "—".to_string()
                    }),
                    continue_files: view
                        .continue_files
                        .into_iter()
                        .map(SharedString::from)
                        .collect(),
                    sessions: view
                        .sessions
                        .into_iter()
                        .map(|s| {
                            let estimated = s.confidence < 1.0;
                            SessionRowUI {
                                when: SharedString::from(format!(
                                    "{} · {}{}",
                                    when(s.start),
                                    span_text(s.start, s.end),
                                    if estimated { " · estimated" } else { "" }
                                )),
                                label: SharedString::from(s.label),
                                events: s.events,
                            }
                        })
                        .collect(),
                    files: view
                        .files
                        .into_iter()
                        .map(|f| SharedString::from(f.path))
                        .collect(),
                    notes: view.notes.into_iter().map(SharedString::from).collect(),
                    majority_writer: view.majority_writer.map(|group| {
                        SharedString::from(format!(
                            "Mostly written by {} ({} of {} files, {:.0}% sure)",
                            group.writer,
                            group.files,
                            view.card.files,
                            group.confidence * 100.0
                        ))
                    }),
                    writers: view
                        .writers
                        .iter()
                        .map(|group| {
                            SharedString::from(format!(
                                "{}: {} files ({:.0}% sure)",
                                group.writer,
                                group.files,
                                group.confidence * 100.0
                            ))
                        })
                        .collect(),
                });
            }
            Some(Ok(None)) => {
                self.status = Some(SharedString::from("Project not found."));
            }
            Some(Err(error)) => {
                self.status = Some(SharedString::from(format!("Project failed: {error}")));
            }
            None => {}
        }
    }

    // ------------------------------------------------------------ W8 Inbox --

    fn load_inbox_notes(&mut self) {
        self.inbox_loaded = true;
        match self.with_conn(|conn| inbox::recent(conn, 50)) {
            Some(Ok(notes)) => {
                self.inbox_notes = notes
                    .into_iter()
                    .map(|(ts, text)| NoteRowUI {
                        when: SharedString::from(when(ts)),
                        text: SharedString::from(text),
                    })
                    .collect();
            }
            _ => self.inbox_notes.clear(),
        }
    }

    fn open_inbox(&mut self, cx: &mut Context<Self>) {
        self.palette = None;
        self.screen = Screen::Inbox;
        if !self.inbox_loaded {
            self.load_inbox_notes();
        }
        self.refresh_watcher();
        self.inbox_overlay = Some(InboxState {
            input: String::new(),
        });
        cx.notify();
    }

    fn submit_inbox(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.inbox_overlay.take() else {
            return;
        };
        let text = state.input.trim().to_string();
        if text.is_empty() {
            cx.notify();
            return;
        }
        let data = filex_core::data_dir();
        let project_id = self.with_conn(|conn| {
            sessions::recent(conn, 1)
                .ok()
                .and_then(|list| list.first().and_then(|s| s.project_id))
        });
        let project_id = project_id.flatten();
        let started = Instant::now();
        let result = self.with_conn(|conn| inbox::capture(conn, &data, &text, project_id));
        match result {
            Some(Ok(path)) => {
                println!(
                    "inbox_save_ms={:.1} note={}",
                    started.elapsed().as_secs_f64() * 1000.0,
                    path.display()
                );
                self.status = Some(SharedString::from(format!("Saved to {}", path.display())));
                self.inbox_loaded = false;
                if self.screen == Screen::Inbox {
                    self.load_inbox_notes();
                }
                self.apply_load(load());
                self.projects_loaded = false;
                self.refresh_today();
            }
            Some(Err(error)) => {
                self.status = Some(SharedString::from(format!("Note failed: {error}")));
                self.inbox_overlay = Some(InboxState { input: state.input });
            }
            None => {
                self.status = Some(SharedString::from("The index is not open."));
            }
        }
        cx.notify();
    }

    // ------------------------------------------------------------ W6 palette --

    fn open_palette(&mut self, cx: &mut Context<Self>) {
        self.palette = Some(PaletteState::new());
        self.refresh_palette(cx);
    }

    /// Show one folder error in the status line, and in the palette when it is open.
    fn set_folder_error(&mut self, message: String) {
        if let Some(p) = self.palette.as_mut() {
            p.error = Some(SharedString::from(message.clone()));
        }
        self.status = Some(SharedString::from(message));
    }

    /// Open the native folder picker for one folder to watch.
    fn pick_folder(&mut self, cx: &mut Context<Self>) {
        if self.picking_folder {
            return;
        }
        self.picking_folder = true;
        println!("folder_picker_open");
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from("Watch this folder")),
        });
        cx.spawn(async move |this, cx| {
            let picked = receiver.await;
            let _ = this.update(cx, |this, cx| {
                this.picking_folder = false;
                match picked {
                    Ok(Ok(paths)) => {
                        if let Some(path) = picked_folder(paths) {
                            println!("folder_picker_chosen={}", path.display());
                            this.palette = None;
                            this.add_root_path(path, cx);
                        } else {
                            println!("folder_picker_cancelled");
                        }
                    }
                    Ok(Err(error)) => {
                        let message = format!(
                            "Cannot open the folder picker: {}",
                            one_line_error(&error.to_string())
                        );
                        println!("folder_picker_error={message}");
                        this.set_folder_error(message);
                    }
                    Err(_) => println!("folder_picker_closed"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_palette(&mut self, cx: &mut Context<Self>) {
        let Some((text, add_root)) = self.palette.as_ref().map(|p| (p.input.clone(), p.add_root))
        else {
            return;
        };
        if add_root {
            cx.notify();
            return;
        }
        let started = Instant::now();
        let result = self.with_conn(
            |conn| -> anyhow::Result<(timeline::SearchPage, palette::Groups)> {
                let page = timeline::search_page(conn, &text, 50, None)?;
                let groups = palette::query(conn, &text, 8)?;
                Ok((page, groups))
            },
        );
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        println!("palette_query_ms={elapsed:.1}");
        let Some(p) = self.palette.as_mut() else {
            return;
        };
        match result {
            Some(Ok((page, groups))) => {
                p.error = None;
                p.files = page.hits.into_iter().map(hit_row).collect();
                p.cursor = page.next;
                p.projects = groups
                    .projects
                    .into_iter()
                    .map(|project| ProjectRowUI {
                        name: SharedString::from(project.name),
                        root: SharedString::from(project.root),
                    })
                    .collect();
                p.notes = groups
                    .notes
                    .into_iter()
                    .map(|note| NoteRowUI {
                        when: SharedString::from(when(note.ts)),
                        text: SharedString::from(note.text),
                    })
                    .collect();
                p.actions = groups
                    .actions
                    .into_iter()
                    .map(|action| ActionRowUI {
                        label: SharedString::from(action.label),
                        key: SharedString::from(action.key),
                    })
                    .collect();
                if text.trim().is_empty() {
                    p.files.clear();
                    p.cursor = None;
                }
                p.selected = 0;
                p.rebuild_items();
            }
            Some(Err(error)) => {
                p.error = Some(SharedString::from(format!("Search failed: {error}")));
            }
            None => {}
        }
        cx.notify();
    }

    fn load_more(&mut self) {
        let Some((text, cursor)) = self.palette.as_ref().and_then(|p| {
            if p.add_root {
                None
            } else {
                p.cursor.clone().map(|cursor| (p.input.clone(), cursor))
            }
        }) else {
            return;
        };
        let started = Instant::now();
        let result = self.with_conn(|conn| timeline::search_page(conn, &text, 50, Some(&cursor)));
        println!(
            "search_page_ms={:.1}",
            started.elapsed().as_secs_f64() * 1000.0
        );
        if let (Some(p), Some(Ok(page))) = (self.palette.as_mut(), result) {
            for hit in page.hits {
                p.files.push(hit_row(hit));
            }
            p.cursor = page.next;
            p.rebuild_items();
        }
    }

    fn run_undo(&mut self, cx: &mut Context<Self>) {
        let started = Instant::now();
        let data = filex_core::data_dir();
        let outcome = self.with_conn(|conn| undo::undo_last(conn, &data));
        let message = match outcome {
            Some(Ok(Some(done))) => Some(done.message),
            Some(Ok(None)) => Some("Nothing to undo.".to_string()),
            Some(Err(error)) => Some(format!("Undo failed: {error}")),
            None => Some("The index is not open.".to_string()),
        };
        if let Some(message) = &message {
            println!("undo_ms={} undo={message}", started.elapsed().as_millis());
        }
        self.status = message.map(SharedString::from);
        self.apply_load(load());
        self.timeline_loaded = false;
        self.timeline_rows.clear();
        self.timeline_next = None;
        self.timeline_last_day = None;
        self.timeline_last_session = None;
        self.timeline_events = 0;
        self.projects_loaded = false;
        self.inbox_loaded = false;
        self.refresh_today();
        if self.screen == Screen::Timeline {
            self.load_timeline_first();
        }
        if self.screen == Screen::Projects {
            self.load_projects();
            self.project_open = None;
        }
        if self.screen == Screen::Rescue {
            self.load_rescue();
        }
        cx.notify();
    }

    fn run_pause(&mut self, cx: &mut Context<Self>) {
        let started = Instant::now();
        let now = db::now();
        let outcome = self.with_conn(|conn| points::pause(conn, now, None));
        match outcome {
            Some(Ok(point)) => {
                println!(
                    "paused_ms={} paused={}",
                    started.elapsed().as_millis(),
                    point.label
                );
                self.paused = Some(SharedString::from(format!("Paused: {}", point.label)));
                self.status = Some(SharedString::from(format!(
                    "Paused {}. Resume from the tray.",
                    point.label
                )));
            }
            Some(Err(error)) => {
                println!(
                    "paused_ms={} paused_error={error}",
                    started.elapsed().as_millis()
                );
                self.status = Some(SharedString::from(format!("Pause failed: {error}")));
            }
            None => {
                self.status = Some(SharedString::from("The index is not open."));
            }
        }
        cx.notify();
    }

    fn on_paused(&mut self, label: String, cx: &mut Context<Self>) {
        self.paused = Some(SharedString::from(format!("Paused: {label}")));
        self.status = Some(SharedString::from(format!(
            "Paused {label}. Resume from the tray."
        )));
        cx.notify();
    }

    fn run_action(&mut self, key: &str, cx: &mut Context<Self>) {
        match key {
            "action:collections" => {
                self.palette = None;
                match self.with_conn(|conn| collections::list(conn)) {
                    Some(Ok(list)) => {
                        self.collections_rows =
                            list.into_iter().map(|c| (c.name, c.query)).collect();
                        self.collections_error = None;
                    }
                    Some(Err(err)) => {
                        self.collections_rows = Vec::new();
                        self.collections_error = Some(SharedString::from(format!(
                            "Could not read collections: {err}"
                        )));
                    }
                    None => {
                        self.collections_rows = Vec::new();
                        self.collections_error = Some(SharedString::from(
                            "Could not read collections: no database connection.",
                        ));
                    }
                }
                self.collections_open = true;
                cx.notify();
            }
            "action:duplicates" => {
                self.palette = None;
                let started = Instant::now();
                let loaded = self.with_conn(|conn| {
                    let totals = duplicates::totals(conn)?;
                    let groups = duplicates::groups_with(
                        conn,
                        DUPLICATE_GROUPS_LIMIT,
                        DUPLICATE_PATHS_PER_GROUP,
                    )?;
                    let rows = duplicate_view_rows(&groups);
                    Ok::<_, anyhow::Error>((rows, groups.len(), totals))
                });
                match loaded {
                    Some(Ok((rows, shown, totals))) => {
                        println!(
                            "duplicates_load_ms={:.1} groups={} rows={}",
                            started.elapsed().as_secs_f64() * 1000.0,
                            shown,
                            rows.len()
                        );
                        self.duplicate_rows = Rc::new(rows);
                        self.duplicate_groups_shown = shown;
                        self.duplicate_totals = totals;
                        self.duplicate_error = None;
                    }
                    Some(Err(err)) => {
                        self.duplicate_rows = Rc::new(Vec::new());
                        self.duplicate_groups_shown = 0;
                        self.duplicate_totals = (0, 0);
                        self.duplicate_error = Some(SharedString::from(format!(
                            "Could not read duplicates: {err}"
                        )));
                    }
                    None => {
                        self.duplicate_rows = Rc::new(Vec::new());
                        self.duplicate_groups_shown = 0;
                        self.duplicate_totals = (0, 0);
                        self.duplicate_error = Some(SharedString::from(
                            "Could not read duplicates: no database connection.",
                        ));
                    }
                }
                self.duplicates_open = true;
                cx.notify();
            }
            "action:keys" => {
                self.palette = None;
                self.keys_open = true;
                cx.notify();
            }
            "action:about" => {
                self.palette = None;
                self.about_mb = shell::memory_mb();
                self.about_open = true;
                cx.notify();
            }
            "action:add-root" | "add_root" => {
                if let Some(p) = self.palette.as_mut() {
                    p.add_root = true;
                    p.input.clear();
                    p.error = None;
                }
                cx.notify();
            }
            "go:today" => {
                self.palette = None;
                self.set_screen(Screen::Today, cx);
            }
            "go:timeline" => {
                self.palette = None;
                self.set_screen(Screen::Timeline, cx);
            }
            "go:projects" => {
                self.palette = None;
                self.set_screen(Screen::Projects, cx);
            }
            "go:search" => {
                self.palette = None;
                self.set_screen(Screen::Search, cx);
            }
            "go:rescue" => {
                self.palette = None;
                self.set_screen(Screen::Rescue, cx);
            }
            "go:inbox" => {
                self.palette = None;
                self.set_screen(Screen::Inbox, cx);
            }
            "action:pause" | "pause" => {
                self.palette = None;
                self.run_pause(cx);
            }
            "action:resume" | "resume" => {
                self.palette = None;
                self.screen = Screen::Resume;
                self.refresh_resume();
                cx.notify();
            }
            "action:undo" | "undo" => {
                self.palette = None;
                self.run_undo(cx);
            }
            "action:quit" | "quit" => {
                self.palette = None;
                self.status = Some(SharedString::from("Quit from the tray menu."));
                cx.notify();
            }
            _ => {}
        }
    }

    fn submit_add_root(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.palette.as_ref().map(|p| p.input.trim().to_string()) else {
            return;
        };
        if text.is_empty() {
            if let Some(p) = self.palette.as_mut() {
                p.error = Some(SharedString::from("Type a folder path first."));
            }
            cx.notify();
            return;
        }
        self.add_root_path(std::path::PathBuf::from(text), cx);
    }

    /// Add one folder from a typed path or the native picker.
    fn add_root_path(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        let text = path.display().to_string();
        if !path.is_dir() {
            self.set_folder_error(format!("Folder not found: {text}"));
            cx.notify();
            return;
        }
        let started = Instant::now();
        let result = self.with_conn(|conn| index::remember_root(conn, &path));
        match result {
            Some(Ok(())) => {
                println!(
                    "root_added={} ms={}",
                    path.display(),
                    started.elapsed().as_millis()
                );
                // Index the folder in the background so the first search finds
                // files without a second command.
                let scan_path = path.clone();
                std::thread::spawn(move || match db::open(&db_path()) {
                    Ok(mut conn) => {
                        let data = filex_core::data_dir();
                        if let Err(error) = index::scan(&mut conn, &scan_path, &data, 4) {
                            println!("scan_error={}", index_error(&error));
                        }
                    }
                    Err(error) => println!("scan_error={}", index_error(&error)),
                });
                self.status = Some(SharedString::from(format!(
                    "Watching {text} — scanning in the background"
                )));
                self.palette = None;
                self.apply_load(load());
                self.projects_loaded = false;
                self.refresh_today();
            }
            Some(Err(error)) => {
                self.set_folder_error(format!("Cannot add folder: {error}"));
            }
            None => {
                self.set_folder_error("Cannot add folder: the index is not open.".to_string());
            }
        }
        cx.notify();
    }

    fn activate_item(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(item) = self.palette.as_ref().and_then(|p| p.items.get(ix).copied()) else {
            return;
        };
        match item {
            Item::File(fi) => {
                let path = self
                    .palette
                    .as_ref()
                    .and_then(|p| p.files.get(fi))
                    .map(|f| f.path.to_string());
                if let Some(path) = path {
                    self.palette = None;
                    open_path(&path);
                    self.status = Some(SharedString::from(format!("Opened {path}")));
                }
            }
            Item::More => {
                self.load_more();
            }
            Item::Project(pi) => {
                if let Some(project) = self.palette.as_ref().and_then(|p| p.projects.get(pi)) {
                    self.status = Some(SharedString::from(format!(
                        "{} — {}",
                        project.name, project.root
                    )));
                }
                self.palette = None;
            }
            Item::Note(ni) => {
                if let Some(note) = self.palette.as_ref().and_then(|p| p.notes.get(ni)) {
                    self.status = Some(note.text.clone());
                }
                self.palette = None;
            }
            Item::Action(ai) => {
                let key = self
                    .palette
                    .as_ref()
                    .and_then(|p| p.actions.get(ai))
                    .map(|a| a.key.to_string());
                if let Some(key) = key {
                    self.run_action(&key, cx);
                }
            }
        }
        cx.notify();
    }

    // ---------------------------------------------------------------- keys --

    fn on_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) {
        let key = ks.key.to_ascii_lowercase();
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;
        let alt = ks.modifiers.alt;

        if self.keys_open || self.about_open || self.collections_open || self.duplicates_open {
            if key == "escape" || key == "?" || ks.key_char.as_deref() == Some("?") {
                self.keys_open = false;
                self.about_open = false;
                self.collections_open = false;
                self.duplicates_open = false;
                cx.notify();
            }
            return;
        }

        if self.inbox_overlay.is_some() {
            match key.as_str() {
                "escape" => {
                    self.inbox_overlay = None;
                }
                "enter" => {
                    self.submit_inbox(cx);
                    return;
                }
                "backspace" => {
                    if let Some(state) = self.inbox_overlay.as_mut() {
                        state.input.pop();
                    }
                }
                _ => {
                    if !ctrl && !alt {
                        if let Some(text) = ks.key_char.as_ref() {
                            if let Some(state) = self.inbox_overlay.as_mut() {
                                for ch in text.chars() {
                                    if !ch.is_control() {
                                        state.input.push(ch);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            cx.notify();
            return;
        }

        if self.palette.is_some() {
            match key.as_str() {
                "escape" => {
                    self.palette = None;
                    cx.notify();
                }
                "enter" => {
                    let add_root = self.palette.as_ref().map(|p| p.add_root).unwrap_or(false);
                    if add_root {
                        self.submit_add_root(cx);
                    } else {
                        let selected = self.palette.as_ref().map(|p| p.selected).unwrap_or(0);
                        self.activate_item(selected, cx);
                    }
                }
                "tab" => {
                    let add_root = self.palette.as_ref().map(|p| p.add_root).unwrap_or(false);
                    if add_root {
                        self.pick_folder(cx);
                    }
                }
                "backspace" => {
                    if let Some(p) = self.palette.as_mut() {
                        p.input.pop();
                    }
                    self.refresh_palette(cx);
                }
                "up" => {
                    if let Some(p) = self.palette.as_mut() {
                        p.move_selection(-1);
                    }
                    cx.notify();
                }
                "down" => {
                    if let Some(p) = self.palette.as_mut() {
                        p.move_selection(1);
                    }
                    cx.notify();
                }
                "f8" => {
                    self.load_more();
                    cx.notify();
                }
                _ => {
                    let printable = !ctrl && !alt;
                    if printable {
                        if let Some(text) = ks.key_char.as_ref() {
                            let mut changed = false;
                            if let Some(p) = self.palette.as_mut() {
                                for ch in text.chars() {
                                    if !ch.is_control() {
                                        p.input.push(ch);
                                        changed = true;
                                    }
                                }
                            }
                            if changed {
                                self.refresh_palette(cx);
                            }
                        }
                    }
                }
            }
            return;
        }

        if ctrl && key == "k" {
            self.screen = Screen::Search;
            self.open_palette(cx);
            return;
        }
        if ctrl && key == "z" {
            self.run_undo(cx);
            return;
        }
        if ctrl && shift && key == "p" {
            self.run_pause(cx);
            return;
        }
        if ctrl && shift && key == "r" {
            self.screen = Screen::Resume;
            self.refresh_resume();
            self.refresh_watcher();
            cx.notify();
            return;
        }
        if !ctrl && !alt && (key == "?" || ks.key_char.as_deref() == Some("?")) {
            self.keys_open = true;
            cx.notify();
            return;
        }
        if !ctrl && !alt {
            match key.as_str() {
                "1" => self.set_screen(Screen::Today, cx),
                "2" => self.set_screen(Screen::Timeline, cx),
                "3" => self.set_screen(Screen::Projects, cx),
                "4" => self.set_screen(Screen::Search, cx),
                "5" => self.set_screen(Screen::Rescue, cx),
                "6" => self.set_screen(Screen::Inbox, cx),
                "escape" => {
                    if self.project_open.is_some() {
                        self.project_open = None;
                        cx.notify();
                    }
                }
                _ => {}
            }
        }
    }

    // -------------------------------------------------------------- render --

    fn render_palette(&self, p: &PaletteState, cx: &mut Context<Self>) -> impl IntoElement {
        let placeholder = if p.add_root {
            "Type a folder path and press Enter, or press Tab to browse"
        } else {
            "Search files, projects, notes, actions..."
        };
        let shown = if p.input.is_empty() {
            div().text_sm().text_color(rgb(0x6a6a78)).child(placeholder)
        } else {
            div()
                .text_sm()
                .text_color(rgb(FG))
                .child(SharedString::from(format!("{}|", p.input)))
        };

        let mut list: Vec<AnyElement> = Vec::new();
        let mut last_group = "";
        for (ix, item) in p.items.iter().enumerate() {
            let group = match item {
                Item::File(_) | Item::More => "Files",
                Item::Project(_) => "Projects",
                Item::Note(_) => "Notes",
                Item::Action(_) => "Actions",
            };
            if group != last_group {
                last_group = group;
                list.push(
                    div()
                        .px_4()
                        .pt_3()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0x6f6f7d))
                        .child(group)
                        .into_any_element(),
                );
            }
            let selected = ix == p.selected;
            let body = match item {
                Item::File(fi) => {
                    let Some(file) = p.files.get(*fi) else {
                        continue;
                    };
                    let dot = div().size_2().rounded_full().bg(rgb(file.accent));
                    let lines = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(0xd8d8e2))
                                .child(file.path.clone()),
                        )
                        .child(snippet_row(&file.snippet))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x7a7a88))
                                .child(file.why.clone()),
                        );
                    let right = div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x8a8a98))
                                .child(file.project.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x5f5f6c))
                                .child(file.when.clone()),
                        );
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .child(dot)
                        .child(lines)
                        .child(right)
                }
                Item::More => div()
                    .text_xs()
                    .text_color(rgb(ORANGE))
                    .child("More results...  (F8 or click)"),
                Item::Project(pi) => {
                    let Some(project) = p.projects.get(*pi) else {
                        continue;
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(0xd8d8e2))
                                .child(project.name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x7a7a88))
                                .child(project.root.clone()),
                        )
                }
                Item::Note(ni) => {
                    let Some(note) = p.notes.get(*ni) else {
                        continue;
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x7a7a88))
                                .child(note.when.clone()),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(0xd8d8e2))
                                .child(note.text.clone()),
                        )
                }
                Item::Action(ai) => {
                    let Some(action) = p.actions.get(*ai) else {
                        continue;
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(0xd8d8e2))
                                .child(action.label.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x5f5f6c))
                                .child(action.key.clone()),
                        )
                }
            };
            list.push(
                div()
                    .id(ix + 1)
                    .flex()
                    .items_center()
                    .w_full()
                    .px_4()
                    .py_2()
                    .cursor_pointer()
                    .when(selected, |this| this.bg(rgb(0x23232e)))
                    .when(!selected, |this| this.bg(rgb(CARD)))
                    .hover(|style| style.bg(rgb(0x1c1c25)))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _event: &gpui::MouseDownEvent, _window, cx| {
                            this.activate_item(ix, cx)
                        }),
                    )
                    .child(body)
                    .into_any_element(),
            );
        }

        let mut panel = div()
            .flex()
            .flex_col()
            .w(px(720.0))
            .mt(px(80.0))
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(0x2c2c36))
            .rounded_md()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(rgb(0x252530))
                    .child(div().text_sm().text_color(rgb(ORANGE)).child(">"))
                    .child(div().flex_1().child(shown)),
            );
        if let Some(error) = &p.error {
            panel = panel.child(
                div()
                    .px_4()
                    .py_1()
                    .text_xs()
                    .text_color(rgb(0xf2a7c3))
                    .child(error.clone()),
            );
        }
        if list.is_empty() {
            panel = panel.child(
                div()
                    .px_4()
                    .py_3()
                    .text_xs()
                    .text_color(rgb(0x7a7a88))
                    .child(if p.add_root {
                        "Type a folder path and press Enter. Press Tab to browse, or Escape to close."
                    } else {
                        "No results. Type a word, or press Escape."
                    }),
            );
        } else {
            panel = panel.child(
                div()
                    .id("palette-list")
                    .max_h(px(420.0))
                    .overflow_y_scroll()
                    .py_1()
                    .children(list),
            );
        }

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .bg(rgba(0x000000b8))
            .child(panel)
    }

    fn render_inbox_overlay(&self, state: &InboxState) -> impl IntoElement {
        let shown = if state.input.is_empty() {
            div()
                .text_sm()
                .text_color(rgb(0x6a6a78))
                .child("One line. Enter saves it. Escape closes.")
        } else {
            div()
                .text_sm()
                .text_color(rgb(FG))
                .child(SharedString::from(format!("{}|", state.input)))
        };
        let panel = div()
            .flex()
            .flex_col()
            .w(px(640.0))
            .mt(px(120.0))
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(0x2c2c36))
            .rounded_md()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0x8fd6b4))
                            .child("INBOX"),
                    )
                    .child(div().flex_1().child(shown)),
            )
            .child(
                div()
                    .px_4()
                    .pb_3()
                    .text_xs()
                    .text_color(rgb(0x6a6a78))
                    .child("Saved to the monthly note and indexed at once."),
            );
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .bg(rgba(0x000000b8))
            .child(panel)
    }

    fn render_resume(&self) -> impl IntoElement {
        let mut block = div().flex().flex_col().gap_3().p_6();
        match &self.resume {
            None => {
                block = block.child(
                    div()
                        .text_sm()
                        .text_color(rgb(MUTED))
                        .child("No pause point yet. Press Ctrl+Shift+P or use the tray Pause."),
                );
            }
            Some(point) => {
                block = block
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(DIM))
                            .child(point.when.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ORANGE))
                            .child(point.label.clone()),
                    );
                if let Some(note) = &point.note {
                    block = block.child(
                        div()
                            .text_sm()
                            .text_color(rgb(0xd8d4cc))
                            .child(SharedString::from(format!("\"{note}\""))),
                    );
                }
                block = block.child(
                    div()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child(format!("{} open files", point.files.len())),
                );
                for file in point.files.iter().take(25) {
                    block = block.child(
                        div()
                            .text_xs()
                            .text_color(rgb(0xa8a4b8))
                            .child(file.clone()),
                    );
                }
            }
        }
        block
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let collapsed_ui = self.pane_shown < 90.0;
        let toggle_label = if self.sidebar_collapsed { ">>" } else { "<<" };
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_3()
            .border_b_1()
            .border_color(rgb(LINE))
            .when(!collapsed_ui, |this| {
                this.child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(FG))
                        .child("Filex"),
                )
                .child(div().flex_1())
            })
            .child(
                div()
                    .id("sidebar-toggle")
                    .cursor_pointer()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded_sm()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .hover(|style| style.bg(rgb(0x1c1c25)))
                    .child(toggle_label)
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _event: &gpui::MouseDownEvent, _window, cx| {
                            this.toggle_sidebar(cx)
                        }),
                    ),
            );

        let mut sidebar = div()
            .flex()
            .flex_col()
            .h_full()
            .w(px(self.pane_shown))
            .flex_shrink_0()
            .bg(rgb(0x0f0f13))
            .overflow_hidden()
            .child(header);

        let nav = [
            Screen::Today,
            Screen::Timeline,
            Screen::Projects,
            Screen::Search,
            Screen::Rescue,
            Screen::Inbox,
        ];
        for (nav_ix, target) in nav.into_iter().enumerate() {
            let active = self.screen == target;
            let digit = match target {
                Screen::Today => "1",
                Screen::Timeline => "2",
                Screen::Projects => "3",
                Screen::Search => "4",
                Screen::Rescue => "5",
                Screen::Inbox => "6",
                Screen::Resume => "",
            };
            let mut item = div()
                .id(("nav", nav_ix))
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .mx_1()
                .rounded_sm()
                .cursor_pointer()
                .when(active, |this| this.bg(rgb(0x1e1e28)))
                .hover(|style| style.bg(rgb(0x17171f)))
                .child(
                    div()
                        .size_2()
                        .rounded_full()
                        .bg(rgb(accent_for(target.title()))),
                );
            if !collapsed_ui {
                item = item
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(if active { FG } else { 0xb0b0c0 }))
                            .child(target.title()),
                    )
                    .child(div().flex_1())
                    .child(div().text_xs().text_color(rgb(0x5f5f6c)).child(digit));
            }
            item = item.on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, _event: &gpui::MouseDownEvent, _window, cx| {
                    this.set_screen(target, cx)
                }),
            );
            sidebar = sidebar.child(item);
        }
        sidebar
    }

    // ------------------------------------------------------------ W9 Today --

    fn wake_button(
        &self,
        card_id: i64,
        slot: usize,
        label: &'static str,
        answer: wake::Answer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(("wake-btn", card_id as usize * 3 + slot))
            .cursor_pointer()
            .px(px(9.0))
            .py(px(3.0))
            .rounded_full()
            .border_1()
            .border_color(rgb(0x2c2c36))
            .text_xs()
            .text_color(rgb(0xd8d8e2))
            .hover(|style| style.bg(rgb(0x1c1c25)))
            .child(label)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, _event: &gpui::MouseDownEvent, _window, cx| {
                    this.answer_wake(card_id, answer, cx)
                }),
            )
            .into_any_element()
    }

    fn render_wake_card(&self, card: &WakeCardUI, cx: &mut Context<Self>) -> AnyElement {
        let snooze = if card.snoozes > 0 {
            format!(" · snoozed {}", card.snoozes)
        } else {
            String::new()
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(CARD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().size_2().rounded_full().bg(rgb(card.accent)))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_sm()
                            .text_color(rgb(0xd8d8e2))
                            .child(card.path.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x8a8a98))
                            .child(card.project.clone()),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(DIM))
                    .child(format!("last open {}{}", card.last_open, snooze)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.wake_button(card.id, 0, "Keep", wake::Answer::Keep, cx))
                    .child(self.wake_button(card.id, 1, "Snooze", wake::Answer::Snooze, cx))
                    .child(self.wake_button(card.id, 2, "Let go", wake::Answer::Drop, cx)),
            )
            .into_any_element()
    }

    fn render_today(&self, cx: &mut Context<Self>) -> AnyElement {
        if welcome_shown(self.roots.is_empty(), self.total, self.db_error.as_ref()) {
            let mut block = div().p_6().flex().flex_col().gap_3().max_w(px(560.0));
            block = block
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(FG))
                        .child("Welcome to Filex"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xd8d8e2))
                        .child("We never move your files. Filex reads, remembers and asks."),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child("Choose a folder to watch. You can add more later."),
                )
                .child(
                    div()
                        .id("first-run-choose")
                        .cursor_pointer()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(rgb(ORANGE))
                        .text_sm()
                        .text_color(rgb(0x14141a))
                        .child(if self.picking_folder {
                            "Choosing a folder..."
                        } else {
                            "Choose a folder..."
                        })
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(|this, _event: &gpui::MouseDownEvent, _window, cx| {
                                this.pick_folder(cx);
                            }),
                        ),
                )
                .child(div().text_xs().text_color(rgb(0x7a7a88)).child(
                    "Excluded by default: node_modules, target, dist, .git, AppData, $RECYCLE.BIN",
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x7a7a88))
                        .child("Ctrl+K, Add watched folder adds another. CLI: filexd setup <folder>"),
                );
            return block.into_any_element();
        }
        let Some(today) = &self.today else {
            let text = if self.db_error.is_some() {
                "Today is not available until the index opens."
            } else {
                "Loading Today..."
            };
            return div()
                .p_6()
                .text_sm()
                .text_color(rgb(MUTED))
                .child(text)
                .into_any_element();
        };
        let mut col = div()
            .id("today-screen")
            .flex()
            .flex_col()
            .gap_2()
            .p_5()
            .overflow_y_scroll();

        // Continue: up to six project cards, ranked.
        col = col.child(section_label("Continue"));
        if today.continue_cards.is_empty() {
            col = col.child(empty_line(
                "No projects yet. Run filexd scan <folder> or add a watched folder with Ctrl+K.",
            ));
        }
        for card in &today.continue_cards {
            let id = card.id;
            col = col.child(
                div()
                    .id(("today-continue", id as usize))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(CARD))
                    .hover(|style| style.bg(rgb(0x1a1a22)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().size_2().rounded_full().bg(rgb(card.accent)))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(FG))
                                    .child(card.name.clone()),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x8a8a98))
                                    .child(format!("{:.2}", card.score)),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(DIM))
                            .child(card.root.clone()),
                    )
                    .child(div().text_xs().text_color(rgb(0x7a7a88)).child(format!(
                        "last alive {} · {} files · {} sessions",
                        card.last_alive, card.files, card.sessions
                    )))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _event: &gpui::MouseDownEvent, _window, cx| {
                            this.set_screen(Screen::Projects, cx);
                            this.open_project(id);
                            cx.notify();
                        }),
                    ),
            );
        }

        // Alive: projects with work in the last 3 days.
        col = col.child(section_label("Alive"));
        if today.alive.is_empty() {
            col = col.child(empty_line("Nothing alive this week yet."));
        }
        for card in &today.alive {
            let id = card.id;
            col = col.child(
                div()
                    .id(("today-alive", id as usize))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(CARD))
                    .hover(|style| style.bg(rgb(0x1a1a22)))
                    .child(div().size_2().rounded_full().bg(rgb(card.accent)))
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0xd8d8e2))
                            .child(card.name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(DIM))
                            .child(card.root.clone()),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x7a7a88))
                            .child(format!("last alive {}", card.last_alive)),
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _event: &gpui::MouseDownEvent, _window, cx| {
                            this.set_screen(Screen::Projects, cx);
                            this.open_project(id);
                            cx.notify();
                        }),
                    ),
            );
        }

        if today.alive_more > 0 {
            col = col.child(
                div()
                    .id("today-alive-more")
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(0x8fc7ff))
                    .child(format!(
                        "and {} more projects in Projects",
                        today.alive_more
                    ))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _event: &gpui::MouseDownEvent, _window, cx| {
                            this.set_screen(Screen::Projects, cx);
                        }),
                    ),
            );
        }

        // Changed today: the files touched in the last day.
        col = col.child(section_label("Changed today"));
        if today.changed.is_empty() {
            col = col.child(empty_line("No changes today."));
        }
        for (ix, file) in today.changed.iter().enumerate() {
            let path = file.path.to_string();
            col = col.child(
                div()
                    .id(("today-changed", ix))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_1()
                    .hover(|style| style.bg(rgb(0x1c1c25)))
                    .child(div().w(px(2.0)).h(px(14.0)).bg(rgb(file.accent)))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_sm()
                            .text_color(rgb(0xcfcfd8))
                            .child(file.path.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(kind_color(file.kind.as_ref())))
                            .child(file.kind.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x6a6a78))
                            .child(file.project.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x55555f))
                            .child(file.when.clone()),
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _event: &gpui::MouseDownEvent, _window, cx| {
                            open_path(&path);
                            this.status = Some(SharedString::from(format!("Opened {path}")));
                            cx.notify();
                        }),
                    ),
            );
        }

        // Wake strip: the next cards, with the three answers.
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .mt_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ORANGE))
                        .child("Wake"),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .id("open-rescue")
                        .cursor_pointer()
                        .text_xs()
                        .text_color(rgb(0x8fc7ff))
                        .child("Review in Rescue")
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(|this, _event: &gpui::MouseDownEvent, _window, cx| {
                                this.set_screen(Screen::Rescue, cx)
                            }),
                        ),
                ),
        );
        if today.wake.is_empty() {
            col = col.child(empty_line("No Wake cards this week."));
        }
        for card in &today.wake {
            col = col.child(self.render_wake_card(card, cx));
        }

        // Apps: the small programs seen by the foreground watcher (W14).
        col = col.child(section_label("Apps"));
        if today.apps.is_empty() {
            col = col.child(empty_line("No apps seen yet."));
        }
        for app in &today.apps {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(CARD))
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0xd8d8e2))
                            .child(app.name.clone()),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x8a8a98))
                            .child(format!("last run {} · {} runs", app.last_run, app.runs)),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(col)
            .into_any_element()
    }

    // ----------------------------------------------------------- W9 Rescue --

    fn render_rescue(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(data) = &self.rescue else {
            return div()
                .p_6()
                .text_sm()
                .text_color(rgb(MUTED))
                .child("Loading Rescue...")
                .into_any_element();
        };
        let mut col = div()
            .id("rescue-screen")
            .flex()
            .flex_col()
            .gap_2()
            .p_5()
            .overflow_y_scroll();
        col = col.child(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("No answer within a week means Let go. A third snooze lets go by itself."),
        );
        col = col.child(div().text_xs().text_color(rgb(ORANGE)).child(format!(
            "{} of 5 answers left this week ({} answered)",
            data.remaining, data.answered_this_week
        )));

        col = col.child(section_label("Wake cards"));
        if data.cards.is_empty() {
            col = col.child(empty_line(if data.remaining == 0 {
                "All five answers are used this week. New cards return next week."
            } else {
                "No Wake cards this week."
            }));
        }
        for card in &data.cards {
            col = col.child(self.render_wake_card(card, cx));
        }

        col = col.child(section_label("History"));
        if data.history.is_empty() {
            col = col.child(empty_line("No past decisions yet."));
        }
        for (ix, h) in data.history.iter().enumerate() {
            let snooze = if h.snoozes > 0 {
                format!("snoozed {}", h.snoozes)
            } else {
                String::new()
            };
            col = col.child(
                div()
                    .id(("history", ix))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_1()
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_xs()
                            .text_color(rgb(0xcfcfd8))
                            .child(h.path.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x8a8a98))
                            .child(h.state.clone()),
                    )
                    .child(div().text_xs().text_color(rgb(0x6a6a78)).child(snooze))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x55555f))
                            .child(h.when.clone()),
                    ),
            );
        }

        col = col.child(section_label("Missing files"));
        if data.missing.is_empty() {
            col = col.child(empty_line("Nothing is missing."));
        }
        for (ix, m) in data.missing.iter().enumerate() {
            col = col.child(
                div()
                    .id(("missing", ix))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_1()
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_sm()
                            .text_color(rgb(0xcfcfd8))
                            .child(m.path.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x8a8a98))
                            .child(m.project.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(kind_color(m.kind.as_ref())))
                            .child(m.kind.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x55555f))
                            .child(format!("last seen {}", m.last_seen)),
                    ),
            );
        }

        col = col.child(section_label("No copy marks"));
        if data.no_copy.is_empty() {
            col = col.child(empty_line("No no-copy marks."));
        }
        for (ix, n) in data.no_copy.iter().enumerate() {
            col = col.child(
                div()
                    .id(("nocopy", ix))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_1()
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_sm()
                            .text_color(rgb(0xcfcfd8))
                            .child(n.path.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(kind_color(n.kind.as_ref())))
                            .child(n.kind.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x55555f))
                            .child(n.when.clone()),
                    ),
            );
        }

        col = col.child(
            div()
                .mt_2()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("The default answer for the five cards is Let go."),
        );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(col)
            .into_any_element()
    }

    fn render_timeline(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.timeline_rows.is_empty() {
            return div()
                .p_6()
                .text_sm()
                .text_color(rgb(MUTED))
                .child(if self.timeline_loaded {
                    "No events yet. Run filexd scan <folder> or add a watched folder with Ctrl+K."
                } else {
                    "Loading the Timeline..."
                })
                .into_any_element();
        }
        let rows = self.timeline_rows.clone();
        let count = rows.len();
        let list = uniform_list(
            "timeline-events",
            count,
            cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                let mut items = Vec::with_capacity(range.len());
                for ix in range {
                    let el = match &rows[ix] {
                        TlRow::Day(label) => div()
                            .id(ix)
                            .flex()
                            .items_center()
                            .px_5()
                            .h(px(30.0))
                            .bg(rgb(0x101015))
                            .border_b_1()
                            .border_color(rgb(0x14141a))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(ORANGE))
                                    .child(label.clone()),
                            )
                            .into_any_element(),
                        TlRow::Session {
                            label,
                            span,
                            writer,
                            session_id,
                            accent,
                            estimated,
                        } => {
                            let sid = *session_id;
                            let mut row = div()
                                .id(ix)
                                .flex()
                                .items_center()
                                .gap_3()
                                .px_5()
                                .h(px(30.0))
                                .bg(rgb(0x13131a))
                                .border_b_1()
                                .border_color(rgb(0x1a1a22))
                                .child(div().w(px(3.0)).h(px(18.0)).bg(rgb(*accent)))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(FG))
                                        .child(label.clone()),
                                )
                                .child(div().text_xs().text_color(rgb(DIM)).child(span.clone()));
                            if *estimated {
                                row = row.child(
                                    div().text_xs().text_color(rgb(ORANGE)).child("estimated"),
                                );
                            }
                            if !writer.is_empty() {
                                row = row.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(writer_color(writer.as_ref())))
                                        .child(SharedString::from(format!("by {writer}"))),
                                );
                            }
                            row.child(div().flex_1())
                                .child(
                                    div()
                                        .id(("resume-session", ix))
                                        .cursor_pointer()
                                        .px(px(8.0))
                                        .py(px(2.0))
                                        .rounded_full()
                                        .border_1()
                                        .border_color(rgb(0x2c2c36))
                                        .text_xs()
                                        .text_color(rgb(0xd8d8e2))
                                        .hover(|style| style.bg(rgb(0x1c1c25)))
                                        .child("Resume")
                                        .on_mouse_down(
                                            gpui::MouseButton::Left,
                                            cx.listener(
                                                move |this,
                                                      _event: &gpui::MouseDownEvent,
                                                      _window,
                                                      cx| { this.open_session_resume(sid, cx) },
                                            ),
                                        ),
                                )
                                .into_any_element()
                        }
                        TlRow::Event {
                            time,
                            kind,
                            path,
                            project,
                            writer,
                            accent,
                        } => {
                            let mut row = div()
                                .id(ix)
                                .flex()
                                .items_center()
                                .gap_3()
                                .pl(px(30.0))
                                .pr_5()
                                .h(px(30.0))
                                .border_b_1()
                                .border_color(rgb(0x14141a))
                                .child(div().w(px(2.0)).h(px(14.0)).bg(rgb(*accent)))
                                .child(
                                    div()
                                        .w(px(40.0))
                                        .text_xs()
                                        .text_color(rgb(0x6a6a78))
                                        .child(time.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(52.0))
                                        .text_xs()
                                        .text_color(rgb(kind_color(kind.as_ref())))
                                        .child(kind.clone()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .overflow_hidden()
                                        .text_sm()
                                        .text_color(rgb(0xcfcfd8))
                                        .child(path.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(0x6a6a78))
                                        .child(project.clone()),
                                );
                            row = row.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(writer_color(writer.as_ref())))
                                    .child(writer.clone()),
                            );
                            row.into_any_element()
                        }
                    };
                    items.push(el);
                }
                items
            }),
        )
        .track_scroll(&self.timeline_scroll)
        .h_full();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .size_full()
            .child(list)
            .into_any_element()
    }

    fn render_projects(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(view) = &self.project_open {
            let mut block = div()
                .id("project-detail")
                .flex()
                .flex_col()
                .gap_3()
                .p_6()
                .overflow_y_scroll();
            block = block.child(
                div()
                    .id("back-projects")
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(ORANGE))
                    .child("< All projects")
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _event: &gpui::MouseDownEvent, _window, cx| {
                            this.project_open = None;
                            cx.notify();
                        }),
                    ),
            );
            block = block
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().size_2().rounded_full().bg(rgb(view.accent)))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(FG))
                                .child(view.name.clone()),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child(view.root.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(format!("Last alive: {}", view.last_alive)),
                );
            if let Some(line) = &view.majority_writer {
                block = block.child(div().text_xs().text_color(rgb(ORANGE)).child(line.clone()));
            }
            if !view.writers.is_empty() {
                block = block.child(div().flex().flex_col().gap_1().children(
                    view.writers.iter().map(|line| {
                        div()
                            .text_xs()
                            .text_color(rgb(0x7a7a88))
                            .child(line.clone())
                    }),
                ));
            }
            if !view.continue_files.is_empty() {
                block = block.child(section_label("Continue"));
                for (file_ix, file) in view.continue_files.iter().enumerate() {
                    let path = file.to_string();
                    block = block.child(
                        div()
                            .id(("continue", file_ix))
                            .cursor_pointer()
                            .text_sm()
                            .text_color(rgb(0xd8d8e2))
                            .hover(|style| style.bg(rgb(0x1c1c25)))
                            .child(file.clone())
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(
                                    move |this, _event: &gpui::MouseDownEvent, _window, cx| {
                                        open_path(&path);
                                        this.status =
                                            Some(SharedString::from(format!("Opened {path}")));
                                        cx.notify();
                                    },
                                ),
                            ),
                    );
                }
            }
            block = block.child(section_label("Sessions"));
            if view.sessions.is_empty() {
                block = block.child(empty_line("No sessions yet."));
            }
            for s in &view.sessions {
                block = block.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x6a6a78))
                                .child(s.when.clone()),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(0xcfcfd8))
                                .child(s.label.clone()),
                        )
                        .child(div().flex_1())
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x6a6a78))
                                .child(format!("{} events", s.events)),
                        ),
                );
            }
            block = block.child(section_label("Files"));
            if view.files.is_empty() {
                block = block.child(empty_line("No files yet."));
            }
            for (file_ix, file) in view.files.iter().take(100).enumerate() {
                let path = file.to_string();
                block = block.child(
                    div()
                        .id(("pfile", file_ix))
                        .cursor_pointer()
                        .text_sm()
                        .text_color(rgb(0xcfcfd8))
                        .child(file.clone())
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |this, _event: &gpui::MouseDownEvent, _window, cx| {
                                open_path(&path);
                                this.status = Some(SharedString::from(format!("Opened {path}")));
                                cx.notify();
                            }),
                        ),
                );
            }
            block = block.child(section_label("Notes"));
            if view.notes.is_empty() {
                block = block.child(empty_line("No notes yet."));
            }
            for note in &view.notes {
                block = block.child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xd8d4cc))
                        .child(note.clone()),
                );
            }
            return block.into_any_element();
        }

        if self.projects.is_empty() {
            return div()
                .p_6()
                .text_sm()
                .text_color(rgb(MUTED))
                .child("No projects yet. Run filexd scan <folder> or add a watched folder with Ctrl+K.")
                .into_any_element();
        }

        let cards = self.projects.clone();
        let count = cards.len();
        let list = uniform_list(
            "projects-list",
            count,
            cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
                let mut items = Vec::with_capacity(range.len());
                for card_ix in range {
                    let card = &cards[card_ix];
                    let id = card.id;
                    items.push(
                        div().h(px(100.0)).px_4().pt_2().child(
                            div()
                                .id(("project", card_ix))
                                .cursor_pointer()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .p_3()
                                .h_full()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(LINE))
                                .bg(rgb(CARD))
                                .hover(|style| style.bg(rgb(0x1a1a22)))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(div().size_2().rounded_full().bg(rgb(card.accent)))
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(rgb(FG))
                                                .child(card.name.clone()),
                                        )
                                        .child(div().flex_1())
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(0x8a8a98))
                                                .child(format!("{:.2}", card.score)),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(DIM))
                                        .child(card.root.clone()),
                                )
                                .child(div().text_xs().text_color(rgb(0x7a7a88)).child(format!(
                                    "last alive {}  ·  {} files  ·  {} sessions",
                                    card.last_alive, card.files, card.sessions
                                )))
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    cx.listener(
                                        move |this, _event: &gpui::MouseDownEvent, _window, cx| {
                                            this.open_project(id);
                                            cx.notify();
                                        },
                                    ),
                                ),
                        ),
                    );
                }
                items
            }),
        )
        .h_full();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .size_full()
            .child(list)
            .into_any_element()
    }

    fn render_inbox(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut block = div()
            .id("inbox-list")
            .flex()
            .flex_col()
            .gap_3()
            .p_6()
            .overflow_y_scroll();
        block = block.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(MUTED))
                        .child("Press Ctrl+Shift+Space anywhere and type one line."),
                )
                .child(
                    div()
                        .id("new-note")
                        .cursor_pointer()
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(0x2c2c36))
                        .text_xs()
                        .text_color(rgb(0xd8d8e2))
                        .hover(|style| style.bg(rgb(0x1c1c25)))
                        .child("New note")
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(|this, _event: &gpui::MouseDownEvent, _window, cx| {
                                this.open_inbox(cx)
                            }),
                        ),
                ),
        );
        if self.inbox_notes.is_empty() {
            block = block.child(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child("No notes yet. Press Ctrl+Shift+Space anywhere and type one line."),
            );
        }
        for note in &self.inbox_notes {
            block = block.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(CARD))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x7a7a88))
                            .child(note.when.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0xdedad2))
                            .child(note.text.clone()),
                    ),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(block)
            .into_any_element()
    }
}

/// The search snippet with `<mark>...</mark>` renders the matched words in orange.
fn snippet_row(snippet: &str) -> impl IntoElement {
    let mut row = div().flex().items_center().overflow_hidden();
    let mut rest = snippet;
    while !rest.is_empty() {
        if let Some(start) = rest.find("<mark>") {
            let before = &rest[..start];
            if !before.is_empty() {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x8a8a98))
                        .child(SharedString::from(before.to_string())),
                );
            }
            let after = &rest[start + 6..];
            if let Some(end) = after.find("</mark>") {
                let hit = &after[..end];
                row = row.child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ORANGE))
                        .child(SharedString::from(hit.to_string())),
                );
                rest = &after[end + 7..];
            } else {
                row = row.child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ORANGE))
                        .child(SharedString::from(after.to_string())),
                );
                break;
            }
        } else {
            row = row.child(
                div()
                    .text_xs()
                    .text_color(rgb(0x8a8a98))
                    .child(SharedString::from(rest.to_string())),
            );
            break;
        }
    }
    row
}

impl Filex {
    fn render_keys(&self) -> impl IntoElement {
        let rows: Vec<AnyElement> = KEYS
            .iter()
            .map(|(key, what)| {
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_4()
                    .py_2()
                    .child(
                        div()
                            .w(px(150.0))
                            .text_xs()
                            .text_color(rgb(ORANGE))
                            .child(*key),
                    )
                    .child(div().text_sm().text_color(rgb(0xd8d8e2)).child(*what))
                    .into_any_element()
            })
            .collect();
        let panel = div()
            .flex()
            .flex_col()
            .w(px(520.0))
            .mt(px(90.0))
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(0x2c2c36))
            .rounded_md()
            .child(
                div()
                    .px_4()
                    .py_3()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(FG))
                    .child("Keys"),
            )
            .children(rows)
            .child(
                div()
                    .px_4()
                    .py_2()
                    .text_xs()
                    .text_color(rgb(0x6a6a78))
                    .child("Press ? or Escape to close."),
            );
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .bg(rgba(0x000000b8))
            .child(panel)
    }

    fn render_collections(&self) -> impl IntoElement {
        let body: Vec<AnyElement> = if let Some(err) = &self.collections_error {
            vec![div()
                .px_4()
                .py_3()
                .text_sm()
                .text_color(rgb(ORANGE))
                .child(err.clone())
                .into_any_element()]
        } else if self.collections_rows.is_empty() {
            vec![div()
                .px_4()
                .py_3()
                .text_sm()
                .text_color(rgb(MUTED))
                .child("No collections yet. Add one with: filexd collections add <name> <query>")
                .into_any_element()]
        } else {
            self.collections_rows
                .iter()
                .map(|(name, query)| {
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .px_4()
                        .py_2()
                        .child(
                            div()
                                .w(px(130.0))
                                .text_sm()
                                .text_color(rgb(ORANGE))
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0xd8d8e2))
                                .child(query.clone()),
                        )
                        .into_any_element()
                })
                .collect()
        };
        let panel = div()
            .flex()
            .flex_col()
            .w(px(560.0))
            .max_h(px(480.0))
            .mt(px(90.0))
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(0x2c2c36))
            .rounded_md()
            .child(
                div()
                    .px_4()
                    .py_3()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(FG))
                    .child(format!("Collections ({})", self.collections_rows.len())),
            )
            .child(
                div()
                    .id("collections-list")
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .children(body),
            )
            .child(
                div()
                    .px_4()
                    .py_2()
                    .text_xs()
                    .text_color(rgb(0x6a6a78))
                    .child(
                        "Live searches. The set follows the files on disk. Press Escape to close.",
                    ),
            );
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .bg(rgba(0x000000b8))
            .child(panel)
    }

    fn render_duplicates(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (group_total, file_total) = self.duplicate_totals;
        let content: AnyElement = if let Some(err) = &self.duplicate_error {
            div()
                .px_4()
                .py_3()
                .text_sm()
                .text_color(rgb(ORANGE))
                .child(err.clone())
                .into_any_element()
        } else if self.duplicate_rows.is_empty() {
            div()
                .px_4()
                .py_3()
                .text_sm()
                .text_color(rgb(MUTED))
                .child("No duplicate files. Files with the same bytes show here.")
                .into_any_element()
        } else {
            let rows = self.duplicate_rows.clone();
            let count = rows.len();
            let list_height = count.min(DUPLICATE_LIST_MAX_ROWS) as f32 * DUPLICATE_ROW_H;
            let list = uniform_list(
                "duplicates-list",
                count,
                cx.processor(move |_this, range: std::ops::Range<usize>, _window, _cx| {
                    let mut items = Vec::with_capacity(range.len());
                    for ix in range {
                        let (text, color, bold, left) = match &rows[ix] {
                            DuplicateRowUI::Head { text } => (text.clone(), ORANGE, true, 16.0),
                            DuplicateRowUI::Path { text } => (text.clone(), 0xd8d8e2, false, 24.0),
                            DuplicateRowUI::More { text } => (text.clone(), MUTED, false, 24.0),
                        };
                        let mut row = div()
                            .id(("duplicate-row", ix))
                            .flex()
                            .items_center()
                            .h(px(DUPLICATE_ROW_H))
                            .pl(px(left))
                            .pr_4()
                            .text_xs()
                            .text_color(rgb(color))
                            .truncate()
                            .child(text);
                        if bold {
                            row = row.font_weight(FontWeight::BOLD);
                        }
                        items.push(row.into_any_element());
                    }
                    items
                }),
            )
            .h_full();
            div().h(px(list_height)).child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .size_full()
                    .child(list),
            )
            .into_any_element()
        };
        let footer = if group_total > self.duplicate_groups_shown {
            format!(
                "Showing {} of {} groups ({} files). Nothing is merged or deleted. Press Escape to close.",
                self.duplicate_groups_shown,
                group_total,
                file_total
            )
        } else {
            format!(
                "{} files in {} groups. Nothing is merged or deleted. Press Escape to close.",
                file_total, group_total
            )
        };
        let panel = div()
            .flex()
            .flex_col()
            .w(px(620.0))
            .max_h(px(520.0))
            .mt(px(80.0))
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(0x2c2c36))
            .rounded_md()
            .child(
                div()
                    .px_4()
                    .py_3()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(FG))
                    .child(format!("Duplicates ({group_total} groups)")),
            )
            .child(content)
            .child(
                div()
                    .px_4()
                    .py_2()
                    .text_xs()
                    .text_color(rgb(0x6a6a78))
                    .child(footer),
            );
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .bg(rgba(0x000000b8))
            .child(panel)
    }

    fn render_about(&self) -> impl IntoElement {
        let text = format!(
            "Filex {}\nThis window uses {:.1} MB.\nOpened in {} ms.\nNo account, no network, no telemetry.",
            env!("CARGO_PKG_VERSION"),
            self.about_mb,
            self.open_ms
        );
        let panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .w(px(460.0))
            .mt(px(110.0))
            .p_5()
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(0x2c2c36))
            .rounded_md()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(FG))
                    .child("About speed"),
            )
            .child(div().text_sm().text_color(rgb(0xd8d8e2)).child(text))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0x6a6a78))
                    .child("Press Escape to close."),
            );
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .bg(rgba(0x000000b8))
            .child(panel)
    }
}

const KEYS: &[(&str, &str)] = &[
    ("Ctrl+K", "Search and palette"),
    ("Ctrl+Z", "Undo the last ledger line"),
    ("Ctrl+Shift+Space", "Inbox: one line from anywhere"),
    ("Ctrl+Shift+P", "Pause: save this moment"),
    ("Ctrl+Shift+R", "Resume the last moment"),
    ("1-6", "Today, Timeline, Projects, Search, Rescue, Inbox"),
    ("?", "This keys sheet"),
    ("F8", "More search results"),
    ("Tab", "Browse for a folder when adding a root"),
    ("Esc", "Close a panel or overlay"),
];

impl Render for Filex {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.painted {
            self.painted = true;
            self.open_ms = self.started.elapsed().as_millis();
            println!("first_render_ms={}", self.started.elapsed().as_millis());
            if let Some(warm) = self.warm_started {
                println!("warm_first_render_ms={}", warm.elapsed().as_millis());
            }
        }

        let rows = self.rows.len();
        let total = self.total;
        let screen = self.screen;
        let status = self.status.clone();
        let paused = self.paused.clone();
        let db_error = self.db_error.clone();

        let undo_button = div()
            .id("undo")
            .cursor_pointer()
            .px_2()
            .py_1()
            .rounded_full()
            .border_1()
            .border_color(rgb(0x2c2c36))
            .text_xs()
            .text_color(rgb(0xd8d8e2))
            .hover(|style| style.bg(rgb(0x1c1c25)))
            .child("Undo  Ctrl+Z")
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _event: &gpui::MouseDownEvent, _window, cx| this.run_undo(cx)),
            );

        let mut bar = div()
            .flex()
            .items_center()
            .gap_3()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .size_2()
                    .rounded_full()
                    .bg(rgb(accent_for(screen.title()))),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(screen.title()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(DIM))
                    .child(format!("{rows} shown, {total} indexed")),
            )
            .child(div().flex_1())
            .child(undo_button)
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0x6a6a78))
                    .child("Ctrl+K Search"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0x6a6a78))
                    .child("Ctrl+Shift+Space Note"),
            );
        if let Some(paused) = paused {
            bar = bar.child(div().text_xs().text_color(rgb(ORANGE)).child(paused));
        }

        // Scroll frame counter and the next Timeline page. Both run before the frame.
        if screen == Screen::Timeline {
            self.note_scroll_frame();
            let near_end = {
                let handle = self.timeline_scroll.clone();
                let state = handle.0.borrow();
                let bottom = state.base_handle.bottom_item();
                let len = self.timeline_rows.len();
                len > 0 && bottom + 25 >= len
            };
            if near_end && self.timeline_next.is_some() && !self.timeline_loading {
                self.timeline_loading = true;
                cx.spawn(async move |this, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.load_timeline_more();
                        cx.notify();
                    });
                })
                .detach();
            }
        }

        let body: AnyElement = match screen {
            Screen::Today => self.render_today(cx),
            Screen::Timeline => self.render_timeline(cx),
            Screen::Projects => self.render_projects(cx),
            Screen::Search => div()
                .flex_1()
                .min_h_0()
                .p_6()
                .text_sm()
                .text_color(rgb(MUTED))
                .child("Press Ctrl+K and type to search files, projects, notes and actions.")
                .into_any_element(),
            Screen::Rescue => self.render_rescue(cx),
            Screen::Inbox => self.render_inbox(cx),
            Screen::Resume => div()
                .flex_1()
                .min_h_0()
                .child(self.render_resume())
                .into_any_element(),
        };

        // W8: the watcher banner, shown on Today, Projects and Inbox.
        let show_watcher_banner =
            self.watcher_off && matches!(screen, Screen::Today | Screen::Projects | Screen::Inbox);
        let divider_color = if self.dragging_divider { ORANGE } else { LINE };
        let divider = div()
            .id("pane-divider")
            .w(px(4.0))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(divider_color))
            .cursor_col_resize()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _window, cx| {
                    this.dragging_divider = true;
                    this.drag_last_x = Some(event.position.x.as_f32());
                    cx.notify();
                }),
            );

        let main_row = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(self.render_sidebar(cx))
            .child(divider)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(body),
            );

        let mut root = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .child(bar);
        if let Some(status) = status {
            root = root.child(
                div()
                    .px_5()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .text_xs()
                    .text_color(rgb(0xb8b4c8))
                    .child(status),
            );
        }
        if let Some(error) = db_error {
            root = root.child(
                div()
                    .px_5()
                    .py_2()
                    .bg(rgb(0x2a1a1f))
                    .border_b_1()
                    .border_color(rgb(0x4d2b36))
                    .text_xs()
                    .text_color(rgb(0xff9fc4))
                    .child(format!(
                        "The index is not available: {error}. Filex tries again when you act."
                    )),
            );
        }
        if show_watcher_banner {
            root = root.child(
                div()
                    .px_5()
                    .py_2()
                    .bg(rgb(0x2a1a1f))
                    .border_b_1()
                    .border_color(rgb(0x4d2b36))
                    .text_xs()
                    .text_color(rgb(0xff9fc4))
                    .child(
                        "The watcher is off. New changes are not recorded until Filex restarts.",
                    ),
            );
        }
        if let Some(note) = self.crash_note.clone() {
            let text = note.to_string();
            root = root.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_5()
                    .py_2()
                    .bg(rgb(0x2a2418))
                    .border_b_1()
                    .border_color(rgb(0x5a4a2a))
                    .text_xs()
                    .text_color(rgb(0xffd28a))
                    .child("Filex closed with a crash note. It stays on this PC.")
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("copy-crash-note")
                            .cursor_pointer()
                            .text_color(rgb(ORANGE))
                            .child("Copy crash note")
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(
                                    move |this, _event: &gpui::MouseDownEvent, _window, cx| {
                                        let ok = shell::copy_to_clipboard(&text);
                                        this.status = Some(SharedString::from(if ok {
                                            "Crash note copied."
                                        } else {
                                            "Could not copy the crash note."
                                        }));
                                        cx.notify();
                                    },
                                ),
                            ),
                    )
                    .child(
                        div()
                            .id("dismiss-crash-note")
                            .cursor_pointer()
                            .text_color(rgb(0x8fc7ff))
                            .child("Dismiss")
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(|this, _event: &gpui::MouseDownEvent, _window, cx| {
                                    filex_core::crash::clear(&filex_core::data_dir());
                                    this.crash_note = None;
                                    cx.notify();
                                }),
                            ),
                    ),
            );
        }
        root = root
            .child(main_row)
            .on_mouse_move(
                cx.listener(|this, event: &gpui::MouseMoveEvent, _window, cx| {
                    this.on_mouse_move(event, cx)
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _event: &gpui::MouseUpEvent, _window, cx| this.end_drag(cx)),
            );

        if let Some(p) = self.palette.clone() {
            root = root.child(self.render_palette(&p, cx));
        }
        if let Some(state) = self.inbox_overlay.clone() {
            root = root.child(self.render_inbox_overlay(&state));
        }
        if self.keys_open {
            root = root.child(self.render_keys());
        }
        if self.collections_open {
            root = root.child(self.render_collections());
        }
        if self.duplicates_open {
            root = root.child(self.render_duplicates(cx));
        }
        if self.about_open {
            root = root.child(self.render_about());
        }
        root
    }
}

/// Filex watches while it runs. The window still reads its rows at open; the
/// live list arrives in W7. The index is current the moment a change lands.
fn start_watcher() {
    std::thread::spawn(|| {
        let data = filex_core::data_dir();
        let Ok(mut conn) = filex_core::db::open(&db_path()) else {
            return;
        };
        // One watcher per machine: a second one would write every change twice.
        let Some(_lock) = filex_core::watch::claim(&data) else {
            return;
        };
        // A root the journal cannot cover gets the fallback watcher. Changes
        // made while the app was closed are walked once, through the queue.
        let roots = filex_core::index::roots(&conn).unwrap_or_default();
        let mut fallback_roots = Vec::new();
        for root in roots {
            if root.exists() && !filex_core::watch::has_journal(&root) {
                let _ = filex_core::watch::mark_dirty(&conn, &root);
                fallback_roots.push(root);
            }
        }
        if !fallback_roots.is_empty() {
            let _ = filex_core::watch::rescan_dirty(&mut conn, &data);
        }
        for root in fallback_roots {
            std::thread::spawn(move || {
                let data = filex_core::data_dir();
                let Ok(mut conn) = filex_core::db::open(&db_path()) else {
                    return;
                };
                let _ = filex_core::watch::follow_fallback(
                    &mut conn,
                    &root,
                    &data,
                    &|| false,
                    |_| {},
                    |_| {},
                );
            });
        }
        let volume = std::env::var("SystemDrive")
            .ok()
            .and_then(|drive| drive.chars().next())
            .unwrap_or('C')
            .to_ascii_uppercase();
        let Ok(mut reader) = filex_core::usn::Reader::open(volume) else {
            return;
        };
        if filex_core::watch::catch_up(&mut conn, &data, &mut reader, volume).is_err() {
            return;
        }
        let _ = filex_core::watch::follow(
            &mut conn,
            &data,
            &mut reader,
            volume,
            100,
            &|| false,
            |_| {},
        );
    });
}

/// Prints one timing mark when `FILEX_TIMING=1` is set. Used to profile open.
fn mark(label: &str, at: Instant) {
    if std::env::var_os("FILEX_TIMING").is_some() {
        println!("timing {label}={}", at.elapsed().as_millis());
    }
}

/// Opens the window, or brings the open one forward. A warm open is measured
/// from the tray click, the hotkey or the second launch that asked for it.
fn open_window(
    cx: &mut App,
    started: Instant,
    warm: Option<Instant>,
    first: Option<FirstData>,
    initial: Screen,
    inbox_overlay: bool,
) {
    if let Some(handle) = cx.windows().into_iter().next() {
        let _ = handle.update(cx, |_, window, _| window.activate_window());
        let view = VIEW.with(|slot| slot.borrow().clone());
        if let Some(view) = view {
            let _ = view.update(cx, |this, cx| {
                if initial == Screen::Resume {
                    this.screen = Screen::Resume;
                    this.refresh_resume();
                } else if inbox_overlay {
                    this.open_inbox(cx);
                } else if initial != Screen::Today {
                    this.set_screen(initial, cx);
                }
                cx.notify();
            });
        }
        if let Some(warm) = warm {
            println!("warm_open_ms={}", warm.elapsed().as_millis());
        }
        cx.activate(true);
        return;
    }
    let want_today = initial == Screen::Today && !inbox_overlay;
    // A warm open reads the rows and Today on a worker while the GPU session
    // attaches. A cold start already read them on the loader thread.
    let data_handle = if first.is_none() {
        Some(std::thread::spawn(move || load_first(want_today)))
    } else {
        None
    };
    // A closed window left the app headless. Attach the GPU session again.
    let t = Instant::now();
    if cx.graphical_environment().is_none() {
        let environment = GraphicalEnvironment::detect();
        mark("env_detect", t);
        let t = Instant::now();
        cx.request_windowing(WindowingRequest::Windowed(environment))
            .detach_and_log_err(cx);
        mark("gpu_attach", t);
    }
    let t = Instant::now();
    let first = match first {
        Some(data) => data,
        None => match data_handle {
            Some(handle) => handle.join().unwrap_or_else(|_| {
                let message = "the startup loader stopped".to_string();
                FirstData {
                    loaded: Err(message.clone()),
                    today: want_today.then(|| Err(message)),
                }
            }),
            None => load_first(want_today),
        },
    };
    mark("data_join", t);
    let (rows, total, roots, load_error) = match first.loaded {
        Ok((rows, total, roots)) => (rows, total, roots, None),
        Err(error) => (Vec::new(), 0, Vec::new(), Some(error)),
    };
    let data_dir = filex_core::data_dir();
    let pane_path = data_dir.join("pane-width");
    let t = Instant::now();
    let pane = Pane::load(&pane_path, SIDEBAR_DEFAULT, SIDEBAR_MIN, SIDEBAR_MAX);
    mark("pane", t);
    let pane_shown = pane.width();
    // Today is the first screen: its three bands were read with the rows,
    // before the frame. Inbox and Resume do not show Today, so they skip it.
    let t = Instant::now();
    let (today_first, today_error) = if want_today {
        match first.today {
            Some(Ok(today)) => (Some(today), None),
            Some(Err(error)) => (None, Some(error)),
            None => match load_today_snapshot() {
                Ok(today) => (Some(today), None),
                Err(error) => (None, Some(error)),
            },
        }
    } else {
        (None, None)
    };
    let rows_ok = load_error.is_none();
    let startup_error = load_error.or(today_error);
    if let Some(message) = &startup_error {
        println!("db_error={message}");
    }
    let db_error = startup_error.map(SharedString::from);
    mark("today_ready", t);
    let bounds = Bounds::centered(None, size(px(1100.0), px(700.0)), cx);
    let t = Instant::now();
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Filex".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        move |_window, cx| {
            println!("window_open_ms={}", started.elapsed().as_millis());
            if let Some(warm) = warm {
                println!("warm_open_ms={}", warm.elapsed().as_millis());
            }
            let view = cx.new(move |_cx| Filex {
                screen: initial,
                rows,
                total,
                roots,
                painted: false,
                started,
                warm_started: warm,
                conn: None,
                status: None,
                paused: None,
                resume: None,
                palette: None,
                picking_folder: false,
                pane,
                pane_path,
                pane_shown,
                sidebar_collapsed: false,
                pane_anim: None,
                dragging_divider: false,
                drag_last_x: None,
                timeline_rows: Vec::new(),
                timeline_next: None,
                timeline_last_day: None,
                timeline_last_session: None,
                timeline_loaded: false,
                timeline_loading: false,
                timeline_scroll: UniformListScrollHandle::new(),
                timeline_events: 0,
                scroll_last_offset: 0.0,
                scroll_last_move: None,
                scroll_started: None,
                scroll_last_frame: None,
                scroll_frames: 0,
                scroll_intervals: Vec::new(),
                projects: Vec::new(),
                projects_loaded: false,
                project_open: None,
                inbox_overlay: if inbox_overlay {
                    Some(InboxState {
                        input: String::new(),
                    })
                } else {
                    None
                },
                inbox_notes: Vec::new(),
                inbox_loaded: false,
                watcher_off: false,
                db_error,
                rows_ok,
                today: today_first,
                rescue: None,
                crash_note: filex_core::crash::read(&data_dir).map(SharedString::from),
                keys_open: false,
                about_open: false,
                open_ms: 0,
                about_mb: 0.0,
                collections_open: false,
                collections_rows: Vec::new(),
                collections_error: None,
                duplicates_open: false,
                duplicate_rows: Rc::new(Vec::new()),
                duplicate_groups_shown: 0,
                duplicate_totals: (0, 0),
                duplicate_error: None,
            });
            let t = Instant::now();
            view.update(cx, |this, cx| {
                if initial == Screen::Resume {
                    this.refresh_resume();
                } else if initial == Screen::Inbox || inbox_overlay {
                    this.screen = Screen::Inbox;
                    this.load_inbox_notes();
                } else if initial != Screen::Today {
                    this.set_screen(initial, cx);
                }
                // Today was already read into `today_first` before the frame.
                mark("screen_load", t);
                let t = Instant::now();
                this.refresh_watcher();
                mark("watcher_check", t);
                cx.notify();
            });
            let handle = view.clone();
            cx.observe_keystrokes(move |event, _window, cx| {
                let _ = handle.update(cx, |this, cx| this.on_key(&event.keystroke, cx));
            })
            .detach();
            VIEW.with(|slot| *slot.borrow_mut() = Some(view.clone()));
            view
        },
    )
    .detach_and_log_err(cx);
    mark("open_window_call", t);
    cx.activate(true);
}

fn open_from_shell(cx: &mut App) {
    let warm = shell::take_request().unwrap_or_else(Instant::now);
    let kind = shell::take_kind().unwrap_or(shell::RequestKind::Open);
    match kind {
        shell::RequestKind::Resume => {
            open_window(cx, process_start(), Some(warm), None, Screen::Resume, false)
        }
        shell::RequestKind::Inbox => {
            open_window(cx, process_start(), Some(warm), None, Screen::Inbox, true)
        }
        shell::RequestKind::Open => {
            open_window(cx, process_start(), Some(warm), None, Screen::Today, false)
        }
    }
}

fn resume_from_shell(cx: &mut App) {
    let warm = shell::take_request().unwrap_or_else(Instant::now);
    let _ = shell::take_kind();
    open_window(cx, process_start(), Some(warm), None, Screen::Resume, false);
}

fn inbox_from_shell(cx: &mut App) {
    let warm = shell::take_request().unwrap_or_else(Instant::now);
    let _ = shell::take_kind();
    open_window(cx, process_start(), Some(warm), None, Screen::Inbox, true);
}

/// Tray Pause or Ctrl+Shift+P: keep this moment, then show it if a window is open.
fn pause_from_shell(cx: &mut App) {
    let started = Instant::now();
    let result = (|| -> anyhow::Result<points::Point> {
        let mut conn = db::open(&db_path())?;
        points::pause(&mut conn, db::now(), None)
    })();
    match result {
        Ok(point) => {
            println!(
                "paused_ms={} paused={}",
                started.elapsed().as_millis(),
                point.label
            );
            let label = point.label.clone();
            let view = VIEW.with(|slot| slot.borrow().clone());
            if let Some(view) = view {
                let _ = view.update(cx, |this, cx| this.on_paused(label, cx));
            }
        }
        Err(error) => println!(
            "paused_ms={} pause_error={error:#}",
            started.elapsed().as_millis()
        ),
    }
}

fn quit_from_shell(cx: &mut App) {
    shell::cleanup();
    cx.quit();
}

fn main() {
    let started = Instant::now();
    let _ = PROCESS_START.set(started);
    let t = Instant::now();
    filex_core::crash::install_hook(filex_core::data_dir());
    mark("crash_hook", t);
    // One instance per machine. A second launch asks the first for its window,
    // then exits without touching the index or starting another watcher.
    let Some(_instance) = shell::claim() else {
        let woke = shell::wake_existing();
        println!("second_instance=1 woke={woke}");
        return;
    };
    // One read, before the window exists. It runs on a helper thread so the
    // database read overlaps the GPU device and window class setup. It reads
    // the rows and the Today snapshot over one connection. This thread also
    // owns the schema and index migration: the watcher, clock and foreground
    // threads start only after it finishes.
    let loader = std::thread::spawn(|| load_first(true));

    // Closing the last window leaves the process in the tray. Only Quit ends it.
    let t = Instant::now();
    let app = application();
    mark("application_new", t);
    mark("before_run", started);
    app.with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            mark("run_callback", started);
            let loaded = loader.join().unwrap_or_else(|_| {
                let message = "the startup loader stopped".to_string();
                FirstData {
                    loaded: Err(message.clone()),
                    today: Some(Err(message)),
                }
            });
            mark("load_join", started);
            let t = Instant::now();
            start_watcher();
            mark("spawn_watcher", t);
            // One background thread owns every periodic job (W5 clock).
            let _clock = filex_core::clock::spawn(db_path(), 60);
            // W10: the foreground watcher reads the active window every 15 s and
            // turns a match in the index into an open event. It never blocks
            // the UI thread.
            let _fg = std::thread::spawn(|| {
                if let Ok(mut conn) = db::open(&db_path()) {
                    foreground::run(&mut conn, &|| false, 15);
                }
            });
            let async_app = cx.to_async();
            shell::install(
                async_app,
                shell::Callbacks {
                    open: open_from_shell,
                    pause: pause_from_shell,
                    resume: resume_from_shell,
                    inbox: inbox_from_shell,
                    quit: quit_from_shell,
                },
            );
            cx.on_app_quit(|_| async { shell::cleanup() }).detach();
            cx.on_window_closed(|cx, _| {
                println!("window_closed");
                if cx.windows().is_empty() {
                    VIEW.with(|slot| *slot.borrow_mut() = None);
                    // Keep the tray light: drop the GPU session until a window opens.
                    cx.request_windowing(WindowingRequest::Headless)
                        .detach_and_log_err(cx);
                    println!("gpu_detached=1");
                }
            })
            .detach();
            open_window(cx, started, None, Some(loaded), Screen::Today, false);
        });
}

#[cfg(test)]
mod tests {
    use super::{
        duplicate_view_rows, index_error, picked_folder, welcome_shown, DuplicateRowUI,
    };
    use filex_core::duplicates::{DupFile, DuplicateGroup};
    use std::path::PathBuf;

    #[test]
    fn an_index_error_is_one_plain_line_and_hides_the_welcome_screen() {
        let error = anyhow::Error::msg("database is locked").context("open C:\\Filex\\filex.db");
        let line = index_error(&error);
        assert!(line.contains("database is locked"), "line was: {line}");
        assert!(!line.contains('\n'));
        assert!(!line.to_lowercase().contains("panicked"));

        let banner = gpui::SharedString::from(line);
        assert!(!welcome_shown(true, 0, Some(&banner)));
        assert!(welcome_shown(true, 0, None));
        assert!(!welcome_shown(false, 0, None));
        assert!(!welcome_shown(true, 3, None));
    }

    #[test]
    fn a_folder_pick_uses_the_first_selected_folder() {
        assert_eq!(picked_folder(None), None);
        assert_eq!(picked_folder(Some(Vec::new())), None);
        let paths = vec![PathBuf::from("C:/work"), PathBuf::from("C:/other")];
        assert_eq!(picked_folder(Some(paths)), Some(PathBuf::from("C:/work")));
    }

    #[test]
    fn duplicate_rows_flatten_groups_with_a_path_cap() {
        let files = (0..8)
            .map(|n| DupFile {
                id: n,
                path: format!("C:/p/dup{n}.txt"),
                last_seen: 100 - n,
            })
            .collect();
        let groups = vec![
            DuplicateGroup {
                hash: "abcdef1234567890".to_string(),
                size: 42,
                total: 12,
                files,
            },
            DuplicateGroup {
                hash: "bbbb".to_string(),
                size: 7,
                total: 2,
                files: vec![
                    DupFile {
                        id: 1,
                        path: "C:/q/a.txt".to_string(),
                        last_seen: 2,
                    },
                    DupFile {
                        id: 2,
                        path: "C:/q/b.txt".to_string(),
                        last_seen: 1,
                    },
                ],
            },
        ];
        let rows = duplicate_view_rows(&groups);
        assert_eq!(rows.len(), 1 + 8 + 1 + 1 + 2);
        match &rows[0] {
            DuplicateRowUI::Head { text } => {
                assert!(text.contains("12 files"));
                assert!(text.contains("hash abcdef123456..."));
            }
            other => panic!("first row was {other:?}"),
        }
        match &rows[9] {
            DuplicateRowUI::More { text } => assert_eq!(text.as_ref(), "and 4 more files"),
            other => panic!("more row was {other:?}"),
        }
        match &rows[10] {
            DuplicateRowUI::Head { text } => assert!(text.contains("2 files")),
            other => panic!("second head was {other:?}"),
        }
        for n in 0..8 {
            match &rows[1 + n] {
                DuplicateRowUI::Path { text } => {
                    assert_eq!(text.as_ref(), format!("C:/p/dup{n}.txt"))
                }
                other => panic!("path row {n} was {other:?}"),
            }
        }
        match (&rows[11], &rows[12]) {
            (DuplicateRowUI::Path { text: a }, DuplicateRowUI::Path { text: b }) => {
                assert_eq!(a.as_ref(), "C:/q/a.txt");
                assert_eq!(b.as_ref(), "C:/q/b.txt");
            }
            other => panic!("second group paths were {other:?}"),
        }
    }
}
