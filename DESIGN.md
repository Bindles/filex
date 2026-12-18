# Filex — the system that makes losing work impossible

> State, 16 December 2026: the product is built through W24, with named gaps.
> The engine, the six screens, the shell, the speed guard, apps, collections,
> duplicates, crash note, update check, backup, first-run, keys sheet and the
> About speed panel are in the code. What is built, what is measured and what
> is still a miss lives in `ROADMAP.md` and `PERF.md`. This file is the design.
> Where this file and the code disagree, `ROADMAP.md` and
> `bench/budgets.toml` win.

Name: **Filex**.

## 0. The name

Filex reads as "a file, and a mark on it". It is short, it is easy to say, and it names the job: files, kept where you can find them.

Checks, run on 14 December 2026:

| Check | Result |
|---|---|
| crates.io | free |
| npm | taken |
| GitHub user `filex` | taken |
| `filex.com` | taken |

**The rule is dropped.** The crate name no longer has to be the app name. The rule was wrong: it threw away good, known words because a stranger owns the crate name. The name is now chosen for the person who uses the app, not for a registry.

The crate is free anyway, so it costs nothing. The crates and the binary are:

- `filex-core` — schema, index, timeline, wake
- `filex-cli` / `filexd` — the daemon and its commands
- `Filex.exe` — the app on the taskbar

Known risk: the name is crowded. About eight products use it, and most of them handle files. Two sit close: `filex.sh` (a self-hosted file manager with a desktop app) and `filexai.com` (an AI file organizer). The risk is not technical. It is that a person who hears the name finds another app first. A rename later costs one config file.

---

## 1. The promise

> You cannot lose work silently.

Not "you will never lose work". That is a lie. A disk dies. A person deletes a folder on purpose.

The real promise is stronger, and it is true: **if a thing goes away, the system tells you, keeps a copy where it can, and asks you what to do.** Nothing disappears in silence. That is the whole product.

---

## 2. Why work gets lost now

1. **One location.** A file lives in one folder. Forget the folder, forget the file.
2. **The app is the only door.** An idea that lives in one app dies when you stop opening that app. The file is still there. You cannot see it.
3. **No memory.** Windows knows the path. It does not know that you were in the middle of something.

Agents make this worse. An agent writes 40 files in ten minutes. You did not name them. You did not choose the folder. One week later you cannot find them.

---

## 3. The trap in "clever frequency sorting"

Frequency sorting feels like the answer. Open a thing often, it rises. Leave it alone, it sinks.

**That is how things get lost.** Frequency is a loop. The things you already remember stay on top. The things you forgot fall to the bottom forever. The list confirms what you know. It never shows you what you lost.

So Filex has two halves:

- **Rank** puts the work you are doing now at the top.
- **Wake** finds the work that went quiet, and puts it in front of you before it is gone.

Rank alone is a to-do list. Rank plus Wake is memory.

---

## 4. The two buttons

**Pause** — "I stop now. Remember this."
One click. Filex saves the state: the project, the files you touched, the note you had open, the last commands.

**Resume** — "Put me back there."
One click on any moment in the past. Filex opens the project, the files and the note you had then. It cannot bring back an unsaved editor buffer. It brings back the room, not the exact state of your hands.

Everything else in the app is a way to choose which moment to Resume.

---

## 5. The six screens

All six screens are built (W6–W9) and reachable in two keys: digits 1–6, or
Ctrl+K and the screen's action. A screen's data is read when the screen opens,
never inside a frame.

### Today (built, W9)
- **Continue** — up to six cards. Each card is a project you are working on, ranked.
- **Alive** — projects opened in the last three days.
- **Changed today** — the files changed in the last day.
- **Wake** — the next five cards from the Wake queue (§8). Three buttons on each: *Keep*, *Snooze*, *Let go*.
- **Apps** — the programs the foreground watcher saw, most recent first, with last run and run count (built, W14). An app unused for 30 days becomes a Wake card.

### Timeline (built, W7)
Vertical time. Scroll down to go back. Blocks are **sessions**: bursts of work with less than 20 minutes between events, marked *estimated* when they come from writes alone (W10). A block shows what changed, which project, how long, and which tool wrote the files. One button on each block: **Resume**.
The list is virtualised with keyset pages (400 events a page) and draws days as headers and sessions as blocks. Four zooms (Hour → Day → Week → Quarter) wait for a later pass; the data page is the unit now.

### Project (built, W8)
One card per project. A project is found by markers: `.git`, `Cargo.toml`, `package.json`, `pyproject.toml`, `*.sln`, `*.code-workspace`.
The card shows the root, the last alive time, the file and session counts, and the project view shows the files, sessions, **Continue** with the last 3 files, and loose notes.

### Search (built, W6)
One bar, opened with **Ctrl+K**. Type a name, a word from inside a file, or a plain question. Results are grouped: files, projects, notes, actions. Files are ordered by Rank, then recency; each row shows the project dot, path, last seen and a snippet with the match marked. Pages are keyset pages of 50 (eight pages) with no OFFSET.
FTS5 finds the best text matches first, then Rank orders that candidate set. Each result carries a short "why this is here" line from the same inputs as the score (built, W18). Filters as chips (*this project*, *last month*, *written by an agent*, *type: note*) are not built yet.

### Rescue (built, W9)
The Wake queue in full, plus every past decision, missing files and *no copy* marks. This is where the rules live. Today only shows the next five cards; this screen owns the queue. Five answers a week; a third snooze lets go by itself; an unanswered card defaults to Let go.

### Inbox (built, W8)
Every idea needs a door with no step. Press **Ctrl+Shift+Space** in any app. A line opens. Type one line. Press Enter. Done.
The line is saved as a note with a time and the project you were in, and in the monthly note file. It enters the index at once. It appears on Today and in the project card. Nothing needs a title, a folder or a save dialog.

---

## 6. The three rules

**Rule 1 — Nothing is invisible.**
The index is built from the filesystem, not from the apps. If a file exists in a watched folder, Filex can see it. No app has to cooperate.
A daily check compares the disk to the index and lists anything on disk that the index does not have.

**Rule 2 — Nothing leaves without a trace.**
Every delete, move, rename and overwrite writes a ledger line, and keeps a copy of the old bytes when a copy exists (see §9). Every ledger line can be undone in one click. The **Undo** button is on screen at all times.

**Rule 3 — Nothing goes quiet without a call back.**
A thing that mattered once and then went silent gets a Wake card. The system asks. The person answers. The answer is stored and it teaches the ranking.

---

## 7. How Rank works

One number from 0 to 1 decides order. The person never sees it.

```
recency   = 2 ^ (-days_since_last_open / 14)
frequency = min(1, opens_in_last_30_days / 10)
pulse     = 0.2 if the project was opened in the last 3 days, else 0

score = 0.5 * recency + 0.3 * frequency + pulse
```

- A **pinned** file or project scores 1.0.
- Continue cards rank projects, not files, so the "alive this week" floor belongs to the project score: a project with an open session never falls below 0.6.
- The score is stored, not computed on each draw. Filex rewrites the top 500 rows once an hour.

Why these numbers: a 14-day half-life means a thing you touched two weeks ago still counts at half strength. Ten opens in a month is "regular use", and more opens do not count.

---

## 8. How Wake works

A thing goes **quiet** when all of these are true:

- 21 days since it was last opened
- it was opened at least twice before, so it mattered once
- its project has not been opened in 21 days

Then it joins the queue. The queue has four rules:

- Five cards a week. More than five is noise, and noise gets ignored.
- One line per card: *"This was alive on 4 March. Two files, one note."*
- Three answers: **Keep** (it returns to Today), **Snooze** (back in 30 days, three times maximum), **Let go** (archived, never shown again, still on disk and still searchable).
- A third snooze becomes an automatic *Let go*. The system does not nag.

The app does the remembering. The person only says yes or no.

---

## 9. Where the facts come from

Every screen and every formula above depends on facts. This is where each fact comes from, and what happens when the source fails.

| Fact | Main source | Fallback | If the source is stale |
|---|---|---|---|
| A file changed | NTFS USN journal (a normal user can read it; file names need Administrator) | `notify` folder watch | Full scan of modified times on start |
| A file was **opened** | Foreground window watcher: window title and process name, matched to the index | Windows `Recent Items` links, plus app jump lists | Treat writes only; Continue and Wake use mtime |
| How long you worked | Foreground window watcher, in 15-second ticks | Session gap of 20 minutes | Session length marked as estimated |
| Old bytes, for undo | Checkpoint copy on first touch, at most once per file per hour | Recycle Bin for a real delete | Ledger line only, marked "no copy" |
| Which tool wrote a file | Process name at write time, from the USN record or the watcher | Content signature (agent output markers) | Row shows "unknown writer" |
| A project exists | Marker scan | Folder name patterns | Confidence drops below 0.5 and the card asks |

Three things must be built with care:

**Read events.** A filesystem journal records writes, not reads. Filex gets opens from a small watcher that reads the active window title and the process name, and matches them against the index. That is also where session length comes from. If the watcher is blocked, Filex works from writes and modified times and says so on screen. *Built (W10):* `foreground::run`, a 15 s tick, at most one open per process and file per 5 minutes; a session with no real open gets confidence 0.5 and is marked *estimated*. Writer labels come from the process name at write time (`events.writer`).

**Copies of old bytes.** A change record arrives after the new bytes are on disk, so the old ones are already gone. Filex takes a **checkpoint** instead: when a file gets its first write of the day, Filex copies the current bytes. That copy is the undo point for the next change. Copies are stored once per content hash, so ten copies of the same file cost one. For a real delete, Filex first tries the Recycle Bin. When neither works, the ledger line stays and says "no copy". *Built (W5, W11, W12):* `checkpoint_with_budget` enforces the disk budget, prunes old copies first, and writes a `no_copy` snapshot row and ledger line when a copy cannot be kept; `prune_at` keeps the last 7 days; the nightly prune job runs on the clock.

**Catching up after downtime.** The USN journal is a ring: it wraps and drops old records. Filex stores the last record it read. On start it compares:
- Same journal, record still present → read forward, nothing is missed.
- Journal was reset or wrapped → walk modified times, then hash the changed files.
- The app was closed for days → the same walk on start, plus one full disk-to-index check at night.

*Built (W11):* the four paths name themselves in the ledger (forward, journal wrapped, journal recreated, long absence of 3 days or more); the nightly check walks the disk against the index and reports differences without fixing them.

That is how a week away does not create a hidden hole.

---

## 10. What Filex stores

Local SQLite. No cloud. No account.

The schema as built (`crates/filex-core/src/db.rs`):

```sql
projects(id, name, root, marker, color, confidence, pinned, created_at)
files(id, fid, volume, path, size, mtime, ext, hash, project_id, pinned,
      first_seen, last_seen, missing, score)
      -- fid = NTFS file reference number. It survives a move or a rename, so the
      -- ledger, Wake and Rank stay attached to the same file. score is the copy
      -- of the rank score that search orders by; rank::rescore updates it.
events(id, ts, kind, source, file_id, project_id, path, from_path, session_id, writer)
      -- kind: open, write, move, delete, rename, create, gap, check, no_copy
      -- source: journal, fallback, scan, foreground, user, nightly
sessions(id, start, end, project_id, label, note, confidence)
resume_points(id, ts, session_id, project_id, payload)   -- JSON: open files, last note
blobs(hash PRIMARY KEY, bytes, path, created_at)          -- one copy per content
snapshots(id, file_id, path, ts, blob_hash, reason)       -- blob_hash NULL = no copy
wake(id, path, due_at, state, snoozes, decided_at, reason)
rank(target_kind, target_id, score, updated_at)
inbox(id, ts, text, project_id, note_path)
apps(name PRIMARY KEY, first_run, last_run, runs, title)  -- W14: a table, not a process
collections(id, name UNIQUE, query, project_id, created_at) -- W15: live search, never a copy
meta(key, value)                       -- last usn, journal id, budget, exclusions, clock stamps
files_fts USING fts5(path, body, tokenize='unicode61')
```

Duplicates come from `files.hash` (SHA-256 stored by the scan): groups of two or
more live files with the same hash. Shown, never merged. The index
`files_hash(hash) WHERE hash IS NOT NULL` serves those groups, and one query
reads the files for all groups on a page. `duplicates::groups_with(conn,
limit, files_per_group)` caps paths per group with a SQL window number; the
app asks for 10,000 groups × 8 paths and draws them through a virtual list. Backup writes the whole
index to one file with `VACUUM INTO`; import checks integrity and keeps the old
index as `.before-import`. Search and timeline order by keyset:
search on `(score, last_seen, id)`, timeline on `(ts, id)`. Pages never use `OFFSET`.
Search drives the ordered index `files_ranked(missing, score DESC, last_seen DESC, id DESC)`
and checks FTS5 membership per row, so it walks rows in final order and stops at 50 hits.
One more query per page reads the path, project, snippet body and why-line inputs
for all hits on that page. The foreground title match asks FTS5 for path tokens that
start with a title word, then checks the longest file stem; it does not scan all paths.

Full text search: SQLite FTS5 (its built-in text index). Tantivy only above about ten million documents.

Disk budget for copies: 2% of the volume, 20 GB maximum (`budget_for_volume_bytes`).
Prune removes the oldest copies first and never a copy from the last 7 days. The
ledger line stays, so the system still says what happened. The 90-day retention
from the early design is not built; 7 days is the kept window today.

Builder of each file: the `events.writer` column keeps the tool per change, so the timeline can group a block by tool. A file does not keep one writer; each change does. Content-signature fallback is built, and each writer label has a confidence: named process 1.0, content signature 0.7, unknown 0.3 (W20). A project whose files were mostly written by one tool shows that majority writer.

---

## 11. What Filex can never do

- **Cloud placeholders.** A OneDrive file that is "online only" has no local bytes. Filex can list it. It cannot copy it.
- **Excluded folders.** Encrypted vaults, other user profiles and system folders stay out.
- **A dead disk.**
- **A file bigger than the budget.** It gets a ledger line and no copy.
- **A hidden read.** A file opened in a background window may not count as an open.
- **The state of your hands.** Resume opens the same files. It does not restore an unsaved buffer or a cursor position inside another app.

So the correct sentence is: *you cannot lose work silently, inside the folders Filex watches.* That sentence is true, and it is still a strong product.

---

## 12. Keys

- **Ctrl+K** — search and actions, from any screen (built, W6)
- **Ctrl+Shift+Space** — inbox. Write one line anywhere (global hotkey, built W8; tray open also shows Today)
- **Ctrl+Shift+P** — pause the current session (global hotkey and tray item, built W5)
- **Ctrl+Shift+R** — resume the last session (global hotkey and tray item, built W5)
- **Ctrl+Z** — undo the last ledger line (and an always-visible Undo control, built W6)
- **1–6** — Today, Timeline, Projects, Search, Rescue, Inbox (built W7–W9)
- **F8** — more search results / older timeline events; **Esc** closes an overlay
- **?** — the keys sheet (built, W21)
- **Up / Down / Enter** — move and choose in the palette and lists
- **Ctrl+K → About speed** — version, working set MB, open ms, no-network line (built, W26)

---

## 13. Build order

**v0.1 — the promise (built through W12, 16 December 2026)**
1. [x] Schema, `fid` identity, index.
2. [x] USN watcher, `ReadDirectoryChangesW` fallback, stored last USN, catch-up with four named paths (forward, wrapped, recreated, long absence), nightly disk-versus-index report.
3. [x] Foreground window watcher for opens and session length (15 s tick; estimated length marked when no open was seen).
4. [x] Checkpoints, blobs, ledger, Undo for every ledger line (Recycle Bin first for a delete, snapshot next, else a `no copy` line); snapshot budget enforced with oldest-first prune and a real 7-day keep.
5. [x] Project detection by markers and a Project screen with the last 3 files to continue.
6. [x] Timeline with sessions, virtualised rows, Resume, and the resizable sidebar pane (`gpui-panes`, 120 ms motion, width remembered).
7. [x] Pause and Resume points from the tray, global keys, the CLI and the Resume screen.
8. [x] Wake queue and the weekly review: five answers a week, Keep / Snooze / Let go, third snooze auto Let go, history, default Let go.
9. [x] Inbox: one line from Ctrl+Shift+Space, monthly note, indexed at once, shown on Today and the project card.
10. [x] Search and palette: FTS5 prefix, Rank then recency, keyset pages of 50, grouped results, marked snippets.
11. [x] The shell: single instance, tray icon (Open, Pause, Resume, Quit), global hotkeys, GPU session released on close (tray about 35 MB), warm reopen recorded as a miss at 118–155 ms (W4) and 138–164 ms (16 Dec startup profile).
12. [x] The speed guard: make, scan, search, watch, timeline, rank, scan --mft, gate (12 checks).
13. [x] Clock: one background thread owns rank hourly, Wake weekly, nightly check and nightly prune.
14. [x] Scale tools: 1,000,000 files / 20,000 projects corpus re-run 16 Dec 2026 with the new scanner (cold scan 74.1–75.4 s, warm 14.7–16.7 s over two runs, 1,000,000 added, 0 missing; before the speed pass 553.4 s / 142.2 s; see §15.5); the scan's quadratic project lookup fixed to a root map and parent walk; MFT fast path behind `scan --mft` (needs Administrator; access denied on the standard account of this PC); crash test of 10 forced kills with 10 clean restarts. On 16 Dec search, rank and the app were run on the 1M index: after the bounded search walk, match-list path and rank transaction, search p50 0.58 / p95 0.84 ms on the 500-query word set and the 30-query p95 0.72 ms meet the 100k budgets on the final build (first A/B: 0.56 / 0.73 ms and 0.92 ms; before: 98.23 / 179.94 ms and 49.22 ms; earlier slower block 97.73 / 292.18 ms and 59.48 ms); edge queries at 1M are 0.19–18.72 ms except an underscore phrase of two common words at 51.46 ms (4,124 matches, over 50 ms); rank 10.04 s in the A/B (final-build reruns 19.10 / 11.70 s; before 23.83 s; 1M not re-run after the 16 Dec follow-up; 100k rank 489–504 ms against 622.6–662.7 ms old in final three pairs); cold start 400–427 ms, warm open 267–281 ms and window memory 81–112 MB (five of six readings over 90 MB) still miss theirs (app numbers from the Today-cap build); the Today Alive cap (20 cards) cut window memory from 746–763 MB. 18 Dec 2026 update, rebuilt 1M index on the final build: scan 87.67 s cold / 15.21 s warm, search p50 0.59–0.60 / p95 0.70–0.71 ms, 30-query p95 0.83 ms, rank 4,272.9 ms for 1,020,000 rows, Timeline 200 pages of 200 rows over 1M events p95 1.671 ms with 0 duplicates, edge `flint_cloud` 37.16–37.58 ms in clean runs (one loaded run 68.51 ms), Today load 22 ms (was 55 ms); app cold start 199–218 ms met the 300 ms budget, while warm open 183–185 ms and window memory 79.9–101.6 MB (3 of 6 readings over 90 MB) missed. 18 Dec follow-up on the final build: fresh 1M index scan 188.21 / 29.97 s under 2–2.8x load, search p50 0.60 / p95 0.69 ms, 30-query p95 0.66 ms, rank 8,254.1 ms (4,275.9 ms morning), Timeline p95 1.672 ms with 0 duplicates; app row load 2–5 ms, Today read 2–9 ms, memory 67.5–84.8 MB in the final six probes (earlier same-build probes 90.2–94.9 MB), warm open still misses (117–296 ms morning; same-state A/B old 380–384 → new 256–284 ms; loaded final probes 263–388 ms plus one 1,262 ms stall), cold 162–234 ms earlier / 199–442 ms loaded final six. Tests 129 pass; three loaded gates pass 12 of 12 checks (binary 10.28 MB).

**v0.2 — the reach (W13–W17 in the roadmap)**
- [x] Snapshots with a real 2% budget and restore preview (W13, built early with W11–W12).
- [x] Shell namespace extension is cut from 1.0 (see roadmap §8).
- [x] Saved collections and duplicate awareness (W15): live collections and duplicate groups in core, CLI and app; the Duplicates overlay shows up to 10,000 groups × 8 paths in a virtual list. 10,000 groups / 30,000 files / 40,000 rows load in 95.57–106.18 ms headless through the shared core row builder; 60 fps scrolling is not measured.
- [x] Apps: run and last-run tracking (W14), unused apps become Wake cards, Today Apps band.
- [x] First-run flow, crash note, update manifest check (W16–W17); Welcome *Choose a folder...* uses the native folder picker (18 Dec); [ ] signed MSI and clean-VM install/upgrade/uninstall not done.

**v0.3 — the intelligence (W18–W21 in the roadmap)**
- [x] "Why this is here" line on every hit (W18).
- [x] Writer confidence and majority writer in the project view (W20).
- [x] Keys sheet on `?` (W21); [ ] Narrator pass and system text scale/contrast not done.
- [ ] Offline embedding trial (W19): decision for 1.0 is **no embedding model**. No model fits the 12 MB binary budget without a new runtime, so FTS5 + Rank stays. This is a decision, not a measurement; the spike was not run.
- [x] Backup and export: whole index in one file and the way back (W23).
- [x] Error paths (W23): a locked, read-only, simulated-full or corrupt index, a missing watched folder, an unavailable root in the nightly check, a failed undo copy and a missing journal volume each give one clean error; the app shows an index-error banner instead of an empty window. A real full disk and a real network share are not run.

**Never**
- Move, rename or reorganise a file on its own. Filex reads by default. Every write needs a click.

---

## 14. Look

Black ground. Pastel rainbow for meaning only: orange = project alive, purple = an agent wrote this, green = kept and safe, blue = quiet, needs a decision, pink = changed in the last hour.
Resizable panels. Transitions at 120 ms. Motion shows where a thing came from. It is never decoration.

---

## 15. The UI shell: GPUI

**Decision, 14 December 2026: the window is drawn with GPUI. Not a web page in Tauri.**

The reason is not style. Two of the rules below are hard, and only a native window meets both at once.

### 15.1 Speed budget

Every number lives in `bench/budgets.toml`. It is the only copy, so there is nothing to drift between documents. A rule that cannot be measured is a wish; that file is how the wish becomes a gate.

Three rules hold the numbers:

- **R1:** a change may not make a number worse by more than 10%.
- **R2:** a budget may change only with a paragraph in `PERF.md` that says why.
- **R3:** a number that looks too good is measured twice, by two methods.

The three laws behind the numbers: open in under 100 ms when warm, stay inside the tray budget when quiet, and end every change in a ledger line.

### 15.1.1 First probe, measured 14 December 2026

Test: a release build of gpui 0.3.0 on Rust 1.100.1, Windows. One window, 900 by 600, black ground, pastel accents, and a real 100,000 row list.

| Measure | Result | Budget |
|---|---|---|
| Process start to window open | 308 ms | — |
| Process start to first frame | 309 ms | — |
| Memory, window open | 61 MB working set, 68 MB private | `memory.window_mb` |
| Memory, tray only | not built yet | `memory.tray_mb` |
| Scroll at 100,000 rows | not measured | 60 frames a second |
| Rebuild after a change | 1.7 s | — |

The cold start of 308 ms is above the 100 ms rule for the hotkey. That rule is for a **warm** app: the process already runs in the tray, so the hotkey only opens a window. The probe measured a cold process start, which no hotkey path pays. A warm open still has to be measured.

One useful fact: all of that memory is the app. There is no second engine, so there is no floor to fight.

### 15.1.2 Second probe: the real app, measured 14 December 2026

Test: `Filex.exe`, release build, lean profile (§17), reading a real database of 18 files. One window, 980 by 640, the Timeline list.

| Measure | Result | Budget |
|---|---|---|
| Read the database, before the window exists | 2 ms | — |
| Process start to window open | 211 ms | — |
| Process start to first frame | 214 ms | — |
| Memory, window open | 60.5 MB working set, 68 MB private | `memory.window_mb` |
| `Filex.exe` on disk | 9.4 MB | — |
| `filexd.exe` on disk | 2.09 MB | — |

The important number: 18 rows and 100,000 rows cost the same memory, about 60 MB. The rows are almost free. **The fixed cost is the GPU renderer and the font atlas.** So the list can grow and memory will not follow it.

That also means 60 MB is a floor today, not a result of the list. To sit inside the tray budget with no window, the renderer has to be released when the window closes. That is the W4 spike in `ROADMAP.md`, not a guess.

### 15.2 Why not Tauri

A Tauri window is a Chromium page. It has its own processes, and they stay alive while the window hides in the tray. Measured in other Windows apps: about 170 MB hidden, about 37 MB with the page suspended, nothing when the page is destroyed. But a destroyed page costs 200 to 400 ms to build again on the next hotkey press.

So Tauri forces a choice between two rules. Warm page: fast open, but 170 MB all day. Cold page: light, but slow open. Filex needs both: under 100 ms warm, and inside the tray budget in `bench/budgets.toml`.

A GPUI window is drawn by Filex itself, on the GPU. There is no second engine and no second process. A window costs a few MB, and closing it frees almost all of that.

### 15.3 What GPUI does not give us

| Need | State in gpui 0.3.0 | What we built (state, 16 Dec 2026) |
|---|---|---|
| Tray icon | Not in core | Built in W4 with raw Win32 `Shell_NotifyIconW` on a hidden shell window; menu Open, Pause, Resume, Quit. No crate. |
| Global hotkey | Not in core | Built in W4 with raw `RegisterHotKey` on the same hidden window. Ctrl+Shift+Space, Ctrl+Shift+P, Ctrl+Shift+R run on GPUI's main thread. No crate. |
| Windows toast | Not in core | Not built. Wake cards live on the Rescue screen. |
| Text input with IME | In core, but the widget is yours | One-line inputs are hand-typed from keystroke events (palette, Inbox, add folder). IME and selection are not solved (W21). |
| Lists, tables, buttons | Not in core | `uniform_list` with hand-drawn rows and buttons. `gpui-component` is not used. |
| Screen reader | AccessKit, added May 2026, new | Not tested yet (W21). |
| Resizable panels | Not in core | Workspace crate `gpui-panes`: drag, width remembered on disk, 120 ms eased collapse. |

A measured limit: a warm reopen from the tray takes 118–155 ms in W4 and
138–164 ms in the 16 December startup profile (empty DB and the 100,000-file
bench index), over the 100 ms law. GPUI 0.3.0 rebuilds the D3D11 device when
the window opens and a direct `D3D11CreateDevice` call alone takes 94–102 ms;
the window and its D3D11 renderer take another 46–59 ms. Keeping the device
alive in the tray makes the open 30 ms but holds 56.5 MB in the tray. W4 keeps
the light tray and records the miss in `PERF.md`. The startup profile cut the
app's part of the open to 12–14 ms on the 100k index; the rest is the GPU floor
above.

### 15.4 The startup path

Cold start and warm open share one path in `crates/filex-app/src/main.rs`:
`open_window` reads what the first screen needs, asks GPUI for a window, and
draws the first frame. The two cases differ only in what exists before it.

**Cold start.** `main` claims the single-instance mutex and starts `load` on
a worker thread. `load` uses `db::open`, so that one thread creates the schema,
builds the five indexes on an old database and reads the 500 rows, total and
roots; no other thread opens the database until it finishes. `main` then
builds the GPUI application. Building the platform (OLE, DirectWrite text
system, window class) takes 41–50 ms; attaching the D3D11 device and connecting
the app takes another 117–125 ms (by subtraction); the first window and its
renderer take 118–140 ms (by subtraction). The run callback joins the worker
(0 ms wait; the worker took 7 ms on an empty DB and 46–49 ms on the first open
of the old 100k index, including the index build), then starts the watcher,
clock and foreground threads and calls `open_window`. That joins nothing
more, reads the Today snapshot once (5–6 ms on the 100k index, 1 ms empty),
and opens the window. First frame: 295–301 ms on an empty DB, 292–300 ms on
the 100k index, inside the 300 ms budget on five of six runs and 1 ms over on
the sixth (W4 measured 254–272 ms quiet; one timing-mark run took 432 ms while
other work loaded the PC).

**Warm open.** Closing the window leaves the process in the tray and calls
`request_windowing(Headless)`, which drops the GPU session so the tray stays
near 35 MB. A hotkey, tray click or second launch calls `open_window` from the
hidden shell window. It reattaches the GPU session (93–97 ms in
`request_windowing`, which runs `DirectXDevices::new` and starts the vsync
thread), reads the rows (5 ms) and the Today snapshot (7–9 ms), and opens the
window (46–59 ms for the Win32 window, D3D11 pipelines, swap chain and
DirectComposition, by subtraction). First render is 0–1 ms after the window
exists. Measured from the shell request to first frame: 138–152 ms on an empty
DB, 163–164 ms on the 100k index. The 100 ms and 40 ms budgets are still missed
because GPU attach and window creation alone cost about 140–156 ms. The one
alternative, keeping the GPU session, was measured in W4 at 56.5 MB in the
tray against the 40 MB tray budget, so the light tray wins.

**Why Today is cheap now.** The first screen must not depend on the size of
the index. `projects::cards` finds the newest event and the file count of each
project with the `events_project(project_id, ts)`, `files_project_missing
(project_id, missing)` and `sessions_project(project_id)` indexes; without
them it scanned every event once per project (30 million visits for 300
projects over 100,000 events, 12.2 s in SQLite, 9.7–10.4 s in the app).
`events_seen(ts DESC, path ASC, kind, project_id)` stores change events in the
order the Changed band needs, so `today::snapshot` walks it and stops after 20
distinct paths (0.14 ms) instead of grouping the whole day. The 500-row read
uses `files_missing_seen(missing, last_seen DESC)`: 0.4 ms instead of 24.4 ms
in SQLite timing; the app's whole warm row read (open, count, roots, query)
falls from 24 ms to 5 ms. The older `files_project` and `files_missing`
indexes are covered by the wider ones and are dropped on open. Today is read
once per open, not twice, and Inbox or Resume opens skip it. The loader thread
opens the database with `db::open` once, so it owns the schema and index
migration before any other thread opens the file; the watcher, clock and
foreground threads start only after it joins.

**How to profile it.** Start `Filex.exe` with `FILEX_TIMING=1`. The usual
counters (`load_ms`, `window_open_ms`, `first_render_ms`, `warm_open_ms`,
`warm_first_render_ms`) are joined by `timing` marks: `application_new`,
`run_callback`, `gpu_attach`, `rows_load`, `today_load`, `screen_load`,
`load_worker`, `load_join`. The full before and after table is in `PERF.md`,
"Startup profile".

The price is weeks of shell work that Tauri gives free. We accept the price. We pay part of it back with crates (§16).

The ecosystem is bigger than it was in mid 2026, so the price is lower than first thought: `gpui-component` has 60+ styled widgets and over a million downloads, and `gpui-tray`, `gpui-base` and `gpui-motion` already exist. The gap is narrow now. It is the hotkey hop and the toast identity that nobody has covered well.

### 15.5 Scale check — one million files

The new scanner was re-run on 16 December 2026 on the 1,000,000-file corpus in
20,000 projects (`filex-bench scan`, two runs, same PC): cold 74.1–75.4 s
(1,000,000 added, 0 missing) and warm 14.7–16.7 s (0 changed), against
553.4 s / 142.2 s before the speed pass (earlier W12 run, not a same-session
A/B). Cold is 7.3–7.5 times faster and sits far inside the 30-minute walk
check; warm is 8.5–9.7 times faster. The gain is not linear: per file it costs
about twice the 100,000-file gate (74–75 µs cold against 37.8 µs; 14.7–16.7 µs
warm against 8.6 µs). Part of that is a different corpus shape (20,000
projects against 300) and a larger database; that gap was not profiled.
"Cold" means an empty index with the page cache not flushed (warm from the
corpus build or the earlier scan), not a cold disk. On 16 December search, rank
and the app were run on the same 1M index, while the PC ran 2.4–2.9 times
slower than in the earlier scan (a re-scan took 216.15 s cold / 35.84 s warm):
search p50 97.73 ms / p95 292.18 ms and the 30-query p95 59.48 ms missed the
100k budgets; rank took 34.06 s; the app took 400–427 ms cold and 267–281 ms
warm, and its working set was 81–112 MB after the Today Alive band was capped
at 20 cards (before the cap Today drew all 19,994 alive projects and used
746–763 MB; 100k control 62–70 MB).

On 16 December a bounded search walk and a one-transaction rank rescore were
measured back-to-back against the old binary on a fresh 1M index (scan
170.81 s cold / 32.26 s warm): search fell from p50 98.23 ms / p95 179.94 ms to
p50 0.56 ms / p95 0.73 ms (500 queries, 50 hits each), the 30-query p95 from
49.22 ms to 0.92 ms (30 of 30 sensible), and rank from 23.83 s to 10.04 s
(100k: 2.62 s to 0.50 s; 16 Dec follow-up: 622.6–662.7 ms to 489–504 ms in final three pairs, 1M not re-run). Search walks `files_ranked` in batches of 256 rows
(cap 2,048 candidates), reads `files_fts` path and body by rowid, applies the
exact ASCII token-prefix rule and stops at 50 hits; non-ASCII rows are decided
by a temporary FTS5 probe. Non-ASCII or underscore query tokens, and ASCII
queries that hit the walk cap, use a match-list path: up to 8,192 FTS5 match
ids are sorted by primary-key join (zero matches return at once); dense
non-ASCII or underscore queries walk ranked rows through the FTS5 probe; the
exact FTS5 query is the last fallback. On the final build the 500-query word
set measured p50 0.58 / p95 0.84 ms and the 30-query p95 0.72 ms; edge queries
at 1M measured 4.41 ms sparse path, 5.81 ms medium prefix, 4.55 ms zero, 0.19
ms non-ASCII zero, 18.72 ms dense non-ASCII and 51.46 ms for an underscore
phrase of two common words (4,124 matches, just over the 50 ms p95 budget).
The 20 / 50 ms budgets are met on the 500-query word set at 1M on this PC;
cold start (400–427 ms against 300 ms), warm open (267–281 ms against 100 / 40
ms) and window memory (81–112 MB against 90 MB; five of six readings over) still
miss at 1M; those app numbers are from the Today-cap build and were not
re-measured after the search and rank fix (no app UI code changed). Timeline
and old-schema migration on 1M are not measured; MFT remains unproven without
Administrator. The full tables are in `PERF.md`, "1,000,000-file scan",
"1,000,000-file search, rank and app" and "1M search and rank after the bounded
walk".

On 18 December 2026 the 1M index was rebuilt on the final build. A morning
pass measured scan 87.67 s cold / 15.21 s warm, search p50 0.59–0.60 / p95
0.70–0.71 ms, 30-query p95 0.83 ms, rank 4,272.9 ms for 1,020,000 rows,
Timeline 200 pages of 200 rows over 1,000,000 events p95 1.671 ms with 0
duplicates (scan events; one shared timestamp, no sessions), and the edge
phrase `flint_cloud` 37.16–37.58 ms in clean runs after medium match sets
began walking `files_ranked` with a 16,384-row cap and an id-set join
fallback. A follow-up pass cached the live file count in
`meta['files.live_count']`, cached each project's rank score in
`projects.score` with `projects_today` and `projects_alive` covering indexes
for Today, and overlapped the warm data read with GPU attach. On the fresh
final-build 1M index, measured while the PC ran 2–2.8x slower late in the day:
scan 188.21 s cold / 29.97 s warm (morning prior build 68.46 / 14.79 s), search
p50 0.60 / p95 0.69 ms, 30-query p95 0.66 ms (30 of 30), rank 8,254.1 ms
(morning 4,275.9 ms), Timeline p50 1.030 / p95 1.672 ms with 0 duplicates,
edge `flint_cloud` 40.60 ms on the loaded run. In the app, row load is 2–5 ms
(was 33–40 ms) and Today read is 2–9 ms (was 16–27 ms after `last_alive`,
53–55 ms before). Final six probes: window memory 67.5–84.8 MB (0 of 12
readings over 90 MB), but earlier same-build probes reached 90.2–94.9 MB
against the 90 MB budget; cold 199–442 ms under load (two over 300; earlier
final-build probes 162–234 ms); warm open still misses 100 / 40 ms (morning
probes 117–296 ms; same-state A/B old 380–384 → new 256–284 ms; loaded final
probes 263–388 ms plus one 1,262 ms stall). Old-schema migration on 1M was
timed once at 43 ms load on first open; scroll frames are still not measured.
The full table is in `PERF.md`, "1M app pass".

A search follow-up on 18 Dec replaced the batched medium-set walk in
`walk_match_ids` with one streaming query over `files_ranked`. On a paired
synthetic 1M-row SQLite index A/B (20,000 projects, 1M FTS rows, 4,124
`flint_cloud` matches; old/new release bench from commit `ffef48c` and the
change, 3 alternating runs each with `--queries 100`; the full 1M disk corpus
was removed before this pass), the `flint_cloud` median fell from 14.89 to
6.73 ms (range 6.62–6.80; 2.2x faster). Unchanged paths stayed within
run-to-run noise: sparse 14.75 → 15.02 (+0.27 ms, +1.8%, ranges overlap),
medium 16.74 → 16.79, zero 16.25 → 16.04, non-ASCII zero 0.15 → 0.09, dense
non-ASCII 28.80 → 28.76 ms; no edge median worsened by more than 2%. The final
100k gate passed 12 of 12 with edge `flint_cloud` 3.88 ms and search p50 0.65 /
p95 0.91 ms. The full-corpus 1M search was not re-run after this change. The
full table is in `PERF.md`, "Search underscore phrase follow-up".

### 15.6 Toolchain

gpui 0.3.0 needs Rust 1.100 or newer. Tested here on 14 December 2026: the PC had 1.97.1, and the build failed in `gpui-macros` with `E0658 trim_prefix_suffix`. After `rustup update stable` (1.100.1) the build passes. The project pins the version in `rust-toolchain.toml`, so every build uses the same one.

### 15.7 The escape hatch

`filex-core` has no UI code. If GPUI fails us, the window can be rebuilt in Tauri without touching the index, the ranking, the ledger or the Wake queue. That is why the engine stays free of UI types.

---

## 16. Crates we publish

Three rules:

1. Build the app first. Extract a crate only when Filex needs the thing.
2. Publish only if the crate is useful to someone who does not use Filex.
3. Do not publish before v0.2. A published name is hard to take back.

Names below were checked free on crates.io on 14 December 2026.

| Crate | What it does | Why Filex needs it | State, 16 Dec 2026 |
|---|---|---|---|
| `gpui-hotkey` | Register a global key, and wake a GPUI app from another thread | Ctrl+Shift+Space | Deferred: the hidden shell window already gives the key its main-thread hop, with no crate (W4) |
| `gpui-panes` | Resizable side panels, width remembered, 120 ms motion | Every screen | Built as a workspace crate `crates/gpui-panes` in W7, not published; used for the sidebar |
| `gpui-notify` | Windows toast with the app identity set correctly | Wake cards | Not started |

The hard part of `gpui-hotkey` is not the key. It is that the key arrives on a system thread, and GPUI state can only change on its own thread. The crate hides that hop. The shell window solves the same problem inside the app today.

The hard part of `gpui-notify` is the Windows App User Model ID. A toast with no identity shows as an unknown app, or does not show at all.

Already taken. Use these, do not rebuild them: `gpui-kit` and `gpui-component` (60+ widgets), `gpui-tray`, `gpui-motion`, `gpui-base`.

---

## 17. Lean rules

Light and fast is a set of rules, not a hope. Every rule below is in the code today, or it is marked as a test to run.

| Rule | Why | State |
|---|---|---|
| One process. No helper processes, no browser engine | a second process costs more than every other saving together | done |
| No IPC and no JSON between the engine and the window | a row becomes a `SharedString`; no serialise step at all | done |
| Read once, before the window opens | a frame does no disk work; 0–1 ms empty DB, 12–14 ms on the 100k index after the startup profile | done (each screen reads when it opens, never in a frame; Today read once, not twice; the cold row read and migration run on one worker thread) |
| Draw only the rows on screen | 100,000 rows cost the same memory as 18 | done (uniform_list on Today, Timeline and Projects; the Today Alive band is capped at 20 cards with an "and N more" link) |
| Free the GPU renderer when the window closes | the window holds about 60 MB; the tray should hold far less | done in W4: tray settles near 35 MB |
| SQLite tuned, not default: WAL, `synchronous=NORMAL`, 8 MB cache, 128 MB mmap, `temp_store=MEMORY` | fewer disk reads, and memory stays fixed | done |
| Keyset paging, never `OFFSET` | `OFFSET 90000` reads 90,000 rows to throw them away | done: timeline pages on (ts, id), search pages on (score, last_seen, id) |
| Index every lookup the first screen makes | one missing index scanned 100,000 events 300 times (12 s) | done: project, Today and list indexes in `db.rs`; Changed today walks `events_seen` and stops after 20 paths |
| Search keeps its speed | a snippet or a sort over 75,000 matches misses the budget | done in W6/W12: FTS5 prefix match checked per row while the ordered index `files_ranked(missing, score DESC, last_seen DESC, id DESC)` is walked; stops at 50 hits; path, project and snippet for the page rows only. 16 Dec: bounded ASCII walk in batches of 256 ranked rows (cap 2,048 candidates), FTS5 probe for non-ASCII rows, match-list path for non-ASCII/underscore tokens and cap misses (up to 8,192 ids sorted by primary-key join), probe walk for dense non-ASCII/underscore, exact FTS5 last; 1M search p50 98.23 → 0.56 ms / p95 179.94 → 0.73 ms in the A/B, 0.59–0.60 / 0.70–0.71 ms on 18 Dec; edge queries 0.13–18.73 ms except an underscore phrase of two common words at 37.16–37.58 ms in clean runs after the 18 Dec medium-set walk (16,384-row cap, id-set join fallback; was 51.46 ms; one loaded run 68.51 ms); the 18 Dec streaming-walk follow-up (one streaming query instead of 512-row batches) cut `flint_cloud` from 14.89 to 6.73 ms median in a paired synthetic 1M-row A/B (3 alternating runs each, `--queries 100`), unchanged sparse/zero/non-ASCII edges stayed within run-to-run noise (sparse +1.8%, ranges overlap), and the final 100k gate edge was 3.88 ms; full-corpus 1M was not re-run after the streaming walk |
| Full LTO, one codegen unit, `panic=abort`, strip | smaller and faster; `Filex.exe` is 9.4 MB with the UI inside | done; 10.22 MB after W5–W24, the polish pass, the speed pass and the startup profile; 10.23 MB after W23; 10.24 MB after the Today Alive cap; 10.25 MB after the bounded search walk and rank transaction; 10.26 MB after the search and rank audit follow-up; 10.25 MB after the rank project-best fix; 10.26 MB after the Today last-alive cache and medium-set walk; 10.28 MB after the 18 Dec follow-up (cached live count, project score cache, overlapped read; undo transaction); 10.28 MB (10,781,696 bytes) after the search streaming follow-up; 10.29 MB (10,786,816 bytes) after the folder picker; 10.29 MB (10,791,424 bytes) after the duplicate view change |
| Hash a file only when its size or time changed | hashing is the most expensive step in a scan | done |
| Store old bytes once per content hash | ten copies of one file cost one | done; oldest-first prune inside the budget, else a `no copy` line |
| USN journal first, folder watch second, full walk last | the journal is one read of a log; a walk touches every file | done (v0.1): journal, ReadDirectoryChangesW fallback, walk; MFT fast path behind `--mft` needs Administrator |
| Nothing is lost in silence | a change must end in a ledger line or a clear mark | done: ledger, catch-up paths, nightly check report, `no copy` marks |

Two things this project will not do, because they cost more than they save: a second process for search, and a copy of a file into a private store.

The renderer floor was measured in W4: a closed window returns the tray to about 35 MB
working set (40 MB budget). The window itself stays at 58–60 MB against a 90 MB
budget. The open law is still a miss: warm reopen is 118–155 ms in W4 and
138–164 ms in the 16 December startup profile against 100 ms, because GPUI
rebuilds the D3D11 device (94–102 ms alone) and then creates the window and
renderer (46–59 ms). App data on the 100k index is now 12–14 ms of that, down
from two ~10 s Today reads. On 16 Dec the 100k control measured 203–256 ms and
the 1M index 267–281 ms warm (400–427 ms cold against 300 ms); window working
set on 1M was 81–112 MB against 90 MB, 62.5–69.5 MB on the 100k control. On
18 Dec follow-up on the rebuilt 1M index, row load is 2–5 ms and Today read is
2–9 ms; GPU attach and window setup now dominate warm open. Warm open still
misses 100 / 40 ms: morning probes 117–296 ms; same-state A/B old 380–384 →
new 256–284 ms (GPU attach about 100 ms quiet, 220–263 ms under load, also on
an empty database); loaded final probes 263–388 ms plus one 1,262 ms stall.
Window working set was 67.5–84.8 MB in the final six probes (0 of 12 readings
over 90 MB), but earlier same-build probes reached 90.2–94.9 MB, so the 90 MB
budget still misses in some runs. Cold was 162–234 ms in earlier final-build
probes and 199–442 ms in the loaded final six (two over 300 ms). Search and the
30-query set meet their budgets on the fresh final-build index (p50 0.60 /
p95 0.69 ms; 30-query p95 0.66 ms), the edge phrase `flint_cloud` is 40.60 ms
on the loaded run (37.16–37.58 ms clean earlier), and rank took 8,254.1 ms for
1,020,000 rows under about 2x load (4,275.9 ms in the morning; 10.04 s in the
16 Dec A/B; §15.5).

---

## 18. When this gets built

`ROADMAP.md` holds the six-month plan: 26 weeks, one gate a month, and the speed guard that keeps §15.1 true. `PERF.md` holds the weekly numbers. The design decides what is true; the roadmap decides when it becomes true; the perf log decides whether it stayed true.

If §13 and `ROADMAP.md` disagree about order, the roadmap wins. §13 is the shape of the product; the roadmap is the promise of a date. One exception is named in the roadmap §8: the shell namespace extension is cut from 1.0.

**Completion state, 18 December 2026.** W1–W24 are built or partly built, with named gaps:
the engine, the watcher paths, the shell, all six screens, the speed guard, the
scale tools, the snapshot budget with restore preview, apps, live collections,
duplicates, first-run, crash note, update manifest check, backup and export,
error paths (locked, read-only, simulated-full and corrupt index, missing folder
and journal volume; clean CLI lines; an index-error banner in the window),
"why this is here", writer confidence, the keys sheet, the About speed panel,
the privacy page and the installer sources. What remains for 1.0: build and
sign the MSI and test install, upgrade and uninstall on a clean VM; fix or
record the two remaining 1M app misses, still open after the 18 Dec follow-up
(warm open 117–296 ms morning and 263–388 ms plus one 1,262 ms stall in loaded
final probes against 100 / 40 ms; window memory 67.5–84.8 MB in the final six
probes but earlier same-build probes reached 94.9 MB against 90 MB; cold
162–234 ms in earlier final-build probes and 199–442 ms in the loaded final six);
write 30 real user queries and tune Rank against them; the embedding spike
(decision for 1.0 is no); Narrator and system text scale/contrast; battery,
4 GB laptop and two-machine gate runs; the ten-person beta; a second machine,
CPU measurement and the signed release. 131 tests pass; three release gate
runs on the final 18 Dec build pass 12 of 12 each under outside load (nineteen
on 16 Dec also passed). On the fresh final-build 1M index, search (p50 0.60 /
p95 0.69 ms), the 30-query set (p95 0.66 ms, 30 of 30 sensible), rank
(8,254.1 ms for 1,020,000 rows under about 2x load; 4,275.9 ms morning) and
Timeline (200 pages of 200 rows over 1M events p95 1.672 ms, 0 duplicates)
are measured; the edge phrase `flint_cloud` is 40.60 ms on the loaded full-corpus
run (37.16–37.58 ms clean earlier), and a streaming-walk follow-up cut it from
14.89 to 6.73 ms median in a paired synthetic 1M-row A/B and measured 3.88 ms
on the final 100k gate, with unchanged sparse, zero and non-ASCII edges within
run-to-run noise (full-corpus 1M search not re-run after that change); row
load is 2–5 ms (was 33–40 ms) and Today
read is 2–9 ms (was 16–27 ms after `last_alive`, 53–55 ms before); scan is
188.21 s cold / 29.97 s warm while the PC ran 2–2.8x slower (morning prior
build 68.46 / 14.79 s). Old-schema migration on 1M was timed once at 43 ms
load on first open; scroll frames with a person scrolling, the MFT fast path
(needs Administrator) and a real full-disk snapshot run are still not proven;
60 fps duplicate or Timeline scrolling is not proven, though the duplicate
view's 10,000-group / 30,000-file / 40,000-row data load took 95.57–106.18 ms
over three headless runs (shared core row builder).
The truth for every week is in `ROADMAP.md` and `PERF.md`.
