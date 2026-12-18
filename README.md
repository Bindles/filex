# Filex

**You cannot lose work silently.**

Filex is a local-first workspace for Windows. It watches the folders you choose, remembers what you were doing, and asks before anything goes quiet. Your files stay where they are.

[Website](https://filex-9a9bz1.freebuff.site/) · [How it works](https://filex-9a9bz1.freebuff.site/how.html) · [Why](https://filex-9a9bz1.freebuff.site/why.html) · [Privacy](https://filex-9a9bz1.freebuff.site/privacy.html) · [Build log](https://filex-9a9bz1.freebuff.site/blog/) · [Latest post: the underscore phrase meets its budget](https://filex-9a9bz1.freebuff.site/blog/build-log-07.html) · [GitHub](https://github.com/Bindles/filex)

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

**First run:** start `Filex.exe`, then click *Choose a folder...* in the Welcome panel. You can also press `Ctrl+K`, choose *Add watched folder*, type a path or press `Tab` to browse. Or use the command line:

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
| Timeline | Works: virtualised days, sessions and events; app keyset pages of 400; bench 200-event pages cost 0.184–0.194 ms p95 in the morning clean gates (18 Dec), 0.321–1.605 ms p95 in the loaded final-build gates, and 1.672 ms p95 over 1,000,000 events with 0 duplicates. |
| Pause and Resume | Works: tray item, `Ctrl+Shift+P` / `Ctrl+Shift+R`, resume point (project, open files, one line), Resume screen. |
| Undo | Works for every ledger line: Recycle Bin first for a delete, then a saved copy, else a clear `no copy` mark. |
| Inbox | Works: `Ctrl+Shift+Space` writes one line to a monthly note and the index at once. |
| Foreground window watcher | Works: opens, session length (estimated is marked *estimated*), writer attribution with confidence. |
| Watch folders, exclusions and rescan | Works: `filexd roots`, `filexd exclude`, the Welcome *Choose a folder...* native picker, `Ctrl+K` *Add watched folder* (typed path or `Tab` to browse), and targeted `filexd rescan`. |
| Fallback watcher (no journal) | Works: `filexd watch --fallback <folder>` with `ReadDirectoryChangesW`; the app starts it for roots without a readable journal. |
| Catch-up and nightly check | Works: four named catch-up paths (forward, wrapped, recreated, long absence); a nightly disk-versus-index report that fixes nothing. |
| Apps, collections, duplicates | Works in core, CLI and palette: apps seen and unused-app Wake cards; live collections; duplicate groups by content hash (never merged). The app duplicate view shows up to 10,000 groups × 8 paths in a virtual list. |
| Wake review | Works: work quiet for 21 days gets a card, five answers a week; Keep, Snooze, Let go. |
| Tray, hotkeys, single instance | Works: Open, Pause, Resume, Quit; global hotkeys; second launch wakes the first window. |
| Crash safety and error paths | Works: 10 forced kills / 10 clean restarts / 0 corrupt reads. Locked, read-only, simulated-full and corrupt index cases give one clean message; the app shows an index-error banner. |
| Backup, import, export | Works: `filexd export <file>` writes the whole index to one file; `filexd import <file>` checks integrity and keeps the old index as `.before-import`. |
| First run and update check | Works: Welcome panel in Today with the native folder picker, `filexd setup <folder>`, local `crash-note.txt` with Copy button. Update check is off by default and reads local files only; no network. |
| MFT fast path | Built behind `filexd scan --mft`; needs Administrator rights, so it stops cleanly with error 5 on this account. |
| Keys sheet and About speed | Works: `?` opens the keys sheet; palette action About speed shows version, working set MB, open ms and the no-network line. |
| Shell namespace extension | Cut from 1.0 (see `ROADMAP.md` §8). |

## Latest measurements

Measured on one Windows 11 PC on 14–18 December 2026, release build. The full log is [`PERF.md`](PERF.md); the only budgets are in [`bench/budgets.toml`](bench/budgets.toml). This table is a snapshot of the latest clean runs and the 1M index rebuilt on 18 December.

| Measure | Result |
|---|---|
| Tests and gate | 131 tests pass (115 core, 6 gpui-panes, 4 app, 1 crash, 5 CLI). Three gate runs on the 18 Dec app-pass build pass 12 of 12 checks each under outside load (scan 4.37–10.21 s cold / 1.57–2.03 s warm); morning clean gates on the prior build were 3.77–3.85 s / 0.87–1.04 s. A final 100k gate after the search streaming follow-up passed 12 of 12 (scan 5.30 s cold / 1.16 s warm, search p50 0.65 / p95 0.91 ms, edge `flint_cloud` 3.88 ms, timeline p95 0.303 ms, binary 10.28 MB). A gate on the final build also passed 12 of 12 (binary 10.29 MB). Loaded runs are in `PERF.md`. |
| Scan 100,000 files | 3.77–3.85 s cold / 0.87–1.04 s warm in the three clean gate runs on 18 Dec. |
| Search 100,000 files | 500 queries: p50 0.57–0.58 ms / p95 0.73–0.79 ms in the three clean gate runs on 18 Dec. |
| Timeline, 100,000 events | 0.184–0.194 ms p95 in the three clean gate runs on 18 Dec; bench 200-event pages, 0 duplicates. The app uses 400-event pages. |
| Watch | 0 lost, 0 deleted; 1.2–1.3 ms from a disk change to a ledger line in the three clean gate runs on 18 Dec. |
| Rank rescore, 100,000 files | 489.1–504.2 ms in the final three A/B pairs against 622.6–662.7 ms before (median 629.1 → 502.0 ms; seven pairs median 622.6 → 489.1 ms); 100,300 rows. |
| `Filex.exe` on disk | 10.29 MB (10,791,424 bytes on the final build, after the duplicate view change). |
| 1M scan (20,000 projects) | Fresh final-build index: 188.21 s cold / 29.97 s warm while the PC ran 2–2.8x slower than in the morning, 1,000,000 added, 0 missing. That morning the prior build took 68.46 / 14.79 s on the same corpus; earlier clean runs 87.67 / 15.21 s and 74.1–75.4 s / 14.7–16.7 s. |
| 1M search | Fresh final-build index before the search streaming follow-up: 500 word queries p50 0.60 ms / p95 0.69 ms; 30-query set 30 of 30 sensible, p95 0.66 ms. Edge phrase `flint_cloud` took 40.60 ms on the loaded run (37.2–37.6 ms clean earlier; was 51.46 ms). Follow-up paired A/B on a synthetic 1M-row index (same schema, 4,124 matches; full 1M corpus was removed; old/new release bench from commit `ffef48c` and the change, 3 alternating runs each with `--queries 100`): `flint_cloud` 14.89 → 6.73 ms median (2.2x faster), sparse 14.75 → 15.02 (+1.8%, ranges overlap, unchanged path), medium 16.74 → 16.79, zero 16.25 → 16.04, non-ASCII zero 0.15 → 0.09, dense non-ASCII 28.80 → 28.76 ms; no edge median worsened by more than 2%. Final 100k gate edge 3.88 ms. The full-corpus 1M search was not re-run after the streaming walk. |
| 1M rank | 8,254 ms for 1,020,000 rows on the fresh final-build index under about 2x load (4,276 ms in the morning on the prior build); was 10.04 s in the 16 Dec A/B and 11.70 s on a warm rerun. |
| 1M Timeline | Fresh final-build index: 200 pages of 200 rows over 1,000,000 events, p50 1.030 ms / p95 1.672 ms / max 2.401 ms, 0 duplicates (morning prior build 0.870 / 1.512 ms). Bench pages over scan events (one shared timestamp, no sessions). |
| 1M app (final build) | Row load 2–5 ms (was 33–40 ms), Today read 2–9 ms (was 16–27 ms after `last_alive`, 53–55 ms before). Final six probes: working set 67.5–84.8 MB (0 of 12 readings over 90 MB; earlier same-build probes reached 90.2–94.9 MB, so the 90 MB budget still misses in some runs) and cold start 199–442 ms under load (two over 300; earlier final-build probes 162–234 ms). Warm open still misses 100 / 40 ms: morning probes 117–296 ms; same-state A/B old 380–384 ms → new 256–284 ms; final loaded probes 263–388 ms plus one 1,262 ms stall. |
| 100k app and memory (16 Dec) | Cold start 292–300 ms on the bench index; warm open 138–164 ms; window memory 62.5–69.5 MB; tray settles near 35 MB. |
| Change journal read | 28.5M records/s. |

The 18 December follow-up rebuilt the 1M index on the final build and made three app changes: a cached live file count, a project score cache with two small indexes for Today, and an overlapped warm read. The probe log checked that no extra screen opened during a measurement; the old desktop probe that disabled window input was deleted because it made the window impossible to close or drag. Row load fell to 2–5 ms and Today read to 2–9 ms. Search met its budgets on the fresh 1M index (p50 0.60 / p95 0.69 ms; 30-query p95 0.66 ms) and Timeline stayed at 1.672 ms p95 with 0 duplicates. The fresh 1M scan (188.21 s cold / 29.97 s warm) and rank (8,254 ms) ran while the PC was 2–2.8x slower than in the morning. Warm open and window memory still miss in some runs; both are recorded in [`docs/blog/build-log-06.html`](docs/blog/build-log-06.html). A search follow-up then replaced the batched medium-set walk with one streaming query: on a paired synthetic 1M-row index A/B the edge phrase `flint_cloud` fell from 14.89 to 6.73 ms median while unchanged sparse, zero and non-ASCII edges stayed within run-to-run noise; the final 100k gate measured 3.88 ms, and the full-corpus 1M search was not re-run; see [Build log 07](docs/blog/build-log-07.html). See [`docs/blog/one-million-current.html`](docs/blog/one-million-current.html) for the earlier pass.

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

- **Roots.** `filexd roots add|remove <folder>` changes the watched folders. Scan and watch honor them. In the window, the Welcome *Choose a folder...* button opens the native folder picker. `Ctrl+K` → *Add watched folder* also accepts a typed path, or press `Tab` there to browse.
- **Exclusions.** `filexd exclude add|remove <pattern>` adds a skip pattern: a folder or file name, a path prefix, or a name with `*` wildcards. Case does not matter. A scan skips excluded folders and files; watch and fallback drop new changes under them. An exclusion is a skip rule, not a delete rule: an old row stays in the index until a later scan marks it missing.
- **Fallback watcher.** A network share, a non-NTFS disk, or a volume whose journal cannot be opened cannot use the journal reader. `filexd watch --fallback <folder>` uses `ReadDirectoryChangesW` (raw Win32 calls, no new crate), writes ledger lines with source `fallback`, and never touches the journal cursor. The app starts this watcher for roots without a readable journal and walks them once at startup.
- **Rescan.** A journal gap queues all watched roots; a fallback buffer overflow queues that folder. `filexd rescan` walks queued branches; `filexd rescan <folder>` adds one folder to the queue and walks the queue. A fallback overflow writes one `gap` line first.

## Limits today

- **Warm open and window memory still miss at 1M in some runs.** Warm open takes 117–296 ms in morning probes and 263–388 ms plus one 1,262 ms stall in loaded final probes against 100 / 40 ms. The data load is now 2–5 ms and Today read is 2–9 ms; most of the time is GPUI rebuilding the D3D11 device and the window renderer (GPU attach about 100 ms quiet, 220–263 ms under the afternoon load, also on an empty database). Keeping the device would hold about 56 MB in the tray, over its 40 MB budget. Window memory was 67.5–84.8 MB in the final six probes (0 of 12 readings over 90 MB), but earlier probes on the same build reached 90.2–94.9 MB, so the 90 MB budget still misses in some runs (100k control 62.5–69.5 MB). Cold start was 162–234 ms in earlier final-build probes and 199–442 ms in the loaded final six (two over 300 ms).
- **The underscore search phrase is measured on a synthetic 1M index after the latest change.** In a paired A/B on a 1,000,000-row SQLite index (same schema, 4,124 matches; 3 alternating old/new runs with `--queries 100`), the streaming ranked walk cut `flint_cloud` from 14.89 to 6.73 ms median (2.2x faster); the final 100k gate measured 3.88 ms. Unchanged sparse, medium, zero and non-ASCII paths stayed within run-to-run noise (sparse +0.27 ms, +1.8%, ranges overlap; medium +0.05, zero −0.21, non-ASCII zero −0.06, dense −0.04 ms); no edge median worsened by more than 2%. The full-corpus 1M search was not re-run after this change; before it, the clean full-corpus result was 37.2–37.6 ms and one loaded run took 68.5 ms (51.46 ms before the medium-set walk). A medium set whose ranked walk hits the 16,384-row cap still pays the walk and then the temp id-set join. Dense non-ASCII or underscore queries with more than 8,192 matches use the probe walk first, with the exact FTS5 query as the last fallback.
- **Old-schema migration on 1M and scroll frames are not measured.** 1M Timeline page cost is measured with bench 200-row pages over scan events (p95 1.67 ms, 0 duplicates); the app uses 400-row pages and a person scrolling is not measured. The duplicate view now shows up to 10,000 groups × 8 paths through a virtual list; its 10,000-group / 30,000-file / 40,000-row load took 95.57–106.18 ms over three headless runs (shared row builder, including text formatting), but 60 fps with a person scrolling is not measured.
- **The MFT success path is not measured** (needs Administrator). A real full disk snapshot and a real network share fallback are not tested.
- **The app's journal watcher follows the system drive only.** Another NTFS volume needs `filexd watch --volume <drive>`. A journal gap still walks every root.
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

The code is feature-complete through W24, and the 1M index was rebuilt and re-measured on the current build on 18 December. What remains for 1.0 is packaging, proof and two measured misses. In order:

1. Build and sign `Filex.msi` from `installer/filex.wxs`; test install, upgrade and uninstall on a clean VM.
2. Record the two remaining 1M app misses: warm open (117–296 ms morning, 263–388 ms plus one 1,262 ms stall in loaded final probes, against 100 / 40 ms; data load is now 2–5 ms) and window memory (67.5–84.8 MB in the final six probes, 0 of 12 over 90 MB, but earlier same-build probes reached 94.9 MB against 90 MB). GPUI rebuilds the D3D11 device and window renderer on reopen; keeping the device would hold about 56 MB in the tray, over its budget.
3. Test 30 real queries; the current set is synthetic (30 of 30 pass).
4. Run a second machine, low-RAM laptop, battery and idle-CPU check.
5. Do the Narrator and text-scale pass.
6. Run the ten-person beta, then tag and publish 1.0.

The detailed handoff is [`ROADMAP.md` §10](ROADMAP.md#10-10-work-queue-and-handoff--16-december-2026): ordered P0/P1/P2 queue, performance leads, file map, verify commands and rules that do not change. The newest build log is [Build log 07: the underscore phrase meets its budget](https://filex-9a9bz1.freebuff.site/blog/build-log-07.html).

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
