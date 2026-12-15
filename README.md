# Filex

**You cannot lose work silently.**

Filex is a local-first workspace for Windows. It watches the folders you choose, remembers what you were doing, and asks before anything goes quiet. Your files stay where they are.

[Website](https://bindles.github.io/filex/) · [How it works](https://bindles.github.io/filex/how.html) · [Why](https://bindles.github.io/filex/why.html) · [Build log](https://bindles.github.io/filex/blog/)

## The promise

A disk can die. A person can delete a folder on purpose. Filex does not pretend otherwise.

The promise is smaller and true: **if a thing goes away, Filex tells you, keeps a copy where it can, and asks you what to do. Nothing disappears in silence.**

## What works today

Filex is an early build. This table is the truth, not the roadmap.

| Part | State |
|---|---|
| Index, file identity, projects, sessions, rank, Wake queue, ledger | works |
| NTFS change journal reader | works: 28.5M records/s, no admin needed |
| CLI `filexd` (24 commands) | works |
| GPUI window | one screen, reads the index, 199 ms cold start |
| Speed guard `filex-bench` | works: 100,000 file corpus, gate green, 10 checks |
| Live watcher: journal into the index | works: `filexd watch`, 300 files and 50 deletes live with 0 missing; 0 lost in a 4,000 file bench |
| Watch roots and exclusions | works: `filexd roots add|remove`, `filexd exclude add|remove`; scan and watch honor them |
| Fallback watcher (no journal) | works: `filexd watch --fallback <folder>`; the app starts it for roots without a journal |
| Targeted rescan | works: a gap or fallback overflow queues folders; `filexd rescan [folder]` walks only them |
| Tray, hotkey, single instance | works: tray icon (Open and Quit; Pause and Resume wait for W5), Ctrl+Shift+Space, one instance; closing the window stays in the tray and releases the GPU session |
| One-click Pause and Resume | next |
| Five of the six screens | next |

## The numbers

Measured on one Windows 11 PC on 14 and 15 December 2026, release build. This table is a snapshot. The log is [`PERF.md`](PERF.md); the only budgets are in [`bench/budgets.toml`](bench/budgets.toml).

| Measure | Value |
|---|---|
| Scan 100,000 files, empty index | 12.8 s on a quiet disk; 29 to 36 s under load |
| Search p95, 100,000 files | 13.3 to 33.7 ms (load varies; p50 8.8 to 20.5 ms) |
| Change on disk to ledger line | 0.6 to 2.0 ms (load varies) |
| Change journal read | 28.5M records/s |
| Tests | 48 pass; speed gate 10 checks |
| App on disk | 9.46 MB |
| Window memory | 58 to 60 MB |
| Tray memory | 35 to 38 MB working set (14 MB private settled) |
| Warm reopen, tray to window | 118 to 155 ms across probes (target 100 ms; the D3D11 device rebuild alone takes 94 to 102 ms) |
| Cold start | 199 to 272 ms quiet; up to 477 ms under load (budget 300 ms) |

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
millisecond. A journal that wrapped or restarted is walked from the folders and
named in the ledger. `filexd log` shows what happened.

`Filex.exe` reads `%LOCALAPPDATA%\Filex\filex.db` unless `FILEX_DB` points elsewhere.

`Filex.exe` runs one instance per session. Closing the window leaves Filex in the tray with the GPU session released. Press `Ctrl+Shift+Space` or use the tray icon to reopen it; quitting is in the tray menu. A second `Filex.exe` launch wakes the first window and exits. The Pause and Resume tray entries are grayed until W5.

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

- **Roots.** `filexd roots add|remove <folder>` changes the watched folders. Scan and watch honor them. The window lists the roots; it has no folder picker yet, so add roots with the CLI (the text field arrives in W6).
- **Exclusions.** `filexd exclude add|remove <pattern>` adds a skip pattern: a folder or file name, a path prefix, or a name with `*` wildcards. Case does not matter. A scan skips excluded folders and files; the watch and fallback paths drop new changes under them. An exclusion is a skip rule, not a delete rule: an old row stays in the index, but a later scan marks it missing, so it leaves the live list and search.
- **Fallback watcher.** A network share, a non-NTFS disk, or a volume whose journal cannot be opened cannot be covered by the journal reader. `filexd watch --fallback <folder>` watches such a folder with `ReadDirectoryChangesW` (raw Win32 calls, no new crate). It uses the same record shape and apply path, writes ledger lines with source `fallback`, and never touches the journal cursor. The app starts the same watcher for each root whose volume has no readable journal and walks those roots once at startup to cover changes made while it was closed.
- **Rescan.** A journal gap queues the watched roots; a fallback buffer overflow queues its folder. `filexd rescan` walks the queued branches; `filexd rescan <folder>` adds that branch to the queue and walks the queue. A fallback overflow writes one `gap` line first, then walks its folder again.

Limits today: the window has no root picker; the app's journal watcher follows the system drive only (a root on another NTFS volume needs `filexd watch --volume <drive>`); a journal gap still walks every root because Filex does not know which folder changed; the fallback has run on a local folder, not a real network share. Warm reopen after closing to the tray takes 118 to 155 ms across probes, over the 100 ms target, because GPUI rebuilds the D3D11 device; keeping it would hold 56 MB in the tray.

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
- [`ROADMAP.md`](ROADMAP.md): 26 weeks, six gates.
- [`PERF.md`](PERF.md): the numbers, week by week.
- [`bench/budgets.toml`](bench/budgets.toml): the only copy of every budget.
- [`docs/`](docs/index.html): the source of the [live site](https://bindles.github.io/filex/), with the how and why pages and the build log.

## License

MIT. See [`LICENSE`](LICENSE).
