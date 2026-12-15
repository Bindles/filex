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

| Part | State on 14 Dec 2026 |
|---|---|
| Schema, file identity, scan, projects, sessions, rank, wake, snapshots, inbox, timeline, ledger | built |
| CLI `filexd` | built: scan, rescan, journal, catchup, watch, roots, exclude, projects, timeline, resume, search, note, notes, wake, answer, rank, pause, points, undo, log, snapshots, restore, stats, where |
| GPUI window | built: reads the index, draws a virtualised Timeline, 199 ms cold start |
| Tests | 48, all pass |
| Live watcher | built: `filexd watch`, journal into rows and ledger |
| Open events and real session length | missing |
| Tray, global hotkey, single instance | built: named mutex, tray icon (Open and Quit), Ctrl+Shift+Space; Pause and Resume wait for W5 |
| Pause and Resume as a state | missing |
| Watch roots and exclusions | built: `filexd roots`, `filexd exclude`; scan and watch honor them; the window lists the roots, with no picker yet |
| Fallback watcher | built: `ReadDirectoryChangesW`, `filexd watch --fallback <folder>`; the app starts it for roots without a journal |
| Six screens | 1 of 6 (Today, read only, no Wake) |
| Undo in the UI | missing (engine undo for move only) |
| Catch-up after downtime | built: the stored cursor, a wrapped or recreated journal, and a backward cursor; W11 adds the nightly check |
| Scheduler for hourly and nightly jobs | missing |
| Speed guard | built: `filex-bench make`, `scan`, `search`, `watch`, `gate` |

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

Built: `make`, `scan`, `search` and `gate` in W1; `watch` in W2. The rest arrive with their weeks: timeline in W7, rank in W10.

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

#### W3 — 28 Dec – 3 Jan · 18 H · roots, gaps, fallback — in progress
- [x] Watch roots and an exclusion list, stored in `meta`: `filexd roots add|remove`, `filexd exclude add|remove`; scan and watch honor them. The window lists the roots; the in-app picker waits for the text field in W6. (5 H)
- [x] Fallback watcher with the same record shape: `ReadDirectoryChangesW`, no new crate, `filexd watch --fallback <folder>`. The app starts it for each root whose volume has no readable journal. (4 H)
- [x] Journal gap and overflow: mark the branch dirty, queue a targeted rescan. `filexd rescan [folder]` walks queued branches only; a gap queues the roots, a fallback overflow queues its folder. (5 H)
- [x] Tests: roots and exclusions (4), fallback records, live watch and app-path follow (3), live watch exclusions and folder delete (15 watch tests). No network-share test yet; a local folder stands in. (4 H)
- Check: a local folder through the fallback produces ledger lines. **Met: create, write, rename and delete, with the journal cursor untouched.** The three remaining items are built: app fallback start, targeted rescan, live-path exclusion and folder-delete tests. A real network share is untested; a local folder stands in.

#### W4 — 4–10 Jan · 20 H · the shell — in progress
- [ ] Tray icon: Open, Pause, Resume, Quit. Raw Win32 `Shell_NotifyIconW` on a hidden shell window; Open and Quit work; Pause and Resume stay grayed placeholders until W5 owns their behavior. (5 H)
- [x] Global hotkey: Ctrl+Shift+Space via `RegisterHotKey` on the shell window. Tray, hotkey and second-instance callbacks run on GPUI's main thread with no `run_embedded` (it blocks on Windows) and no new crate. (5 H)
- [x] Single instance with a named mutex: a second launch opens the first window, then exits. (2 H)
- [x] **Spike:** the renderer is released when the last window closes by calling `App::request_windowing(Headless)`. Tray settles at about 35 MB working set / 14 MB private (56.5 MB if the GPU session stays alive). Result and budget change are in `PERF.md`; tray budget raised 35 → 40 MB. (4 H)
- [ ] Start the `gpui-hotkey` crate. Deferred: the shell window already gives the hotkey its main-thread hop without a crate. (4 H)
- Check: tray memory inside the budget **met** (about 35 MB working set settled; 40 MB budget). Hotkey shows the window in under 100 ms **not met**: tray reopen measures 118 to 155 ms across probes after the GPU session is rebuilt (96 ms attach + 29 ms window), and a direct `D3D11CreateDevice` call alone takes 94 to 102 ms. Keeping the session makes reopen 30 ms, at 56.5 MB tray. Recorded in `PERF.md`.

#### W5 — 11–17 Jan · 18 H · Pause, Resume, Undo, the clock
- [ ] Pause writes a resume point: project, open files, one line of intent. Resume restores that screen. (4 H)
- [ ] Undo a delete: Recycle Bin first, `no copy` mark when that fails. (4 H)
- [ ] Undo a rename or a move from the ledger, matched by `fid`. (4 H)
- [ ] **The clock:** one background thread owns every periodic job. Rank hourly, Wake weekly; the nightly check and prune are stubs until W11 and W13. (4 H)
- [x] `filex-bench` skeleton: `make`, `scan`, `search`, `gate`, and `bench/budgets.toml`. Built early, in W1: the first 100,000 file scan found a real bug. (2 H)
- **Gate 1 (17 Jan):** tray inside budget · hotkey under 100 ms · 0 lost events in a 3k copy · undo of a delete works from the CLI · roots choosable · `cargo test` green.

### Month 2 — "Six screens" (W6–W9, 18 Jan – 14 Feb)

**One hard problem:** six screens that each answer one question, and a Wake review that makes Filex more than an index.

Each screen ships with its own focus ring, empty state, and reduced-motion respect. There is no separate "make it pretty" week.

#### W6 — 18–24 Jan · 20 H · Search, palette, Undo key
- [ ] Ctrl+K palette: one input, grouped results (files, projects, notes, actions). (7 H)
- [ ] FTS5 search with prefix and a recency tiebreak; keyset pages of 50. (6 H)
- [ ] Result row: path, project dot, last seen, a snippet with the match marked. (3 H)
- [ ] The Undo control and Ctrl+Z, for every ledger line, not just moves. (4 H)
- Check: 100,000 files, p95 under 50 ms, no dropped frames while typing.

#### W7 — 25–31 Jan · 18 H · Timeline
- [ ] Timeline: days as sections, sessions as blocks, events as lines, virtualised at 100,000 events. (10 H)
- [ ] `gpui-panes` crate: resizable panels, width remembered, 120 ms motion. (6 H)
- [ ] Scroll frame counter, wired to the budget. (2 H)
- Check: 100,000 events scroll at 60 fps; panel width survives a restart.

#### W8 — 1–7 Feb · 18 H · Project and Inbox
- [ ] Project screen: files, sessions, last alive, Continue with the last 3 files. (9 H)
- [ ] Inbox: Ctrl+Shift+Space writes one line, saves it to a monthly note, indexes it at once. (6 H)
- [ ] Both screens: empty states and the "watcher is off" banner. (3 H)
- Check: every screen is two keys from every other screen.

#### W9 — 8–14 Feb · 20 H · Today, Wake, Rescue
- [ ] Today: three bands (Continue, Alive, Changed today) plus a strip of the next Wake cards. (6 H)
- [ ] **Wake review, the whole rule:** five cards a week, Keep / Snooze / Let go, three snoozes then automatic Let go, and a history of past decisions. This is the feature the product is named for in `DESIGN.md` §3. (10 H)
- [ ] Rescue: missing files, "no copy" marks, and the default answer for the five cards. (4 H)
- **Gate 2 (14 Feb):** six screens · a card survives Keep, Snooze and Let go, and the third snooze lets go by itself · 60 fps at 100,000 events · p95 search under 50 ms · window inside its budget.

### Month 3 — "Trust under stress" (W10–W13, 15 Feb – 14 Mar)

**One hard problem:** prove the promise when the machine is against us.

#### W10 — 15–21 Feb · 20 H · opens, sessions, writers
- [ ] Foreground window watcher: process name and window title, 15 s tick, matched to the index. (8 H)
- [ ] Session length from real opens. Estimated values are marked as estimated. (4 H)
- [ ] Writer attribution: process at write time, content signature as a fallback. (4 H)
- [ ] Wire rank and Wake jobs to the clock from W5; they now run on real data. (4 H)
- Check: a 2-hour session split by a 25-minute lunch shows two sessions, not one.

#### W11 — 22–28 Feb · 20 H · catch-up and the daily check
- [ ] Catch-up: stored USN, journal gap, wrapped journal, long absence. Each path named in the ledger. (8 H)
- [ ] Nightly disk-versus-index walk at low priority. It reports differences, it never fixes them silently. (7 H)
- [ ] Crash tests: kill the process during a scan, a write, and a checkpoint. Ten runs. (5 H)
- Check: 10 forced kills, 10 clean restarts, 0 corrupt reads.

#### W12 — 1–7 Mar · 20 H · scale
- [ ] `filex-bench` at 1,000,000 files and 20,000 projects. (5 H)
- [ ] MFT fast path behind a flag: enumerate the NTFS master file table for a full scan. (8 H)
- [ ] Fix the first three bottlenecks the bench names. Measure after each. (7 H)
- Check: 100,000 files under 180 s; 1,000,000 under 30 min by the walk, or under 3 min with MFT.

#### W13 — 8–14 Mar · 18 H · snapshots with a real budget
- [ ] The 2% rule per volume with the 20 GB cap; prune oldest first, never a restore point from the last 7 days. (7 H)
- [ ] Restore with a diff: "this is what you get back" before the click. (6 H)
- [ ] Ledger says "no copy" when the budget is full. (2 H)
- [ ] Wire the nightly prune job to the clock. (3 H)
- **Gate 3 (14 Mar):** 1M files indexed · 10 clean crash restarts · four catch-up paths covered by tests · snapshot budget honest on a full disk.

### Month 4 — "Reach" (W14–W17, 15 Mar – 11 Apr)

**One hard problem:** be present without getting heavy. The shell namespace extension is **cut from 1.0** (see §8): it risks the promise and buys little.

#### W14 — 15–21 Mar · 16 H · Apps
- [ ] Track programs run and last run, from the same foreground watcher. (8 H)
- [ ] An app unused for 30 days becomes a Wake card. (5 H)
- [ ] Check memory: this is a table, not a process. (3 H)
- Check: no rise in idle memory or CPU after two days of tracking.

#### W15 — 22–28 Mar · 18 H · collections and duplicates
- [ ] Saved collections: a named, live set of files. Never a copy. (8 H)
- [ ] Duplicates by content hash, shown and never merged automatically. (8 H)
- [ ] 10,000 duplicates in one view, 60 fps. (2 H)
- Check: the duplicate view holds the scroll budget on 10,000 rows.

#### W16 — 29 Mar – 4 Apr · 20 H · install to first result
- [ ] A signed `.msi`, per user, no admin, inside the binary budget. (7 H)
- [ ] First-run flow: choose folders, exclusion list, "we never move your files" in one screen. (7 H)
- [ ] Clean install, upgrade and uninstall on a fresh VM. (6 H)
- Check: install to first useful search result under 60 s, on a clean VM.

#### W17 — 5–11 Apr · 16 H · update and crash notes
- [ ] Update with a signed manifest. Off by default for 1.0, opt-in for beta. (9 H)
- [ ] Crash note: a local file only, no network, one button to copy it. (5 H)
- [ ] Re-run the budget gate after packaging. (2 H)
- **Gate 4 (11 Apr):** installer inside budget · clean VM install, upgrade and uninstall · no telemetry call, checked with a network monitor.

### Month 5 — "Find" (W18–W21, 12 Apr – 9 May)

**One hard problem:** search that answers the question in your head.

#### W18 — 12–18 Apr · 18 H · rank, then tune it
- [ ] Write 30 real queries down this week, before touching the formula. (4 H)
- [ ] "Why this is here": one short line per result, from the same inputs as the score. (6 H)
- [ ] Tune Rank, one change at a time, against those 30 queries. (8 H)
- Check: 30 queries, 30 sensible first results. The failures become a test set.

#### W19 — 19–25 Apr · 16 H · search by meaning, offline
- [ ] In-process embedding spike on a 20,000-file sample, off by default. (10 H)
- [ ] Decide with numbers: does it beat FTS5 on the 30-query set? (4 H)
- [ ] Write the yes or no into `DESIGN.md` with the measurement. (2 H)
- Check: a written decision, not a vibe.

#### W20 — 26 Apr – 2 May · 16 H · the writer question
- [ ] Group a project's files by writer when one tool made more than half. (8 H)
- [ ] Confidence shown on every writer label. (4 H)
- [ ] Project view polish: the file list becomes the default view. (4 H)
- Check: an agent-written folder is labelled right on 9 of 10 files.

#### W21 — 3–9 May · 18 H · keys and reach
- [ ] Every action has a key; a "?" sheet is generated from the action table. (8 H)
- [ ] Narrator pass: labels, roles, focus order; fix the worst ten. (8 H)
- [ ] Text scale and contrast follow the system. (2 H)
- **Gate 5 (9 May):** p95 under 40 ms on the 30-query set · Narrator reads every screen · no feature above the tray budget.

### Month 6 — "Ship" (W22–W26, 10 May – 13 Jun)

**One hard problem:** hold every number while adding nothing new.

#### W22 — 10–16 May · 18 H · the hard machines
- [ ] Two-hour battery test, window open and tray only. Report the drain as a percentage. (6 H)
- [ ] 4 GB RAM laptop, 1366×768 screen, 200% scaling. (6 H)
- [ ] 1,000,000 file machine, if one can be borrowed or made. (6 H)
- Check: every budget holds on every machine tried.

#### W23 — 17–23 May · 20 H · hardening
- [ ] Full gate on two machines, cold and warm. (5 H)
- [ ] Error paths: disk full, locked DB, journal gone, no admin, network drive, read-only folder. (8 H)
- [ ] Backup and export: the whole index in one file, and the way back. (7 H)
- Check: no error path shows a stack trace or an empty window.

#### W24 — 24–30 May · 14 H · docs that answer
- [ ] README: what it does in 5 lines, install in 3, keys in one table. (5 H)
- [ ] "Why is this here?" page: the four facts Filex uses, in plain words. (5 H)
- [ ] Privacy page: no account, no network, what is stored and where. (4 H)
- Check: a person who has never seen Filex finds the uninstall steps in under a minute.

#### W25 — 31 May – 6 Jun · 18 H · the beta
- [ ] 10 people, 2 weeks, one form. Watch them install; do not help. (10 H)
- [ ] Fix the top 5 problems by pain, not by votes. (8 H)
- Check: no new feature added this week. Only fixes.

#### W26 — 7–13 Jun · 16 H · 1.0
- [ ] Re-measure every budget on the release build, cold and warm, three runs each. (5 H)
- [ ] A small "about speed" panel in the app: this app uses X MB, opens in Y ms. (4 H)
- [ ] Tag, sign, publish. Site with one screenshot and one sentence. (7 H)
- **Gate 6 (13 Jun):** every number in `bench/budgets.toml` met on two machines · beta fixes in · install to first result under 60 s · clean uninstall · no telemetry.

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
