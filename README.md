# ExiLense

Independent local Path of Exile 2 Waystone Risk Analyzer, Defence Analyzer, and offline game data browser.

ExiLense is an independent project not affiliated with or endorsed by Grinding Gear Games. Review the [GGG Third-Party Policy](https://www.pathofexile.com/developer/docs) and [Terms of Use](https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy) before each release.

## Current status

- Application language: English (EN) (`32.5%`, `1,000` formatting).
- Default rule pack: `rules/poe2-1.0.1.en.json` (`1.0.1-beta.1`, status `provisional`, patch `poe2-1.0.1-en`), built from Path of Exile 2 1.0.1 EN Waystone client stat strings while EX-02 blind holdout validation is pending. Unknown modifier lines always route to `REVIEW` without a score.
- Synthetic spec pack: `rules/poe2-0.1-demo.en.json` (`0.1-demo`, status `unverified_demo`) stays available for spec `V01..V18` preview.
- Future-patch F13 fallback: selecting `PoE 2 Next Patch (Unverified)` (`poe2-next-unverified`) routes Waystone analysis to `REVIEW` without a score.
- Scope: Path of Exile 2 Waystones (Magic or Rare identified Waystones) plus an offline read-only browser for synced RePoE game data, GGG patch changelogs, and cross-patch entity diffs.
- Primary play target: Windows 11 x64 borderless fullscreen.

## Strict GGG compliance controls (G01-G05)

| ID | Control | Enforced behavior |
| --- | --- | --- |
| G01 | Consent | Hotkey mode always starts OFF on launch (never persisted as enabled) and requires per-session consent. |
| G02 | One action | At most one clipboard read per physical key-down transition. Key repeats, key releases, busy overlap, polling, and retries are blocked. |
| G03 | No game control | Never simulates `Ctrl+C`, never sends keys, clicks, or commands, and never reads game memory, network traffic, logs, or game files. |
| G04 | Data isolation | Desktop binary embeds `exilense-backend` with `default-features = false` (no HTTP client) and enforces CSP `connect-src 'none'`. Sync runs only through the separate CLI when invoked by the user. |
| G05 | Identity and review | Independence notice appears in About and this README. |

## Architecture

- `src/domain/`: Pure, zero-I/O, zero-clock TypeScript types, profile validation, defence gap analyzer, EN Waystone parser, W1 elemental hit simulator, deterministic evaluator, and overlay summary whitelist projection.
- `rules/`: Versioned local JSON rule packs (`poe2-1.0.1.en.json`, `poe2-0.1-demo.en.json`).
- `src/main/`: React main window for profile management, Defence Analyzer, manual Paste analysis, detailed breakdowns, Game Data & Patches offline browser, settings, and compliance notices.
- `src/overlay/`: Passive click-through, non-focusable React overlay window. It receives only whitelisted `OverlaySummary` events and has no clipboard, DB, filesystem, or raw item text access.
- `src-tauri/`: Tauri 2 Rust desktop crate with SQLite profile persistence (`rusqlite` bundled), backup and restore, ephemeral fallback for newer schemas or read-only directories, GGG-strict global hotkey controller, read-only `gamedata.db` query commands via `exilense-backend` (`default-features = false`), and Windows 11 Win32 passive overlay flags (`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`, `SW_SHOWNOACTIVATE`).
- `backend/`: Local SQLite library and CLI crate (`exilense-backend`) for Path of Exile 2 game data from `repoe-fork/poe2`, GGG and PoE2Wiki patch changelogs, and snapshot-to-snapshot entity diffs stored in `data/gamedata.db`. See [backend/README.md](backend/README.md).
- `devkit/`: Unmodified copy of the ExiLense v0.1 specification, backlog, acceptance matrix, and synthetic risk vectors.

## Windows WebView2 memory budget

ExiLense bounds idle desktop RAM on Windows 11 with four mechanisms:

- `src-tauri/tauri.conf.json` passes `additionalBrowserArgs` to WebView2 (`--disable-gpu`, `--disable-gpu-compositing`, `--in-process-gpu`, `--renderer-process-limit=1`, `--js-flags=--max-old-space-size=48`, `--disable-background-networking`, `--disable-component-update`, `--disable-sync`, `--disable-default-apps`, `--disable-extensions`, and `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`).
- `src-tauri/src/overlay.rs` creates the overlay WebView2 window on demand instead of at launch, shares the same browser flags, and closes the overlay window when display mode switches to standard window only.
- `src-tauri/src/lib.rs` sets the Windows WebView2 memory usage target to `LOW` on startup and when minimized.
- Both `db.rs` and `exilense-backend` open SQLite with `PRAGMA cache_size = -1024` (1 MB page cache) and `PRAGMA mmap_size = 0`.

## Stack choice

- Uses Bun as package manager and script runner with Tauri 2, Vite, React, TypeScript, Rust, SQLite, and Vitest.
- GPUI was declined for MVP v0.1 because the spec and `risk-vectors.json` contract center on a pure TypeScript domain and Tauri 2 per-window capabilities, and Tauri 2 WebView2 provides Windows 11 click-through overlays and form accessibility (`N02`) while meeting `N01`.

## Commands

```bash
bun install
bun run typecheck
bun run test
bun run build
bun run rust:test
bun run backend:test
bun run gamedata:sync
bun run check
bun run tauri dev
bun run tauri build
```

### Syncing local PoE 2 game data and changelogs

`bun run gamedata:sync` runs `cargo run --release --manifest-path backend/Cargo.toml -- sync --db data/gamedata.db --include-ea-forum` and forwards any extra arguments such as `--history-refs <commit1>,<commit2>` or `--skip-changelogs`. On Windows, it also copies `data/gamedata.db` to `%LOCALAPPDATA%\io.exilense.desktop\gamedata.db` so the installed desktop app picks up the new database when you click Reload Local DB in the Game Data & Patches tab.

The desktop app opens `gamedata.db` read-only by checking these paths in order:

1. `EXILENSE_GAMEDATA_DB` environment variable
2. `%LOCALAPPDATA%\io.exilense.desktop\gamedata.db`
3. `<app_data_dir>/gamedata.db`
4. `<resource_dir>/gamedata.db`
5. `<exe_dir>/gamedata.db`
6. `<cwd>/data/gamedata.db`
7. `<cwd>/../data/gamedata.db`

## Building and testing on Windows 11 x64

1. Install Bun, Rust (`stable-x86_64-pc-windows-msvc`), and Microsoft Edge WebView2 (preinstalled on Windows 11).
2. Run `bun install`, `bun run gamedata:sync`, and `bun run check`.
3. Run `bun run tauri dev` alongside Path of Exile 2 in Borderless Fullscreen mode.
4. Verify:
   - Passive overlay stays on top without stealing focus or blocking clicks (`QA-18`).
   - Enable hotkey via session consent in Settings; confirm hold and repeat read clipboard once, conflict disables hotkey, and Paste mode still works (`QA-01..QA-05`).
   - Open the Game Data & Patches tab and verify synced patches, historical entity diffs, Waystone mods, and catalog search load offline.
   - Check 1080p and 1440p at 100%, 125%, and 150% DPI scaling (`QA-23`).
   - Measure 100 warm analyses and 10-minute idle CPU and RAM against `N01` (`QA-24`).
5. GitHub Actions pipelines:
   - `.github/workflows/ci.yml` runs on `push` to `main`, `pull_request`, and manual dispatch on `windows-latest`. It runs typecheck, Vitest, Vite build, `backend` formatting, clippy, and offline plus full tests, `src-tauri` unit tests, Windows compile, and the G02-G04 compliance audit.
   - `.github/workflows/release.yml` runs after `.github/workflows/ci.yml` passes on `main`. For Conventional Commits (`fix:` and `feat:` bump `0.1.x` pre-1.0, breaking changes bump `0.2.0`), it runs `release-please`, merges the pending release PR, updates `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `CHANGELOG.md`, tags `exilense-vX.Y.Z`, creates the GitHub Release, builds Windows x64 MSI, NSIS `.exe`, `ExiLense-v<version>-windows-x64-portable.zip`, and `SHA256SUMS.txt`, and attaches them.

## Collecting real Waystone samples (EX-02)

1. Store raw samples locally under `local-samples/` (gitignored). Never commit clipboard dumps, account names, or chat text.
2. Collect 30 English `Ctrl+C` or `Ctrl+Alt+C` copies of Magic or Rare identified Waystones from the target PoE 2 patch.
3. Reserve 10 for pattern development (`D01-D10`) and hold out 20 for blind validation (`H01-H20`).
4. Annotate expected lines, metadata, modifier IDs, values, and verdicts in `devkit/planning/validation.md` before running the parser.
5. Run `bun run verify:samples` against `local-samples/` (with optional `local-samples/annotations.json`), or `bun run verify:samples -- --demo` to sanity-check the synthetic demo samples without raw clipboard output.
