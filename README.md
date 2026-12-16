# Filex

**You cannot lose work silently.**

Filex is a local-first workspace for Windows. It watches the folders you choose, remembers what you were doing, and asks before anything goes quiet. Your files stay where they are.

[Website](https://bindles.github.io/filex/) · [How it works](https://bindles.github.io/filex/how.html) · [Why](https://bindles.github.io/filex/why.html) · [Privacy](https://bindles.github.io/filex/privacy.html) · [Build log](https://bindles.github.io/filex/blog/)

## The promise

A disk can die. A person can delete a folder on purpose. Filex does not pretend otherwise.

The promise is smaller and true: **if a thing goes away, Filex tells you, keeps a copy where it can, and asks you what to do. Nothing disappears in silence.**

## What works today

Filex is built through W24 of the roadmap, with named gaps. This table is the truth, not the roadmap.

| Part | State |
|---|---|
| Index, file identity, projects, sessions, rank, Wake queue, ledger | works |
| NTFS change journal reader | works: 28.5M records/s, no admin needed |
| CLI `filexd` (37 commands) | works: scan, check, journal, catchup, watch, roots, exclude, setup, projects, apps, collections, duplicates, timeline, resume, search, palette, note, notes, wake, answer, today, rescue, rank, pause, points, undo, crash-note, update, export, import, clock, log, snapshots, restore, stats, where, plus `scan --mft` |
| GPUI window, six screens | works: Today, Timeline, Projects, Search/palette, Rescue, Inbox; resizable sidebar (`gpui-panes`); cold start 292–300 ms on the 100,000-file bench index and 295–301 ms on an empty DB (16 Dec startup profile; 199–272 ms quiet in W4) |
| Search and palette (`Ctrl+K`) | works: FTS5 prefix, ranked by score then recency, keyset pages of 50, stops at 50 hits through the ordered index `files_ranked` with a match-list path for non-ASCII/underscore tokens and cap misses and a probe walk for dense non-ASCII/underscore queries, grouped files/projects/notes/actions, marked snippets, a "why this is here" line on each result |
| Timeline | works: virtualised days, sessions and events; keyset pages of 400; page cost 0.20–0.60 ms p95 over 100,000 events across thirteen release gate runs on 16 Dec (latest three 0.34–0.49 ms) |
| Pause and Resume | works: tray items, `Ctrl+Shift+P` / `Ctrl+Shift+R`, a resume point (project, open files, one line), the Resume screen |
| Undo | works: Undo control and `Ctrl+Z` for every ledger line; a delete comes back from the Recycle Bin first, then a saved copy, else a `no copy` line |
| Inbox | works: `Ctrl+Shift+Space` writes one line to a monthly note and the index at once; shown on Today and the project card |
| Foreground window watcher | works: opens and session length (15 s tick); estimated length is marked *estimated* |
| Catch-up and nightly check | works: four named catch-up paths (forward, wrapped, recreated, long absence); a nightly disk-versus-index report that fixes nothing |
| Speed guard `filex-bench` | works: 100,000 file corpus, gate green, 12 checks |
| Live watcher: journal into the index | works: `filexd watch`, 300 files and 50 deletes live with 0 missing; 0 lost in a 4,000 file bench |
| Watch roots and exclusions | works: `filexd roots add\|remove`, `filexd exclude add\|remove`; add a root in the app from `Ctrl+K` (Add watched folder) or the CLI |
| Fallback watcher (no journal) | works: `filexd watch --fallback <folder>`; the app starts it for roots without a journal |
| Targeted rescan | works: a gap or fallback overflow queues folders; `filexd rescan [folder]` walks only them |
| Tray, hotkeys, single instance | works: tray icon (Open, Pause, Resume, Quit), `Ctrl+Shift+Space`, `Ctrl+Shift+P`, `Ctrl+Shift+R`, one instance; closing the window stays in the tray and releases the GPU session (about 35 MB) |
| Crash safety | works: 10 forced kills during scan, write and checkpoint, 10 clean restarts, 0 corrupt reads |
| MFT fast path | built behind `filexd scan --mft` and `filex-bench scan --mft`; needs Administrator rights, so it fails cleanly with error 5 on a standard account |
| Apps (W14) | works: foreground watcher records programs, last run and run count; `filexd apps [--unused]`; Today shows an Apps band; an app unused for 30 days becomes a Wake card |
| Collections and duplicates (W15) | works in core, CLI and app: `filexd collections add\|show\|remove` (live search, never a copy), `filexd duplicates [n]` (same content hash, never merged); palette actions Collections and Duplicates open lists in the app (duplicates show 50 groups with 8 paths each and totals in the footer) |
| First-run flow (W16) | works: Welcome panel in Today when no folder is watched (Choose a folder, the promise, default exclusions); `filexd setup <folder>`; installer sources in `installer/` (MSI not built or signed here) |
| Crash note and update check (W17) | works: local `crash-note.txt` with a Copy button in the app and `filexd crash-note`; `filexd update --manifest <file> --payload <file>` checks SHA-256 and Authenticode, off by default, no network code |
| Why this is here, writer confidence (W18, W20) | works: `rank::explain` line in search results; project view shows majority writer and confidence (process 1.0, content signature 0.7, unknown 0.3) |
| Keys sheet, About speed (W21, W26) | works: `?` opens the keys sheet; palette action About speed shows version, working set MB, open ms and the no-network line |
| Backup and export (W23) | works: `filexd export <file>` writes the whole index to one file; `filexd import <file>` checks integrity and keeps the old index as `.before-import`; error paths: a locked, read-only, simulated-full or corrupt index, a missing watched folder, an unavailable root in the check, a failed undo copy and a missing journal volume each give one clean error; the app shows an index-error banner instead of an empty window |
| Shell namespace extension | cut from 1.0 (see `ROADMAP.md` §8) |

## The numbers

Measured on one Windows 11 PC on 14–16 December 2026, release build. This table is a snapshot. The log is [`PERF.md`](PERF.md); the only budgets are in [`bench/budgets.toml`](bench/budgets.toml).

| Measure | Value |
|---|---|
| Scan 100,000 files | 5.07–5.58 s cold (5.58, 5.17 and 5.07 s) / 1.54–1.62 s warm in the latest three release gate runs on 16 Dec; earlier ten runs: 4.22–15.26 s cold / 1.02–2.57 s warm (the three after the bounded walk: 5.15–11.42 s / 1.67–2.57 s; the seven before: 4.22–15.26 s / 1.02–1.96 s; earlier gates 3.78 s / 0.86 s and 4.04 s / 0.90 s; 5.1 s / 1.2 s standalone; before the speed pass: 17.8 s cold on a quiet disk and 45 to 81 s under load, 9 to 14 s warm) |
| Scan 1,000,000 files in 20,000 projects | 74.1–75.4 s cold (1.2–1.3 min); 14.7–16.7 s warm over two runs with the new scanner; 1,000,000 added, 0 missing; page cache not flushed; a 16 Dec re-run while the PC ran 2.4–2.9× slower took 216.15 s cold / 35.84 s warm, and a later 16 Dec re-run took 170.81 s cold / 32.26 s warm (0 missing); before the speed pass 553.4 s (9.2 min) cold, 142.2 s warm |
| Search and rank on 1,000,000 files | Search 500 word queries: p50 0.58 ms / p95 0.84 ms with 50 hits each on the final build (0.56 / 0.73 ms in the first same-index A/B), against 98.23 / 179.94 ms before the bounded walk (earlier: 97.73 / 292.18 ms); 30-query set 30 of 30 sensible, p95 0.72 ms (0.92 ms in the first A/B) against 49.22 ms before (target 40 ms met). Edge queries at 1M (median of 5): sparse path 4.41 ms, medium prefix 5.81 ms, zero 4.55 ms, non-ASCII zero 0.19 ms, dense non-ASCII 18.72 ms, underscore phrase of two common words 51.46 ms (4,124 matches; over 50 ms, see `PERF.md`). Rank rescore 10.04 s in the A/B (1,020,000 rows; 23.83 s before; final-build reruns 19.1 s cold and 11.7 s warm); 100k rank 0.50 s against 2.62 s before (final rerun 0.58 s). The 20 / 50 ms budgets are met on the 500-query word set at 1M; see `PERF.md` |
| App on the 1,000,000-file index (20,000 projects) | Cold 400–427 ms, warm 267–281 ms, working set 81–112 MB after the Today Alive cap (measured on the Today-cap build; no app UI code changed in the search and rank fix); before the cap Today's Alive list (19,994 cards) used 746–763 MB working set and Today took 118 ms (now 55 ms); 100k control 62–70 MB, 335–392 ms cold, 203–256 ms warm; budgets 300 / 100 / 40 ms and 90 MB missed at 1M on this PC |
| Search p50 / p95, 100,000 files | 0.78–1.08 ms / 1.41–1.74 ms across the latest three release gate runs on the final binary (16 Dec); earlier ten runs: 0.48–1.20 ms / 0.82–7.69 ms after the bounded walk and 4.67–9.58 ms / 8.12–30.01 ms before it (4.7 / 8.0 ms in the quiet startup-profile gate); 0.58 / 0.75 ms standalone with 500 queries after the bounded walk (4.6 / 8.1 ms standalone before) (budget 20 / 50 ms) |
| Timeline page, 100,000 events | 0.34–0.49 ms p95 in the latest three release gate runs (0.49, 0.34 and 0.36 ms); 0.20 to 0.60 ms p95 across the thirteen release gate runs on 16 Dec; 200 rows, budget 8 ms |
| Rank rescore, 100,000 files | 0.50 s (496 ms), 100,300 rows (was 2.15 s; 3.8 s in a debug build earlier) |
| Change on disk to ledger line | 1.1–4.5 ms across thirteen release gate runs on 16 Dec (latest three 1.7 / 4.5 / 2.5 ms); 0.6 to 2.9 ms across earlier runs |
| Change journal read | 28.5M records/s |
| Tests | 120 pass (106 core, 6 gpui-panes, 2 app, 1 crash, 5 CLI error paths); speed gate 12 checks, 0 failed in thirteen release runs on 16 Dec (latest three on the final binary); 30-query synthetic set 30 of 30 (p95 0.84 ms at 100k, 0.72 ms on 1M; 5.01 ms at 100k in the startup gate before) |
| App on disk | 10.26 MB |
| Window memory | 58 to 60 MB (W4 probe); 16 Dec 100k control 62.5–69.5 MB; 1M index 81–112 MB after the Today Alive cap (before: 746–763 MB), budget 90 MB |
| Tray memory | 35 to 38 MB working set (14 MB private settled; W4 probe) |
| Warm reopen, tray to window | 138 to 152 ms on an empty DB, 163 to 164 ms on the 100,000-file bench index (16 Dec startup profile; 118 to 155 ms in W4); target 100 ms, first frame 40 ms; the D3D11 device rebuild alone takes 94 to 102 ms and the window renderer 46 to 59 ms; the app's data part is 12 to 14 ms; 1M index 267–281 ms (100k control 203–256 ms in the slower session) |
| Cold start | 295 to 301 ms on an empty DB, 292 to 300 ms on the 100,000-file bench index (16 Dec startup profile; 199 to 272 ms quiet in W4; budget 300 ms). Before the profile, a 100,000-file index took 10.0 to 10.7 s to the window because Today scanned every event once per project; 1M index 400–427 ms (100k control 335–392 ms in the slower session) |

## Install in 3 lines

```powershell
cargo build --release
powershell -ExecutionPolicy Bypass -File installer\install.ps1
# Start Filex from the Start Menu, or run %LOCALAPPDATA%\Filex\bin\Filex.exe
```

The script installs for one user, with no admin rights. The WiX source for a
per-user MSI is in `installer/filex.wxs` (`wix build installer/filex.wxs -o
Filex.msi`); it was not built or signed on this machine.

**Uninstall:** Settings > Apps > Installed apps > Filex, or run
`installer\uninstall.ps1 -Purge` (the `-Purge` flag also deletes the index in
`%LOCALAPPDATA%\Filex`). Your own files were never moved.

## Build and run

Rust 1.100 is pinned in `rust-toolchain.toml`.

```bash
cargo build --release
./target/release/filexd.exe scan "C:\Users\you\Projects"
./target/release/filexd.exe watch
./target/release/Filex.exe
```

`filexd watch` catches up from the stored journal place, then follows the
journal. A change on disk becomes a row and a ledger line in about a
millisecond. A journal that wrapped, restarted, or was closed for more than
three days is walked from the folders and named in the ledger. `filexd log`
shows what happened.

`Filex.exe` reads `%LOCALAPPDATA%\Filex\filex.db` unless `FILEX_DB` points elsewhere.

`Filex.exe` runs one instance per session. Closing the window leaves Filex in the tray with the GPU session released. Press `Ctrl+Shift+Space` or use the tray icon to reopen it; quitting is in the tray menu. A second `Filex.exe` launch wakes the first window and exits.

### Keys in the window

| Key | Action |
|---|---|
| `1`–`6` | Today, Timeline, Projects, Search, Rescue, Inbox |
| `Ctrl+K` | Search and actions (grouped files, projects, notes, actions) |
| `Ctrl+Shift+Space` | Inbox: write one line from any app |
| `Ctrl+Shift+P` | Pause: save this moment with one line of intent |
| `Ctrl+Shift+R` | Resume the last pause point |
| `Ctrl+Z` | Undo the last ledger line |
| `F8` | More search results / older timeline events |
| `?` | Keys sheet |
| `Esc` | Close an overlay |
| `Ctrl+K` → About speed | Version, working set MB, open ms, no-network line |

### Command line extras

```bash
./target/release/filexd.exe today          # continue, alive, changed today, wake
./target/release/filexd.exe rescue         # missing files, no copy marks, default answers
./target/release/filexd.exe check          # nightly disk-versus-index report (fixes nothing)
./target/release/filexd.exe wake --history # past Keep / Snooze / Let go answers
./target/release/filexd.exe clock --once   # run the due periodic jobs once
./target/release/filexd.exe scan "D:\Work" --mft   # MFT fast path (needs Administrator)
./target/release/filexd.exe apps           # programs seen, last run and run count
./target/release/filexd.exe collections add notes lantern   # live saved search
./target/release/filexd.exe duplicates     # same content hash, never merged
./target/release/filexd.exe crash-note     # local crash note (no network)
./target/release/filexd.exe export backup.db   # whole index in one file
./target/release/filexd.exe import backup.db   # restore an exported index
./target/release/filexd.exe setup "D:\Work"    # first-run: watch a folder
```

### Watched folders, exclusions and the fallback

Filex keeps two lists in `meta`: the folders to watch and the names to leave out.

```bash
./target/release/filexd.exe roots add "D:\Work"
./target/release/filexd.exe roots
./target/release/filexd.exe exclude add "node_modules"
./target/release/filexd.exe exclude add "*.tmp"
./target/release/filexd.exe watch --fallback "\\server\share"
./target/release/filexd.exe rescan            # walk queued dirty branches
```

- **Roots.** `filexd roots add|remove <folder>` changes the watched folders. Scan and watch honor them. In the window, `Ctrl+K` and *Add watched folder* adds one too.
- **Exclusions.** `filexd exclude add|remove <pattern>` adds a skip pattern: a folder or file name, a path prefix, or a name with `*` wildcards. Case does not matter. A scan skips excluded folders and files; the watch and fallback paths drop new changes under them. An exclusion is a skip rule, not a delete rule: an old row stays in the index, but a later scan marks it missing, so it leaves the live list and search.
- **Fallback watcher.** A network share, a non-NTFS disk, or a volume whose journal cannot be opened cannot be covered by the journal reader. `filexd watch --fallback <folder>` watches such a folder with `ReadDirectoryChangesW` (raw Win32 calls, no new crate). It uses the same record shape and apply path, writes ledger lines with source `fallback`, and never touches the journal cursor. The app starts the same watcher for each root whose volume has no readable journal and walks those roots once at startup to cover changes made while it was closed.
- **Rescan.** A journal gap queues the watched roots; a fallback buffer overflow queues its folder. `filexd rescan` walks the queued branches; `filexd rescan <folder>` adds that branch to the queue and walks the queue. A fallback overflow writes one `gap` line first, then walks its folder again.

Limits today: the MFT success path is not measured (the MFT call needs Administrator); on the 1,000,000-file index, a bounded search walk, a match-list path and one-transaction rank rescore meet the 20 / 50 ms search budgets on the 500-query word set and the 40 ms 30-query target (final build: p50 0.58 / p95 0.84 ms, 30-query p95 0.72 ms; first A/B: 0.56 / 0.73 ms and 0.92 ms; before 98.23 / 179.94 ms and 49.22 ms; rank 10.04 s in the A/B, 11.7 s on a later warm rerun, before 23.83 s), while edge queries at 1M range from 0.19 ms (non-ASCII zero) to 18.72 ms (dense non-ASCII) except an underscore phrase of two common words at 51.46 ms (4,124 matches, over 50 ms; dense non-ASCII or underscore queries with more than 8,192 matches still use the exact FTS5 query); cold start (400–427 ms), warm open (267–281 ms) and window memory (81–112 MB; five of six readings over 90 MB) still miss their 100k budgets; those app numbers are from the Today-cap build and were not re-measured after the search and rank fix; the Today Alive cap (20 cards plus "and N more") cut 1M window memory from 746–763 MB, and the Projects list now builds only visible rows; Timeline on 1M and old-schema migration of a 1M index are not measured; the app's journal watcher follows the system drive only (a root on another NTFS volume needs `filexd watch --volume <drive>`); a journal gap still walks every root because Filex does not know which folder changed; the fallback has run on a local folder, not a real network share; the MFT fast path needs Administrator rights; scroll frames with a person scrolling have not been measured; window memory was 58 to 60 MB in W4 and measured again on 16 Dec (100k control 62.5–69.5 MB; 1M index 81–112 MB after the Today cap); cold start and warm open were profiled again on 16 Dec (see the Startup profile and the 1M sections in `PERF.md`). Warm reopen after closing to the tray takes 138 to 152 ms on an empty DB and 163 to 164 ms on the 100,000-file bench index (118 to 155 ms in W4), over the 100 ms target and the 40 ms first-frame target, because GPUI rebuilds the D3D11 device and the window renderer; keeping the session would hold 56 MB in the tray. Error paths covered by tests: a locked, read-only, simulated-full (SQLite page cap) or corrupt index, a missing watched folder, an unavailable root in the nightly check, a failed undo copy and a missing journal volume each give one clean message; the app shows an index-error banner instead of an empty window (headless run on a corrupt index: first frame 329–379 ms over two runs, no crash note; the banner was not viewed by a person). A real full disk and a real network share were not run. Not done yet: the MSI was not built or signed and install/upgrade/uninstall on a clean VM was not run; the 30-query set is synthetic and Rank was not tuned against real queries; the embedding spike was not run (decision for 1.0: no); Narrator and system text scale/contrast were not done; battery, 4 GB laptop and two-machine gate runs were not done; the ten-person beta was not done; the duplicate view has no app screen; a real full-disk snapshot run was not done.

### The speed guard

```bash
cargo build --release
./target/release/filex-bench.exe make      # 100,000 files, once
./target/release/filex-bench.exe gate      # exit 1 if a budget is missed
```

## Rules

- **Your files stay where they are.** Filex never moves, renames or deletes on its own. Every write needs a click.
- **The index is local.** SQLite in `%LOCALAPPDATA%\Filex`. No account, no network call, no telemetry.
- **No private copy of your drive.** Old bytes are kept only as undo points, inside a disk budget.
- **It says what it cannot do.** See [what Filex can never do](DESIGN.md#11-what-filex-can-never-do).

## Docs

- [`DESIGN.md`](DESIGN.md): the spec, the promise and the limits.
- [`ROADMAP.md`](ROADMAP.md): 26 weeks, six gates, and where the code stands today.
- [`PERF.md`](PERF.md): the numbers, week by week.
- [`bench/budgets.toml`](bench/budgets.toml): the only copy of every budget.
- [`docs/`](docs/index.html): the source of the [live site](https://bindles.github.io/filex/), with the how and why pages and the build log.

## License

MIT. See [`LICENSE`](LICENSE).
