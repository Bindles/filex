# Filex — the system that makes losing work impossible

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

### Today
- **Continue** — up to six cards. Each card is a project you are working on, ranked.
- **Wake** — the next five cards from the Wake queue (§8). Two buttons on each: *Keep*, *Let go*.
- **Apps** — the small apps you built and can still run. Each one has a **Run** button and the last time you ran it.

### Timeline
Vertical time. Scroll down to go back. Blocks are **sessions**: bursts of work with less than 20 minutes between events.
Four zooms: **Hour → Day → Week → Quarter**. A block shows what changed, which project, how long, and which tool wrote the files. One button on each block: **Resume**.

### Project
One card per project. A project is found by markers: `.git`, `Cargo.toml`, `package.json`, `pyproject.toml`, `*.sln`, `*.code-workspace`.
The card shows the root, the last session, the files that changed most, and the open threads: loose notes, half-done branches, uncommitted work.

### Search
One bar. Type a name, a word from inside a file, or a plain question. Results are ranked by Rank, not by path.
Filters appear as chips after the search: *this project*, *last month*, *written by an agent*, *type: note*. You do not set filters before you search.

### Rescue
The Wake queue in full, plus every past decision. This is where the rules live. Today only shows the next five cards; this screen owns the queue.

### Inbox
Every idea needs a door with no step. Press **Ctrl+Shift+Space** in any app. A line opens. Type one line. Press Enter. Done.
The line is saved as a note with a time and the project you were in. It enters the index at once. It appears on Today and in the project card. Nothing needs a title, a folder or a save dialog.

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

**Read events.** A filesystem journal records writes, not reads. Filex gets opens from a small watcher that reads the active window title and the process name, and matches them against the index. That is also where session length comes from. If the watcher is blocked, Filex works from writes and modified times and says so on screen.

**Copies of old bytes.** A change record arrives after the new bytes are on disk, so the old ones are already gone. Filex takes a **checkpoint** instead: when a file is opened, or gets its first write of the day, Filex copies the current bytes. That copy is the undo point for the next change. Copies are stored once per content hash, so ten copies of the same file cost one. At most one checkpoint per file per hour. For a real delete, Filex first tries the Recycle Bin. When neither works, the ledger line stays and says "no copy".

**Catching up after downtime.** The USN journal is a ring: it wraps and drops old records. Filex stores the last record it read. On start it compares:
- Same journal, record still present → read forward, nothing is missed.
- Journal was reset or wrapped → walk modified times, then hash the changed files.
- The app was closed for days → the same walk on start, plus one full disk-to-index check at night.

That is how a week away does not create a hidden hole.

---

## 10. What Filex stores

Local SQLite. No cloud. No account.

```sql
projects(id, name, root, marker, color, confidence, pinned, app_id)
files(id, fid, volume, path, size, mtime, ext, hash, project_id, pinned)
      -- fid = NTFS file reference number. It survives a move or a rename, so the
      -- ledger, Wake and Rank stay attached to the same file.
events(id, ts, kind, source, file_id, from_path, session_id, writer)
      -- kind: open, write, move, delete, rename
      -- source: usn, watcher, recent, user, bin
sessions(id, start, end, project_id, label, note, confidence)
resume_points(id, ts, session_id, project_id, open_files, last_note, last_commands)
snapshots(id, file_id, ts, blob_hash, reason)
blobs(hash, bytes, refcount)          -- one copy per content, shared by many files
wake(id, file_id, due_at, state, snoozes, decided_at)
rank(id, target_kind, target_id, score, updated_at)
inbox(id, ts, text, project_id, note_path)
apps(id, project_id, name, run_cmd, last_run)
meta(key, value)                       -- last usn, journal id, budget, exclusions
```

Full text search: SQLite FTS5 (its built-in text index). Tantivy only above about ten million documents.

Disk budget for copies: 2% of the volume, 20 GB maximum by default, 90 days by default. Old ones go first, oldest first. The ledger line stays, so the system still says what happened.

Builder of each file: the `events.writer` column keeps the tool per change, so the timeline can group a block by tool. A file does not keep one writer; each change does.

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

- **Ctrl+K** — search, from any screen
- **Ctrl+Shift+Space** — inbox. Write one line anywhere
- **Ctrl+Shift+P** — pause the current session
- **Ctrl+Shift+R** — resume the last session
- **Ctrl+Z** — undo the last ledger line

---

## 13. Build order

**v0.1 — the promise**
1. Schema, `fid` identity, index.
2. USN watcher, `notify` fallback, stored last USN, start-up catch-up.
3. Foreground window watcher for opens and session length.
4. Checkpoints, blobs, ledger, Undo.
5. Project detection by markers.
6. Timeline with sessions and Resume.
7. Pause and Resume points.
8. Wake queue and the weekly review.
9. Inbox.

**v0.2 — the reach**
- Shell namespace extension, so Filex appears in other apps' Open and Save dialogs.
- Saved collections and duplicate awareness.
- Apps: run and last-run tracking.

**v0.3 — the intelligence**
- Local model for plain-question search, then optional AI.
- Agent awareness: group files by the tool that wrote them.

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
| `Filex.exe` on disk | 9.16 MB | — |
| `filexd.exe` on disk | 2.09 MB | — |

The important number: 18 rows and 100,000 rows cost the same memory, about 60 MB. The rows are almost free. **The fixed cost is the GPU renderer and the font atlas.** So the list can grow and memory will not follow it.

That also means 60 MB is a floor today, not a result of the list. To sit inside the tray budget with no window, the renderer has to be released when the window closes. That is the W4 spike in `ROADMAP.md`, not a guess.

### 15.2 Why not Tauri

A Tauri window is a Chromium page. It has its own processes, and they stay alive while the window hides in the tray. Measured in other Windows apps: about 170 MB hidden, about 37 MB with the page suspended, nothing when the page is destroyed. But a destroyed page costs 200 to 400 ms to build again on the next hotkey press.

So Tauri forces a choice between two rules. Warm page: fast open, but 170 MB all day. Cold page: light, but slow open. Filex needs both: under 100 ms warm, and inside the tray budget in `bench/budgets.toml`.

A GPUI window is drawn by Filex itself, on the GPU. There is no second engine and no second process. A window costs a few MB, and closing it frees almost all of that.

### 15.3 What GPUI does not give us

| Need | State in gpui 0.3.0 | Plan |
|---|---|---|
| Tray icon | Not in core | Use the `gpui-tray` crate. Check it first |
| Global hotkey | Not in core | Use `global-hotkey`, plus work to wake the app from its thread |
| Windows toast | Not in core | Build it, or use a crate (§16) |
| Text input with IME | In core, but the widget is yours | Use `gpui-component`, or write one field |
| Lists, tables, buttons | Not in core | `gpui-component` from GPUI Kit: 60+ components |
| Screen reader | AccessKit, added May 2026, new | Test with Narrator early, not at the end |

The price is weeks of shell work that Tauri gives free. We accept the price. We pay part of it back with crates (§16).

The ecosystem is bigger than it was in mid 2026, so the price is lower than first thought: `gpui-component` has 60+ styled widgets and over a million downloads, and `gpui-tray`, `gpui-base` and `gpui-motion` already exist. The gap is narrow now. It is the hotkey hop and the toast identity that nobody has covered well.

### 15.4 Toolchain

gpui 0.3.0 needs Rust 1.100 or newer. Tested here on 14 December 2026: the PC had 1.97.1, and the build failed in `gpui-macros` with `E0658 trim_prefix_suffix`. After `rustup update stable` (1.100.1) the build passes. The project pins the version in `rust-toolchain.toml`, so every build uses the same one.

### 15.5 The escape hatch

`filex-core` has no UI code. If GPUI fails us, the window can be rebuilt in Tauri without touching the index, the ranking, the ledger or the Wake queue. That is why the engine stays free of UI types.

---

## 16. Crates we publish

Three rules:

1. Build the app first. Extract a crate only when Filex needs the thing.
2. Publish only if the crate is useful to someone who does not use Filex.
3. Do not publish before v0.2. A published name is hard to take back.

Names below were checked free on crates.io on 14 December 2026.

| Crate | What it does | Why Filex needs it |
|---|---|---|
| `gpui-hotkey` | Register a global key, and wake a GPUI app from another thread | Ctrl+Shift+Space |
| `gpui-panes` | Resizable side panels, width remembered, 120 ms motion | Every screen |
| `gpui-notify` | Windows toast with the app identity set correctly | Wake cards |

The hard part of `gpui-hotkey` is not the key. It is that the key arrives on a system thread, and GPUI state can only change on its own thread. The crate hides that hop.

The hard part of `gpui-notify` is the Windows App User Model ID. A toast with no identity shows as an unknown app, or does not show at all.

Already taken. Use these, do not rebuild them: `gpui-kit` and `gpui-component` (60+ widgets), `gpui-tray`, `gpui-motion`, `gpui-base`.

---

## 17. Lean rules

Light and fast is a set of rules, not a hope. Every rule below is in the code today, or it is marked as a test to run.

| Rule | Why | State |
|---|---|---|
| One process. No helper processes, no browser engine | a second process costs more than every other saving together | done |
| No IPC and no JSON between the engine and the window | a row becomes a `SharedString`; no serialise step at all | done |
| Read once, before the window opens | a frame does no disk work; measured at 2 ms | done |
| Draw only the rows on screen | 100,000 rows cost the same memory as 18 | done |
| Free the GPU renderer when the window closes | the window holds about 60 MB; the tray should hold far less | to test |
| SQLite tuned, not default: WAL, `synchronous=NORMAL`, 8 MB cache, 128 MB mmap, `temp_store=MEMORY` | fewer disk reads, and memory stays fixed | done |
| Keyset paging, never `OFFSET` | `OFFSET 90000` reads 90,000 rows to throw them away | to do |
| Full LTO, one codegen unit, `panic=abort`, strip | smaller and faster; `Filex.exe` is 9.16 MB with the UI inside | done |
| Hash a file only when its size or time changed | hashing is the most expensive step in a scan | done |
| Store old bytes once per content hash | ten copies of one file cost one | done |
| USN journal first, folder watch second, full walk last | the journal is one read of a log; a walk touches every file | to do (v0.1) |

Two things this project will not do, because they cost more than they save: a second process for search, and a copy of a file into a private store.

The renderer is the current floor at about 60 MB. The next measurement is a window that closes to the tray. If the renderer is not released, the tray state holds 60 MB, and that breaks the tray budget in `bench/budgets.toml`. The switch is named in `ROADMAP.md` §7.

---

## 18. When this gets built

`ROADMAP.md` holds the six-month plan: 26 weeks, one gate a month, and the speed guard that keeps §15.1 true. `PERF.md` holds the weekly numbers. The design decides what is true; the roadmap decides when it becomes true; the perf log decides whether it stayed true.

If §13 and `ROADMAP.md` disagree about order, the roadmap wins. §13 is the shape of the product; the roadmap is the promise of a date. One exception is named in the roadmap §8: the shell namespace extension is cut from 1.0.
