# ExiLense local game-data backend

`exilense-backend` is a local SQLite library and CLI crate for Path of Exile 2 game data, GGG patch changelogs, and cross-patch entity diff history.

## Crate modes

- **Offline query library (`default-features = false`).** Compiles `GameDataStore`, schema validation, parsers, and read queries without `reqwest`, `tokio`, or `clap`. `src-tauri` embeds this mode so the desktop app makes no network calls.
- **Sync CLI (`default` feature `sync`).** Adds the `exilense-gamedata` binary to fetch `repoe-fork/poe2` snapshots and PoE2Wiki or GGG forum patch changelogs into `gamedata.db`.

## Build and test

Run checks from the repository root. On Windows with self-contained linking, set `RUSTFLAGS` first.

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:RUSTFLAGS = "-C link-self-contained=yes"

cargo fmt --manifest-path backend/Cargo.toml -- --check
cargo clippy --manifest-path backend/Cargo.toml --no-default-features -- -D warnings
cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path backend/Cargo.toml --no-default-features
cargo test --manifest-path backend/Cargo.toml --all-targets
```

## CLI commands

All commands output JSON to stdout.

### Sync game data and changelogs

Fetch the latest `repoe-fork/poe2` commit and PoE2Wiki `Version_1.*` patch notes, then checkpoint and vacuum `gamedata.db`:

```powershell
cargo run --manifest-path backend/Cargo.toml --bin exilense-gamedata -- sync --db gamedata.db
```

Ingest historical `repoe-fork/poe2` commits in chronological order to populate `data_snapshots` and `entity_history`:

```powershell
cargo run --manifest-path backend/Cargo.toml --bin exilense-gamedata -- sync --db gamedata.db --history-refs <commit1>,<commit2>
```

Available flags for `sync`:

- `--db <path>`: SQLite database path.
- `--git-ref <ref>`: Branch, tag, or commit ref on `repoe-fork/poe2`. Defaults to `master` when `--history-refs` is empty.
- `--history-refs <ref1,ref2,...>`: Comma-separated commits or refs ingested in order.
- `--skip-changelogs`: Skip fetching PoE2Wiki and forum patch notes.
- `--include-ea-forum`: Include thread links parsed from the GGG Early Access patch notes forum (`view-forum/2212`).

### Query a synced database

All query commands open the database in read-only mode.

```powershell
exilense-gamedata status --db gamedata.db
exilense-gamedata history --db gamedata.db --version 1.0.1 --entity-type mod --change-type modified --limit 50
exilense-gamedata changelogs --db gamedata.db
exilense-gamedata changelogs --db gamedata.db --version 1.0.1
exilense-gamedata search --db gamedata.db --entity-type unique --query Astramentis --limit 25
```

## Database layout

`gamedata.db` uses SQLite schema `user_version = 1` with `foreign_keys = ON`, `journal_mode = WAL`, `cache_size = -1024`, and `mmap_size = 0`. Read-only connections set `cache_size = -1024` and `mmap_size = 0`.

- `meta` and `data_snapshots`: Sync metadata and an immutable commit ledger. Re-syncing an existing `source_commit` returns `alreadySynced: true` with no writes.
- `item_classes`, `mods`, `mod_stats`, `mod_spawn_weights`, `stat_translations`, `base_items`, `uniques`, `skill_gems`, and `buffs`: Normalized PoE 2 game data with SHA-256 `content_hash` values and `is_active` flags.
- `entity_history`: Per-snapshot `added`, `modified` (field-level `before` and `after` diffs), and `removed` events starting from snapshot 2.
- `patch_changelogs`, `patch_changelog_items`, and `patch_changelog_history`: Cleaned Markdown patch notes, entity-linked bullet entries, and content-hashed hotfix revisions.
