# Filex — perf log

One line a week. This file is the memory of the speed guard (`ROADMAP.md` §2).
A number that is not here was not measured.

Budgets live in `bench/budgets.toml`. That file is the only copy. Why each number exists: `ROADMAP.md` §2.1.

## The log

| Week | Date | Cold start | Window open | Tray only | Search p95 | Scan 100k | `Filex.exe` | Notes |
|---|---|---|---|---|---|---|---|---|
| W0 | 2026-12-14 | 199 ms (3 runs) | 60.5 MB (18 rows) / 61 MB (100k rows) | not built | not built | not built | 9.16 MB | release, LTO fat, 1 CGU, panic=abort, strip |
| W1 | 2026-12-14 | — (no UI change) | — | not built | 13.3 ms p95 | 12.8 s cold / 3.2 s warm | 9.16 MB | journal 28.5M records/s; `filex-bench` built early; gate 7 of 7 |
| W2 | 2026-12-15 | — (no UI change) | — | not built | 13.3 to 22.0 ms p95 | 26.6 to 31.3 s cold / 3.45 to 9.0 s warm | 9.4 MB | watch: 0 lost in 4,000, 0.6 to 1.4 ms to ledger; gate 10 of 10, five runs |
| W3 | 2026-12-15 | — (no UI change) | — | not built | 14.9 ms p50 / 23.5 ms p95 | 29.4 s cold | 9.4 MB | roots and exclusions; fallback watcher; gate 10 of 10; p50 budget raised to 20 ms |
| W3 | 2026-12-15 | — (no UI change) | — | not built | 13.3 ms p50 / 19.9 ms p95 | 30.2 s cold | 9.4 MB | W3 remainder: app starts fallback for roots without a journal; targeted rescan; 47 tests; gate 10 of 10 |
| W4 | 2026-12-15 | 254 to 272 ms quiet (334 and 477 loaded, empty DB) | 58.1 to 60.0 MB ws / 68.3 to 71.3 MB private | 35.1 MB settled; 36.3 to 37.5 MB at 5 s (14.1 MB private settled) | 8.7 to 8.9 ms p50 / 14.1 to 14.2 ms p95 | 13.7 to 14.6 s cold | 9.46 MB | shell: mutex, tray, hotkey, GPU release; warm open 118 to 155 ms across probes (162 to 172 loaded); gate 10 of 10 |
| W5 | 2026-12-16 | — (W4 probe: 254–272 ms quiet) | — (W4 probe: 58.1–60.0 MB) | — (W4 probe: 35.1 MB settled) | — (see W6) | — (see W12) | — (see W6) | pause/resume, undo for every ledger line, clock thread; W5–W12 landed as one block, so measurements sit on the weeks that own the tool or screen |
| W6 | 2026-12-16 | — | — | — | 9.5 ms p50 / 16.7 ms p95 (500 queries, 100k files, gate under load) | 57.4 s cold / 13.4 s warm (gate under load; 17.8 s / 3.5 s on a quiet PC earlier) | 10.06 MB | search, palette, undo key; FTS5 prefix, keyset pages of 50, ranked by (score, last_seen, id); first version 367 ms p50, fixed to an index-driven query (see fact 1) |
| W7 | 2026-12-16 | — | — | — | — | — | — | timeline: 100 pages × 200 rows over 100,000 events, p50 0.14 ms / p95 0.18 ms / max 0.23 ms, 0 duplicates; window scroll fps not measured |
| W8 | 2026-12-16 | — | — | — | — | — | — | Projects screen and Inbox (Ctrl+Shift+Space); empty states and watcher-off banner; six screens built |
| W9 | 2026-12-16 | — | — | — | — | — | — | Today, Wake review, Rescue; gate 2: six screens met, Wake rules tested, search p95 met; 60 fps scroll and window memory not re-measured |
| W10 | 2026-12-16 | — | — | — | — | — | — | foreground watcher, estimated sessions, writer labels; `filex-bench rank` 2,150 ms release over 100,000 files (3,835 ms debug earlier; 100,300 rows) |
| W11 | 2026-12-16 | — | — | — | — | — | — | four catch-up paths and long absence, nightly disk-versus-index report, crash test: 10 kills, 10 clean restarts, 0 corrupt reads, 2.8 s |
| W12 | 2026-12-16 | — (not re-measured) | — (not re-measured) | — (not re-measured) | 9.5 ms p50 / 16.7 ms p95 | 57.4 s cold (100,000 files, gate under load); 553.4 s cold / 142.2 s warm (1,000,000 files, before the speed pass) | 10.06 MB | gate 12 of 12; MFT fast path built but needs Administrator (error 5 here); search and scan fixes; see W5–W12 detail |
| W13 | 2026-12-16 | — | — | — | — | — | — | built early with W11–W12: 2% snapshot budget (20 GB cap), oldest-first prune with 7-day keep, `no_copy` line, restore preview, nightly prune on the clock; tests pass; no real full-disk run |
| W14 | 2026-12-16 | — | — | — | — | — | — | apps table fed by the foreground watcher, unused apps become Wake cards, Today Apps band; two-day idle memory/CPU check not measured |
| W15 | 2026-12-16 | — | — | — | — | — | — | live collections and duplicate groups in core, CLI and app; Duplicates overlay shows up to 10,000 groups × 8 paths in a virtual list; 10,000-group / 30,000-file / 40,000-row load 95.57–106.18 ms headless (18 Dec); 60 fps scroll check not measured |
| W16 | 2026-12-16 | — | — | — | — | — | — | first-run Welcome panel and `filexd setup`; WiX source and per-user scripts in `installer/`; MSI not built or signed, clean VM not run |
| W17 | 2026-12-16 | — | — | — | — | — | — | crash note (local file, Copy button, CLI); opt-in update manifest check with SHA-256 and Authenticode, no network; gate 4: installer and VM not met, no telemetry by code |
| W18 | 2026-12-16 | — | — | — | — | — | — | "why this is here" line on every hit; 30-query synthetic set passes 30 of 30 (`filex-bench queries`); real queries and Rank tuning not done |
| W19 | — | — | — | — | — | — | — | decision for 1.0: no embedding model (no model fits the 12 MB binary without a new runtime); spike not run, not a measurement |
| W20 | 2026-12-16 | — | — | — | — | — | — | writer confidence (process 1.0, signature 0.7, unknown 0.3), majority writer in project view; 9 of 10 agent files labelled right (test) |
| W21 | 2026-12-16 | — | — | — | — | — | — | keys sheet on `?`, Keys and About speed palette actions; Narrator and system text scale/contrast not done |
| W22 | 2026-12-16 | — | — | — | — | — | — | 1M index (20,000 projects) search, rank and app measured; search and the 30-query target meet after the bounded walk and match-list path; app budgets miss on 1M; Today Alive cap fixed; battery, 4 GB laptop and two-machine tests still need other hardware |
| W23 | 2026-12-16 | — | — | — | — | — | — | export/import one-file backup with integrity check; error paths built and tested (13 new tests): locked, read-only, simulated-full and corrupt index, missing folder/volume, failed copy; CLI clean lines, app index-error banner; headless app run on a corrupt index: first frames 329 and 379 ms over two runs, no crash note; real full disk/share and two-machine gate not run |
| W24 | 2026-12-16 | — | — | — | — | — | — | README install in 3 lines, keys table, uninstall steps; privacy page; "why is this here" section; not tested with a person |
| W25 | — | — | — | — | — | — | — | not done: ten-person beta |
| W26 | 2026-12-16 | — | — | — | — | — | — | About speed panel built; seven release gate runs pass 12/12 on 16 Dec (three on the W23 build: scan 4.22–5.89 s cold / 1.02–1.89 s warm, search p50 4.67–9.58 / p95 8.12–30.01 ms, binary 10.23 MB; four after the Today cap: scan 5.79–15.26 s cold — 15.26 s in run 1 right after the 1M cleanup, the other three 5.79–6.33 s — / 1.72–1.96 s warm, search p50 8.82–9.58 / p95 16.29–17.85 ms, binary 10.24 MB); start, memory, journal and CPU not re-run three times; at that point 1M search and app budgets miss (search and the 30-query p95 fixed in the next row); two-machine gate, signing and publish not done |
| Startup | 2026-12-16 | 295–301 ms empty DB; 292–300 ms on the 100,000-file index (0.30 s; was 10.0–10.7 s to the window) | — (not re-measured) | — (not re-measured) | 4.7 ms p50 / 8.0 ms p95 (startup-profile gate, quiet PC) | 3.78 s cold / 0.86 s warm (startup-profile gate) | 10.22 MB at the time | startup profile: five indexes, early-stop Today query, one Today read, cold row load and migration on one worker thread; warm open 138–164 ms, still misses 100 / 40 ms (see Startup profile) |
| Scan 1M | 2026-12-16 | — | — | — | — | 3.78 s cold / 0.86 s warm (100k startup-profile gate) | 10.22 MB at the time | 1M scan re-run with the new scanner: 74.1–75.4 s cold / 14.7–16.7 s warm over two runs; 1,000,000 added, 0 missing; 7.3–7.5x faster cold and 8.5–9.7x faster warm than 553.4 s / 142.2 s before the speed pass; see 1,000,000-file scan |
| 1M search/app | 2026-12-16 | 400–427 ms cold on the 1M index after the Today cap (before: 452–495 ms; 100k control 335–392 ms) | 81–112 MB ws after the cap (before: 746–763 MB; 100k control 62–70 MB) | — | 292.18 ms p95 on 1M (97.73 ms p50; misses 20 / 50 ms); 30-query p95 59.48 ms | 100k: 6.22–15.26 s cold / 1.80–1.96 s warm in three gates after the fix | 10.24 MB | rank 34,064 ms on 1M; 1M scan re-run 216.15 s cold / 35.84 s warm while the PC ran 2.4–2.9x slower; Today Alive capped at 20 (fixed ~750 MB window); tests 113 pass; see "1,000,000-file search, rank and app" |
| Search/rank fix | 2026-12-16 | — (not re-measured) | — (not re-measured) | — | 0.73 ms p95 on 1M (0.56 ms p50; 500 queries; before: 179.94 / 98.23 ms), 100k gates 0.82–7.69 ms p95 | 100k gates 5.15–11.42 s cold / 1.67–2.57 s warm | 10.25 MB | bounded search walk (50 hits from ranked rows; exact FTS5 fallback) and rank in one transaction with cached statements: rank 1M 23,831 → 10,040 ms, 100k 2,617 → 496 ms; 30-query p95 1M 49.22 → 0.92 ms; tests 115 pass; three gates 12/12; see "1M search and rank after the bounded walk" |
| Search/rank audit fixes | 2026-12-16 | — (not re-measured) | — (not re-measured) | — | 0.84 ms p95 on 1M (0.58 ms p50; 500 word queries; 30-query p95 0.72 ms; edge 0.19–51.46 ms), 100k gates 1.41–1.74 ms p95 | 100k gates 5.07–5.58 s cold / 1.54–1.62 s warm | 10.26 MB | match-list path for non-ASCII/underscore and cap misses, FTS5 probe walk for dense non-ASCII/underscore, cached project-best query in rank, six edge queries in `filex-bench search`; tests 120 pass; three final gates 12/12; see "1M search and rank after the bounded walk" fact 5 |
| Rank loop | 2026-12-16 | — (not re-measured) | — | — | — (rank only) | 100k gates 4.36–4.53 s cold / 0.96–0.97 s warm | 10.25 MB | project best computed in the file loop, file scan in id order, file score copy updated in the same loop, one cached rank upsert statement; seven 100k A/B pairs: rank old median 622.6 ms → new 489.1 ms (final three pairs 629.1 → 502.0 ms); 1M not re-run; tests 121 pass; three clean final gates 12/12; see "Rank rescore follow-up" |
| 1M app pass | 2026-12-18 | 162–234 ms in earlier final-build probes; final six loaded probes 199–442 ms (2 over 300) | 67.5–84.8 MB in final six probes (0 of 12 readings over 90); earlier same-build probes 90.2–94.9 MB; down from 79.9–101.6 MB | — | 1M p50 0.60 / p95 0.69 ms, 30-query p95 0.66 ms; 100k loaded gates p50 0.57–1.10 / p95 0.64–2.00 ms | 1M fresh scan 188.21 s cold / 29.97 s warm under 2–2.8x load (morning prior build 68.46 / 14.79 s); 100k gates 4.37–10.21 s cold / 1.57–2.03 s warm, all pass 180 s | 10.28 MB | cached live count, project score cache with `projects_today`/`projects_alive` indexes, overlapped warm read; Today read 2–9 ms (was 16–27 ms), load 2–5 ms (was 33–40); warm open still misses (same-state A/B old 380–384 → new 256–284 ms; morning 117–296 ms); rank 8.25 s loaded (morning 4.28 s); Timeline p95 1.672 ms, 0 duplicates; 129 tests; three gates 12/12; see "1M app pass" |

## W0 detail — 14 December 2026

Machine: this PC, Windows, rustc 1.100.1, release profile with full LTO.

| Measure | Value | How |
|---|---|---|
| `Filex.exe` on disk | 9.16 MB | `ls -l` |
| `filexd.exe` on disk | 2.09 MB | `ls -l` |
| Process start to window open | 197 / 199 / 203 ms, median 199 | app counter, printed, three quiet runs |
| Process start to first frame | 199 ms median | same runs |
| Database read before the window | 2 ms | app counter, printed |
| Memory, window open, 18 rows | 60.5 MB working set / 68 MB private | `Get-Process` |
| Memory, window open, 100,000 rows (probe) | 61 MB working set | `Get-Process` |
| Tray only | not built | — |
| Search, 100k files | not built | — |
| Full scan, 100k files | not built (18 files scanned in under 1 s) | — |

The spread is real. Earlier runs measured 211 and 214 ms, and an audit run under load measured 284 ms. Three runs on a quiet machine give a median of 199 ms. Budget: 300 ms. That is the honest shape of this number, and why R3 exists.

Two facts from W0:

1. Row count does not move memory. 18 rows and 100,000 rows are the same 60 MB. The floor is the GPU renderer and the font atlas.
2. So the tray budget (35 MB, in `budgets.toml`) rests on releasing the renderer when the window closes. That is W4 work, and it is the first number in gate 1.

## W1 detail — 14 December 2026

Machine: this PC, Windows 11 26H2 (build 26300), release build. Volume `C:`, a 32 MB journal.

| Measure | Value | How |
|---|---|---|
| Whole journal read and parsed | 375,814 records, 28.7 MB, 13 ms | `filexd journal --all`, three runs |
| Journal read rate | 28.9M / 28.2M / 28.5M records/s, median 28.5M | same runs |
| Journal bytes per second | 2,207 / 2,152 / 2,173 MB/s | same runs |
| Records skipped | 0 | same runs |
| Delta read from the stored cursor | 6,428 records, 0.5 MB, under 1 ms | `filexd journal --read` |
| Paths in a 20 record tail | 18 of 20 | the index, then `OpenFileById` |
| Names in a 20 record tail | 0 of 20 | no admin: Windows strips names |
| `filexd.exe` | 2.12 MB, up from 2.09 MB | `ls -l` |

Four facts from W1:

1. **The page cache was warm.** The build had just written those 28 MB. A cold read after a boot will be slower, so the budget floor is 1M records/s: 28 times below the measured rate. It catches a regression, not machine noise. A later run taken during a build took 40 ms (8.2M records/s) on the same 25 MB journal, which is the spread to expect from disk pressure.
2. **Without admin the journal gives file numbers, not names.** That is a Windows privacy rule. A live file can still be named with `OpenFileById`, and a deleted file that the index knows is named from `files.fid`. Only an unindexed deletion needs the path cache that W2 builds, so the tail shows `(no path)` rather than a guess for that case.
3. **A read must start on a record boundary.** A start USN in the middle of a record fails with error 87. A USN is a byte offset, so a record carries the offset it sits at, and that is how the parser lines a buffer up again. The tail reads from the first record: 13 ms for 32 MB.
4. **The volume handle is the root folder, not the device path.** With a normal user token, `\\.\C:` plus `FILE_TRAVERSE` returns error 123 on this build; `C:\` with backup semantics works for both the journal read and `OpenFileById`.

## W2 detail — 15 December 2026

Machine: this PC, release build. The journal work ran on `C:` while builds ran.

| Measure | Value | How |
|---|---|---|
| Watch, 4,000 file copy | 4,500 events, 0 lost; 626 ms to write, 876 ms to drain | `filex-bench watch` |
| Change on disk to ledger line | 0.8 and 0.9 ms over two runs | same, one file at a time |
| Deletes, 500 of 4,000 | 0 lost, every row marked gone | same |
| Whole journal, 297,649 records | 35.8 ms, 8.3M records/s, 0 skipped | `filexd journal --all` |
| Live watch: 300 files, then 50 deletes | 300 rows, 50 gone, 0 missing | `filexd watch --seconds 15` |
| Gap after a wrap | 1 of 1 folders walked, 251 files, one `gap` line | cursor pushed below the journal, `filexd catchup` |
| Gate | 10 checks, 0 failed | `filex-bench gate` |

Three facts from W2:

1. **V4 records exist on this volume.** The first live run stopped on a record it could not read. The journal offers versions 2 to 4; a read that asks for 2 to 3 gets no V4 records, and Windows leaves their bytes out of the stream, so the USNs jump. A parser that demanded a contiguous USN failed. It now reads V2, V3 and V4, and walks a buffer by record length, not by a guessed offset.
2. **The cold scan is slower under load.** The gate run took 26.6 s, against 12.5 to 14.8 s in W1 on a quiet disk. The same code ran; a release build and the watch bench were running with it. Later runs took 29.2, 30.1 and 31.3 s, and search p95 moved from 13.7 to 17.4, 20.5 and 22.0 ms. The warm scan moved from 3.45 to 9.0 s in the last run. No search code changed. The budgets of 180 s and 50 ms have room; the p50 budget of 15 ms had 0.8 ms left at 14.2 ms.
3. **The cursor never passes a record it did not store.** File row, event and cursor commit in one transaction. On a gap the root walk comes first, then the `gap` line, then the new cursor.

## W3 bench detail — 15 December 2026

`filexd roots` and `filexd exclude` store the watched folders and the skip patterns in `meta`; scan and watch honor both. `filexd watch --fallback <folder>` uses `ReadDirectoryChangesW` (no new crate) and feeds the same apply path, with the journal cursor left alone. The app starts the same fallback loop for each root whose volume has no readable journal. A journal gap marks the roots dirty, a fallback overflow marks its folder, and `filexd rescan [folder]` walks only the queued branches.

| Measure | Value | How |
|---|---|---|
| Tests | 47, all pass | `cargo test --workspace` |
| Gate | 10 checks, 0 failed | `filex-bench gate` |
| Search p50 | 12.6 to 15.1 ms across runs; budget raised to 20 ms | `filex-bench gate`, `search` |
| Fallback watch, local folder | 8 changes, 6 events: create, write, rename, delete | `filexd watch --fallback <folder> --seconds 4` |
| Targeted rescan, CLI | 1 of 1 queued folders walked, 2 files seen; the other branch stayed out | `filexd rescan <folder>` |
| Fallback CLI, live run | 2 changes, 2 events: create, write | `filexd watch --fallback <folder> --seconds 2` |

One budget moved. Search p50 measured 8.8 ms on a quiet disk for W1 and 12.6 to 15.1 ms on the same code and corpus on a busy machine. The gate failed once at 15.08 ms and passed at 14.9 ms. The budget was raised from 15 to 20 ms with the reason in the budget changes below. p95 stays at 50 ms, measured 23.5 ms at worst.

After W3's last change, a gate run right after the release build failed p50 at 20.53 ms under load. Two standalone search runs then measured 12.6 and 13.1 ms, and the next gate passed at 19.3 ms (p95 31.9 ms, scan cold 35.8 s). No search code changed. The gate row above keeps the earlier passing run; the spread is the load on the machine.

## W1 bench detail — 14 December 2026

`filex-bench` was planned for W5 and built in W1, because the first scan found a bug.
Machine: this PC, release build, corpus on the system SSD.

| Measure | Value | How |
|---|---|---|
| Corpus, 100,000 files in 300 projects | built in 23.5 s, 133 MB on disk | `filex-bench make` |
| Cold scan, empty index | 12.5 to 14.8 s over four runs | `filex-bench scan`, `gate` |
| Warm scan, no change | 3.1 to 3.6 s | same |
| Search, 500 queries, 50 hits each | p50 8.3–9.0 ms, p95 12.9–14.4 ms, p99 13.3–14.3 ms | `filex-bench search`, `gate` |
| Index size after 100,000 files | 129 MB | `ls -l` |
| Gate | 7 checks, 0 failed, exit 0 | `filex-bench gate` |

Three facts from the bench:

1. **The first scan did not finish in 295 s.** It was worse than linear: 2,000 files took 0.5 s, 10,000 took 5.4 s, 100,000 never finished. The search table was replaced by path on every insert, and a full-text table has no index on a column, so every insert scanned the whole table. Keying the table by file id took 10,000 files to 1.4 s and 100,000 to 12.5 s. That is why this tool exists before the first screen is finished.
2. **"Cold" means an empty index, not a cold disk.** The corpus was just written, so the page cache is warm. A scan after a reboot will be slower. The budget of 180 s has room for that; the measured 12.5 s is the shape of the number, not the worst case.
3. **The warm scan still costs 3.4 s.** It opens every file for its id. That is the price of identity on 100,000 files, and it is the number W12's MFT path must beat.

## W4 detail — 15 December 2026

Machine: this PC, Windows 11 26H2 (build 26300), release build. Empty temporary database and isolated `FILEX_HOME`; memory from `Get-Process` (`WorkingSet64` / `PrivateMemorySize64`). The shell is a hidden Win32 window (`FilexShell`) on the GPUI main thread: a named mutex guards one instance, `Shell_NotifyIconW` owns the tray icon, and `RegisterHotKey` binds Ctrl+Shift+Space. Closing the last window calls `App::request_windowing(Headless)`; opening again calls `request_windowing(Windowed)`.

| Measure | Value | How |
|---|---|---|
| Tray icon present | `Shell_NotifyIconGetRect` returned `S_OK` with a taskbar rect | probe |
| Single instance, in tray | second launch woke the first window, exit 0, 17 ms wall | probe |
| Single instance, window open | second launch exited in 14 ms; first window stayed, `warm_open_ms=0` | probe |
| Cold start | 254 to 272 ms quiet; 334 and 477 ms while loaded right after a build, empty database | app counters |
| Window open | 58.1 to 60.0 MB working set / 68.3 to 71.3 MB private | `Get-Process` |
| Tray with GPU session kept (comparison) | 56.5 MB working set / 67.0 MB private, flat after 11 s | probe |
| Tray with GPU session detached | 36.1 to 37.5 MB working set / 26.7 to 33.0 MB private after 5 s; 34.9 to 35.1 MB working set / 14.0 to 14.5 MB private settled (about 11 s) | probe |
| Warm reopen, all paths | 118 to 138 ms quiet in the first probe; 133 to 155 ms in a later recheck; 162 to 172 ms while loaded right after a build; 137 ms hotkey in the final probe | `warm_open_ms`, `warm_first_render_ms` |
| Warm reopen, tray click | 126 to 127 ms | same |
| Warm reopen, second launch | 123 to 124 ms | same |
| Warm reopen, DirectComposition off | 133 to 149 ms over three reopens | probe with `GPUI_DISABLE_DIRECT_COMPOSITION=1` |
| Warm open breakdown | GPU attach 96 ms, window build 29 ms, rows 0 ms | app counters |
| D3D11 device creation alone | 94 to 102 ms per call after warm-up; 120 to 127 ms on the first call | direct `D3D11CreateDevice` calls from a short Python probe, with no window or app code |
| Tray menu | Open and Quit work; Pause and Resume are grayed until W5 | code; Quit path verified by message |
| Quit | process exited; hidden shell window and tray icon gone | probe |
| Gate | 10 checks, 0 failed over two runs; search p50 8.7 to 8.9 ms, p95 14.1 to 14.2 ms; cold scan 13.7 to 14.6 s; binary 9.46 MB; tests 48 pass | `filex-bench gate`, `cargo test` |

Three facts from the spike:

1. **The renderer release is real, but it is a platform release.** Dropping the window alone leaves GPUI's shared D3D11 session alive: the tray stays at 56.5 MB working set / 67.0 MB private. Calling `request_windowing(Headless)` drops that session too, and the tray settles at 35.1 MB working set / 14.1 MB private. That fits the 40 MB tray budget, and sits far below the 58 to 60 MB window.
2. **The price is warm open.** Reattaching the GPU session rebuilds the shared D3D11 device: 96 ms of the 126 ms reopen, with 29 ms for the window and renderer. A direct `D3D11CreateDevice` call measured 94 to 102 ms per call after warm-up (120 to 127 ms on the first call), for feature levels 11.1 down to 10.1. Device creation alone leaves almost no room in the 100 ms budget. The measured 118 to 155 ms across probes (162 to 172 ms under load) misses the 100 ms warm-open budget and the 40 ms first-frame budget. With the GPU session kept, warm open is 30 ms, but the tray cannot go below 56.5 MB. `GPUI_DISABLE_DIRECT_COMPOSITION=1` did not help: warm open measured 133 to 149 ms. Both laws cannot hold with GPUI 0.3.0 as built; W4 keeps the light tray and records the miss.
3. **No new crate and no `run_embedded` hop.** `Application::run_embedded` never returns on Windows because its loop blocks in `GetMessageW`. A hidden Win32 window created on the GPUI main thread gets tray, hotkey and second-instance messages in GPUI's existing message loop; `AsyncApp` stored in a thread-local calls back into the app. The `gpui-hotkey` crate is not started.

## W5–W13 detail — 16 December 2026

Machine: this PC, Windows 11 26H2, release build (rustc 1.100.1). The 100,000
file corpus in 300 projects; every gate number below comes from one run of
`filex-bench gate` after `cargo build --release`.

| Measure | Value | How |
|---|---|---|
| Tests | 84 pass (76 core, 6 gpui-panes, 1 app, 1 crash test) | `cargo test --workspace` |
| Gate | 12 checks, 0 failed, exit 0 | `filex-bench gate` |
| Cold scan, 100,000 files | 57.4 s (gate, PC under load); 17.8 s on a quiet PC earlier | gate |
| Warm scan, no change | 13.4 s (same loaded gate); 3.48 s quiet | gate |
| Search, 500 queries | p50 9.5 ms, p95 16.7 ms, p99 23.3 ms, max 47.2 ms, 50 hits each | gate (last 12-check run, exit 0) |
| Search, 500 queries, ranked scores | p50 4.6 ms, p95 7.9 ms | standalone after `filex-bench rank` on the same 100,000 files |
| Watch, 4,000 file copy | 4,500 events, 0 lost, 0 deletes lost, 1.7 ms to ledger | gate |
| Timeline, 100,000 events | 100 pages × 200 rows: p50 0.25 ms, p95 0.27 ms, max 0.39 ms, 0 duplicates; 0.14 / 0.18 ms quiet earlier | gate |
| `Filex.exe` on disk | 10.06 MB (budget 12 MB) | gate |
| Crash test | 10 kills across scan, write and checkpoint; 10 clean restarts, `PRAGMA integrity_check = ok`, 0 corrupt reads; 2.83 s | `cargo test -p filex-cli --test crash` |
| Rank rescore, 100,000 files | 2,150 ms release, 100,300 rows (3,835 ms in a debug build earlier) | `filex-bench rank` with real scores; search stays at 4.6 / 7.9 ms after it |
| 1,000,000 files, 20,000 projects corpus | built in 356.8 s | `filex-bench make --files 1000000 --projects 20000` |
| 1M cold scan, empty index (before the speed pass) | 553.4 s (9.2 min), 1,000,000 added, 0 changed/moved/missing | `filex-bench scan` |
| 1M warm scan, no change (before the speed pass) | 142.2 s (2.4 min), 0 changed | same |
| 1M search and rank | not measured at 1M; the old `scan --mft` bug removed the 1M index before those commands ran. The re-run produced a 1M index, but search, rank, timeline and the app were still not run on it | — |
| MFT fast path | `filexd scan --mft` and `filex-bench scan --mft` stop with Windows error 5 (access denied: needs Administrator) | CLI and bench on this account |
| Window, tray, warm open, cold start | not re-measured in this block; W4 probe values above stand | — |

Five facts from this block:

1. **Search missed, and the fix is the query shape.** W6 ordered the FTS5 match with `snippet()` over every match: 367 ms p50 and 568 ms p95, far over 20 / 50 ms. Moving the snippet to the 50 page rows in Rust gave 21.4 ms; dropping path and size from the sorter gave 15.1 ms p50 / 23.0 ms p95 in the quiet 03:10 gate run. That was still fragile on this shared PC: under other work (a Rust compile, Node servers, Windows Indexer) gates measured 25 to 33 ms p50. A covering index `files_order(id, missing, last_seen)` helped (16.4 vs 25.9 ms in a probe) but the sorter still had to visit every match. The final query drives the ordered index `files_ranked(missing, score DESC, last_seen DESC, id DESC)` and checks FTS5 membership per row (`f.id IN (SELECT rowid FROM files_fts WHERE MATCH ?)`): the planner materialises the matches once, walks the index in order, and stops at 50 hits. That needed a `score` column on `files`, kept in step by `rank::rescore` (one bulk `UPDATE` at the end) and filled from `rank` when an older database is opened. `files_order` is dropped. Standalone: 4.3–4.6 ms p50, 7.6–7.9 ms p95, both with all scores 0 and after a real 100,000-file rescore; the 12-check gate under load measured 9.5 ms p50 / 16.7 ms p95. A `prepare_cached` trial measured slower on this join and was reverted to a fresh prepare.
2. **Timeline keyset pages are cheap.** One page of 200 rows over 100,000 events takes 0.18 to 0.27 ms p95 across quiet and loaded runs and repeats no row. The 60 fps scroll claim still needs a person scrolling: the app has the frame counter wired, and no interactive scroll run was done.
3. **One million files finish inside the walk check (before the speed pass).** The 1M corpus in 20,000 projects took 356.8 s to build. The first 1M cold scan was stopped after 16 minutes: every file was checked against all 20,000 project roots, a quadratic loop. `scan_files` now uses one root map and walks the file's parents (a few hash lookups), and the cold scan finished in 553.4 s (9.2 min) with 1,000,000 added and 0 missing; the warm scan took 142.2 s. That is inside the 30 min walk check in `ROADMAP.md`; the under-3-min MFT check is unproven on this account.
4. **The MFT fast path is built, not proven here.** The parser, path resolution and `scan --mft` path are unit-tested on synthetic pages. The ioctl opens the volume only with read access, so on this standard account it fails cleanly with error 5 and the plain walk stays the default. `filex-bench scan --mft` also removed `scan.db` before it checked availability; fixed to check first. That old bug removed the 1M index before the 1M search and rank runs, so those two numbers are not measured at 1M.
5. **The crash test is short and real.** A hidden `filexd crash-probe` loops a real scan, a real transaction write, or a real checkpoint, and the test kills it ten times after `ready`, then opens the database and reads every table. No corrupt read in ten runs.

## W14–W24 detail — 16 December 2026

Machine: this PC, Windows 11 26H2, release build. The 100,000-file corpus in
300 projects. Gate run after the speed pass (W14–W24, audit fixes, polish
and speed work); the later W23 three-run gate is in its own section below.

| Measure | Value | How |
|---|---|---|
| Tests | 98 pass (90 core, 6 gpui-panes, 1 app, 1 crash test) | `cargo test --workspace` |
| Gate | 12 checks, 0 failed, exit 0 | `filex-bench gate` |
| Cold scan, 100,000 files | 3.78 s in the startup-profile gate (4.04 s in the gate before it, 4.08 s before the review fixes, 3.55 s earlier, 5.06 s standalone). Same-session A/B before the speed pass: 44.63 s old binary, then 24.63 s, then 17.46 s; earlier gates 80.6 s, 51.6 s, 45.7 s | gate + same-session A/B |
| Warm scan, no change | 0.86 s in the startup-profile gate (0.90 s before it, 1.50 s before the startup audit fixes, 1.29 s before the review fixes, 1.18 s standalone). Same-session A/B: 9.13 s old binary, then 1.49 s, then 1.36 s; earlier gates 9.4 s, 11.9 s, 14.3 s | gate + same-session A/B |
| Search, 500 queries | p50 4.7 ms, p95 8.0 ms, p99 8.5 ms, max 9.0 ms, 50 hits each in the startup-profile gate on a quiet PC. Earlier gates: 4.7 / 8.2 ms, 8.1 / 16.1 ms, 8.6 / 18.1 ms, 8.3 / 17.1 ms, 8.6 / 25.9 ms, 9.7 / 18.7 ms, 10.2 / 19.4 ms. Standalone after the polish changes: 4.64 / 8.08 ms and 4.66 / 8.19 ms. Search code did not change in the speed or startup passes (fact 7) | gate + `filex-bench search` |
| Watch, 4,000 file copy | 4,500 events, 0 lost, 0 deletes lost, 1.7 ms to ledger in the startup-profile gate (burst 0.55 s, drain 0.92 s; earlier runs 0.8 to 2.9 ms to ledger) | gate |
| Timeline, 100,000 events | p50 0.14 ms, p95 0.19 ms, max 0.24 ms, 0 duplicates in the startup-profile gate (earlier gates 0.15 / 0.20 / 0.34 ms, 0.24 / 0.32 / 0.92 ms, 0.24 / 0.35 / 2.27 ms, 0.26 / 0.81 / 2.46 ms, 0.24 / 0.48 / 2.74 ms and 0.14 / 0.16 / 0.25 ms) | gate |
| `Filex.exe` on disk | 10.22 MB at the time (10.23 MB after W23; 10.24 MB after the Today Alive cap; budget 12 MB) | gate |
| 30-query set | 30 of 30 sensible first results, p95 5.01 ms in the latest run (5.16 ms, 8.49 ms and 4.64 ms in earlier runs) | `filex-bench queries` |
| 1M cold scan, empty index | 74.1 s and 75.4 s over two runs, 1,000,000 added, 0 changed/moved/missing (before the speed pass: 553.4 s) | `filex-bench scan`, separate 1M corpus |
| 1M warm scan, no change | 14.7 s and 16.7 s over two runs, 0 changed (before the speed pass: 142.2 s) | same |
| CLI smoke | setup, scan, search with why line, collections add/show, duplicates (1 group, 2 files), crash-note, export/import, today apps band, update manifest check (hash matches, no trusted signature), apps | temp folder, release `filexd.exe` |

Facts from this block:

1. **Search still holds after the why line.** Adding "why this is here" first cost three queries per hit (search p50 21.4 ms in a loaded gate). One query per page then read the why-line inputs, and the polish change now reads path, project, snippet body and why-line inputs for all 50 hits in one query: two queries per page instead of 101. Gate at that time p50 8.3 ms / p95 17.1 ms (earlier gate 8.6 / 25.9 ms); two standalone runs gave 4.64 / 8.08 and 4.66 / 8.19 ms, about the same as 4.6 / 7.9 ms before, so the index walk now holds the time. Machine load also changed across runs (scan cold 167 s → 59.5 s → 45.7 s → 51.6 s → 80.6 s).
2. **The 30-query set is synthetic.** `bench/queries.json` holds 30 single-word queries over the bench corpus; all 30 return a first hit that shows the expected word. Real user queries and Rank tuning are not done, so this is not Gate 5's real-query proof.
3. **No new process or crate.** Apps, collections, duplicates, crash note, update check and backup are tables, queries and local files. The binary grew from 10.06 to 10.21 MB (budget 12 MB).
4. **Fewer scans in the background.** The foreground title match now asks the FTS5 index for path tokens that start with a title word instead of `LIKE` over every path, so a tick does not read 100,000 paths. Duplicate groups use the `files_hash` index and one query for all groups on the page. Neither change was timed on its own; both remove a full scan from a path that runs on a timer or on a view open.
5. **Update check never touches the network.** `WinVerifyTrust` runs with cache-only retrieval and no revocation check; the manifest check reads two local files. A signed payload is unproven here (no certificate).
6. **What is not measured:** MSI build/sign and clean-VM install, two-day app memory/CPU, 60 fps duplicate or Timeline scrolling, real 30-query tuning, embedding spike, Narrator/text scale, battery / 4 GB laptop / two-machine gate, ten-person beta, full-disk snapshot run.
7. **The scan is much faster.** Same-session A/B on the 100,000-file corpus: old binary 44.63 s cold / 9.13 s warm. Step 1, one open per file for id, hash, text and writer signature plus cached SQL statements: 24.63 s / 1.49 s. Step 2, parallel file opens and hashing (8 threads, 8,192-file chunks) and no exclusion work when no patterns are set: 17.46 s / 1.36 s. Step 3, the writer content signature read from the same bytes instead of a second open: 5.06 s / 1.18 s standalone and 3.55 s / 1.29 s in the gate. Gate after the review fixes: 4.08 s / 1.50 s; startup-profile gate: 3.78 s / 0.86 s. Unchanged files on a warm scan are never opened. The 1,000,000-file scan was re-run with the new scanner: 74.1–75.4 s cold and 14.7–16.7 s warm over two runs (old: 553.4 s / 142.2 s); see "1,000,000-file scan". Files over 1 MB stream the hash with a 64 KB buffer, and a chunk holds at most 8 MB of stored text (or 8,192 files), so worker memory stays bounded. Unchanged files keep their stored file id without an open, so a file deleted and recreated at the same path with the same size and second keeps the old id. A changed or moved file that is no longer text drops its old search row. Search did not change: the FTS match list (about 37,000 rows per word on this corpus) costs about 4 ms and page details under 1 ms.

## Startup profile — 16 December 2026

Machine: this PC, Windows 11 26H2, release build (rustc 1.100.1). Two databases:
an empty file, and a copy of the 100,000-file bench index (300 projects, 100,000
events, all at one timestamp). The probe started `Filex.exe` in an isolated
home, waited for `first_render_ms`, closed the window with `WM_CLOSE`, waited
350 ms, then started a second `Filex.exe` to wake the first (`warm_open_ms`,
`warm_first_render_ms`). No mouse or key input was sent. `FILEX_TIMING=1`
adds the named marks below; without it the app prints only its usual counters.

| Measure | Before | After | How |
|---|---|---|---|
| Empty DB, cold start | 296–354 ms over 3 runs (timing build 336–337 ms) | 295–301 ms over 3 runs (295 / 295 / 301) | `first_render_ms` |
| Empty DB, warm open | 237–274 ms in the first probe; 159–171 ms with timing marks | 138–152 ms over 3 runs (138 / 141 / 152); first frame 0–1 ms later | `warm_open_ms`, `warm_first_render_ms` |
| 100k index, cold start | 10.00–10.68 s to the window; first frame not reached in the 8 s probe timeout | 292–300 ms over 3 runs (300 / 296 / 292); first frame in the same ms | app counters |
| 100k index, `load_today_snapshot` (cold) | 9,660–10,366 ms per read; the view then read Today a second time | 5–6 ms; warm 7–9 ms | `FILEX_TIMING` `today_load` |
| 100k index, first row read and migration (`load`) | 25–27 ms before the window, on the main thread, plus two 9.7–10.4 s Today reads | One worker thread: `db::open` migrates the old index and reads the rows in 46–49 ms, then `load_join` waits 0 ms; warm row read 5 ms. Empty DB 6–7 ms | `load_ms`, `load_worker`, `load_join` |
| 100k index, warm open | two Today reads of about 10 s each (one before the window, one in view init); not timed to first frame | 163–164 ms over 3 runs (164 / 163 / 163); with timing marks 152–170 ms | `warm_open_ms`, `warm_first_render_ms` |
| Warm breakdown, 100k index | GPU attach ~96 ms, rows 24 ms, Today 9.7–10.4 s twice, window build and renderer ~54–60 ms (device and window parts from W4; Today and rows from the app marks) | GPU attach 93–97 ms, rows 5 ms, Today 7–9 ms, window build and renderer 46–59 ms by subtraction, first frame 0–1 ms | `FILEX_TIMING` marks |
| Cold breakdown, empty DB | not split; timing build reached the run callback at 176–185 ms and the window at 335–336 ms | platform and text system 41–50 ms; GPU attach and app connect ~117–125 ms (by subtraction); window build and renderer ~118–136 ms by subtraction; app data 0–1 ms; on the 100k index Today adds 5–6 ms on top of the worker | `FILEX_TIMING` marks |
| Tests | 96 pass | 98 pass (90 core, 6 gpui-panes, 1 app, 1 crash test) | `cargo test --workspace` |
| Gate after the startup profile | 12 of 12, scan 4.08 s / 1.50 s, search 8.1 / 16.1 ms, binary 10.21 MB | 12 of 12, exit 0: scan 3.78 s cold / 0.86 s warm, search 4.7 / 8.0 ms, watch 1.7 ms, timeline 0.14 / 0.19 ms, binary 10.22 MB, queries 30 of 30 p95 5.01 ms | `filex-bench gate`, `queries` |

Why the 100,000-file index was slow:

1. **Three correlated subqueries had no index to use.** `projects::cards`
   asks for the newest event and the file count of each project. `events` had
   no `project_id` index and `files` had no `(project_id, missing)` index, so
   SQLite scanned all 100,000 events once per project. With 300 projects that
   is 30 million row visits: 12.2 s in a Python `sqlite3` timing of the same
   SQL, 9.7–10.4 s in the app. `db.rs` now creates `events_project
   (project_id, ts)`, `files_project_missing (project_id, missing)`,
   `files_missing_seen (missing, last_seen DESC)`,
   `sessions_project (project_id)` and `events_seen (ts DESC, path ASC, kind,
   project_id)`. The two older single-column indexes `files_project` and
   `files_missing` are covered by the wider ones and are dropped on open. The
   cards query fell to 4.3 ms on the same database; the 500-row list query
   fell from 24.4 ms to 0.4 ms in SQLite timing (the app's whole warm row
   read, including open, count and roots, fell from 24 to 5 ms).
2. **Changed today read the whole day.** The old `GROUP BY e.path` query with
   `LEFT JOIN files` read every event in the last day and built two temp
   trees: 135 ms on 100,000 events. `events_seen` stores rows in the exact
   `ORDER BY ts DESC, path ASC` order, so `today::snapshot` now walks that
   index and stops after 20 distinct paths: 0.14 ms for the first 20 rows.
   A duplicate event for a path is skipped; the first row for a path has its
   newest time. The new test covers repeated
   included change events for one path and the project fallback through the
   file row, and another test drops the five indexes to check that an old
   database gets them back on open.
3. **Today was read twice.** `open_window` read the snapshot before the
   window and the new view called `refresh_today` again in its first update.
   One read now feeds both. Inbox and Resume opens skip the Today snapshot
   because those screens do not show it.
4. **The cold row read and migration moved off the main thread, with one
   owner.** `main` starts `load` on a worker thread before `application()`
   and joins it in the run callback. `load` now uses `db::open`, so that one
   thread creates the schema, builds the five indexes on an old database and
   reads the rows; the watcher, clock and foreground threads start only after
   the join. On the old 100k index the worker takes 46–49 ms (7 ms on an
   empty DB) while the platform and GPU are built, so the main thread waits
   0 ms. `busy_timeout` is set first in `tune`, before the journal change.
5. **The rest is the GPU floor.** On an empty database the app does 0–1 ms of
   data work, yet a warm open still takes 138–152 ms: 93–97 ms in
   `request_windowing` to rebuild the D3D11 device, and 46–59 ms in GPUI to
   create the Win32 window and its D3D11 renderer (pipelines, swap chain,
   DirectComposition), measured by subtracting the app marks. The first render
   is 0–1 ms later. Cold start adds the platform setup (41–50 ms) and the
   first window build (~118–140 ms). No app code runs in those pieces. With
   the GPU session kept, warm open is 30 ms, but the tray stays at 56.5 MB
   against a 40 MB budget, so W4's light-tray rule stays. The warm-open
   budgets of 100 ms and 40 ms are still missed; the app-side data part of a
   warm open on the 100k index is now 12–14 ms instead of about 20 s.

Limits: one PC under other load, three runs per case, no second machine, no
visual check of the window beyond the frame counters. One earlier run with
timing marks took 432 ms cold on the empty DB (window build outlier); the
final timing runs took 289 and 319 ms. The window build and connect pieces
are by subtraction from the marks, because `open_window` returns before its
task runs and its mark is 0 ms. The size and write cost of the new indexes
were not measured separately. The 100k index is the synthetic bench corpus;
a real database with fewer events will do less work. `FILEX_TIMING=1` gives
the same marks for another database.

## 1,000,000-file scan — 16 December 2026

Machine: this PC, Windows 11 26H2, release build (rustc 1.100.1). Corpus:
`filex-bench make --files 1000000 --projects 20000`, built in 259.1 s at
`%LOCALAPPDATA%\Filex\bench1m`, a separate folder so the 100,000-file gate
corpus stayed intact. Command: `filex-bench scan --home %LOCALAPPDATA%\Filex\bench1m`,
two full runs on the same day. "Cold" means an empty index; the OS page cache
was not flushed (the first cold run followed the corpus build, and the second
followed a warm scan). "Warm" means a second scan straight after the cold run
with no file changes.

| Measure | Before the speed pass | After (two runs) | How |
|---|---|---|---|
| 1M cold scan, empty index | 553.4 s (9.2 min), 1,000,000 added, 0 missing | 74.1 s and 75.4 s (about 1.25 min), 1,000,000 added, 0 missing | `filex-bench scan` |
| 1M warm scan, no change | 142.2 s (2.4 min), 0 changed | 14.7 s and 16.7 s, 0 changed | same |

The speed holds at scale, but it is not linear. Cold is 7.3–7.5 times faster
and warm 8.5–9.7 times faster than the old scanner on the same corpus shape.
The old column is the earlier W12 run on that corpus shape, not a same-session
A/B; the new scanner was re-run twice today.
The walk check is 30 min, so 74–75 s sits far inside it. Per file, the new
scanner costs about twice the 100,000-file gate time: 74–75 µs cold against
37.8 µs (3.78 s / 100,000), and 14.7–16.7 µs warm against 8.6 µs (0.86 s /
100,000). Part of that gap is a different corpus shape: 20,000 projects
instead of 300, so the project lookup and the database are larger. That cause
was not profiled. The under-3-minute MFT check is still unproven (needs
Administrator).

Not measured: a cold disk after a reboot (the corpus build left the page cache
warm); a second machine; search, rank, timeline or the app on the 1M index;
migration of an old-schema 1M index; write cost and size of the new indexes at
1M; MFT scan (error 5 on this account). One PC, two runs, no budget number changed.

## W23 error paths and three-run gate — 16 December 2026

Machine: this PC, Windows 11 26H2, release build (rustc 1.100.1), 100,000-file
corpus in 300 projects. The error-path change was built and tested, then the
release gate was run three times in a row. No budget number changed.

| Measure | Value | How |
|---|---|---|
| Tests | 111 pass: 97 core, 6 gpui-panes, 2 app, 1 crash test, 5 CLI error paths (was 98) | `cargo test --workspace` |
| Error-path tests | 13 new: 7 core, 5 CLI, 1 app unit; all pass | `tests/error_paths.rs` in core and CLI, app unit test |
| App on a corrupt index | index-error banner state set in the window (not viewed by a person); `db_error=create schema: file is not a database: Error code 26...`; load 1 ms, window open 379 ms, first frame 379 ms (329 ms in an earlier probe); process alive, no crash note, empty stderr | release `Filex.exe`, isolated home, output read, probe process stopped |
| Gate run 1 | 12 checks, 0 failed: scan 4.22 s cold / 1.02 s warm; search p50 4.67 ms / p95 8.12 ms; watch 0 lost, 4.0 ms to ledger; timeline p95 0.20 ms; binary 10.23 MB | `filex-bench gate` |
| Gate run 2 | 12 checks, 0 failed: scan 5.66 s cold / 1.89 s warm; search p50 9.14 ms / p95 17.39 ms; watch 0 lost, 1.5 ms to ledger; timeline p95 0.22 ms; binary 10.23 MB | same |
| Gate run 3 | 12 checks, 0 failed: scan 5.89 s cold / 1.88 s warm; search p50 9.58 ms / p95 30.01 ms; watch 0 lost, 1.2 ms to ledger; timeline p95 0.21 ms; binary 10.23 MB | same |
| Error messages, CLI | `filexd: folder not found: ...`; `filexd: attempt to write a readonly database: ...`; `filexd: create schema: file is not a database: ...`; exit 1, one line, no backtrace, no crash note | release `filexd.exe` on temp databases and folders |

Facts from this block:

1. **A missing folder no longer looks like a folder full of deletions.**
   `index::scan` on a watched folder that was not there (offline share, removed
   drive, typo) used to walk nothing, mark every indexed file below it missing,
   write `missing` events and return "scanned 0 files". It now fails with
   `folder not found` and changes nothing. `check::diff` / `check::nightly` now
   name an unavailable watched folder (`unavailable` in the report and summary)
   and leave its rows out of `in_index_gone`. The CLI `roots add` and `setup`
   reject a missing folder, and the app's Add watched folder does the same; the
   CLI `watch --fallback` now rejects a missing folder before it adds the root. A
   failed undo copy (`snapshots::checkpoint_with_budget`) already failed the scan
   and rolled the row back; a new test now pins that down.
2. **Every failure is one clean line.** The CLI's `main` now prints
   `filexd: {error}` and exits 1 instead of a Rust `Error:` debug dump. The app
   keeps a `db_error` banner across every screen: "The index is not available:
   ... Filex tries again when you act." A failed row read or Today/Rescue read
   sets the same banner and clears the rows instead of showing the Welcome
   screen; a successful read clears the banner only when the row list was also
   read cleanly. A failed write through an open connection still shows the
   existing status line. The 13 new tests cover: a
   locked index (a second connection holds `BEGIN IMMEDIATE`), a read-only
   `filex.db`, a full database simulated with SQLite's `PRAGMA max_page_count`,
   a corrupt index file, a missing watched folder, an unavailable root in the
   check, a failed undo copy, and a missing journal volume. No admin MFT error
   and the four catch-up paths were already covered.
3. **The app paints on a corrupt index.** The probe started the release
   `Filex.exe` with `FILEX_DB` on a file that is not a database and an isolated
   `FILEX_HOME`. It printed `db_error=create schema: file is not a database:
   Error code 26: File opened that is not a database file`, `load_ms=1`,
   `window_open_ms=379`, `first_render_ms=379` (an earlier probe before the
   final cleanup measured 328 / 329 ms); the process stayed alive, stderr
   was empty and no crash note was written. This checks counters and logs only:
   the banner itself and the retry-on-action path were not exercised by a person.
4. **Three release gate runs all pass.** Gates 1–3 in a row after the W23
   build: 12 checks, 0 failed each time. All budgets held with room. Cold scan
   varied from 4.22 to 5.89 s (budget 180 s), warm from 1.02 to 1.89 s; search
   p50 4.67–9.58 ms / p95 8.12–30.01 ms (budgets 20 / 50 ms; run 3's p95 of
   30.01 ms is the widest spread and still under 50); timeline p95 0.20–0.22 ms
   (budget 8 ms); watch 0 lost and 1.2–4.0 ms to ledger (budget 100 ms); binary
   10.23 MB (budget 12 MB). The spread comes from this shared PC, not from a
   code change: the error-path change adds one `is_dir` check per scan and
   touches no search, watch or timeline path. Why the cold scan was slower
   than the 3.78 s startup-profile gate was not profiled. Three runs from the
   build before the final cleanup measured 12.89 / 6.01 / 5.21 s cold and 1.88
   / 1.53 / 1.58 s warm; the numbers above are the W23 binary.
5. **What is still not measured or run:** a real full disk (the full case is a
   SQLite page cap, not a full volume), a real network share (the offline-folder
   case stands in), a folder denied by ACLs (the read-only case is a read-only
   `filex.db` file), and the full error-path checks on a second machine. Start,
   memory and journal budgets were not re-run three times: start and memory are
   from the Startup profile and W4, journal from W1; CPU is not measured. A
   two-machine gate, the signed MSI, real-query tuning, Narrator and text scale,
   battery and 4 GB laptop runs, and the beta are still open. No budget number
   changed.

## 1,000,000-file search, rank and app — 16 December 2026

Machine: this PC, Windows 11 26H2, release build (rustc 1.100.1). The 1M corpus
(1,000,000 files in 20,000 projects) was rebuilt at
`%LOCALAPPDATA%\Filex\bench1m`; this build took 635.9 s (the earlier build took
259.1 s). The scan on it took 216.15 s cold (1,000,000 added, 0 missing) and
35.84 s warm (0 changed), against 74.1–75.4 s / 14.7–16.7 s earlier: the PC ran
about 2.4–2.9 times slower during this session. The index (`scan.db` after
`rank`) was 1,722,777,600 bytes (1.72 GB; 1,643 MiB of SQLite pages). The
numbers below are raw; the slowdown is named where it changes a conclusion.
No budget number changed.

| Measure | Value | How |
|---|---|---|
| 1M search, 500 queries | p50 97.73 ms, p95 292.18 ms, p99 512.72 ms, max 641.37 ms, 50.0 hits each; budgets 20 / 50 ms: missed | `filex-bench search --queries 500` on the 1M index |
| 1M 30-query set | 30 of 30 sensible first results; p95 59.48 ms (target 40 ms: missed on this run) | `filex-bench queries` |
| 1M rank rescore | 34,064.1 ms for 1,020,000 rows (100k: 2,150 ms, 100,300 rows) | `filex-bench rank` |
| 1M app, fresh bench index (clock jobs due) | two probes before the fixes: load 35–45 ms, window open and first frame 765–805 ms, working set 783–827 MB, private 937–981 MB, WAL 149 MB; mixed with the clock's first session rebuild and rank | headless `Filex.exe` probe, isolated home, 1M index copy, no input |
| 1M app, clock jobs stamped, before the Alive fix | 3 probes: cold load 36–40 ms, first frame 452 / 460 / 495 ms; warm open 339 / 347 / 349 ms, warm first frame 340 / 347 / 350 ms; working set 746–763 MB, private 901–918 MB; Today load 118 ms | same probe; warm reopen by second launch after `WM_CLOSE` |
| 100k control, same probe before the fix | 2 probes: cold load 6 / 9 ms, first frame 371 / 417 ms; warm 201 / 184 ms, first frame 202 / 185 ms; working set 75 MB, private 89–100 MB | copy of the 100k bench index, same clock stamping |
| 1M app, after the Alive cap | 3 probes: cold load 35–37 ms, first frame 427 / 400 / 421 ms; warm open 267 / 277 / 280 ms, warm first frame 267 / 277 / 281 ms; working set 81–112 MB (cold 80.7–99.9, warm 95.1–112.4), private 96–122 MB; Today load 55 ms; timed run 78.4–87.9 MB ws over 10 s | release `Filex.exe` after the fix, same probe; budgets 300 ms cold, 100 / 40 ms warm, 90 MB window: missed at 1M |
| 100k control, same probe after the fix | 2 probes: cold load 8 ms, first frame 335 / 392 ms; warm 256 / 203 ms, first frame 257 / 203 ms; working set 62.5–69.5 MB, private 75–82 MB | same probe |
| CLI `today` on 1M | 148 ms wall, 54 lines; 20 Alive cards and "... and 19974 more projects" | `filexd today` |
| Tests | 113 pass: 99 core, 6 gpui-panes, 2 app, 1 crash, 5 CLI (two new Today tests) | `cargo test --workspace` |
| Gate after the fix, three runs | 12 checks, 0 failed each: scan 15.26 / 6.22 / 6.33 s cold and 1.93 / 1.96 / 1.80 s warm (run 1 cold right after the 1M cleanup); search p50 9.21 / 9.20 / 9.58 ms, p95 16.29 / 16.38 / 17.85 ms; watch 0 lost, 1.4 / 2.8 / 2.7 ms; timeline p95 0.29 / 0.42 / 0.60 ms; binary 10.24 MB | `filex-bench gate`, first run right after the 1M folder cleanup finished |
| Gate after the audit fixes (final binary) | 12 checks, 0 failed: scan 5.79 s cold / 1.72 s warm; search p50 8.82 ms / p95 16.54 ms; watch 0 lost, 2.4 ms; timeline p95 0.31 ms; binary 10.24 MB | `filex-bench gate` on the final binary (shared sort helper, clickable "and N more" line) |

Facts from this block:

1. **Search misses the 100k budgets at 1M.** On the 1M index, 500 queries gave
   p50 97.73 ms and p95 292.18 ms (p99 512.72 ms), with 50 hits each; the
   budgets are 20 / 50 ms and the 100k gate measured 4.67–9.58 / 8.12–30.01 ms
   on the same day. The 30-query set still gave 30 of 30 sensible first
   results, with p95 59.48 ms (40 ms target; 5.01 ms at 100k in the quiet
   startup gate). The PC ran 2.4–2.9 times slower during this block (build
   635.9 s vs 259.1 s; 1M scan 216.15 s vs 74.1–75.4 s); even divided by that
   factor, p50 is about 34–41 ms and p95 about 101–122 ms, still over 20 / 50.
   The FTS match list grows about ten times with the corpus (roughly 37,000
   rows per word at 100k; the query materialises matches before walking the
   ranked index). A bounded 1M search query was still open at this point; the
   next section has the fix and the new numbers. Rank on 1M took 34.06 s for
   1,020,000 rows (100k: 2,150 ms, 100,300 rows); it is an hourly background
   job, not a budget row.
2. **Today drew every alive project and used ~750 MB.** On the 1M index with
   clock jobs stamped (`clock --once` ran rank, wake, nightly_check and
   nightly_prune), three app probes measured 746–763 MB working set and
   901–918 MB private (budget 90 MB), Today load 118 ms, cold first frame
   452–495 ms and warm open 339–349 ms. A 100k control with 300 projects and
   the same binary and probe measured 75 MB working set, 371–417 ms cold and
   184–201 ms warm. Root cause: `today::snapshot` called `projects::cards`,
   which returns all 20,000 project cards (102 ms in a Python timing; 55 ms
   without per-project file and session counts), and Today's Alive band built
   a card for every alive project: 19,994 cards because every project had an
   event in the last day.
3. **The Alive band is capped at 20 and counts only shown cards.**
   `projects::today_cards` now reads scores and last-alive for the project
   list, sorts the same way as `cards`, keeps Continue at 6 and Alive at 20,
   returns the hidden count as `alive_more`, and reads file and session counts
   only for the cards that are shown. The app shows "and N more projects in
   Projects" on Today and the CLI `today` prints "... and N more projects".
   The Projects screen now uses `uniform_list` with 100 px rows, so only the
   visible cards are built. Two new tests (25 alive projects over the cap; same
   order and counts as `cards()`) check the 20-card cap, the hidden count,
   counts on shown cards and that a project quiet for ten days is not alive or
   counted. After the fix, Today
   load is 55 ms, the 1M app measured 400–427 ms cold and 267–281 ms warm,
   working set 81–112 MB (six probe readings: five above 90 MB; a timed run
   stayed at 78.4–87.9 MB over 10 s), and the 100k control 62.5–69.5 MB,
   335–392 ms cold and 203–256 ms warm. The Projects screen, the CLI Today
   text cap and the new row layout were not viewed by a person; no input was
   sent.
4. **Budgets at 1M: some still miss.** At this point search p50 / p95 and the
   30-query p95 missed (fact 1); the next section records them met after the
   bounded walk. Cold start 400–427 ms (budget 300 ms), warm open 267–281 ms
   (budgets 100 / 40 ms) and window working set 81–112 MB (budget 90 MB) also
   miss on this PC and index; the PC was slower than in the startup profile
   (100k control: 335–392 ms cold, 203–256 ms warm vs 292–300 / 163–164 ms in
   the quiet profile). The 1M Timeline, old-schema migration of a 1M index,
   write cost and size of the indexes apart from the 1.72 GB file, MFT,
   battery, 4 GB laptop, a second machine and the beta are not measured. A
   first app launch on a freshly bench-scanned index (clock stamps absent)
   starts the clock thread's session rebuild (20,000 sessions and 1M event
   updates), rank rescore and nightly check; the separate `filexd clock --once`
   pass took about 3 minutes on 1M and uses `run_due_with`, so it does not
   rebuild sessions. Those background jobs were not optimised.
5. **Four release gates after the fix pass.** 12 checks, 0 failed in each of
   three gate runs after the Today cap and Projects list change: scan 15.26 /
   6.22 / 6.33 s cold (run 1 right after the 1M cleanup; earlier W23 gates
   4.22–5.89 s) and 1.93 / 1.96 / 1.80 s warm; search p50 9.21 / 9.20 / 9.58 ms
   and p95 16.29 / 16.38 / 17.85 ms; watch 0 lost and 1.4 / 2.8 / 2.7 ms to
   ledger; timeline p95 0.29 / 0.42 / 0.60 ms; binary 10.24 MB (budget 12 MB).
   A fourth gate on the final binary after the audit fixes (shared sort helper,
   clickable "and N more" line) also passed 12 checks, 0 failed: scan 5.79 s
   cold / 1.72 s warm; search p50 8.82 ms / p95 16.54 ms; watch 0 lost, 2.4 ms;
   timeline p95 0.31 ms; binary 10.24 MB. All 113 tests pass. No budget number
   changed.

## 1M search and rank after the bounded walk — 16 December 2026

Machine: this PC, Windows 11 26H2, release build (rustc 1.100.1). The 1M corpus
(1,000,000 files in 20,000 projects) was rebuilt at
`%LOCALAPPDATA%\Filex\bench1m`: 621.2 s to make, scan 170.81 s cold (1,000,000
added, 0 missing) and 32.26 s warm (0 changed), index 1,722,961,920 bytes
(1.72 GB). This session ran faster than the earlier 1M block above (scan
170.81 / 32.26 s against 216.15 / 35.84 s), so the before and after columns
below are back-to-back runs on the same index with the old release binary
(commit `d9b4a97`) and the new build. No budget number changed.

| Measure | Before | After |
|---|---|---|
| Search, 500 queries, 1M index | p50 98.23 ms, p95 179.94 ms, p99 188.34 ms, max 197.29 ms; 50.0 hits each; budgets 20 / 50 ms missed | p50 0.56 ms, p95 0.73 ms, p99 0.81 ms, max 0.86 ms; 50.0 hits each; budgets met |
| 30-query set, 1M index | 30 of 30 sensible first results; p95 49.22 ms (target 40 ms missed) | 30 of 30 sensible first results; p95 0.92 ms (target met) |
| Rank rescore, 1M index | 23,830.6 ms, 1,020,000 rows (earlier block on the slower session: 34,064.1 ms) | 10,040.3 ms, 1,020,000 rows (2.4x faster) |
| Search, 500 queries, 100k control | p50 5.08 ms, p95 8.86 ms, p99 15.27 ms, max 15.96 ms | p50 0.58 ms, p95 0.75 ms, p99 0.86 ms, max 1.09 ms |
| Rank rescore, 100k control | 2,617.4 ms, 100,300 rows (earlier: 2,150 ms) | 496.4 ms, 100,300 rows (5.3x faster) |
| 30-query set, 100k control | — | 30 of 30 sensible; p95 0.84 ms |
| Hit parity | — | `filexd search` output identical old/new on 10 sample queries (prefix, mixed case, project id, file id, two words, no match); parity and fallback covered by tests |
| Tests | 113 pass | 115 pass in the first pass (101 core, 6 gpui-panes, 2 app, 1 crash, 5 CLI); 120 pass on the final build (106 core, 6 gpui-panes, 2 app, 1 crash, 5 CLI) |
| Gate after the change, three runs | — | 12 checks, 0 failed each: scan 11.42 / 5.80 / 5.15 s cold and 2.57 / 1.77 / 1.67 s warm; search p50 1.20 / 0.88 / 0.48 ms, p95 7.69 / 1.84 / 0.82 ms, p99 15.63 / 2.66 / 1.67 ms; watch 0 lost, 0 deleted, 3.8 / 4.2 / 1.1 ms to ledger; timeline p95 0.41 / 0.31 / 0.20 ms; binary 10.25 MB |
| `Filex.exe` on disk | 10,740,736 bytes = 10.24 MB (Today-cap build) | 10,746,880 bytes = 10.25 MB in the first pass; 10,758,656 bytes = 10.26 MB on the final build (budget 12 MB) |
| Search, 500 queries, 1M, final build | — | p50 0.58 ms, p95 0.84 ms, p99 1.34 ms, max 2.25 ms; 50.0 hits each |
| 30-query set, 1M, final build | — | 30 of 30 sensible first results; p95 0.72 ms |
| Edge queries, 1M, final build (median of 5) | — | sparse path 4.41 ms (1 hit); medium prefix 5.81 ms (50); zero 4.55 ms (0); underscore phrase 51.46 ms (50); non-ASCII zero 0.19 ms (0); dense non-ASCII 18.72 ms (50); see fact 5 |
| Rank rescore, 1M, final build | — | 19,097.2 ms first run (cold pages), 11,696.7 ms second run; 1,020,000 rows |
| CLI wall on 1M, old vs new (median of 5, includes process start) | dense alpha 78.3 ms, sparse 000123 105.8 ms, zero zzznope 107.8 ms, prefix 004 107.1 ms, underscore flint_cloud 68.7 ms, café 107.4 ms, alphá 85.8 ms, project-00042 133.7 ms, file-000123 163.4 ms | 32.3, 39.2, 42.4, 40.6, 87.0, 42.8, 57.8, 34.2, 35.2 ms; output identical in all 10 cases |
| Gate after the audit fixes, three runs | — | 12 checks, 0 failed each: scan 5.58 / 5.17 / 5.07 s cold and 1.55 / 1.62 / 1.54 s warm; search p50 0.78 / 1.08 / 1.06 ms, p95 1.51 / 1.41 / 1.74 ms, p99 2.43 / 1.79 / 2.88 ms; watch 0 lost, 0 deleted, 1.7 / 4.5 / 2.5 ms to ledger; timeline p95 0.494 / 0.341 / 0.359 ms; edge medians sparse 4.47–8.68 ms, medium 8.55–16.01 ms, zero 4.10–7.94 ms, underscore 3.59–6.64 ms, non-ASCII zero 0.04–0.07 ms, non-ASCII dense 12.99–25.55 ms; binary 10.26 MB |

Facts from this block:

1. **Bounded search walk.** Search no longer materialises every FTS5 posting
   for a common word (about 37,000 rows per word at 100k and about 370,000 at
   1M). It now walks `files_ranked(missing, score DESC, last_seen DESC, id
   DESC)` in batches of 256 rows (cap 2,048 candidates), reads each row's
   stored `path` and `body` through the `files_fts` rowid, applies the exact
   ASCII token-prefix rule in Rust, and stops at 50 hits. It returns the same
   order and hits as the FTS5 query. When a row has non-ASCII text (unicode61
   folds case and removes diacritics), the walk asks a small temporary FTS5
   table about that row; when a query token has non-ASCII or underscore, or
   when 50 hits are not found within the cap, the match-list path in fact 5
   handles it. Search at 1M fell from p50 98.23 / p95 179.94 ms to p50 0.56 /
   p95 0.73 ms (500 queries, 50 hits each); the 30-query set fell from p95
   49.22 ms to 0.92 ms (30 of 30 sensible). At 100k the gate went from
   8.82–9.58 ms p50 / 16.29–17.85 ms p95 to 0.48–1.20 / 0.82–7.69 ms.
   Budgets stay at 20 / 50 ms.
2. **Rank rescore in one transaction.** `rank::rescore` now opens one
   transaction and uses cached upsert statements instead of committing each
   row and parsing its SQL again; the per-project best-score query is cached
   too. On 1M it fell from 23,830.6 ms to 10,040.3 ms (100k: 2,617.4 → 496.4
   ms, 5.3x). Rank rows and file scores agree with the old code: same keys and
   row counts, and on two 100k copies the largest score delta was 2.2e-6 from
   the 6 s timestamp difference. On the final build a later 1M rerun took
   19,097.2 ms with cold pages and 11,696.7 ms on the second run (100k: 583.1
   ms) while the PC was slower than in the A/B. Rank is still an hourly
   background job, not a budget row.
3. **What still misses at 1M.** The 500-query word set and the 30-query set
   meet their 20 / 50 ms and 40 ms budgets at 1M on this PC. Edge queries
   measured on the final build are mostly under 50 ms (sparse path 4.41 ms,
   medium prefix 5.81 ms, zero 4.55 ms, non-ASCII zero 0.19 ms, dense
   non-ASCII 18.72 ms), but an underscore phrase of two common words
   (`flint_cloud`, 4,124 matches) takes 51.46 ms at 1M, just over the 50 ms
   p95 budget and about 20 ms slower than the old ranked scan (~31 ms).
   Dense non-ASCII or underscore queries with more than 8,192 matches use the
   probe walk when it finds 50 hits within the 2,048-row cap, and otherwise
   the exact FTS5 query. Cold start 400–427 ms (budget 300 ms), warm open
   267–281 ms (budgets 100 / 40 ms) and window working set 81–112 MB (budget
   90 MB; five of six readings over, timed 10 s run 78.4–87.9 MB) still miss
   on this PC and index. Those app numbers were measured on the Today-cap build
   (10.24 MB); no app UI code changed in this search and rank fix, and the
   app probe was not re-run. Timeline and old-schema migration on 1M, write
   cost and size of indexes apart from the 1.72 GB file, MFT, battery, 4 GB
   laptop, a second machine and the beta are still not measured.
4. **Thirteen release gate runs on 16 Dec pass 12 checks each.** Ten earlier
   runs and the three on the final binary (in the table: scan cold 5.07–5.58
   s, warm 1.54–1.62 s; search p50 0.78–1.08 ms / p95 1.41–1.74 ms; timeline
   p95 0.34–0.49 ms; watch 0 lost, 1.7–4.5 ms to ledger; binary 10.26 MB).
   All 120 tests pass.
5. **Audit follow-up: match-list path, probe walk and edge bench.** The first
   pass left sparse, zero, underscore and non-ASCII queries on the exact FTS5
   fallback, which scanned `files_ranked` for up to ~70 ms at 1M. The final
   build adds two bounded paths. (a) `match_list_order`: for non-ASCII or
   underscore query tokens, and for ASCII queries that hit the walk cap, FTS5
   returns up to 8,193 match rowids. Zero matches return at once; up to 8,192
   matches are loaded into a temporary id table and joined by primary key to
   `files`, then sorted by score, recency and id with the same keyset cursor.
   (b) Dense non-ASCII or underscore queries (more than 8,192 matches) walk
   `files_ranked` and decide each 256-row batch through a temporary FTS5 table
   with the same `unicode61` tokenizer; if the cap is reached, the exact FTS5
   query runs. ASCII queries that hit the walk cap and have more than 8,192
   matches also use the exact FTS5 query. `filex-bench search` now also times
   six fixed edge queries (median of 5 after one warm run) and prints them in
   an `edge` object; the gate ignores the extra fields. At 1M: sparse path
   `000123` 4.41 ms (was ~67 ms fallback), zero `zzznope` 4.55 ms (was ~67 ms),
   medium prefix `004` 5.81 ms, non-ASCII zero `café` 0.19 ms, dense non-ASCII
   `alphá` 18.72 ms (exact FTS fallback measured 57 ms earlier), underscore
   phrase `flint_cloud` 51.46 ms (4,124 matches; the old ranked scan took
   ~31 ms, so this class is slightly slower and is named in the limits). CLI
   wall on 1M (median of 5, includes process start) improved on dense alpha
   (78.3 → 32.3 ms), sparse `000123` (105.8 → 39.2 ms), zero `zzznope` (107.8
   → 42.4 ms), prefix `004` (107.1 → 40.6 ms), `café` (107.4 → 42.8 ms),
   `alphá` (85.8 → 57.8 ms), `project-00042` (133.7 → 34.2 ms) and
   `file-000123` (163.4 → 35.2 ms), and regressed on `flint_cloud` (68.7 →
   87.0 ms); output was identical old/new on all 10 queries. Tests grew to
   120 (106 core): fast ASCII walk parity against an independent FTS oracle,
   non-ASCII rows and queries, match-list pagination, a match beyond the walk
   cap, medium match-list sorting through the temp id set, dense non-ASCII and
   underscore probe walk, and dense ASCII fallback beyond the cap.

## Rank rescore follow-up — 16 December 2026

Machine: this PC, release build. Measured on fresh copies of the 100k gate
index (100,000 files, 300 projects, rank empty) with the old release binary
(commit `cd46b52`) and the new build. The 1M index was already removed, so 1M
was not re-run after this change. No budget number changed.

| Measure | Before | After |
|---|---|---|
| Rank rescore, 100k, final three A/B pairs | 662.7 / 622.6 / 629.1 ms, median 629.1 | 489.1 / 502.0 / 504.2 ms, median 502.0 |
| Rank rescore, 100k, all seven A/B pairs | 563.1–662.7 ms, median 622.6 | 447.6–504.3 ms, median 489.1 |
| Rows written | 100,300 | 100,300 |
| Parity, old vs new on 100k copies | — | same target keys and counts; max score delta 1.1e-6 from the 3 s timestamp difference; non-missing `files.score` equals `rank.score` on all rows, 0 mismatches |
| Tests | 120 pass | 121 pass (107 core, 6 gpui-panes, 2 app, 1 crash, 5 CLI; new missing-file rank test) |
| Release gates, three clean runs on the final binary | — | 12 checks, 0 failed each: scan 4.53 / 4.36 / 4.38 s cold and 0.97 / 0.96 / 0.97 s warm; search p50 0.63 / 0.64 / 0.63 ms, p95 0.94 / 0.92 / 0.90 ms; watch 0 lost, 0 deleted, 1.7 / 1.5 / 1.6 ms to ledger; timeline p95 0.159 / 0.218 / 0.162 ms; binary 10.25 MB |
| `Filex.exe` on disk | 10,758,656 bytes = 10.26 MB | 10,752,512 bytes = 10.25 MB (budget 12 MB) |

Facts from this follow-up:

1. **Project best comes from the file loop.** The old rescore ran one
   `SELECT COALESCE(MAX(score), 0) FROM rank WHERE target_kind = 'file' AND
   target_id IN (SELECT id FROM files WHERE project_id = ?1)` query for every
   project (46.3 ms in a Python profile on 100k; 20,000 such queries on a 1M
   index). `rank::rescore` now tracks the maximum fresh score per project in a
   Rust map while it scores each non-missing file. Missing files keep their old
   rank rows, so one grouped query reads their stale best scores first and the
   map starts from those. The result is the same: same project scores within the
   timestamp delta. One cached upsert statement is prepared once and reused for
   both file and project rows.
2. **The file scan runs in id order.** `SELECT ... FROM files f LEFT JOIN
   events e ... WHERE f.missing = 0 GROUP BY f.id` now says `files f NOT
   INDEXED`. A table scan is already in id order, so SQLite streams the group by
   without a temporary B-tree and avoids the `files_missing_seen` index scan plus
   a table lookup for each file. In the Python profile on 100k the query fell
   from 173.6 ms to 156.5 ms; the plan shows `SCAN f` + `SEARCH e USING INDEX
   events_file` and no temp B-tree.
3. **The file score copy is updated in the same loop.** Search reads `f.score`
   through `files_ranked`, so the score copy stays on `files`. The old bulk
   `UPDATE files SET score = COALESCE((SELECT r.score ...))` took 190.7 ms in
   the Python profile. The new loop executes a cached `UPDATE files SET score =
   ?1 WHERE id = ?2` with the value it just computed; missing rows keep their old
   rank score through one bulk update over `WHERE missing = 1`. A three-pair
   test of this change against the bulk update measured 441.6 / 440.2 / 478.2 ms
   against 465.6 / 444.7 / 484.6 ms. In a side test, changing the search walk
   batch from 256 to 128 rows lowered 500-query p50 from 0.79–0.80 ms to
   0.70–0.71 ms on 100k but raised sparse and zero edge queries from about 5.0 ms
   to 5.6–6.3 ms; it was reverted to 256.
4. **What remains unmeasured.** The 1M index was removed before this pass, so
   the 1M rank figures stay at the earlier 1M block: 10.04 s in the same-index
   A/B, 19.10 s first run (cold pages) and 11.70 s warm rerun on the previous
   build. At 100k the final build is 489.1–504.2 ms against 622.6–662.7 ms old
   (about 20% faster on the median; median 489.1 against 622.6 over seven
   pairs). Rank is still an hourly background job, not a budget row.
5. **Gates.** Nineteen release gate runs on 16 Dec pass 12 checks each. The
   latest three, on the rank build on a quiet PC, are in the table above;
   search p50 0.63–0.64 ms / p95 0.90–0.94 ms, timeline p95 0.159–0.218 ms and
   scan 4.36–4.53 s cold / 0.96–0.97 s warm. Three earlier runs on the same
   build overlapped another process using about 60% CPU; they also passed
   12 checks, with scan 9.13–28.82 s cold / 2.91–8.61 s warm, search p50
   1.52–12.20 ms / p95 4.09–15.85 ms and timeline p95 0.68–7.44 ms. Budgets
   are unchanged.

## 1M on the current build, Today cache and edge walk — 18 December 2026

Machine: this PC, release build. The 1M corpus (1,000,000 files, 20,000
projects) was rebuilt at `%TEMP%\filex-1m`: 295.6 s to make. Scan on the final
build: 87.67 s cold (1,000,000 added, 0 missing) and 15.21 s warm (0 changed).
The same corpus took 78.18 s cold / 16.33 s warm just before the code changes;
earlier clean runs were 74.1–75.4 s / 14.7–16.7 s. The index after rank is
1,725,960,192 bytes (1.73 GB). No budget number changed.

| Measure | Value | How |
|---|---|---|
| 1M search, 500 queries, final build | p50 0.59–0.60 ms, p95 0.70–0.71 ms, p99 0.77–0.81 ms, max 0.95–1.03 ms; 50.0 hits each; budgets 20 / 50 ms met | `filex-bench search --queries 500`, two clean runs |
| 1M 30-query set, final build | 30 of 30 sensible first results; p95 0.83 ms | `filex-bench queries` |
| 1M edge queries, final build (median of 5) | sparse `000123` 4.19–4.43 ms (1 hit); medium prefix `004` 5.81–5.93 ms (50); zero `zzznope` 4.29–4.41 ms (0); underscore phrase `flint_cloud` 37.16–37.58 ms (50; 4,124 matches); non-ASCII zero `café` 0.13 ms (0); dense non-ASCII `alphá` 18.49–18.73 ms (50) | same runs |
| Rank rescore, 1M, final build | 4,272.9 ms for 1,020,000 rows (three runs today: 4,272.9 / 4,323.8 / 4,456.6 ms); was 10,040.3 ms in the 16 Dec A/B and 11,696.7 ms on a warm rerun | `filex-bench rank` after the scan |
| Today cards query, 1M | old per-project `MAX(ts)` + rank subquery 53.8–57.9 ms; cached `last_alive` + rank join 27.2–30.1 ms (same DB, Python timings, 5 runs each); 0 mismatches against `MAX(events.ts)` on all 20,000 projects | profile script on `scan.db` |
| Today load in the app, 1M | 22 ms cold and 22 ms warm; was 53 and 50 ms on the Today-cap build | timing marks from the probe below |
| CLI `today` on 1M | 52 ms wall, 54 lines (20 Alive cards and the hidden count); earlier 71 ms and 148 ms | `filexd today` |
| 1M app, final build, clock jobs stamped | three probes: cold load 37–41 ms, first frame 199–218 ms (budget 300 ms met); warm open 183–185 ms (budgets 100 / 40 ms missed; GPU attach 111 ms, rows 35 ms, Today 22 ms); window working set 79.9–101.6 MB (budget 90 MB; 3 of 6 readings over; earlier Today-cap build 81–112 MB, five of six over) | headless `Filex.exe` probe, isolated 1M copy, no input |
| Timeline, 1M events | 200 pages of 200 rows: 40,000 rows, 0 duplicates, p50 0.949 ms, p95 1.671 ms, max 1.987 ms; budget 8 ms met | `filex-bench timeline --pages 200` on a copy of the 1M index as `timeline.db` |
| Release gates, final build, three clean runs | 12 checks, 0 failed each: scan 3.85 / 3.77 / 3.78 s cold and 0.87 / 1.04 / 0.92 s warm; search p50 0.57–0.58 ms, p95 0.73–0.79 ms; watch 0 lost, 0 deleted, 1.2–1.3 ms to ledger; timeline p95 0.184–0.194 ms; binary 10.26 MB | `filex-bench gate` |
| Tests | 125 pass: 111 core, 6 gpui-panes, 2 app, 1 crash, 5 CLI (+2 `db` tests for the migration and cache update, +2 `timeline` tests for the match walk and fallback) | `cargo test --workspace` |
| `Filex.exe` on disk | 10,758,656 bytes = 10.26 MB at measurement time; 10,762,240 bytes after the audit follow-up (budget 12 MB) | `ls -la target/release/filex.exe` |

Facts from this pass:

1. **Today caches each project's last event time.** `projects.last_alive` now
   holds the newest event ts per project. An older database gets the column
   and a one-time fill in one transaction on open; a meta marker records the
   fill, so a half-applied migration fills its NULL rows on the next open.
   Event writers move the value forward in the same transaction as the event:
   the scan once per touched project at the end of the scan (not once per
   file), `add_event` (used by the journal watcher inside its transaction),
   the inbox, and the foreground watcher. Undo, snapshots and ledger rows do
   not write project events. Two tests cover the migration and the
   forward-only update. A trigger was tried first and
   dropped: in an A/B on the 100k gate index it raised cold scan from
   3.83–4.03 s to 7.33–7.34 s (about 82%), far over the 10% rule. On the
   rebuilt 1M index, 0 of 20,000 projects had a `last_alive` that differed
   from `MAX(events.ts)`. The old Today query spent about 40 ms on 20,000
   correlated `MAX(ts)` index seeks and 12 ms on rank; the new query reads the
   cached value and one rank join. `cards()` uses the same column and join.
2. **Medium match sets walk the ranked index.** `match_list_order` now reads
   up to 8,192 FTS5 match ids, then for a set of at least 512 ids walks
   `files_ranked` in page order and checks a hash set. It takes this path when
   the expected rows to fill the page (`limit × max file id / matches`) fit in
   80% of a 16,384-row cap; batches are 512 rows. If the cap is reached or the
   set is sparse, the temp id-set join runs as before. Tests cover the cap,
   the fallback order against the join, and paging. On the rebuilt 1M index
   the underscore phrase `flint_cloud` (4,124 matches) fell from 47.71 ms in
   this session and 51.46 ms in the 16 Dec log to 37.16–37.58 ms in two clean
   runs. One run right after a gate under outside load took 68.51 ms; the
   edge query is not a budget row, but it is still named as a limit. If the
   walk reaches its cap it then runs the id-set join, so that case pays both.
3. **Audit follow-up after the 18 Dec measurements.** The column add and fill
   now run in one transaction with a meta marker (`last_alive_filled`), so a
   half-applied migration fills its NULL rows on the next open. The inbox and
   foreground writers put their event row and `touch_project` in one
   transaction, and the scan batch calls `db::touch_project` instead of its
   own copy of the UPDATE. `cargo test --workspace` passes 125 tests. The
   rebuilt `Filex.exe` is 10,762,240 bytes = 10.26 MB. One gate run on this
   audit-fixed build, under outside load, passed 12 of 12 checks (scan 9.18 s
   cold / 1.72 s warm, search p50 1.06 / p95 1.93 ms, watch 0 lost / 0
   deleted, 1.1 ms to ledger, timeline p95 1.657 ms, binary 10.26 MB). The
   1M numbers above were measured before this follow-up; no search order,
   Today query or scan-project code changed in it.
3. **1M Timeline is measured.** The bench ran 200 pages of 200 rows over
   1,000,000 events on a copy of the rebuilt index as `timeline.db`: p50
   0.949 ms, p95 1.671 ms, max 1.987 ms, 0 duplicates. These are scan events:
   all share one timestamp and have no sessions, so the keyset tie-break is
   exercised but session joins are not. The app pages at 400 rows; scroll
   frames with a person scrolling are still not measured. Old-schema
   migration on a 1M database is still not measured (the migration fill has
   small unit tests only).
4. **App at 1M: cold start now passes; warm open and memory still miss.**
   Cold first frame was 199–218 ms against the 300 ms budget on three probes
   (was 400–427 ms on the earlier Today-cap build; probe runs vary with PC
   load). Warm open is 183–185 ms against 100 / 40 ms: 111 ms is GPU attach,
   35 ms is the row read and 22 ms is Today. Window working set is 79.9–101.6
   MB against 90 MB (3 of 6 readings over; 100k control 62.5–69.5 MB on
   16 Dec). A 16 MB `mmap_size` cap was tried for memory and did not help
   (76.3–99.9 MB over three probes), so the 128 MB mapping stayed.
5. **Loaded runs still pass but are slower.** Five gate runs while the PC
   was busy passed 12 of 12 with scan 7.56–16.69 s cold, search p50 1.06–1.20
   ms / p95 1.36–1.92 ms, and one 1M rescan of the same corpus took 363.84 s
   cold / 35.66 s warm with the trigger build. Those numbers show the machine
   load, not the final build; the clean runs above are the record. No budget
   number changed.

## 1M app pass: cached counts, project scores and overlapped open — 18 December 2026

Machine: this PC, release build (rustc 1.100.1). The 1M corpus stayed at
`%TEMP%\filex-1m` (1,000,000 files, 20,000 projects). Outside load rose during
this pass: the PC ran about 2–2.8x slower late than in the morning. The fresh
1M scan, rank and gate runs below were taken under that load; the morning
figures from the same day are listed for comparison. No budget number
changed.

| Measure | Value | How |
|---|---|---|
| Fresh 1M scan, final build | 188.21 s cold / 29.97 s warm, 1,000,000 added, 0 missing; the same corpus took 68.46 / 14.79 s in the morning on the build before the project score cache, and the PC ran 2–2.8x slower here | `filex-bench scan --home <1M home>` |
| 1M search, final build | 500 queries: p50 0.60 ms, p95 0.69 ms, p99 0.76 ms, max 1.61 ms, 50.0 hits; edges: sparse 4.29, medium 5.96, zero 4.52, `flint_cloud` 40.60, non-ASCII zero 0.13, dense non-ASCII 17.65 ms | `filex-bench search --queries 500` |
| 1M 30-query set, final build | 30 of 30 sensible, p95 0.66 ms | `filex-bench queries` |
| 1M rank, final build | 8,254.1 ms for 1,020,000 rows; morning prior build 4,275.9 ms (about 1.9x slower PC by this run) | `filex-bench rank` |
| 1M Timeline, final build | 200 pages of 200 rows: 40,000 rows, 0 duplicates, p50 1.030 ms, p95 1.672 ms, max 2.401 ms (budget 8 ms met) | `filex-bench timeline --pages 200` on a copy of the index as `timeline.db` |
| 1M window memory, final build | final six probes: 67.5–83.1 MB cold and 69.4–84.8 MB warm, 0 of 12 readings over 90 MB; earlier same-build probes reached 90.2–94.9 MB, so the 90 MB budget still misses in some runs; before this pass 79.9–101.6 MB (3 of 6 over) | headless `Filex.exe` probe, 1M copy, clock jobs stamped, no input |
| 1M app timing, final build | load 2–5 ms (was 33–40 ms); Today read 2–9 ms (was 16–27 ms after `last_alive`, 53–55 ms before); final six probes warm 263–388 ms plus one 1,262 ms stall; morning probes on this build 117–296 ms; same-state A/B: old 380–384 ms → new 256–284 ms (GPU attach 220–263 ms on both); cold first frame 199–442 ms in the loaded final six (two over 300), 162–234 ms in earlier final-build probes (A/B 175 / 190) | same probes; `FILEX_TIMING=1` marks; old binary built from `fb09c33` |
| 100k gates, final build, three loaded runs | 12 checks, 0 failed each: scan 10.21 / 4.37 / 6.13 s cold and 1.57 / 1.63 / 2.03 s warm; search p50 1.02 / 0.57 / 1.10 ms, p95 2.00 / 0.64 / 1.70 ms; watch 0 lost, 0 deleted, 2.1 / 2.2 / 3.1 ms; timeline p95 1.605 / 0.500 / 0.321 ms; binary 10.28 MB. Morning clean gates on the prior build: 3.85 / 3.77 / 3.78 s cold, 0.87 / 1.04 / 0.92 s warm, search 0.57–0.58 / 0.73–0.79 ms, timeline 0.184–0.194 ms, watch 1.2–1.3 ms | `filex-bench gate` |
| Tests and binary | 129 tests pass (115 core, 6 gpui-panes, 2 app, 1 crash, 5 CLI); `Filex.exe` is 10,781,184 bytes = 10.28 MB (budget 12 MB) | `cargo test --workspace`, `ls -l` |

Facts from this pass:

1. **The live file count is cached.** Each app open ran a 29 ms `COUNT(*)`
   scan over `files_missing_seen` at 1M files. The value now lives in
   `meta['files.live_count']`; an older database gets it once on open. Writers
   move it by the rows they really add, hide or bring back: folder, file and
   row changes in `watch.rs`, capture upserts in `inbox.rs`, revive rows in
   `undo.rs`. A full scan recounts exactly before its transaction commits.
   Tests cover the cache rebuild, corrupt and missing values, and writer
   deltas. Undo runs its file-row change, count delta, ledger line and done
   marker in one transaction, so a failed undo rolls both back; a new test
   checks that rollback.
2. **Today walks a project-score index instead of sorting the whole table.**
   The old Today query joined 20,000 projects to rank, sorted them, then built
   cards; it touched the projects table on every open, and a no-Today probe
   showed it added 8–18 MB of working set. `projects.score` now holds a copy
   of the project's rank score, written by `rank::rescore` with the rank row;
   an older database gets the column and one-time fill from `rank` on open.
   `projects_today(score DESC, COALESCE(last_alive, created_at) DESC, name)`
   serves the card order and `projects_alive(COALESCE(last_alive, created_at))`
   serves the alive count; the query plan uses covering index scans. Cards,
   `card_by_id` and palette project hits read `projects.score`; cards are
   built only for the 26 shown. Today read fell to 2–9 ms.
3. **A warm open reads data while the GPU session attaches.** The rows and
   Today snapshot are read on a worker started before `request_windowing`; the
   main thread joins after the GPU attach. The cold loader already did this
   before the first frame. `load_ms` still covers open, schema check and rows.
   On the same slow GPU state, old 380–384 ms vs new 256–284 ms (load 33 → 2
   ms). Morning probes on this build were 117–296 ms, so warm open still missed
   before the afternoon load rose; the earlier pass on the rebuilt index
   measured 183–185 ms.
4. **Window memory is still an intermittent miss.** The final six probes all
   stayed under 90 MB (67.5–84.8 MB), but earlier probes on the same build
   reached 90.2–94.9 MB. The extra 8–18 MB from the old Today scan is gone;
   the remaining spread appears during GPU attach and window creation and
   moves with machine state. Before this pass: 79.9–101.6 MB, 3 of 6 over.
   The 100k control was 62.5–69.5 MB (16 Dec).
5. **Warm open still misses, and the GPU attach floor varies with the PC.**
   Probes on this build saw GPU attach at about 100 ms in the morning and
   220–260 ms in the loaded afternoon (an empty database also took 180–224 ms
   warm in the afternoon). In the same-state A/B the new build cut 124 ms from
   warm open but stayed over the 100 / 40 ms budget. Keeping the GPU session
   would hold about 56 MB in the tray against its 40 MB budget. Do not change
   the budget without a written reason here.
6. **The loaded runs are outside load, not a code regression.** Morning clean
   gates (prior build) passed 12/12 with scan 3.77–3.85 s cold / 0.87–1.04 s
   warm and search p95 0.73–0.79 ms. The final build's three gate runs under
   load also passed 12/12, with scan up to 10.21 s cold and timeline p95 up to
   1.605 ms. The fresh 1M scan and rank ran about 2–2.8x slower than the
   morning; the same 1M Timeline p95 stayed within 0.4% (1.671 → 1.672 ms).
   Old-schema migration on a 1M copy was measured once in this pass: adding
   `projects.score` and the two project indexes took 43 ms in `load_ms` on the
   first open of the older 1M copy (one run, not a benchmark).

## Search underscore phrase follow-up — 18 December 2026

Machine: this PC, Windows 11, release build. The full 1M disk corpus from the
1M app pass was removed to free disk. For a paired A/B this pass used a
1,000,000-row SQLite index built directly in the temp folder with the bench
schema: 20,000 projects, one `files_fts` row per file with an 80-word body,
realistic word frequencies, and 4,124 matches for `flint_cloud` (the same
match count as the full corpus). It measures the 1M-row query path, not a disk
scan. The full-corpus 1M search was not re-run after this change. No budget
number changed.

Change: `walk_match_ids` used 512-row batches, with a new prepared statement,
keyset seek and vector collect for each batch. A medium set needs about 12,000
ranked rows to find 50 hits, so `flint_cloud` paid about 24 batch queries. It
now runs one streaming query over the covering `files_ranked` index and drops
the row cursor as soon as 50 hits are found, or after the same 16,384-row cap
(which then falls back to the temp id-set join). The search order, keyset
paging, sparse/zero match-list path, dense non-ASCII/underscore probe walk and
existing tests are unchanged.

| Edge query, synthetic 1M-row index | Before: batched walk | After: streaming walk |
|---|---|---|
| sparse path `000123` (1 hit) | 14.75 ms (14.69–15.29) | 15.02 ms (14.76–15.29) |
| medium prefix `004` (50 hits) | 16.74 ms (16.32–17.08) | 16.79 ms (16.65–17.04) |
| zero `zzznope` (0 hits) | 16.25 ms (16.00–16.36) | 16.04 ms (15.07–16.71) |
| underscore phrase `flint_cloud` (50 hits) | 14.89 ms (14.72–14.90) | 6.73 ms (6.62–6.80) |
| non-ASCII zero `café` (0 hits) | 0.15 ms (0.09–0.16) | 0.09 ms (0.09–0.13) |
| dense non-ASCII `alphá` (50 hits) | 28.80 ms (28.65–29.98) | 28.76 ms (28.26–29.31) |

Method: old and new `filex-bench` release binaries were built from this tree;
old is commit `ffef48c`, new is the streaming change. They ran alternating
old/new three times each on the same synthetic 1M-row index with `filex-bench
search --queries 100`. Each edge figure is its median of five timed runs after
one warm run; the table shows the median and range over the three invocations.
The underscore phrase is 2.2x faster (14.89 → 6.73 ms). Sparse, medium, zero
and non-ASCII paths are unchanged and stay within run-to-run noise: sparse is
+0.27 ms (+1.8%, ranges overlap), medium +0.05 ms, zero −0.21 ms, non-ASCII
zero −0.06 ms, dense non-ASCII −0.04 ms. No edge median worsened by more than
2%. Random 100-query runs: old p50 1.95–1.99 / p95 2.57–2.86 ms; new p50
1.92–2.05 / p95 2.45–2.72 ms, 50.0 hits each. Before this change the
full-corpus 1M record for `flint_cloud` was 37.16–37.58 ms clean and 40.60 ms
loaded with the batched walk; the original 51.46 ms baseline stays in the
earlier sections. The 1M app-pass numbers in those sections were not
re-measured after this change.

Final build, default 100k gate: 12 of 12 checks pass. Scan 5.30 s cold / 1.16
s warm; search 500 queries p50 0.65 / p95 0.91 / p99 1.10 / max 1.24 ms, 50.0
hits each; edge queries sparse 5.40, medium 20.06, zero 4.71, `flint_cloud`
3.88, non-ASCII zero 0.04 and dense non-ASCII 14.78 ms; watch 0 lost, 0
deleted, 1.7 ms to ledger; timeline 100 pages of 200 rows p50 0.239 / p95
0.303 / max 0.43 ms, 0 duplicates; binary 10.28 MB (10,781,696 bytes, budget
12 MB). `cargo test --workspace` passes 129 tests (115 core, 6 gpui-panes, 2
app, 1 crash, 5 CLI). The full-corpus 1M timing with the streaming walk is not
measured.

## Duplicate view follow-up — 18 December 2026

Change: `duplicates::groups_with(conn, limit, files_per_group)` caps paths per
group inside a SQL window query, so a group with hundreds of copies does not
read them all. `groups` keeps its 50-path default for the CLI and tests. The
app Duplicates overlay now asks for 10,000 groups × 8 paths, formats and
flattens the groups through the shared core `view_rows` builder, stores the
rows in `Rc`, and draws only visible rows with `uniform_list` (fixed-height
rows with truncation so long paths cannot wrap over the next row). An app
unit test covers the flattening, path order and path cap; the existing core
duplicate test also checks the 8-path window.

Measurement: a temp DB was built from the bench schema with 30,000 live files
in 10,000 groups of 3 (plus the 10 corpus files). The release bench ran
`filex-bench duplicates --groups 10000` three times: **95.57, 106.18, 100.69 ms**
for `totals` + `groups_with` + the shared row builder (text formatting and
flatten; median 100.69 ms), returning 10,000 of 10,000 groups, 30,000 of
30,000 files shown and 40,000 flat rows. This measures the data load the app
does before opening the list, not frame time. The app also wraps the rows as
`SharedString` for GPUI after the timed block; that wrapper step is not timed
separately. The list is
virtualized, but 60 fps with a person scrolling in the app was not measured;
no Filex window was opened. Final build gate: 12 of 12 pass; `cargo test
--workspace` passes 131 tests (115 core, 6 gpui-panes, 4 app, 1 crash, 5 CLI);
`Filex.exe` is 10.29 MB (10,791,424 bytes, budget 12 MB). No budget number
changed.

## Budget changes

Every change to a budget needs an entry here, with a reason.

- 2026-12-14: budgets set for the first time. Sources: measured W0 numbers for memory and binary, and design targets for anything not built yet (search, scan, tray, CPU). Unbuilt budgets are marked "unbuilt" in the log until their week lands.
- 2026-12-14: the tray budget is **35 MB**, one number, in `bench/budgets.toml`. 12 MB is a stretch goal, not a gate. Reason: W0 showed the renderer is the 60 MB floor, so a window that closes must release it. W4 spiked whether that is possible; the answer is logged here when it lands.
- 2026-12-14: new budget `[journal] read_records_per_s = 1,000,000`. Reason: W1 measured 28.5M records/s on a warm cache and the number must not regress in silence. The floor sits 28 times lower than the measurement, because a cold disk and a smaller page cache are not regressions.
- 2026-12-14: new budget `[search] hits_per_query = 40`. Reason: the gate could go green with an empty search table, because a search that finds nothing is fast. The bench asks for 50 hits and the corpus returns 50 every time, so 40 catches a broken index and keeps room for a query that matches fewer files.
- 2026-12-15: new budget `[watch] burst_files = 4000`. Reason: the gate now checks lost events on a copy, and the copy needs a size in the one place numbers live. 4,000 is the number ROADMAP §2.2 and DESIGN name. The bench deletes one in eight after the copy and checks those rows too. Measured: 0 lost, 0.9 ms to the ledger.
- 2026-12-15: no number changed. The journal floor of 1M records/s held at 8.3M on a busy disk, over a full 297,649 record read.
- 2026-12-15: `[search] p50_ms` 15 → 20. Reason: the same 100,000 file search, with no search change since W1, measured p50 8.8 ms on a quiet disk and 12.6 to 15.1 ms on a busy one. The gate failed once at 15.08 ms and passed at 14.9 ms. The old number guarded a quiet-run measurement, not the machine a user has. p95 stays at 50 ms.
- 2026-12-16: no number changed in W14–W24. Final gate after the audit fixes: 12 checks, 0 failed (search p50 9.7 ms / p95 18.7 ms; timeline p95 0.16 ms; binary 10.13 MB; scan cold 45.7 s under load). The 30-query synthetic set: 30 of 30, p95 5.11 ms. No budget number changed.
- 2026-12-16: no number changed in the polish pass. Latest gate after the audit fixes: 12 checks, 0 failed (search p50 8.3 ms / p95 17.1 ms; timeline p95 0.81 ms; binary 10.19 MB; scan cold 80.6 s under load). The 30-query synthetic set: 30 of 30, p95 4.90 ms. No budget number changed.
- 2026-12-16: no number changed in the speed pass. Gate after review fixes: 12 checks, 0 failed (scan cold 4.08 s, warm 1.50 s; search p50 8.1 ms / p95 16.1 ms; timeline p95 0.32 ms; binary 10.21 MB). The 30-query synthetic set: 30 of 30, p95 8.49 ms (4.64 ms just before).
- 2026-12-16: no number changed in the startup profile. Latest gate: 12 checks, 0 failed (scan cold 3.78 s, warm 0.86 s; search p50 4.7 ms / p95 8.0 ms; timeline p95 0.19 ms; binary 10.22 MB). The 30-query set: 30 of 30, p95 5.01 ms. Tests 98 pass. Warm open still misses its 100 ms and 40 ms budgets (138–164 ms across an empty DB and the 100k index); see Startup profile. No budget number changed.
- 2026-12-16: no number changed in the 1,000,000-file scan re-run. Latest gate remains 12 checks, 0 failed. 1M cold scan 74.1–75.4 s and warm 14.7–16.7 s over two runs (before the speed pass 553.4 s / 142.2 s), 1,000,000 added, 0 missing. No budget number changed.
- 2026-12-16: no number changed in a quiet re-run after the speed and polish commits (same release binaries). Gate: 12 checks, 0 failed (scan cold 8.19 s, warm 1.44 s; search p50 8.6 ms / p95 15.9 ms; timeline p95 0.44 ms; watch 0 lost; binary 10.21 MB). No budget number changed.
- 2026-12-16: no number changed in W5–W13. Search p50 stayed at 20 ms and p95 at 50 ms after the index-driven query fix (9.5 / 16.7 ms in the final gate under load; 4.6 / 7.9 ms standalone with ranked scores); timeline page stayed at 8 ms (0.14 to 0.27 ms p95 across runs); binary stayed at 12 MB (10.06 MB); scan stayed at 180 s (17.8 s cold quiet; 57.4 s with the PC busy; 553.4 s for 1,000,000 files). `[timeline] scroll_fps` remains 60 and unmeasured interactively.
- 2026-12-15: `[memory] tray_mb` 35 → 40. Reason: the W4 spike released the GPU session on window close and measured 36.3 to 37.5 MB working set 5 s after close, settling to 35.1 MB working set / 14.1 MB private at about 11 s (against 56.5 MB when the session stays alive). The old 35 MB left no room for the settle tail or machine noise. 40 MB keeps the tray far below the 58 to 60 MB open window. The warm-open budgets stay at 100 / 40 ms and are missed: 118 to 138 ms quiet because reattaching rebuilds the D3D11 device.
- 2026-12-16: no number changed in the W23 error-path pass or in the three-run release gate. Tests 111 pass (13 new error-path tests). Three consecutive release gates on the W23 binary: 12 checks, 0 failed each (scan 4.22–5.89 s cold / 1.02–1.89 s warm; search p50 4.67–9.58 ms / p95 8.12–30.01 ms; timeline p95 0.20–0.22 ms; watch 0 lost, 1.2–4.0 ms to ledger; binary 10.23 MB). The full-disk test uses SQLite's page cap, not a full volume; a real network share was not run. No budget number changed.
- 2026-12-16: no number changed in the 1M search, rank and app pass or the Today Alive cap. Tests 113 pass. Four release gates after the fix, 12 checks, 0 failed each: scan 5.79–15.26 s cold (15.26 s in run 1 right after the 1M cleanup; the other three 5.79–6.33 s) and 1.72–1.96 s warm; search p50 8.82–9.58 ms / p95 16.29–17.85 ms; timeline p95 0.29–0.60 ms; watch 0 lost, 1.4–2.8 ms; binary 10.24 MB; the last gate on the final binary after the audit fixes measured scan 5.79 s / 1.72 s, search 8.82 / 16.54 ms, watch 2.4 ms, timeline 0.31 ms. On the 1M index the same budgets miss: search p50 97.73 / p95 292.18 ms and 30-query p95 59.48 ms (measured while the PC ran 2.4–2.9x slower; even divided by that, still over 20 / 50), cold start 400–427 ms, warm open 267–281 ms and window working set 81–112 MB. Today's Alive band is capped at 20 with "and N more projects in Projects", only shown cards read counts, and the Projects list draws visible rows only; this cut 1M window memory from 746–763 MB to 81–112 MB (Today load 118 → 55 ms). No budget number changed.
- 2026-12-16: no number changed in the bounded search walk and the rank transaction. Tests 115 pass. Same-session A/B on a fresh 1M index (scan 170.81 s cold / 32.26 s warm): search p50 98.23 → 0.56 ms / p95 179.94 → 0.73 ms (500 queries, 50 hits each), 30-query p95 49.22 → 0.92 ms (30 of 30 sensible), rank 23,830.6 → 10,040.3 ms; 100k rank 2,617.4 → 496.4 ms and 500-query search 5.08 / 8.86 → 0.58 / 0.75 ms. Search and the 30-query target now meet at 1M; cold start, warm open and window memory still miss (measured earlier on the Today-cap build); Timeline and old-schema migration on 1M still not measured. Three release gates on the new binary: 12 checks, 0 failed each (scan 11.42 / 5.80 / 5.15 s cold and 2.57 / 1.77 / 1.67 s warm; search p50 1.20 / 0.88 / 0.48 ms, p95 7.69 / 1.84 / 0.82 ms; timeline p95 0.41 / 0.31 / 0.20 ms; watch 0 lost, 3.8 / 4.2 / 1.1 ms; binary 10.25 MB). No budget number changed.
- 2026-12-16: no number changed in the search and rank audit follow-up. Tests 120 pass. Final build on the same 1M index: 500 word queries p50 0.58 / p95 0.84 ms (50 hits each), 30-query p95 0.72 ms (30 of 30 sensible); edge medians sparse path 4.41 ms, medium prefix 5.81 ms, zero 4.55 ms, non-ASCII zero 0.19 ms, dense non-ASCII 18.72 ms, underscore phrase 51.46 ms (4,124 matches; over 50 ms, named in the limits); rank 11,696.7 ms on a warm rerun (19,097.2 ms first run with cold pages); CLI output identical old/new on 10 queries. Three final release gates: 12 checks, 0 failed each (scan 5.58 / 5.17 / 5.07 s cold and 1.55 / 1.62 / 1.54 s warm; search p50 0.78 / 1.08 / 1.06 ms, p95 1.51 / 1.41 / 1.74 ms; timeline p95 0.494 / 0.341 / 0.359 ms; watch 0 lost, 1.7 / 4.5 / 2.5 ms; binary 10.26 MB). The 20 / 50 ms budgets are met on the 500-query word set at 1M; cold start, warm open and window memory still miss (Today-cap build); Timeline and old-schema migration on 1M still not measured. No budget number changed.
- 2026-12-16: no number changed in the rank follow-up. Tests 121 pass. Seven A/B pairs on fresh 100k copies: rank old 563.1–662.7 ms (median 622.6) → new 447.6–504.3 ms (median 489.1); final three pairs 622.6–662.7 → 489.1–504.2 ms. 1M rank not re-run (index removed; last 1M readings 10.04 s A/B and 11.70 s warm rerun). Nineteen release gates on 16 Dec pass 12 of 12; latest three clean on the rank build: scan 4.53 / 4.36 / 4.38 s cold and 0.97 / 0.96 / 0.97 s warm; search p50 0.63–0.64 ms / p95 0.90–0.94 ms; timeline p95 0.159–0.218 ms; watch 0 lost, 1.5–1.7 ms; binary 10.25 MB. Three earlier gates on the rank build ran under outside load (about 60% CPU) and also passed 12 of 12. No budget number changed.
- 2026-12-18: no number changed in the 1M re-run, Today cache and edge walk. Tests 125 pass. Three clean release gates on the final build pass 12 of 12 each: scan 3.85 / 3.77 / 3.78 s cold and 0.87 / 1.04 / 0.92 s warm; search p50 0.57–0.58 ms / p95 0.73–0.79 ms; watch 0 lost, 0 deleted, 1.2–1.3 ms to ledger; timeline p95 0.184–0.194 ms; binary 10.26 MB. Loaded gates also passed 12 of 12 with slower numbers. Rebuilt 1M index (final build): scan 87.67 s cold / 15.21 s warm, 1,000,000 added, 0 missing; search 500-query p50 0.59–0.60 / p95 0.70–0.71 ms, 30-query p95 0.83 ms (30 of 30 sensible), edge `flint_cloud` 37.16–37.58 ms in two clean runs (was 51.46 ms; one loaded run 68.51 ms); rank 4,272.9 ms for 1,020,000 rows (was 10.04 s A/B and 11.70 s warm rerun); Timeline 200 pages of 200 rows over 1M events p95 1.671 ms, 0 duplicates; Today load 22 ms (was 53–55 ms); app cold start 199–218 ms (meets 300 ms), warm open 183–185 ms (misses 100 / 40 ms), window memory 79.9–101.6 MB (misses 90 MB; 3 of 6 readings over). Cold start is the one 1M app budget that moved from miss to pass; warm open and memory stay misses. No budget number changed.
- 2026-12-18: no number changed in the duplicate view follow-up. Tests 131 pass. The 10,000-group / 30,000-file / 40,000-flat-row load took 95.57 / 106.18 / 100.69 ms over three release bench runs; the final 100k gate passes 12 of 12 and `Filex.exe` is 10.29 MB (10,791,424 bytes). 60 fps scrolling is not measured.
- 2026-12-18: no number changed in the folder picker follow-up. Tests 130 pass (115 core, 6 gpui-panes, 3 app, 1 crash, 5 CLI). The Welcome *Choose a folder...* button and `Ctrl+K` → Add watched folder (Tab) now call GPUI `prompt_for_paths` for one directory, then use the same `remember_root` and background scan path as a typed path. The app unit test covers the first-path pick result; picker errors go to the status line (and the palette error when it is open) so no failure is silent. No speed number changed; the native dialog was not opened on the desktop during this pass. Final 100k gate on the folder-picker build: 12 of 12 pass; binary 10.29 MB (10,786,816 bytes, budget 12 MB).
- 2026-12-18: no number changed in the search streaming walk follow-up. Tests 129 pass. The final 100k gate passes 12 of 12 (search p50 0.65 / p95 0.91 ms; edge `flint_cloud` 3.88 ms; binary 10.28 MB = 10,781,696 bytes). On the paired synthetic 1M-row A/B (3 alternating runs each, `--queries 100`), the `flint_cloud` median fell from 14.89 to 6.73 ms (2.2x faster). Unchanged paths stayed within run-to-run noise: sparse 14.75 → 15.02 ms (+1.8%, ranges overlap), medium 16.74 → 16.79, zero 16.25 → 16.04, non-ASCII zero 0.15 → 0.09, dense non-ASCII 28.80 → 28.76 ms; no edge median worsened by more than 2%. The full-corpus 1M search was not re-run after this change.
- 2026-12-18: no number changed in the 1M app pass (cached live count, project score cache, overlapped warm read). Tests 129 pass. Three loaded release gates on the final build pass 12 of 12 each (scan 10.21 / 4.37 / 6.13 s cold, 1.57 / 1.63 / 2.03 s warm; search p50 0.57–1.10 / p95 0.64–2.00 ms; timeline p95 0.321–1.605 ms; watch 0 lost, 2.1–3.1 ms; binary 10.28 MB). Fresh 1M index on the final build under 2–2.8x outside load: scan 188.21 s cold / 29.97 s warm, search p50 0.60 / p95 0.69 ms, 30-query p95 0.66 ms, rank 8,254.1 ms, Timeline p95 1.672 ms with 0 duplicates. App final six probes: memory 67.5–84.8 MB (0 of 12 readings over 90; earlier same-build probes 90.2–94.9 MB), Today read 2–9 ms (was 16–27 ms), load 2–5 ms (was 33–40 ms), warm open still misses (same-state A/B old 380–384 → new 256–284 ms; morning probes 117–296 ms; final loaded probes 263–388 ms plus one 1,262 ms stall), cold 199–442 ms in the loaded final six (two over 300; earlier final-build probes 162–234 ms). No budget number changed.
