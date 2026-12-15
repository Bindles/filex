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
| W5 | — | — | — | — | — | — | — | |
| W6 | — | — | — | — | — | — | — | |
| W7 | — | — | — | — | — | — | — | |
| W8 | — | — | — | — | — | — | — | gate 2 |
| W9 | — | — | — | — | — | — | — | |
| W10 | — | — | — | — | — | — | — | |
| W11 | — | — | — | — | — | — | — | |
| W12 | — | — | — | — | — | — | — | gate 3 |
| W13 | — | — | — | — | — | — | — | |
| W14 | — | — | — | — | — | — | — | |
| W15 | — | — | — | — | — | — | — | |
| W16 | — | — | — | — | — | — | — | gate 4 |
| W17 | — | — | — | — | — | — | — | |
| W18 | — | — | — | — | — | — | — | |
| W19 | — | — | — | — | — | — | — | |
| W20 | — | — | — | — | — | — | — | gate 5 |
| W21 | — | — | — | — | — | — | — | |
| W22 | — | — | — | — | — | — | — | |
| W23 | — | — | — | — | — | — | — | |
| W24 | — | — | — | — | — | — | — | |
| W25 | — | — | — | — | — | — | — | |
| W26 | — | — | — | — | — | — | — | gate 6, 1.0 |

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

## Budget changes

Every change to a budget needs an entry here, with a reason.

- 2026-12-14: budgets set for the first time. Sources: measured W0 numbers for memory and binary, and design targets for anything not built yet (search, scan, tray, CPU). Unbuilt budgets are marked "unbuilt" in the log until their week lands.
- 2026-12-14: the tray budget is **35 MB**, one number, in `bench/budgets.toml`. 12 MB is a stretch goal, not a gate. Reason: W0 showed the renderer is the 60 MB floor, so a window that closes must release it. W4 spiked whether that is possible; the answer is logged here when it lands.
- 2026-12-14: new budget `[journal] read_records_per_s = 1,000,000`. Reason: W1 measured 28.5M records/s on a warm cache and the number must not regress in silence. The floor sits 28 times lower than the measurement, because a cold disk and a smaller page cache are not regressions.
- 2026-12-14: new budget `[search] hits_per_query = 40`. Reason: the gate could go green with an empty search table, because a search that finds nothing is fast. The bench asks for 50 hits and the corpus returns 50 every time, so 40 catches a broken index and keeps room for a query that matches fewer files.
- 2026-12-15: new budget `[watch] burst_files = 4000`. Reason: the gate now checks lost events on a copy, and the copy needs a size in the one place numbers live. 4,000 is the number ROADMAP §2.2 and DESIGN name. The bench deletes one in eight after the copy and checks those rows too. Measured: 0 lost, 0.9 ms to the ledger.
- 2026-12-15: no number changed. The journal floor of 1M records/s held at 8.3M on a busy disk, over a full 297,649 record read.
- 2026-12-15: `[search] p50_ms` 15 → 20. Reason: the same 100,000 file search, with no search change since W1, measured p50 8.8 ms on a quiet disk and 12.6 to 15.1 ms on a busy one. The gate failed once at 15.08 ms and passed at 14.9 ms. The old number guarded a quiet-run measurement, not the machine a user has. p95 stays at 50 ms.
- 2026-12-15: `[memory] tray_mb` 35 → 40. Reason: the W4 spike released the GPU session on window close and measured 36.3 to 37.5 MB working set 5 s after close, settling to 35.1 MB working set / 14.1 MB private at about 11 s (against 56.5 MB when the session stays alive). The old 35 MB left no room for the settle tail or machine noise. 40 MB keeps the tray far below the 58 to 60 MB open window. The warm-open budgets stay at 100 / 40 ms and are missed: 118 to 138 ms quiet because reattaching rebuilds the D3D11 device.
