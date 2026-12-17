# Filex

**You cannot lose work silently.**

Filex is a local-first workspace for Windows. It watches the folders you choose, remembers what you were doing, and asks before anything goes quiet. Your files stay where they are.

[Website](https://filex-9a9bz1.freebuff.site/) · [How it works](https://filex-9a9bz1.freebuff.site/how.html) · [Why](https://filex-9a9bz1.freebuff.site/why.html) · [Privacy](https://filex-9a9bz1.freebuff.site/privacy.html) · [Build log](https://filex-9a9bz1.freebuff.site/blog/) · [Latest post: rank + 1.0 handoff](https://filex-9a9bz1.freebuff.site/blog/speed-and-1-0.html) · [GitHub](https://github.com/Bindles/filex)

## The promise

A disk can die. A person can delete a folder on purpose. Filex does not pretend otherwise.

The promise is smaller and true: **if a thing goes away, Filex tells you, keeps a copy where it can, and asks you what to do. Nothing disappears in silence.**

## Quick start

Rust 1.100 is pinned in `rust-toolchain.toml`. Run these commands from the repo root in PowerShell or Git Bash:

```powershell
cargo build --release
powershell.exe -ExecutionPolicy Bypass -File installer/install.ps1
```

The script installs for one user and needs no admin rights. Start Filex from the Start Menu. The installed app is `%LOCALAPPDATA%\Filex\bin\Filex.exe` and the installed CLI is `%LOCALAPPDATA%\Filex\bin\filexd.exe` (PowerShell: `& "$env:LOCALAPPDATA\Filex\bin\Filex.exe"`; Git Bash: `"$LOCALAPPDATA/Filex/bin/Filex.exe"`). The WiX source for a per-user MSI is in `installer/filex.wxs`; it was not built or signed on this machine.

**Uninstall:** open Settings > Apps > Installed apps > Filex, or from the repo run `powershell.exe -ExecutionPolicy Bypass -File installer/uninstall.ps1 -Purge`. The `-Purge` flag also removes the index in `%LOCALAPPDATA%\Filex`. Without `-Purge`, the index stays. Your own files are never moved.

**First run:** start `Filex.exe`, then press `Ctrl+K` and choose *Add watched folder*. Or use the command line:

```bash
./target/release/filexd.exe scan "C:\Users\you\Projects"
./target/release/filexd.exe roots add "C:\Users\you\Projects"
./target/release/filexd.exe watch
./target/release/Filex.exe
```

`filexd watch` catches up from the stored journal place, then follows the journal. A change on disk becomes a row and a ledger line in about a millisecond. `filexd log` shows what happened.

`Filex.exe` reads `%LOCALAPPDATA%\Filex\filex.db` unless `FILEX_DB` points elsewhere. It runs one instance per session. Closing the window leaves Filex in the tray and releases the GPU session. Press `Ctrl+Shift+Space` or use the tray icon to reopen it. Quitting is in the tray menu.

## What works today

Filex is built through W24 of the roadmap, with named gaps. This table says what works now.

| Part | State |
|---|---|
| Index, file identity, projects, sessions, rank, Wake queue, ledger | Works. SQLite index is local; files stay in place. |
| NTFS change journal reader | Works without admin: 28.5M records/s. Watcher turns changes into rows and ledger lines; 0 lost in a 4,000-file bench. |
| Six-screen GPUI window | Works: Today, Timeline, Projects, Search/palette, Rescue, Inbox. Resizable sidebar (`gpui-panes`); one window, one process. |
| Search and palette (`Ctrl+K`) | Works: FTS5 prefix, ranked by score then recency, keyset pages of 50, grouped files/projects/notes/actions, marked snippets, "why this is here" line on each result. |
| Timeline | Works: virtualised days, sessions and events; app keyset pages of 400; bench 200-event pages cost 0.16–0.22 ms p95 in the latest clean gates. |
| Pause and Resume | Works: tray item, `Ctrl+Shift+P` / `Ctrl+Shift+R`, resume point (project, open files, one line), Resume screen. |
| Undo | Works for every ledger line: Recycle Bin first for a delete, then a saved copy, else a clear `no copy` mark. |
| Inbox | Works: `Ctrl+Shift+Space` writes one line to a monthly note and the index at once. |
| Foreground window watcher | Works: opens, session length (estimated is marked *estimated*), writer attribution with confidence. |
| Watch folders, exclusions and rescan | Works: `filexd roots`, `filexd exclude`, `Ctrl+K` *Add watched folder*, and targeted `filexd rescan`. |
| Fallback watcher (no journal) | Works: `filexd watch --fallback <folder>` with `ReadDirectoryChangesW`; the app starts it for roots without a readable journal. |
| Catch-up and nightly check | Works: four named catch-up paths (forward, wrapped, recreated, long absence); a nightly disk-versus-index report that fixes nothing. |
| Apps, collections, duplicates | Works in core, CLI and palette: apps seen and unused-app Wake cards; live collections; duplicate groups by content hash (never merged). |
| Wake review | Works: work quiet for 21 days gets a card, five answers a week; Keep, Snooze, Let go. |
| Tray, hotkeys, single instance | Works: Open, Pause, Resume, Quit; global hotkeys; second launch wakes the first window. |
| Crash safety and error paths | Works: 10 forced kills / 10 clean restarts / 0 corrupt reads. Locked, read-only, simulated-full and corrupt index cases give one clean message; the app shows an index-error banner. |
| Backup, import, export | Works: `filexd export <file>` writes the whole index to one file; `filexd import <file>` checks integrity and keeps the old index as `.before-import`. |
| First run and update check | Works: Welcome panel in Today, `filexd setup <folder>`, local `crash-note.txt` with Copy button. Update check is off by default and reads local files only; no network. |
| MFT fast path | Built behind `filexd scan --mft`; needs Administrator rights, so it stops cleanly with error 5 on this account. |
| Keys sheet and About speed | Works: `?` opens the keys sheet; palette action About speed shows version, working set MB, open ms and the no-network line. |
| Shell namespace extension | Cut from 1.0 (see `ROADMAP.md` §8). |

## Latest measurements

Measured on one Windows 11 PC on 14–16 December 2026, release build. The full log is [`PERF.md`](PERF.md); the only budgets are in [`bench/budgets.toml`](bench/budgets.toml). This table is a snapshot of the latest clean runs and the earlier 1M index.

| Measure | Result |
|---|---|
| Tests and gate | 121 tests pass. 19 release gate runs on 16 Dec pass 12 of 12 checks each; the latest three clean runs on the rank build pass all checks. Earlier runs and the three outside-load runs are in `PERF.md`. |
| Scan 100,000 files | 4.36–4.53 s cold (4.53, 4.36 and 4.38 s) / 0.96–0.97 s warm in the latest three clean gate runs. |
| Search 100,000 files | 500 queries: p50 0.63–0.64 ms / p95 0.90–0.94 ms in the latest three clean gate runs. |
| Timeline, 100,000 events | 0.159–0.218 ms p95 in the latest three clean gate runs; bench 200-event pages, 0 duplicates. The app uses 400-event pages. |
| Watch | 0 lost, 0 deleted; 1.7 / 1.5 / 1.6 ms from a disk change to a ledger line in the latest three clean gate runs. |
| Rank rescore, 100,000 files | 489.1–504.2 ms in the final three A/B pairs against 622.6–662.7 ms before (median 629.1 → 502.0 ms; seven pairs median 622.6 → 489.1 ms); 100,300 rows. |
| `Filex.exe` on disk | 10.25 MB (10,752,512 bytes). |
| 1M scan (20,000 projects) | 170.81 s cold / 32.26 s warm on the later run; 1,000,000 added, 0 missing. Earlier runs are in `PERF.md`. |
| 1M search | 500 word queries p50 0.58 ms / p95 0.84 ms; 30-query set 30 of 30 sensible, p95 0.72 ms. Both meet the search budgets on the word set. |
| 1M rank | 10.04 s in the earlier same-index A/B; 19.10 s first run (cold pages) and 11.70 s warm rerun. Not re-run after the 16 Dec rank follow-up. |
| 1M app (earlier Today-cap build) | Cold start 400–427 ms, warm open 267–281 ms, working set 81–112 MB. These miss the budget rows in `bench/budgets.toml`. Today load is 55 ms; Today's Alive band is capped at 20 cards (cut memory from 746–763 MB). |
| 100k app and memory | Cold start 292–300 ms on the bench index; warm open 138–164 ms; window memory 62.5–69.5 MB; tray settles near 35 MB. |
| Change journal read | 28.5M records/s. |

The latest speed pass made rank rescore about 20% faster on 100,000 files. It computes each project's best score in the file loop, scans files in id order with `NOT INDEXED`, updates `files.score` in the same loop, and reuses one cached upsert statement. The output matches the old code: same 100,300 rows, max score delta 1.1e-6 from a timestamp difference, 0 file-score mismatches. See [`docs/blog/speed-and-1-0.html`](docs/blog/speed-and-1-0.html) for the full story.

## Keys in the window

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

## Command line

`filexd` has 37 commands. Common ones:

```bash
./target/release/filexd.exe today          # continue, alive, changed today, wake
./target/release/filexd.exe rescue         # missing files, no copy marks, default answers
./target/release/filexd.exe check          # nightly disk-versus-index report (fixes nothing)
./target/release/filexd.exe wake --history # past Keep / Snooze / Let go answers
./target/release/filexd.exe clock --once   # run the due periodic jobs once
./target/release/filexd.exe apps           # programs seen, last run and run count
./target/release/filexd.exe collections add notes lantern   # live saved search
./target/release/filexd.exe duplicates     # same content hash, never merged
./target/release/filexd.exe crash-note     # local crash note (no network)
./target/release/filexd.exe export backup.db   # whole index in one file
./target/release/filexd.exe import backup.db   # restore an exported index
./target/release/filexd.exe setup "D:\Work"    # first-run: watch a folder
./target/release/filexd.exe scan "D:\Work" --mft   # MFT fast path (needs Administrator)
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

- **Roots.** `filexd roots add|remove <folder>` changes the watched folders. Scan and watch honor them. In the window, `Ctrl+K` → *Add watched folder* adds one too.
- **Exclusions.** `filexd exclude add|remove <pattern>` adds a skip pattern: a folder or file name, a path prefix, or a name with `*` wildcards. Case does not matter. A scan skips excluded folders and files; watch and fallback drop new changes under them. An exclusion is a skip rule, not a delete rule: an old row stays in the index until a later scan marks it missing.
- **Fallback watcher.** A network share, a non-NTFS disk, or a volume whose journal cannot be opened cannot use the journal reader. `filexd watch --fallback <folder>` uses `ReadDirectoryChangesW` (raw Win32 calls, no new crate), writes ledger lines with source `fallback`, and never touches the journal cursor. The app starts this watcher for roots without a readable journal and walks them once at startup.
- **Rescan.** A journal gap queues all watched roots; a fallback buffer overflow queues that folder. `filexd rescan` walks queued branches; `filexd rescan <folder>` adds one folder to the queue and walks the queue. A fallback overflow writes one `gap` line first.

## Limits today

- **1M app budgets still miss.** Cold start 400–427 ms, warm open 267–281 ms and window memory 81–112 MB come from the earlier Today-cap build. GPUI rebuilds the D3D11 device (93–97 ms) and the window renderer (46–59 ms) on reopen. Keeping the device would hold about 56 MB in the tray, over its budget.
- **1M rank was not re-run** after the rank follow-up; the last 1M readings are 10.04 s in the A/B and 11.70 s warm rerun.
- **One search edge case is over budget at 1M.** The underscore phrase `flint_cloud` took 51.46 ms (4,124 matches). Dense non-ASCII or underscore queries with more than 8,192 matches still use the exact FTS5 query.
- **Timeline and old-schema migration on 1M are not measured.** Scroll frames with a person scrolling are not measured. The duplicate view is capped at 50 groups × 8 paths; 10,000 rows at 60 fps is not measured.
- **The MFT success path is not measured** (needs Administrator). A real full disk snapshot and a real network share fallback are not tested.
- **The app's journal watcher follows the system drive only.** Another NTFS volume needs `filexd watch --volume <drive>`. A journal gap still walks every root.
- **No folder picker in the window.** Add roots from `Ctrl+K` or the CLI.
- **The MSI is not built or signed.** Clean-VM install, a second machine, battery, low-RAM laptop, Narrator/text-scale pass and the ten-person beta are still open.

## The speed guard

```bash
cargo build --release
./target/release/filex-bench.exe make      # build the 100,000-file corpus once
./target/release/filex-bench.exe gate      # exit 1 if a budget is missed
./target/release/filex-bench.exe queries   # run the 30-query set
```

Budgets live only in [`bench/budgets.toml`](bench/budgets.toml). A budget change needs a written reason in `PERF.md`. A change may not make a number worse by more than 10%.

## 1.0 roadmap and handoff

The code is feature-complete through W24. What remains for 1.0 is packaging, proof and a small set of measured misses. In order:

1. Build and sign `Filex.msi` from `installer/filex.wxs`; test install, upgrade and uninstall on a clean VM.
2. Rebuild a 1M index on the current build and re-measure search, rank, the app and Timeline.
3. Fix or record the three 1M app misses: cold start, warm open and memory. GPUI rebuilds the D3D11 device and window renderer on reopen; profile Today on a rebuilt 1M index before editing.
4. Test 30 real queries; the current set is synthetic (30 of 30 pass).
5. Run a second machine, low-RAM laptop, battery and idle-CPU check.
6. Do the Narrator and text-scale pass.
7. Run the ten-person beta, then tag and publish 1.0.

The detailed handoff is [`ROADMAP.md` §10](ROADMAP.md#10-10-work-queue-and-handoff--16-december-2026): ordered P0/P1/P2 queue, performance leads, file map, verify commands and rules that do not change. The newest build log is [Build log 04: rank is 20% faster, and the road to 1.0](https://filex-9a9bz1.freebuff.site/blog/speed-and-1-0.html).

## Rules

- **Your files stay where they are.** Filex never moves, renames or deletes on its own. Every write needs a click.
- **The index is local.** SQLite in `%LOCALAPPDATA%\Filex`. No account, no network call, no telemetry.
- **No private copy of your drive.** Old bytes are kept only as undo points, inside a disk budget.
- **It says what it cannot do.** See [what Filex can never do](DESIGN.md#11-what-filex-can-never-do).

## Docs

- [`docs/`](docs/index.html): source of the [live site](https://filex-9a9bz1.freebuff.site/), with the how, why and privacy pages and the [build log](https://filex-9a9bz1.freebuff.site/blog/).
- [`DESIGN.md`](DESIGN.md): the spec, the promise and the limits.
- [`ROADMAP.md`](ROADMAP.md): 26 weeks, six gates, the 1.0 work queue and the handoff (§10).
- [`PERF.md`](PERF.md): the numbers, week by week.
- [`bench/budgets.toml`](bench/budgets.toml): the only copy of every budget.
- [`installer/README.md`](installer/README.md): MSI and PowerShell install steps.

## License

MIT. See [`LICENSE`](LICENSE).
