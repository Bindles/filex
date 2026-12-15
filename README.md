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
| Tray, hotkey, one-click Pause and Resume | next |
| Five of the six screens | next |

## The numbers

Measured on one Windows 11 PC on 14 and 15 December 2026, release build. This table is a snapshot. The log is [`PERF.md`](PERF.md); the only budgets are in [`bench/budgets.toml`](bench/budgets.toml).

| Measure | Value |
|---|---|
| Scan 100,000 files, empty index | 12.8 s on a quiet disk; 26 to 31 s under load |
| Search p95, 100,000 files | 13.3 to 22.0 ms (load varies) |
| Change on disk to ledger line | 0.6 to 1.4 ms (load varies) |
| Change journal read | 28.5M records/s |
| App on disk | 9.4 MB |
| Window memory | 60 MB |
| Cold start | 199 ms |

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
