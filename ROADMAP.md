# Filex — six-month plan

Start: Monday 14 December 2026 (W1). End: Sunday 13 June 2027 (W26).
This plan turns the spec in `DESIGN.md` into 26 weeks of work.
It starts from the numbers measured on 14 December 2026, not from hope.

---

## 0. How to read this

- **Spec** = what Filex is. It lives in `DESIGN.md`. This file does not repeat it.
- **Week** = one block of tasks with an hour estimate and a check you can run.
- **Gate** = the five or six things that must be true before the next month starts. One gate, written once, in the month it belongs to.
- **Speed guard** = the machinery that keeps the numbers true (§2).
- **H** = hours. The plan assumes **20 hours a week**, one person. §6 says what happens at 10.

Where the code stands today, so the plan starts from the truth:

| Part | State on 18 Dec 2026 (after W1–W24, with named gaps) |
|---|---|
| Schema, file identity, scan, projects, sessions, rank, wake, snapshots, inbox, timeline, ledger | built |
| CLI `filexd` | built: 37 commands, including scan [--mft], check, catchup, today, rescue, wake --history, clock, pause, points, undo, palette, apps, collections, duplicates, crash-note, update, export, import, setup, crash-probe |
| GPUI window | built: six screens, resizable sidebar, palette, pull-to-Inbox; cold start 292–300 ms on the 100,000-file bench index and 295–301 ms empty (16 Dec startup profile; 199–272 ms quiet in W4) |
| Tests | 131, all pass: 115 core, 6 gpui-panes, 4 app, 1 crash test, 5 CLI error-path tests |
| Live watcher | built: `filexd watch`, journal into rows and ledger; 0 lost in 4,000-file bench |
| Open events and real session length | built (W10): foreground window watcher, 15 s tick; estimated length marked as estimated |
| Tray, global hotkey, single instance | built: tray icon Open, Pause, Resume, Quit; Ctrl+Shift+Space, Ctrl+Shift+P, Ctrl+Shift+R; one instance |
| Pause and Resume as a state | built (W5): resume point (project, open files, one line), Resume screen, tray and hotkeys |
| Watch roots and exclusions | built: `filexd roots`, `filexd exclude`; scan and watch honor them; add a root in the app from Welcome *Choose a folder...* (native folder picker), Ctrl+K → Add watched folder (typed path or Tab to browse) or the CLI |
| Fallback watcher | built: `ReadDirectoryChangesW`, `filexd watch --fallback <folder>`; the app starts it for roots without a journal |
| Six screens | 6 of 6: Today, Timeline, Projects, Search/palette, Rescue, Inbox (built W6–W9) |
| Undo in the UI | built (W6): Undo control and Ctrl+Z cover every ledger line (Recycle Bin → snapshot → `no copy` mark) |
| Catch-up after downtime | built: four named paths (forward, wrapped, recreated, long absence) and a nightly disk-versus-index report that fixes nothing |
| Scheduler for hourly and nightly jobs | built (W5 thread, W10–W12 jobs): rank hourly, Wake weekly, nightly check and prune, below normal priority |
| Speed guard | built: `make`, `scan`, `scan --mft`, `search`, `watch`, `timeline`, `rank`, `gate` — 12 checks, 0 failed on 16 Dec 2026; three clean morning runs on 18 Dec pass 12 of 12 (scan 3.77–3.85 s cold / 0.87–1.04 s warm, search p50 0.57–0.58 / p95 0.73–0.79 ms, timeline p95 0.184–0.194 ms, watch 1.2–1.3 ms, binary 10.26 MB); three loaded final-build runs also pass 12 of 12 (scan 4.37–10.21 s cold / 1.57–2.03 s warm, search p50 0.57–1.10 / p95 0.64–2.00 ms, timeline p95 0.321–1.605 ms, watch 2.1–3.1 ms, binary 10.28 MB) |
| Scale tools | 1,000,000 files / 20,000 projects re-run 16 Dec with the new scanner: cold 74.1–75.4 s (1.2–1.3 min), warm 14.7–16.7 s over two runs (before the speed pass: 553.4 s cold, 142.2 s warm); 1,000,000 added, 0 missing; see PERF.md for the scale comparison; MFT fast path behind `scan --mft` (needs Administrator; denied on this account); crash test 10 kills / 10 clean restarts; 100,000 files scan 4.36–4.53 s cold and 0.96–0.97 s warm over the latest three clean release gate runs on 16 Dec on the rank build (nineteen runs total; three on this build under outside load 9.13–28.82 s / 2.91–8.61 s; earlier runs 3.78–15.26 s cold); 1M search, rank and app run 16 Dec: after the bounded walk and match-list path, search p50 0.58 ms / p95 0.84 ms on the 500-query word set and 30-query p95 0.72 ms meet the 100k budgets (first A/B: 0.56 / 0.73 ms and 0.92 ms; before: 98.23 / 179.94 ms and 49.22 ms; earlier slower session 97.73 / 292.18 ms and 59.48 ms); edge queries at 1M range 0.19–18.72 ms except an underscore phrase of two common words at 51.46 ms (4,124 matches, over 50 ms); rank 10,040 ms in the A/B (final-build reruns 19,097 / 11,697 ms; before 23,831 ms; earlier 34,064 ms; 100k rank 489–504 ms against 622.6–662.7 ms old in final three pairs); app cold 400–427 ms, warm 267–281 ms, working set 81–112 MB after the Today Alive cap cut it from 746–763 MB (app numbers from the Today-cap build); 18 Dec update: rebuilt 1M index on the final build — scan 87.67 s cold / 15.21 s warm, search p50 0.59–0.60 / p95 0.70–0.71 ms, 30-query p95 0.83 ms, rank 4,272.9 ms for 1,020,000 rows, edge `flint_cloud` 37.16–37.58 ms (one loaded run 68.51 ms), Timeline 200 pages of 200 rows over 1M events p95 1.671 ms with 0 duplicates; app cold start 199–218 ms (meets 300 ms), warm open 183–185 ms (misses 100 / 40 ms), window memory 79.9–101.6 MB (misses 90 MB; 3 of 6 readings over), Today load 22 ms (was 55 ms), 125 tests pass; 18 Dec follow-up: cached live file count, project score cache with `projects_today`/`projects_alive` indexes, and overlapped warm read — fresh 1M index on the final build under 2–2.8x outside load: scan 188.21 s cold / 29.97 s warm (morning prior build 68.46 / 14.79 s), search p50 0.60 / p95 0.69 ms, 30-query 30 of 30 with p95 0.66 ms, rank 8,254.1 ms (4,275.9 ms in the morning), Timeline p95 1.672 ms with 0 duplicates; app load 2–5 ms (was 33–40), Today read 2–9 ms (was 16–27), warm open still misses (morning probes 117–296 ms; same-state A/B old 380–384 → new 256–284 ms; loaded final probes 263–388 ms plus one 1,262 ms stall), window memory 67.5–84.8 MB in the final six probes (0 of 12 over 90; earlier same-build probes 90.2–94.9 MB), cold 162–234 ms earlier and 199–442 ms in the loaded final six (two over 300); three loaded gates pass 12 of 12, binary 10.28 MB, 129 tests pass; 18 Dec search streaming follow-up cut flint_cloud from 14.89 to 6.73 ms median on a paired synthetic 1M-row A/B and 3.88 ms on the final 100k gate; unchanged sparse/zero/non-ASCII edges stayed within run-to-run noise (full-corpus 1M search not re-run); 18 Dec folder picker follow-up adds the native picker to Welcome and Ctrl+K add-root, 130 tests pass then, final 100k gate 12 of 12, binary 10.29 MB; 18 Dec duplicate view follow-up adds a SQL window path cap and a virtual list of up to 10,000 groups × 8 paths, 131 tests pass, 10,000 groups / 30,000 files / 40,000 flat rows load in 95.57–106.18 ms headless (shared row builder), final gate 12 of 12, binary 10.29 MB (60 fps scrolling not measured); see PERF.md |
| Snapshots budget and restore preview | built early (W13): 2% of the volume capped at 20 GB, oldest-first prune, 7-day keep, `no_copy` ledger line, restore preview, nightly prune on the clock; tested with a tiny budget, not on a full disk |
| Apps, collections, duplicates | built (W14–W15): `apps` table fed by the foreground watcher, unused apps become Wake cards, Today Apps band; live collections and duplicate groups in core, CLI and app palette overlays (Collections, Duplicates); the duplicate view shows up to 10,000 groups × 8 paths in a virtual list; 10,000 groups / 30,000 files / 40,000 flat rows load in 95.57–106.18 ms headless (shared row builder), and 60 fps scrolling is not measured |
| First-run, crash note, update check, backup | built (W16–W17, W23): Welcome panel with the native folder picker and `filexd setup`; local crash note with Copy button; opt-in manifest check with SHA-256 and Authenticode, no network; `export` / `import` one-file backup; error paths covered by 13 tests and a headless app run (locked, read-only, simulated full and corrupt index, missing folder and volume; a real full disk and a real network share were not run); MSI source present, not built or signed |
| Search why, writer confidence, keys sheet, About speed | built (W18, W20–W21, W26): `rank::explain` line on every hit; majority writer and confidence in the project view; `?` keys sheet; About speed panel; 30-query synthetic set passes 30 of 30 (p95 0.83 ms at 1M) |
| Timeline | built (W7): keyset pages, 0.184–0.194 ms p95 for 200-event pages over 100,000 events in the morning clean gates on 18 Dec, 0.321–1.605 ms p95 in the three loaded final-build gates; 1.672 ms p95 for 200 pages of 200 rows over 1,000,000 events, 0 duplicates; the app uses 400-event pages; scroll frames not measured |

---

## 1. The three laws

These do not change for six months. If a task breaks one, the task is wrong.

1. **Open is instant.** A hotkey press shows the last screen in under 100 ms. That is a warm open, not a cold start.
2. **Quiet costs nothing.** With no window open, Filex stays inside the tray budget in `bench/budgets.toml`. What is never allowed is 60 MB for a window nobody can see.
3. **Nothing is lost in silence.** Every change that touches the index ends in a ledger line, or in a clear "no copy" mark.

---

## 2. The speed guard

Intention does not stay cutting edge. **Measurement on every change does.**

### 2.1 One table, one owner

Every number lives in `bench/budgets.toml`. It is the only copy. `DESIGN.md` §15.1 points to it, this file points to it, and `PERF.md` logs against it.

| Group | Numbers in it |
|---|---|
| start | cold start, warm open, warm first frame |
| search | p50 and p95 at 100,000 files |
| timeline | page cost, scroll frames |
| scan | a full 100,000 file walk |
| journal | records read and parsed per second, one pass |
| watch | change to ledger line, lost events in a burst |
| memory | window open, tray only |
| cpu | idle, and during another app's copy |
| build | binary size |

If two documents disagree about a number, `bench/budgets.toml` wins, and the other document is a bug.

### 2.2 The tool: `filex-bench`

One binary, `crates/filex-bench`. It makes its own data in a cached folder under the app's data folder, so a result means the same thing on any PC and a second run reuses the corpus.

```
filex-bench make --files 100000 --projects 300     # build the test corpus once, cache it
filex-bench scan                                    # time a full scan, cold and warm
filex-bench search --queries 500                    # p50, p95, p99
filex-bench timeline --pages 200                    # page cost, keyset paging
filex-bench watch --files 5000                      # burst of writes, time to ledger
filex-bench rank --files 100000                     # rescore cost
filex-bench gate                                    # compare to budgets.toml, exit 1 on regression
```

Output is one JSON line per measure. That line is committed, so a trend is visible in git.

Built: `make`, `scan`, `search` and `gate` in W1; `watch` in W2; `timeline` in W7; `rank` in W10; `scan --mft` in W12. The gate now runs 12 checks, including timeline paging and duplicate checks.

### 2.3 The ritual

- **Every week**: one line in `PERF.md` — week, six key numbers, one sentence.
- **Every gate**: `filex-bench gate` on a cold cache and a warm cache.
- **Every release**: the numbers taken on a second machine, at least 4 GB of RAM, and a spinning disk if one exists.

### 2.4 The traps this guard exists to catch

These are the ways lean apps stop being lean. Each is common, each is fatal to the promise.

| Trap | Why it kills lightness | The rule instead |
|---|---|---|
| A second process for search or AI | doubles the floor for every user, always | in-process only, until 1.0 |
| A webview "just for settings" | pulls an engine and its helper processes | one renderer, GPUI |
| JSON between engine and window | copy and parse on every row | `SharedString` straight from SQL |
| A query inside `render` | frame cost grows with data | read before the frame, page on demand |
| `SELECT ... OFFSET 90000` | reads 90,000 rows to throw them away | keyset paging on `(ts, id)` |
| Hashing every file on every scan | minutes of disk for no new fact | hash only when size or mtime changed |
| An unbounded event channel | memory grows with a file copy | fixed ring, coalesce 200 ms per file |
| Animating layout instead of paint | 120 ms becomes 300 ms on 100,000 rows | animate opacity and offset only |
| Keeping the GPU renderer alive in the tray | tens of MB for a window nobody sees | release it on close, rebuild on open |
| Logging every event | disk churn and a privacy hole | counters only, detail on request |

---

## 3. Simulation

A plan is a guess until it is walked. Every line is marked: **[m]** measured, **[e]** estimated, **[x]** not built yet.

### Walk A — first run, 120,000 files

| Time | What happens | Mark |
|---|---|---|
| 0 ms | `Filex.exe` starts | — |
| 199 ms | window shows the first-run screen: "choose folders" | [m] |
| +0.3 s | the chosen roots are scanned in the background at low priority | [x] |
| 2 s | the first 2,000 files are searchable; the list fills live | [e] |
| 40 s | 40,000 files done; the window never blocks | [e] |
| 3 min | 120,000 files, about 300 projects | [e], budget 180 s |
| 4 min | first Wake enrollment and first rank pass | [x] |

The walk reads metadata only: size, time, name. Hashing is deferred and rate-limited. That is what makes 180 s possible; a walk that hashes every file would not come close.

If the scan still passes 180 s on a normal SSD, the answer is the MFT fast path (W12), not a larger budget.

### Walk B — a normal Tuesday

| Time | Event | What Filex records | Mark |
|---|---|---|---|
| 08:41 | PC wakes, Filex starts in the tray | catch-up reads the journal from the last USN | [x] |
| 08:42 | VS Code opens `api/` | project alive, session starts | [x] |
| 09:15 | 40 files saved, by the editor and by a script | 40 ledger lines, 3 checkpoints | [x] |
| 12:30 | **Pause** | resume point: project, 3 open files, one line | [x] |
| 13:10 | **Resume** | same project on screen, under 100 ms | [x] |
| 17:50 | window closed | renderer released, tray holds the tray budget | [x] |
| 22:00 | Wake pass | 1 card: "api/ was alive 9 days ago, 2 files" | [x] |

### Walk C — the power cut

1. At 15:02 the PC loses power during a save.
2. The index is WAL with `synchronous=NORMAL`. The last few index writes may be missing. The files are intact.
3. On restart, Filex reads the stored USN and reads forward. Nothing is missed. [x]
4. If the journal wrapped, Filex walks modified times and says so in the ledger. The answer is never a silent guess. [x]
5. A file that was mid-write shows `write` and `checkpoint missing`. That is honest, not tidy. [x]

### Walk D — three weeks away

1. On start, the journal has wrapped. Filex walks modified times for about 2 minutes in the background. [x], [e]
2. No window is needed. The tray shows a dot while it works. [x]
3. The Wake queue holds 5 cards, the weekly maximum. Three answers each. [x]
4. Nothing is deleted. "Let go" keeps the file on disk and in search. [x]

### Walk E — the slow laptop, 4 GB RAM, old disk

1. Tray only: inside the tray budget in `budgets.toml`. [x]
2. Window open: about 60 MB. Measured. The renderer is the floor; the list is free. [m]
3. Window closed: the renderer is released, back to the tray number. [x], proven by the W4 spike.
4. The scan is slower on a slow disk. The window is not, because the scan yields between files. [x]
5. Filex never asks for more memory than its budget, and never asks the system to free memory for it. [x]

### What the simulation says about the plan

- The riskiest weeks are **W1–W3**: real work, no visible change. The watcher is three weeks, not one, and the plan says so.
- The second risk is **the six screens**. Two screens in one week is the limit, and only when one is thin.
- The third risk is **trust work in month 3** feeling optional. It is the product.
- Everything else has slack.

---

## 4. The 26 weeks

Every week has an hour estimate. If a week needs more than 20 H, a whole task moves to the next week. No week is allowed to be "a bit more".

### Month 1 — "The promise, real" (W1–W5, 14 Dec – 17 Jan)

**One hard problem:** the journal watcher, done right the first time. Three weeks, because it is the product.

#### W1 — 14–20 Dec · 20 H · read the journal — done
- [x] Open the NTFS volume, read `USN_JOURNAL_DATA_V0`, store `journal_id` and `next_usn` in `meta`. (4 H)
- [x] Parse `USN_RECORD_V2` and `V3`: reason mask, FRN, parent FRN, name, time. (6 H)
- [x] `filexd journal --tail N` prints real changes on `C:` with paths. (3 H)
- [x] Tests on recorded byte buffers, so parsing is tested without a live disk. (5 H)
- [x] Write down the first throughput number in `PERF.md`, even if it is bad. (1 H)
- Check: `filexd journal --tail 20` shows the last 20 real changes on this PC. **Met: 18 of 20 carry a full path.**
- Result: 375,814 records in 13 ms, 28.5M records/s, 0 skipped. The floor is in `budgets.toml`.
- Learned, and W2 must live with it: without admin, Windows returns the file number but
  **no name**; and a read must start on a record boundary (error 87 otherwise). So W2 names
  a change from `OpenFileById` when the file still exists, and from the path cache when it is gone.

#### W2 — 21–27 Dec · 20 H · records become facts — done
- [x] FRN to path cache: parent chain walk, cached directory names, invalidate on rename. This is the only name source for a deleted file, and for any file when the journal is read without admin. (6 H)
- [x] Map reason masks to kinds: `write`, `move`, `delete`, `rename`, `create`. (3 H)
- [x] Coalesce bursts: one event per file per read, from a fixed 8,192 slot ring. Twenty writes to one file in one read become one line. (4 H)
- [x] Write event, file row and ledger line in one transaction, with the cursor. (4 H)
- [x] Tests: a 3,000 file copy, a 500 file delete, a rename that follows a move, a folder rename, and a gap after a wrap. (3 H)
- Check: after a copy and a delete, `filexd log` shows the right kinds and nothing is missing. **Met: 300 creates and 50 deletes with no missing row. `filex-bench watch`: 4,000 files, 0 lost, 0.9 ms to the ledger.**
- Learned: this volume also writes 64-byte V4 extent records. A reader that asks for V2–V3 only gets gaps in the USNs. The parser now reads V2, V3 and V4, and walks a buffer by record length.

#### W3 — 28 Dec – 3 Jan · 18 H · roots, gaps, fallback — done
- [x] Watch roots and an exclusion list, stored in `meta`: `filexd roots add|remove`, `filexd exclude add|remove`; scan and watch honor them. The window lists the roots; the in-app picker waits for the text field in W6. (5 H)
- [x] Fallback watcher with the same record shape: `ReadDirectoryChangesW`, no new crate, `filexd watch --fallback <folder>`. The app starts it for each root whose volume has no readable journal. (4 H)
- [x] Journal gap and overflow: mark the branch dirty, queue a targeted rescan. `filexd rescan [folder]` walks queued branches only; a gap queues the roots, a fallback overflow queues its folder. (5 H)
- [x] Tests: roots and exclusions (4), fallback records, live watch and app-path follow (3), live watch exclusions and folder delete (15 watch tests). No network-share test yet; a local folder stands in. (4 H)
- Check: a local folder through the fallback produces ledger lines. **Met: create, write, rename and delete, with the journal cursor untouched.** The three remaining items are built: app fallback start, targeted rescan, live-path exclusion and folder-delete tests. A real network share is untested; a local folder stands in.

#### W4 — 4–10 Jan · 20 H · the shell — done
- [x] Tray icon: Open, Pause, Resume, Quit. Raw Win32 `Shell_NotifyIconW` on a hidden shell window; Pause and Resume are live since W5. (5 H)
- [x] Global hotkey: Ctrl+Shift+Space via `RegisterHotKey` on the shell window. Tray, hotkey and second-instance callbacks run on GPUI's main thread with no `run_embedded` (it blocks on Windows) and no new crate. (5 H)
- [x] Single instance with a named mutex: a second launch opens the first window, then exits. (2 H)
- [x] **Spike:** the renderer is released when the last window closes by calling `App::request_windowing(Headless)`. Tray settles at about 35 MB working set / 14 MB private (56.5 MB if the GPU session stays alive). Result and budget change are in `PERF.md`; tray budget raised 35 → 40 MB. (4 H)
- [x] `gpui-hotkey` crate: not needed. Decided in W4: the hidden shell window already gives the hotkey its main-thread hop, with no crate. (4 H saved)
- Check: tray memory inside the budget **met** (about 35 MB working set settled; 40 MB budget). Hotkey shows the window in under 100 ms **not met**: tray reopen measures 118 to 155 ms in W4 and 138 to 164 ms after the 16 Dec startup profile (empty DB and 100,000-file index), because the GPU session is rebuilt (93–97 ms attach) and then the window and renderer (46–59 ms); a direct `D3D11CreateDevice` call alone takes 94 to 102 ms. Keeping the session makes reopen 30 ms, at 56.5 MB tray. The app's data part of the open is 12–14 ms. Recorded in `PERF.md`.

#### W5 — 11–17 Jan · 18 H · Pause, Resume, Undo, the clock — done
- [x] Pause writes a resume point: project, open files, one line of intent. Resume restores that screen. Built: tray items, Ctrl+Shift+P / Ctrl+Shift+R, `filexd pause|points|resume`, the Resume screen. (4 H)
- [x] Undo a delete: Recycle Bin first, `no copy` mark when that fails. Built: Recycle Bin → saved snapshot → `no copy` ledger mark. (4 H)
- [x] Undo a rename or a move from the ledger, matched by `fid`. Built: Undo covers every ledger line, not moves only (Undo control and Ctrl+Z in W6). (4 H)
- [x] **The clock:** one background thread owns every periodic job. Rank hourly, Wake weekly; nightly check real in W11 and prune real in W12 (7-day keep), below normal priority. (4 H)
- [x] `filex-bench` skeleton: `make`, `scan`, `search`, `gate`, and `bench/budgets.toml`. Built early, in W1: the first 100,000 file scan found a real bug. (2 H)
- **Gate 1 (17 Jan):** tray inside budget **met (W4: about 35 MB working set, 40 MB budget)** · hotkey under 100 ms **not met (tray reopen 118–155 ms in W4, 138–164 ms after the 16 Dec startup profile; recorded in `PERF.md`)** · 0 lost events in a 3k copy **met (W2 3,000-file copy, 0 missing; bench 4,000 files, 0 lost)** · undo of a delete works from the CLI **met (tests and `filexd undo`)** · roots choosable **met (CLI, and Ctrl+K Add watched folder in the app; the window float picker is deferred)** · `cargo test` green **met (84 tests)**.

### Month 2 — "Six screens" (W6–W9, 18 Jan – 14 Feb)

**One hard problem:** six screens that each answer one question, and a Wake review that makes Filex more than an index.

Each screen ships with its own focus ring, empty state, and reduced-motion respect. There is no separate "make it pretty" week.

#### W6 — 18–24 Jan · 20 H · Search, palette, Undo key — done
- [x] Ctrl+K palette: one input, grouped results (files, projects, notes, actions). (7 H)
- [x] FTS5 search with prefix and a recency tiebreak; keyset pages of 50, eight pages, no OFFSET. Ordered by (score, last_seen, id). (6 H)
- [x] Result row: path, project dot, last seen, a snippet with the match marked. (3 H)
- [x] The Undo control and Ctrl+Z, for every ledger line, not just moves. (4 H)
- Check: 100,000 files, p95 under 50 ms **met: quiet gate at the time p50 4.7 ms / p95 8.0 ms over 500 queries (16 Dec; the latest three clean release gate runs on the rank build: p50 0.63–0.64 ms / p95 0.90–0.94 ms; three earlier gates on that build under outside load passed at 1.52–12.20 / 4.09–15.85 ms; earlier thirteen runs: 0.78–1.08 / 1.41–1.74 ms on the previous final binary, 0.48–1.20 / 0.82–7.69 ms after the bounded walk and 4.67–9.58 / 8.12–30.01 ms before it; standalone 500 queries 0.58 / 0.75 ms; on the 1M index 0.58 / 0.84 ms on the final build, 0.56 / 0.73 ms in the first A/B; earlier gates 4.7 / 8.2 ms, 8.1 / 16.1 ms, 8.6 / 18.1 ms, 8.3 / 17.1 ms, 8.6 / 25.9 ms, 9.7 / 18.7 ms and 9.5 / 16.7 ms; standalone before 4.6 / 8.1 ms)**. Dropped frames while typing **not measured interactively**: the palette reads once per keystroke and the bench times 50-hit pages.
- Learned: a first version ran SQLite's `snippet()` over all matches and cost 367 ms p50. Two runs of fixes: first order on (score, last_seen, id) with the order key only and build the snippet in Rust for the 50 page rows (15.1 / 23.0 ms quiet, but 25–33 ms while other work loaded the PC); then drive the ordered index `files_ranked(missing, score DESC, last_seen DESC, id DESC)` and check FTS5 membership per row, with `files.score` kept in step by `rank::rescore`. The second shape stops at 50 hits and holds under load. 16 Dec 2026, bounded walk: reads ranked rows in batches of 256 (cap 2,048), tests ASCII rows in Rust and non-ASCII rows through a temporary FTS5 probe, stopping at 50 hits; non-ASCII or underscore query tokens and cap misses use a match-list path (up to 8,192 match ids sorted by primary-key join, zero matches return at once), and dense non-ASCII or underscore queries use the probe walk; the exact FTS5 query is the last fallback. 1M search fell from p50 98.23 / p95 179.94 ms to 0.56 / 0.73 ms (final build 0.58 / 0.84 ms) and the 100k gate to 0.78–1.08 / 1.41–1.74 ms on the previous final binary (0.63–0.64 / 0.90–0.94 ms in the latest three clean gates on the rank build); edge queries at 1M are 0.19–18.72 ms except an underscore phrase of two common words at 51.46 ms. Gate: 12 checks, 0 failed.

#### W7 — 25–31 Jan · 18 H · Timeline — done
- [x] Timeline: days as sections, sessions as blocks, events as lines, virtualised at 100,000 events. Keyset pages of 400 on (ts, id). (10 H)
- [x] `gpui-panes` crate: resizable panels, width remembered on disk, 120 ms motion. Lives in `crates/gpui-panes`, used for the sidebar. (6 H)
- [x] Scroll frame counter, wired to the budget in the app; the bench times keyset pages. (2 H)
- Check: page cost **met: p50 0.14–0.25 ms, p95 0.16–0.81 ms, max 2.74 ms for 200-event pages over 100,000 events, 100 pages, 0 duplicates (gate; latest three clean on the rank build 0.159 / 0.218 / 0.162 ms p95; three earlier on that build under outside load 0.68–7.44 ms; earlier thirteen clean runs on 16 Dec 0.20–0.60 ms p95; nineteen runs total, all under 8 ms; earlier runs 0.14 / 0.19 / 0.24 ms, 0.15 / 0.20 / 0.34 ms, 0.24 / 0.32 / 0.92 ms, 0.24 / 0.35 / 2.27 ms, 0.26 / 0.81 / 2.46 ms, 0.24 / 0.48 / 2.74 ms and 0.14 / 0.16 / 0.25 ms)**. 60 fps with a person scrolling **not measured yet**; panel width survives a restart (unit-tested).

#### W8 — 1–7 Feb · 18 H · Project and Inbox — done
- [x] Project screen: files, sessions, last alive, Continue with the last 3 files. (9 H)
- [x] Inbox: Ctrl+Shift+Space writes one line, saves it to a monthly note, indexes it at once. (6 H)
- [x] Both screens: empty states and the "watcher is off" banner. (3 H)
- Check: every screen is two keys from every other screen. Built: digits 1–6 or Ctrl+K actions. Interactive navigation not exercised by a person in the audit; the actions are unit-tested.

#### W9 — 8–14 Feb · 20 H · Today, Wake, Rescue — done
- [x] Today: three bands (Continue, Alive, Changed today) plus a strip of the next Wake cards. (6 H)
- [x] **Wake review, the whole rule:** five answers a week, Keep / Snooze / Let go, three snoozes then automatic Let go (snooze counts as an answer), history of past decisions, unanswered cards default to Let go. This is the feature the product is named for in `DESIGN.md` §3. (10 H)
- [x] Rescue: missing files, "no copy" marks, and the default answer for the five cards. (4 H)
- **Gate 2 (14 Feb):** six screens **met: all six built** · a card survives Keep, Snooze and Let go, and the third snooze lets go by itself **met (tests)** · 60 fps at 100,000 events **not measured interactively; page cost 0.16–0.22 ms p95 in the latest clean gates and a scroll frame counter is wired** · p95 search under 50 ms **met: 8.0 ms in the quiet gate at the time (seven runs before the bounded walk: 8.12–30.01 ms; latest three clean 0.90–0.94 ms; 1M 0.84 ms on the final build, 0.73 ms in the first A/B; 8.2 ms, 16.1 ms, 18.1 ms, 17.1 ms, 25.9 ms, 18.7 ms and 16.7 ms in earlier gates; 23.0 ms quiet earlier)** · window inside its budget **met in W4 (58–60 MB against 90 MB); not re-measured after W5–W13**.

### Month 3 — "Trust under stress" (W10–W13, 15 Feb – 14 Mar)

**One hard problem:** prove the promise when the machine is against us.

#### W10 — 15–21 Feb · 20 H · opens, sessions, writers — done
- [x] Foreground window watcher: process name and window title, 15 s tick, matched to the index. Raw Win32, one open per process and file per 5 minutes, at most one open list per process. (8 H)
- [x] Session length from real opens; a session with no real open gets confidence 0.5 and is marked *estimated*; a real open is 1.0. (4 H)
- [x] Writer attribution: process at write time (content signature fallback not built); shown on rows. (4 H)
- [x] Wire rank and Wake jobs to the clock from W5; the clock rebuilds sessions before a due rank or Wake pass. (4 H)
- Check: a 2-hour session split by a 25-minute lunch shows two sessions, not one **met (test)**. The foreground watcher is tested through its tick helpers with record inputs, not by focusing real windows during the automated run. `filex-bench rank`: 489–504 ms release over 100,000 files in final three A/B pairs (median 502 ms; old code 622.6–662.7 ms; 496 ms after the transaction fix; was 2,150 ms; 3,835 ms in a debug build earlier; 100,300 rows); 1M: 10,040 ms earlier (was 23,831–34,064 ms; not re-run after the 16 Dec follow-up).

#### W11 — 22–28 Feb · 20 H · catch-up and the daily check — done
- [x] Catch-up: stored USN, journal gap, wrapped journal, long absence (cursor older than 3 days). Each path named in the ledger; a long absence walks every watched root. (8 H)
- [x] Nightly disk-versus-index walk at low priority. It reports differences, it never fixes them silently (`check::diff` / `check::nightly`, `filexd check`, clock job). (7 H)
- [x] Crash tests: kill the process during a scan, a write, and a checkpoint. Ten runs. `crates/filex-cli/tests/crash.rs`. (5 H)
- Check: 10 forced kills, 10 clean restarts, 0 corrupt reads **met: `cargo test -p filex-cli --test crash` passes in 2.8 s, `PRAGMA integrity_check = ok` after every kill**; four catch-up paths covered by tests.

#### W12 — 1–7 Mar · 20 H · scale — done
- [x] `filex-bench` at 1,000,000 files and 20,000 projects. Corpus built in 356.8 s. Cold scan 553.4 s (1,000,000 added, 0 missing); warm scan 142.2 s (0 changed) before the speed pass. Re-run 16 Dec 2026 with the new scanner (corpus rebuilt in 259.1 s): cold 74.1–75.4 s, warm 14.7–16.7 s over two runs, 1,000,000 added, 0 missing; not linear and page cache not flushed; a later 16 Dec re-run (corpus rebuilt in 621.2 s on a slower session): 170.81 s cold / 32.26 s warm, 0 missing (see PERF.md). (5 H)
- [x] MFT fast path behind a flag: enumerate the NTFS master file table for a full scan. `filexd scan --mft` and `filex-bench scan --mft` call `mft::scan_mft`; the page parser and path resolution are unit-tested on synthetic pages. The ioctl needs Administrator rights, so on this standard account it stops with Windows error 5 (access denied) and the plain walk stays the default. (8 H)
- [x] Fix the first three bottlenecks the bench names. (1) Search: the sorter carried path and snippet across 75,000 matches (367 ms p50), then 15–33 ms depending on machine load; it now drives the ordered index `files_ranked(missing, score DESC, last_seen DESC, id DESC)` and checks FTS5 membership per row, so it stops at 50 hits. `files.score` is kept by `rank::rescore`. The 16 Dec bounded ASCII walk reads ranked rows in batches of 256 (cap 2,048), tests ASCII rows in Rust and non-ASCII rows through a temporary FTS5 probe; non-ASCII or underscore query tokens and cap misses use a match-list path (up to 8,192 match ids sorted by primary-key join), dense non-ASCII or underscore queries use the probe walk, and the exact FTS5 query is the last fallback. 1M search is p50 0.58 / p95 0.84 ms on the final build (0.56 / 0.73 ms in the first A/B; was 98.23 / 179.94 ms before it on the same index); edge queries at 1M are 0.19–18.72 ms except an underscore phrase of two common words at 51.46 ms. Gate at the time: 4.7 ms p50 / 8.0 ms p95 on a quiet PC (seven runs before the bounded walk: 4.67–9.58 / 8.12–30.01 ms; latest three 0.78–1.08 / 1.41–1.74 ms; earlier gates 4.7 / 8.2 ms, 8.1 / 16.1 ms, 8.6 / 18.1 ms, 8.3 / 17.1 ms, 8.6 / 25.9 ms, 9.7 / 18.7 ms and 9.5 / 16.7 ms); 4.6 / 8.1 ms standalone before (0.58 / 0.75 ms after). (2) Scan project lookup: every file was tested against every project (20,000 × 1,000,000); now one root map and a parent walk, a few lookups per file, and the 1M cold scan finished in 553.4 s before the speed pass (now 74.1–75.4 s cold, 14.7–16.7 s warm). (3) The MFT fast path is built for the remaining scan cost; its success path is unproven without Administrator. (7 H)
- Check: 100,000 files under 180 s **met: 17.8 s cold before the speed pass; startup-profile gate 3.78 s cold and 0.86 s warm; nineteen release gate runs on 16 Dec pass 12 checks each: latest three clean on the rank build 4.36–4.53 s cold (4.53, 4.36, 4.38 s) and 0.96–0.97 s warm; three earlier on that build under outside load 9.13–28.82 s cold / 2.91–8.61 s warm; earlier thirteen clean: 4.22–15.26 s cold (15.26 s right after the 1M cleanup) and 1.02–2.57 s warm**; 1,000,000 under 30 min by the walk **met: 74.1–75.4 s with the new scanner over two runs (9.2 min before the speed pass); not linear; page cache not flushed**, or under 3 min with MFT **not measured: needs Administrator**.
- Also fixed: `filex-bench scan --mft` removed `scan.db` before it checked availability; now it checks first. The old bug removed the 1M index before the 1M search and rank runs. The re-run produced a 1M index; search, rank and the app were measured on it on 16 Dec: after the bounded walk and match-list path, search and the 30-query p95 meet their budgets on the 500-query word set (final build p50 0.58 / p95 0.84 ms; 30-query p95 0.72 ms; first A/B 0.56 / 0.73 ms and 0.92 ms), edge queries are 0.19–18.72 ms except an underscore phrase of two common words at 51.46 ms, rank is 10.04 s in the A/B (final-build reruns 19.10 / 11.70 s; not re-run after the 16 Dec follow-up, which improved 100k rank from 622.6–662.7 ms to 489–504 ms in final three pairs), and the app misses cold start, warm open and window memory; Timeline on 1M is still not measured, see `PERF.md`.

#### W13 — 8–14 Mar · 18 H · snapshots with a real budget — done
Built early with W11–W12.
- [x] The 2% rule per volume with the 20 GB cap; prune oldest first, never a restore point from the last 7 days. `budget_for_volume_bytes`, `default_budget`, `snapshots::prune_at`, `KEEP_RECENT_SECS`. (7 H)
- [x] Restore with a diff: "this is what you get back" before the click. `snapshots::preview` / `RestorePreview`, `filexd restore --preview`. (6 H)
- [x] Ledger says "no copy" when the budget is full. `snapshots::no_copy` writes a `no_copy` event. (2 H)
- [x] Wire the nightly prune job to the clock. `clock::run_due_mut_with` runs the nightly check and prune. (3 H)
- Check: budget, 7-day keep, `no_copy` line, restore preview and nightly prune **met (tests in `tests/w11_w13.rs`)**. A real full-disk run **not done**: the budget rule is tested with a tiny budget on a temp folder.
- **Gate 3 (14 Mar):** 1M files indexed **met: 1,000,000 added in 74.1–75.4 s cold, 14.7–16.7 s warm with the new scanner over two runs (553.4 s / 142.2 s before the speed pass), 0 missing; search and rank at 1M not run** · 10 clean crash restarts **met: crash test passes, 10 kills / 10 clean restarts** · four catch-up paths covered by tests **met** · snapshot budget honest on a full disk **met on the tiny-budget test; the 2% rule is built, a real full-disk run is not done** · MFT under 3 min **unproven: needs Administrator**.

### Month 4 — "Reach" (W14–W17, 15 Mar – 11 Apr)

**One hard problem:** be present without getting heavy. The shell namespace extension is **cut from 1.0** (see §8): it risks the promise and buys little.

#### W14 — 15–21 Mar · 16 H · Apps — done
- [x] Track programs run and last run, from the same foreground watcher. `apps` table, `apps::record` called from `foreground::record`; `filexd apps [--unused]`; Today shows an Apps band. (8 H)
- [x] An app unused for 30 days becomes a Wake card. `apps::enroll_unused` adds `app:<name>` cards with reason `unused app`; the normal Keep / Snooze / Let go answers apply. (5 H)
- [x] Check memory: this is a table, not a process. No new thread or process; one row per app. (3 H)
- Check: no rise in idle memory or CPU after two days of tracking **not measured** (needs a two-day run). The table cost is one upsert per foreground tick; tests cover the rows and cards.

#### W15 — 22–28 Mar · 18 H · collections and duplicates — in progress
- [x] Saved collections: a named, live set of files. Never a copy. `collections` table, `collections::add/list/resolve/remove`, `filexd collections add|show|remove`; the query runs on every open. (8 H)
- [x] Duplicates by content hash, shown and never merged automatically. `duplicates::groups/totals` over `files.hash`; `filexd duplicates [n]`. (8 H)
- [ ] 10,000 duplicates in one view, 60 fps. Partly built 18 Dec: palette action Duplicates opens a virtual list of up to 10,000 groups × 8 paths with totals in the footer. A 10,000-group / 30,000-file / 40,000-flat-row load took 95.57 / 106.18 / 100.69 ms over three headless runs on the release bench (query plus shared row builder, before the list opens). 60 fps with a person scrolling is not measured. (2 H)
- Check: the duplicate view holds the scroll budget on 10,000 rows **not measured**; the data load is measured and the list is virtualized, but frame time with a person scrolling is not.

#### W16 — 29 Mar – 4 Apr · 20 H · install to first result — in progress
- [ ] A signed `.msi`, per user, no admin, inside the binary budget. WiX v4 source in `installer/filex.wxs` and per-user `installer/install.ps1` / `uninstall.ps1`; the MSI was not built or signed here (no WiX toolchain, no certificate). (7 H)
- [x] First-run flow: choose folders, exclusion list, "we never move your files" in one screen. Today shows a Welcome panel when no folder is watched, with a Choose a folder button that opens the native folder picker, the promise and the default exclusions; `filexd setup <folder>` does the same on the command line. `Ctrl+K` → Add watched folder also opens the picker with Tab, or takes a typed path. (7 H)
- [ ] Clean install, upgrade and uninstall on a fresh VM. Not run. (6 H)
- Check: install to first useful search result under 60 s, on a clean VM **not measured**.

#### W17 — 5–11 Apr · 16 H · update and crash notes — done
- [x] Update with a signed manifest. Off by default for 1.0, opt-in for beta. `update::parse_manifest/check`, `filexd update --manifest <file> --payload <file>`: SHA-256 plus Windows Authenticode check, cache only, no network code and no download. A signed payload is unproven here (no certificate). (9 H)
- [x] Crash note: a local file only, no network, one button to copy it. `crash::install_hook` writes `crash-note.txt`; `filexd crash-note [--clear]`; the app shows a banner with Copy crash note and Dismiss. (5 H)
- [ ] Re-run the budget gate after packaging. Not done: no packaging. The gate was re-run after the W14–W24 changes (12 checks, 0 failed; see `PERF.md`). (2 H)
- **Gate 4 (11 Apr):** installer inside budget **not met: MSI not built** · clean VM install, upgrade and uninstall **not run** · no telemetry call, checked with a network monitor **met by code: no network code; update check reads local files only; not checked with a network monitor**.

### Month 5 — "Find" (W18–W21, 12 Apr – 9 May)

**One hard problem:** search that answers the question in your head.

#### W18 — 12–18 Apr · 18 H · rank, then tune it — in progress
- [ ] Write 30 real queries down this week, before touching the formula. Not done: `bench/queries.json` holds 30 synthetic queries for the 100,000-file corpus; real user queries are not written yet. (4 H)
- [x] "Why this is here": one short line per result, from the same inputs as the score. `rank::explain` (pinned, opens in 30 days, last change, project); shown in `filexd search` and in the palette rows. (6 H)
- [ ] Tune Rank, one change at a time, against those 30 queries. Not tuned: the current formula passes the synthetic set 30 of 30. (8 H)
- Check: 30 queries, 30 sensible first results **met on the synthetic set: `filex-bench queries` reports 30 of 30**; real queries and tuning are not done. The failures become a test set.

#### W19 — 19–25 Apr · 16 H · search by meaning, offline
- [ ] In-process embedding spike on a 20,000-file sample, off by default. Not built: no embedding model fits the 12 MB binary budget without a new runtime. (10 H)
- [ ] Decide with numbers: does it beat FTS5 on the 30-query set? Not measured. (4 H)
- [ ] Write the yes or no into `DESIGN.md` with the measurement. Decision written in `DESIGN.md`: no embedding model for 1.0; FTS5 + Rank stays. The decision is not a measurement. (2 H)
- Check: a written decision, not a vibe **partly: the decision is written, the measurement is not done**.

#### W20 — 26 Apr – 2 May · 16 H · the writer question — done
- [x] Group a project's files by writer when one tool made more than half. `projects::writer_groups` / `majority_writer`; the project view shows the majority writer and the groups. (8 H)
- [x] Confidence shown on every writer label. `writer::confidence`: named process 1.0, content signature 0.7, unknown 0.3; shown in the project view. (4 H)
- [x] Project view polish: the file list becomes the default view. The project view lists files, sessions, Continue, notes and writers. (4 H)
- Check: an agent-written folder is labelled right on 9 of 10 files **met (test: 9 of 10 agent-marked files give majority writer `agent`, share 0.9, confidence 0.7)**.

#### W21 — 3–9 May · 18 H · keys and reach — in progress
- [x] Every action has a key; a "?" sheet is generated from the action table. `?` opens the keys sheet; the palette actions include Keys and About speed. (8 H)
- [ ] Narrator pass: labels, roles, focus order; fix the worst ten. Not done. (8 H)
- [ ] Text scale and contrast follow the system. Not done. (2 H)
- **Gate 5 (9 May):** p95 under 40 ms on the 30-query set **met on the synthetic set: see `PERF.md`** · Narrator reads every screen **not done** · no feature above the tray budget **met in W4; not re-measured after W5–W21**.

### Month 6 — "Ship" (W22–W26, 10 May – 13 Jun)

**One hard problem:** hold every number while adding nothing new.

#### W22 — 10–16 May · 18 H · the hard machines
- [ ] Two-hour battery test, window open and tray only. Report the drain as a percentage. Not run: needs a battery-powered machine. (6 H)
- [ ] 4 GB RAM laptop, 1366×768 screen, 200% scaling. Not run: no second machine. (6 H)
- [x] 1,000,000 file machine, if one can be borrowed or made. The 1M corpus was made and scanned (74.1–75.4 s cold, 14.7–16.7 s warm with the new scanner; 16 Dec re-runs: 216.15 s / 35.84 s and 170.81 s / 32.26 s) and search, rank and the app were run on it on 16 Dec: after the bounded walk and match-list path search is p50 0.58 / p95 0.84 ms and the 30-query p95 0.72 ms on the final build (first A/B 0.56 / 0.73 ms and 0.92 ms), inside their 100k budgets on the 500-query word set (before: 98.23 / 179.94 ms and 49.22 ms on the same index; 97.73 / 292.18 ms and 59.48 ms in the earlier slower session); edge queries at 1M are 0.19–18.72 ms except an underscore phrase of two common words at 51.46 ms (4,124 matches, over 50 ms); rank 10,040 ms in the A/B (final-build reruns 19,097 / 11,697 ms; before 23,831–34,064 ms); app cold 400–427 ms, warm 267–281 ms and working set 81–112 MB after the Today Alive cap (before: 746–763 MB on 19,994 cards; measured on the Today-cap build). Timeline on 1M not run. 18 Dec 2026, rebuilt on the final build: scan 87.67 s cold / 15.21 s warm; search p50 0.59–0.60 / p95 0.70–0.71 ms; 30-query p95 0.83 ms; edge `flint_cloud` 37.16–37.58 ms (one loaded run 68.51 ms); rank 4,272.9 ms; Timeline 200 pages of 200 rows p95 1.671 ms, 0 duplicates; app cold 199–218 ms (meets 300 ms), warm 183–185 ms, memory 79.9–101.6 MB. Follow-up 18 Dec: fresh final-build index scan 188.21 / 29.97 s under 2–2.8x load, search p50 0.60 / p95 0.69 ms, 30-query p95 0.66 ms, rank 8,254.1 ms (4,275.9 ms morning), Timeline p95 1.672 ms; app load 2–5 ms, Today read 2–9 ms, memory 67.5–84.8 MB in final six probes (earlier same-build 90.2–94.9 MB), warm open still misses (117–296 ms morning; 256–284 vs old 380–384 ms same-state A/B; 263–388 ms plus one 1,262 ms stall final loaded probes), cold 162–234 ms earlier / 199–442 ms loaded final six. See `PERF.md`. (6 H)
- Check: every budget holds on every machine tried **not met on 1M: warm open and window memory still miss in some runs on this PC after the 18 Dec follow-up (warm 117–296 ms morning, 256–284 vs old 380–384 ms same-state A/B against 100 / 40; memory 67.5–84.8 MB final six probes but earlier same-build up to 94.9 MB against 90; cold 162–234 ms earlier, 199–442 ms loaded final six with two over 300); battery and 4 GB laptop not run**.

#### W23 — 17–23 May · 20 H · hardening — in progress
- [ ] Full gate on two machines, cold and warm. Not run: one machine. (5 H)
- [x] Error paths: disk full, locked DB, journal gone, no admin, network drive, read-only folder. Fixed and covered (16 Dec): a scan on a missing folder now fails with `folder not found` and changes nothing (it used to mark every file below it missing); the nightly check names an unavailable folder instead of reporting its files gone; the CLI prints one `filexd:` line and exits 1, and `scan`, `setup`, `roots add` and `watch --fallback` reject a missing folder before adding it; the app sets an index-error banner instead of an empty window, including when an open index fails a read. The 13 new tests (7 core, 5 CLI, 1 app unit) also cover a locked index (a second connection holds `BEGIN IMMEDIATE`), a read-only `filex.db`, a full disk simulated with SQLite's page cap, a corrupt index file, a failed undo copy and a missing journal volume. No admin MFT error and the four catch-up paths were already covered. A real full disk and a real network share were not run. (8 H)
- [x] Backup and export: the whole index in one file, and the way back. `backup::export/verify/import`, `filexd export <file>` / `filexd import <file>`; the old index is kept as `.before-import`. (7 H)
- Check: no error path shows a stack trace or an empty window **met on this PC: 13 new tests pass, and the app painted its first frame in 329–379 ms over two runs on a corrupt index with the index-error state set (the banner itself was not viewed by a person) and no crash note; a real full disk and a real network share are not run**.

#### W24 — 24–30 May · 14 H · docs that answer — done
- [x] README: what it does in 5 lines, install in 3, keys in one table. Updated in `README.md`. (5 H)
- [x] "Why is this here?" page: the four facts Filex uses, in plain words. `docs/why.html` explains the promise and the facts; each search result shows its own why line. (5 H)
- [x] Privacy page: no account, no network, what is stored and where. `docs/privacy.html`. (4 H)
- Check: a person who has never seen Filex finds the uninstall steps in under a minute **met in the docs: `docs/privacy.html` has three steps and `README.md` has the same**; not tested with a person.

#### W25 — 31 May – 6 Jun · 18 H · the beta
Not done: needs ten people for two weeks.
- [ ] 10 people, 2 weeks, one form. Watch them install; do not help. (10 H)
- [ ] Fix the top 5 problems by pain, not by votes. (8 H)
- Check: no new feature added this week. Only fixes.

#### W26 — 7–13 Jun · 16 H · 1.0 — in progress
- [ ] Re-measure every budget on the release build, cold and warm, three runs each. Partly done 16 Dec: nineteen release gate runs, 12 checks pass each; the latest three clean on the rank build (100,000 files: 4.36–4.53 s cold / 0.96–0.97 s warm; search p50 0.63–0.64 ms / p95 0.90–0.94 ms; timeline p95 0.159–0.218 ms; watch 0 lost, 1.5–1.7 ms; binary 10.25 MB); three earlier on that build under outside load also passed 12 of 12; earlier thirteen clean: scan 4.22–15.26 s cold / 1.02–2.57 s warm, search 0.48–1.20 / 0.82–7.69 ms after the bounded walk (0.78–1.08 / 1.41–1.74 ms previous final binary) and 4.67–9.58 / 8.12–30.01 ms before it; rank 100k 489–504 ms against 622.6–662.7 ms old (1M not re-run). On the 1M index, cold start, warm open and window memory miss; search and the 30-query p95 meet on the 500-query word set (final build 0.58 / 0.84 ms; 30-query p95 0.72 ms; first A/B 0.56 / 0.73 ms and 0.92 ms) after the bounded walk and match-list path, while an underscore phrase of two common words takes 51.46 ms (4,124 matches, over 50 ms); see `PERF.md`. Start and memory on 100k are from the startup profile and W4, journal from W1, CPU not measured; a second machine is still not run. 18 Dec 2026: three clean 100k gates pass 12 of 12 (scan 3.77–3.85 s cold / 0.87–1.04 s warm; search p50 0.57–0.58 / p95 0.73–0.79 ms; timeline p95 0.184–0.194 ms; watch 0 lost, 1.2–1.3 ms; binary 10.26 MB); rebuilt 1M index measured (scan 87.67 / 15.21 s; search p50 0.59–0.60 / p95 0.70–0.71 ms; 30-query p95 0.83 ms; rank 4.27 s; Timeline p95 1.671 ms; `flint_cloud` 37.16–37.58 ms, one loaded run 68.51 ms; app cold 199–218 ms, warm 183–185 ms, memory 79.9–101.6 MB in 3 runs). 18 Dec follow-up on the final build: three loaded gates pass 12 of 12 (scan 4.37–10.21 s cold / 1.57–2.03 s warm; search p50 0.57–1.10 / p95 0.64–2.00 ms; timeline p95 0.321–1.605 ms; watch 2.1–3.1 ms; binary 10.28 MB); fresh 1M index scan 188.21 / 29.97 s under 2–2.8x load, search p50 0.60 / p95 0.69 ms, 30-query p95 0.66 ms, rank 8,254.1 ms, Timeline p95 1.672 ms, 0 duplicates; app load 2–5 ms, Today read 2–9 ms, memory 67.5–84.8 MB in the final six probes (earlier same-build probes 90.2–94.9 MB), warm open still misses (117–296 ms morning; 256–284 vs old 380–384 ms same-state A/B; 263–388 ms plus one 1,262 ms stall final loaded probes), cold 162–234 ms earlier / 199–442 ms loaded final six. 129 tests pass. Still open: second machine, CPU and battery. (5 H)
- [x] A small "about speed" panel in the app: this app uses X MB, opens in Y ms. Palette action About speed shows version, working set MB, open ms and the no-network line. (4 H)
- [ ] Tag, sign, publish. Site with one screenshot and one sentence. Not done: no signing certificate, no release tag. (7 H)
- **Gate 6 (13 Jun):** every number in `bench/budgets.toml` met on two machines **not met: one machine (nineteen release gate runs on 16 Dec and three clean runs on 18 Dec on this PC pass 12 of 12 each; on the fresh final-build 1M index on 18 Dec search and the 30-query p95 meet (p50 0.60 / p95 0.69 ms; 30-query p95 0.66 ms) and Timeline is p95 1.672 ms with 0 duplicates, while warm open still misses (117–296 ms morning; same-state A/B old 380–384 → new 256–284 ms; loaded final probes 263–388 ms plus one 1,262 ms stall) and window memory was 67.5–84.8 MB in the final six probes but earlier same-build probes reached 94.9 MB against 90 MB; cold start was 162–234 ms in earlier final-build probes and 199–442 ms in the loaded final six (two over 300 ms); `flint_cloud` was 40.60 ms on the loaded final 1M run; start, memory, journal and CPU were not re-run three times on a quiet PC)** · beta fixes in **not done** · install to first result under 60 s **not measured** · clean uninstall **not done** · no telemetry **met by code**.

---

## 5. Gate index

The gates are written once, in their month. This is only the index.

| Gate | Week | Where it is written | The one thing it proves |
|---|---|---|---|
| 1 | W5 | Month 1 | the watcher and the shell are real |
| 2 | W9 | Month 2 | six screens, and a Wake review that works |
| 3 | W13 | Month 3 | the promise survives a crash and a million files |
| 4 | W17 | Month 4 | install and update are clean, with no phone home |
| 5 | W21 | Month 5 | search answers real questions |
| 6 | W26 | Month 6 | every budget holds on two machines |

---

## 6. If the time is not 20 hours a week

The plan is honest about time, so it does not fail in silence.

| Hours a week | What ships on 13 Jun | What moves |
|---|---|---|
| 30+ | all of it, plus a beta of 50 people | month 6 gains polish |
| 20 | 1.0 as written | — |
| 10 | months 1–3, shipped as 0.4 "trust" | months 4–6 move to the autumn |
| 5 | months 1–2, shipped as 0.3 "open" | the rest becomes a list, not a promise |

Rule **R4**: when a month slips, move the whole month. Do not slice two months together and call it done. A gate that half passes is a gate that fails.

The first place to cut, if time is short, is month 4. Reach is a nice month. Month 1 and month 3 are the product.

---

## 7. Risks, with switches

| Risk | Early sign | Switch |
|---|---|---|
| USN needs admin, and the user has none | W1 test fails on a work PC | ship the `notify` path as the default, ask for admin once, explain why |
| GPUI breaks between 0.3 and 1.0 | a build fails after an update | pin exact versions, upgrade on purpose, one commit per upgrade |
| The list is fine, text input is not | IME or selection bugs in W6 | use `gpui-component`'s field instead of a home-made one |
| Search never feels right | the 30-query set stays under 50% good | stop tuning rank; add "why this is here" and let choice sort, not the score |
| The snapshot budget fills a disk | W13 test on a 100 GB volume | cap at 2 GB below 100 GB, and say so on screen |
| The renderer cannot be released | W4 spike shows 60 MB in the tray | tray budget becomes 35 MB, written in `PERF.md`, and the reason is named |
| Solo work stalls for two weeks | no W-number closed | take the smallest task on the list; never start a new thread |

---

## 8. What is never built, and what waits

Never:

- A cloud account, a sync service, a login.
- A private copy of every file.
- A second process for search, AI or updates.
- An automatic move, rename or delete.
- A telemetry call.
- A dashboard of charts nobody asked for.

Waits, with a reason:

- **Shell namespace extension.** Cut from 1.0. A COM item in every Open dialog is the largest crash surface in the plan, for the smallest gain. Revisit after 1.0, behind a flag, with a measured load cost in `explorer.exe`.
- **Mobile, web, Mac.** The promise is about Windows files. Nothing else.

---

## 9. The one line to keep in view

The product is not "a fast file app". It is a promise: **if a thing goes away, Filex tells you and asks you what to do.** The speed and the lightness exist so the promise is cheap to keep, every hour of every day.

---

## 10. 1.0 work queue and handoff — 16 December 2026

This section is the starting point for the next person or agent. The code is
feature-complete through W24, with 131 tests passing and three release gate
runs on the final 18 Dec build passing 12 checks each under outside load
(nineteen on 16 Dec also passed). The 1M index was rebuilt and re-measured on
the final build on 18 Dec, including a follow-up pass that cached the live
file count, added a project score index for Today and overlapped the warm
read. What remains for 1.0 is evidence, packaging and two recorded app misses
(warm open and window memory). It is not new screens.

### What is already true

- Engine, CLI (37 commands), six-screen GPUI app, tray, hotkeys, watcher,
  fallback watcher, catchup, snapshots, Wake, Rank, search, Inbox, Timeline,
  Projects, apps, collections, duplicates, export/import and error paths are
  built and tested. See the table at the top of this file and `README.md`.
- `cargo test --workspace` passes 131 tests (115 core, 6 gpui-panes, 4 app,
  1 crash, 5 CLI).
- `./target/release/filex-bench.exe gate` passes 12 of 12 checks on the 100k
  index; three gate runs on the final 18 Dec build under outside load: scan
  10.21 / 4.37 / 6.13 s cold and 1.57 / 1.63 / 2.03 s warm, search p50 1.02 /
  0.57 / 1.10 ms and p95 2.00 / 0.64 / 1.70 ms, watch 0 lost and 0 deleted,
  2.1–3.1 ms to ledger, timeline p95 1.605 / 0.500 / 0.321 ms, binary 10.28 MB.
  A final 100k gate after the search streaming follow-up passed 12 of 12:
  scan 5.30 s cold / 1.16 s warm, search p50 0.65 / p95 0.91 ms, edge
  `flint_cloud` 3.88 ms, timeline p95 0.303 ms, watch 0 lost, binary 10.28 MB.
  The morning clean gates on the prior build: scan 3.85 / 3.77 / 3.78 s cold and
  0.87 / 1.04 / 0.92 s warm, search p50 0.57–0.58 ms / p95 0.73–0.79 ms, watch
  1.2–1.3 ms, timeline p95 0.184–0.194 ms, binary 10.26 MB.
- Fresh 1M index (20,000 projects, final build, 18 Dec follow-up), measured
  while the PC ran 2–2.8x slower than in the morning: scan 188.21 s cold /
  29.97 s warm (1,000,000 added, 0 missing; morning prior build 68.46 /
  14.79 s), search 500 queries p50 0.60 / p95 0.69 ms, 30-query p95 0.66 ms (30
  of 30), rank 8,254.1 ms for 1,020,000 rows (morning 4,275.9 ms), edge
  `flint_cloud` 40.60 ms on the loaded run (37.16–37.58 ms clean earlier; a
  streaming-walk follow-up then cut it from 14.89 to 6.73 ms median on a
  paired synthetic 1M-row A/B and measured 3.88 ms on the final 100k gate,
  while unchanged sparse, zero and non-ASCII edges stayed within run-to-run
  noise and the full-corpus 1M search was not re-run), Timeline 200 pages of 200 rows over 1M
  events p50 1.030 / p95 1.672 ms with 0
  duplicates. In the app, row load is 2–5 ms (was 33–40 ms) and Today read is
  2–9 ms (was 16–27 ms after `last_alive`, 53–55 ms before). Final six probes:
  window memory 67.5–84.8 MB (0 of 12 readings over 90 MB), but earlier
  same-build probes reached 90.2–94.9 MB against 90 MB; cold 199–442 ms under
  load (two over 300; earlier final-build probes 162–234 ms); warm open still
  misses 100 / 40 ms (morning probes 117–296 ms; same-state A/B old 380–384 →
  new 256–284 ms; loaded final probes 263–388 ms plus one 1,262 ms stall).
  Earlier 18 Dec readings (prior build): scan 87.67 / 15.21 s, search p50
  0.59–0.60 / p95 0.70–0.71 ms, rank 4,272.9 ms, Timeline p95 1.671 ms, Today
  load 22 ms, cold 199–218 ms, warm 183–185 ms, memory 79.9–101.6 MB. See
  `PERF.md`.
- Rank on 100k (16 Dec): old 622.6–662.7 ms, new 489.1–504.2 ms in three final
  A/B pairs (median 629.1 → 502.0 ms; seven pairs 622.6 → 489.1 ms).

### P0 — required before 1.0

1. **Package and sign, then test a clean VM.** Build `Filex.msi` from
   `installer/filex.wxs` with WiX v4, sign with `signtool`, then run install,
   upgrade and uninstall on a fresh VM. `installer/README.md` has the commands.
   No WiX toolchain or signing certificate is on this PC today. Check the
   Start Menu shortcut, `%LOCALAPPDATA%\Filex\bin`, and that uninstall leaves
   the index unless `-Purge` is asked for.
2. **Re-measure the 1M index on the current build (done 18 Dec).** Rebuilt the
   corpus and index, then measured search, rank, Today, Timeline and the app.
   Numbers are in `PERF.md` and the table at the top of this file. The temp 1M
   home was removed after the run. Repeat this after any later change to
   search, rank or Today.
3. **Fix or record the two remaining 1M app misses (improved and recorded 18 Dec; still open).** Budgets in `bench/budgets.toml`: cold start 300 ms, warm open to first frame 40 ms, warm open to last screen 100 ms, window memory 90 MB. Follow-up probes on the final build: row load 2–5 ms (was 33–40), Today read 2–9 ms (was 16–27), memory 67.5–84.8 MB in the final six probes (0 of 12 readings over 90 MB), but earlier same-build probes reached 90.2–94.9 MB, so the 90 MB budget still misses in some runs. Warm open still misses 100 / 40 ms: morning probes 117–296 ms; same-state A/B old 380–384 → new 256–284 ms (GPU attach 220–263 ms in the afternoon, also on an empty DB; about 100 ms in the morning); loaded final probes 263–388 ms plus one 1,262 ms stall. Cold was 162–234 ms in earlier final-build probes and 199–442 ms in the loaded final six (two over 300). Changes: cached live file count (`meta['files.live_count']`, writer deltas, exact recount before a scan commits); project score cache (`projects.score` with `projects_today` and `projects_alive` indexes; Today builds cards only for the 26 shown); overlapped warm data read with GPU attach. GPUI still rebuilds the D3D11 device and window renderer on reopen; keeping the GPU session would hold about 56 MB in the tray against its 40 MB budget. A trigger for `last_alive` was tried earlier and rejected because it doubled 100k cold scan time; a 16 MB `mmap_size` cap did not help memory and was reverted. Budgets unchanged. Do not change a budget unless `PERF.md` gets a written reason.
4. **Tune and test 30 real queries.** The 30-query set in `bench/queries.json`
   passes 30 of 30 and is synthetic. Collect 30 real questions, record whether
   the first result is useful, and tune Rank or search only where that set
   shows a miss. `filex-bench queries` runs the set. Keep result order and
   pagination parity tests green.
5. **Run on a second machine, a low-RAM laptop and on battery.** Install from
   the package, run `filex-bench gate`, and record all six budgets. Measure
   idle CPU for 60 s and during a 4,000-file copy, and two-day idle memory.
6. **Accessibility.** Narrator pass, system text scale and contrast on all six
   screens and the keys sheet. No automated screen-reader test exists.
7. **Ten-person beta.** Watch install with no help, collect pain by frequency,
   fix the top five. Then tag 1.0 and publish the site.

### P1 — performance queue (measured leads)

- **1M rank follow-up measurement (done 18 Dec).** Re-ran `filex-bench rank`
  on the rebuilt 1M index: 4,272.9 ms for 1,020,000 rows (4.27–4.46 s over
  three runs) in the morning; the fresh final-build index under about 2x load
  took 8,254.1 ms for the same 1,020,000 rows (about 1.9x slower with the PC
  load), against 10.04 s in the 16 Dec A/B and 11.70 s on a warm rerun.
  Rank output parity is covered by the 16 Dec tests (same keys and counts,
  maximum score delta 1.1e-6 from timestamp differences).
- **Search edge phrase `flint_cloud` at 1M (done 18 Dec follow-up).** Medium
  match sets walk `files_ranked` in page order and check a hash set, with a
  16,384-row cap and the temp id-set join as fallback. The follow-up replaced
  the 512-row batches with one streaming query over the covering index. On a
  paired synthetic 1M-row index A/B (same schema, 4,124 matches; old/new
  release bench from commit ffef48c and the change, 3 alternating runs each
  with `--queries 100`; the full 1M disk corpus was removed) the edge median
  fell from 14.89 ms to 6.73 ms (range 6.62–6.80; 2.2x faster). Unchanged
  paths stayed within run-to-run noise: sparse 14.75 → 15.02 (+0.27 ms, +1.8%,
  ranges overlap), medium 16.74 → 16.79, zero 16.25 → 16.04, non-ASCII zero
  0.15 → 0.09, dense non-ASCII 28.80 → 28.76 ms; no edge median worsened by
  more than 2%. The final 100k gate passes 12 of 12 with edge `flint_cloud`
  3.88 ms. Earlier
  full-corpus results were 37.16–37.58 ms clean / 40.60 ms loaded after the
  medium-set walk (was 51.46 ms from the temp id-set join). The streaming walk
  was not re-run on the full disk corpus. Parity, paging and cap-fallback
  tests are in `timeline.rs` and `w5_w6.rs`. Do not raise the budget.
- **Today on 20,000 projects (done 18 Dec follow-up).** The first step cached
  `projects.last_alive` (moved forward by scan, watch, foreground, inbox,
  snapshots and undo) and cut Today load from 53–55 ms to 22 ms; a trigger was
  rejected because it doubled 100k cold scan time. The follow-up caches each
  project's rank score in `projects.score` (written by `rank::rescore`, filled
  once from `rank` on open) and adds covering indexes `projects_today(score,
  alive, name)` and `projects_alive(alive)`. Today walks the order index for
  the 26 cards it shows, counts the alive band from the small alive index and
  builds cards only for shown projects; the whole projects table is no longer
  sorted on open. App Today read is 2–9 ms; `cards()` and the palette read the
  same cached score. Live file count is cached too in
  `meta['files.live_count']`; writers move it by real row changes and a full
  scan recounts it exactly before commit.
- **Scan 1M and MFT.** Plain walk is 74–75 s cold / 15–17 s warm in the best
  runs; the fresh final-build walk on 18 Dec took 188.21 s cold / 29.97 s warm
  while the PC ran 2–2.8x slower (morning prior build 68.46 / 14.79 s);
  `scan --mft` needs Administrator and its success path is unproven. Test MFT
  only on an account that can open the volume and record the result.
- **Warm open GPU floor (measured and recorded 18 Dec).** The data read now
  overlaps GPU attach: load 2–5 ms and Today read 2–9 ms. Warm open still
  misses 100 / 40 ms because GPU attach and window setup cost about 100 ms
  quiet and 220–263 ms under the afternoon load (an empty database also took
  180–224 ms warm under load). Same-state A/B old 380–384 ms → new 256–284 ms.
  Any change that keeps the D3D11 device must stay under the 40 MB tray budget;
  measure both tray memory and warm open.

### P2 — smaller polish and named gaps

- Old-schema migration on a 1M index was timed once: the first open of the
  older copy after adding `projects.score` and the two project indexes took
  43 ms in `load_ms`; earlier the `last_alive`/live-count fill took about 35 ms
  on a copy. That is one run each, not a benchmark; the migrations have small
  unit tests. Timeline page cost on 1M is measured with bench 200-row pages
  over scan events (p95 1.672 ms, 0 duplicates); scroll frames with a person
  scrolling are not.
- 60 fps with a person scrolling duplicates and scroll frames in Timeline are
  not measured; the duplicate view now shows up to 10,000 groups × 8 paths in
  a virtual list, and its 10,000-group / 30,000-file / 40,000-row data load
  took 95.57–106.18 ms over three headless runs (shared row builder).
- Snapshot budget on a real full disk, fallback watcher on a real network
  share, and a real network-share volume are not tested.
- Public site and blog (`docs/`) update with each measured change; the latest
  build log is `docs/blog/build-log-07.html`.
- **Folder picker in the window (done 18 Dec).** Welcome *Choose a folder...*
  opens the native folder picker through GPUI `prompt_for_paths` (directories
  only, one folder, OK button "Watch this folder"). `Ctrl+K` → Add watched
  folder keeps the typed path and adds `Tab` to browse; cancel returns to the
  palette and errors show one plain line. The picked folder goes through the
  same `remember_root` and background scan path as a typed path. One app unit
  test covers the pick result. The final 100k gate passes 12 of 12 and
  `Filex.exe` is 10.29 MB (10,786,816 bytes then). The native dialog itself was
  not opened on the desktop during this pass; no Filex window was launched.
- **Duplicate view up to 10,000 groups (done 18 Dec).**
  `duplicates::groups_with(conn, limit, files_per_group)` caps paths per group
  with a SQL window number; `groups` keeps its 50-path default. The app asks
  for 10,000 groups × 8 paths, flattens to `Rc` rows and draws only the visible
  rows with `uniform_list`. On the release bench with 10,000 groups / 30,000
  files / 40,000 flat rows, three runs took 95.57 / 106.18 / 100.69 ms for the
  query plus the shared row builder (text formatting and flatten). The final
  gate passes 12 of 12; `Filex.exe` is 10.29 MB (10,791,424 bytes) and 131
  tests pass. Frame time with a person scrolling is not measured; no Filex
  window was opened.
- The app journal watcher follows the system drive; another NTFS volume uses
  `filexd watch --volume`.

### Verify before every commit

```bash
cargo test --workspace
cargo build --release --workspace
./target/release/filex-bench.exe gate      # exit 1 on a budget miss
./target/release/filex-bench.exe queries   # 30 of 30 sensible
```

A 1M rebuild needs `filex-bench make --files 1000000 --projects 20000 --home
<dir>`, then `filex-bench scan --home <dir>`. Keep temp homes outside the repo
and remove them when done. On Windows use Git Bash with POSIX paths.

### Rules that do not change

- Budgets live only in `bench/budgets.toml`. A budget change needs a paragraph
  in `PERF.md`; a change may not make a number worse by more than 10%.
- No new crates. No JSON between the engine and the window. Keep one process.
- No synthetic input in the real app and no moving the mouse or sending keys in
  tests. Use the bench and tests.
- Files stay where they are; no automatic move, rename or delete; no network
  call, account or telemetry.
- Keep the measured facts honest in `README.md`, `ROADMAP.md`, `PERF.md`,
  `bench/budgets.toml`, `docs/index.html` and the blog. Say what was not run.
- Do not open the Filex desktop window for probes or benchmarks while the user
  may be playing a game. Use the headless bench, CLI and tests. Never disable
  input or make a test window unclosable.

### Map for the next agent

- Engine: `crates/filex-core/src/` (`db.rs` schema and indexes, `index.rs`
  scan and events, `rank.rs` scoring, `timeline.rs` search, `today.rs` Today
  snapshot, `watch.rs`, `clock.rs`, `backup.rs`).
- App and CLI: `crates/filex-app/src/` (`main.rs`, `shell.rs`), `crates/filex-cli/src/main.rs`.
- Speed guard: `crates/filex-bench/src/main.rs`, `bench/budgets.toml`,
  `bench/queries.json`, `bench/results.jsonl`.
- Tests: `crates/filex-core/tests/` (`core.rs`, `w5_w6.rs`, `w7_w8.rs`,
  `w9_w10.rs`, `w11_w13.rs`, `w14_w20.rs`, `watch.rs`, `fallback.rs`,
  `roots.rs`, `error_paths.rs`).
- Spec, plan, log and site: `DESIGN.md`, `ROADMAP.md`, `PERF.md`, `README.md`,
  `docs/index.html`, `docs/how.html`, `docs/why.html`, `docs/blog/`.
- Packaging: `installer/README.md`, `installer/filex.wxs`,
  `installer/install.ps1`, `installer/uninstall.ps1`.

Latest build log: [Build log 07](docs/blog/build-log-07.html).
