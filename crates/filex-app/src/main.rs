//! Filex: the window.
//!
//! Lean rules this file follows:
//! - No IPC and no JSON. The UI reads SQLite rows straight into the view.
//! - All rows are read once, before the window exists. A frame does no query.
//! - Text is `SharedString`, so the per-frame clone is a pointer copy.
//! - `uniform_list` draws only the rows that are on screen.

use std::time::Instant;

use gpui::{
    App, Bounds, Context, SharedString, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    rgb, size, uniform_list,
};
use gpui_platform::application;
use rusqlite::Connection;

/// Pastel accents, as in DESIGN.md section 14.
const ACCENTS: [u32; 5] = [0xf7b267, 0xb9a7e8, 0x8fd6b4, 0x9ec5e8, 0xf2a7c3];

struct Row {
    path: SharedString,
    project: SharedString,
    when: SharedString,
    accent: u32,
}

struct Filex {
    rows: Vec<Row>,
    total: i64,
    roots: Vec<SharedString>,
    painted: bool,
    started: Instant,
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

fn accent_for(name: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in name.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(16777619);
    }
    ACCENTS[(h % ACCENTS.len() as u32) as usize]
}

/// One read, before the first frame. LIMIT keeps the view small and the start flat.
fn load() -> (Vec<Row>, i64, Vec<SharedString>) {
    let conn = match Connection::open(db_path()) {
        Ok(c) => c,
        Err(_) => return (Vec::new(), 0, Vec::new()),
    };
    let total: i64 = conn
        .query_row("SELECT COUNT(*) FROM files WHERE missing = 0", [], |r| r.get(0))
        .unwrap_or(0);
    let roots: Vec<SharedString> = filex_core::index::roots(&conn)
        .unwrap_or_default()
        .into_iter()
        .map(|root| SharedString::from(root.to_string_lossy().to_string()))
        .collect();
    let mut stmt = match conn.prepare(
        "SELECT f.path, COALESCE(p.name, ''), f.last_seen
           FROM files f LEFT JOIN projects p ON p.id = f.project_id
          WHERE f.missing = 0
          ORDER BY f.last_seen DESC
          LIMIT 500",
    ) {
        Ok(s) => s,
        Err(_) => return (Vec::new(), total, roots),
    };
    let rows = stmt
        .query_map([], |r| {
            let path: String = r.get(0)?;
            let project: String = r.get(1)?;
            let seen: i64 = r.get(2)?;
            Ok((path, project, seen))
        })
        .map(|it| {
            it.flatten()
                .map(|(path, project, seen)| Row {
                    accent: accent_for(&project),
                    path: SharedString::from(path),
                    project: SharedString::from(project),
                    when: SharedString::from(when(seen)),
                })
                .collect()
        })
        .unwrap_or_default();
    (rows, total, roots)
}

impl Render for Filex {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.painted {
            self.painted = true;
            println!("first_render_ms={}", self.started.elapsed().as_millis());
        }

        let rows = self.rows.len();
        let empty = rows == 0;

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x0b0b0e))
            .text_color(rgb(0xe8e8ee))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_5()
                    .py_3()
                    .border_b_1()
                    .border_color(rgb(0x1d1d24))
                    .child(div().size_2().rounded_full().bg(rgb(ACCENTS[2])))
                    .child(div().text_sm().child("Today"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x7a7a88))
                            .child(format!("{rows} shown, {} indexed", self.total)),
                    ),
            )
            .when(empty, |this| {
                let mut block = div()
                    .p_6()
                    .text_sm()
                    .text_color(rgb(0x9a9aa8))
                    .child(if self.roots.is_empty() {
                        "No watched folders yet."
                    } else {
                        "No index yet."
                    });
                if self.roots.is_empty() {
                    block = block.child(div().mt_2().child("Add one: filexd roots add <folder>"));
                } else {
                    block = block.child(div().mt_2().child("Watched folders:"));
                    for root in &self.roots {
                        block = block.child(div().text_color(rgb(0xcfcfd8)).child(root.clone()));
                    }
                    block = block.child(div().mt_2().child("Run: filexd scan <folder>"));
                }
                this.child(block)
            })
            .when(!empty, |this| {
                this.child(
                    div().flex_1().min_h_0().child(
                        uniform_list(
                            "timeline",
                            rows,
                            cx.processor(|this, range: std::ops::Range<usize>, _window, _cx| {
                                let mut items = Vec::with_capacity(range.len());
                                for ix in range {
                                    let row = &this.rows[ix];
                                    items.push(
                                        div()
                                            .id(ix)
                                            .flex()
                                            .items_center()
                                            .gap_3()
                                            .px_5()
                                            .h(px(30.0))
                                            .border_b_1()
                                            .border_color(rgb(0x14141a))
                                            .child(div().w(px(2.0)).h(px(15.0)).bg(rgb(row.accent)))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .overflow_hidden()
                                                    .text_sm()
                                                    .text_color(rgb(0xcfcfd8))
                                                    .child(row.path.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(0x6a6a78))
                                                    .child(row.project.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(0x55555f))
                                                    .child(row.when.clone()),
                                            ),
                                    );
                                }
                                items
                            }),
                        )
                        .h_full(),
                    ),
                )
            })
    }
}

/// Filex watches while it runs. The window still reads its rows at open; the
/// live list is W7. The index is current the moment a change lands.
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

fn main() {
    let started = Instant::now();
    // One read, before the window exists.
    let (rows, total, roots) = load();
    println!("load_ms={}", started.elapsed().as_millis());
    start_watcher();

    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(980.0), px(640.0)), cx);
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
                cx.new(move |_cx| Filex {
                    rows,
                    total,
                    roots,
                    painted: false,
                    started,
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
