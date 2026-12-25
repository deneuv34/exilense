# ExiLense

Independent local Path of Exile 2 **Waystone Risk Analyzer** and **Defence Analyzer** desktop overlay.

ExiLense is an independent project not affiliated with or endorsed by Grinding Gear Games. Review the [GGG Third-Party Policy](https://www.pathofexile.com/developer/docs) and [Terms of Use](https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy) before each release.

## Current status

- Application language: **English (EN)** (`32.5%`, `1,000` formatting)
- Default rule pack: `rules/poe2-1.0.1.en.json` (`1.0.1-beta.1`, status `provisional`, patch `poe2-1.0.1-en`), built from Path of Exile 2 1.0.1 EN Waystone client stat strings while EX-02 blind holdout validation is pending. Unknown modifier lines always route to `REVIEW` without a score.
- Synthetic spec pack: `rules/poe2-0.1-demo.en.json` (`0.1-demo`, status `unverified_demo`) remains available for spec `V01..V18` preview.
- Future-patch F13 safety fallback: selecting `PoE 2 Next Patch (Unverified)` (`poe2-next-unverified`) routes all Waystone analysis to `REVIEW` without a score.
- Scope: **Path of Exile 2 Waystones only** (Magic or Rare identified Waystones).
- Primary play target: **Windows 11 x64** borderless fullscreen
- Development host verified on: **macOS arm64** (domain tests, UI tests, Vite build, Rust tests, macOS desktop build)

## Strict GGG compliance controls (G01-G05)

| ID | Control | Enforced behavior |
| --- | --- | --- |
| G01 | Consent | Hotkey mode always starts **OFF** on launch (never persisted as enabled) and requires per-session consent. |
| G02 | One action | At most one clipboard read per physical key-down transition. Key repeats, key releases, busy overlap, polling, and retries are blocked. |
| G03 | No game control | Never simulates `Ctrl+C`, never sends keys/clicks/commands, never reads game memory, network, logs, or game files. |
| G04 | Data isolation | Offline MVP with CSP `connect-src 'none'`. No telemetry, scraping, remote webviews, or auto-downloads. |
| G05 | Identity & review | Independence statement shown in About and this README. |

## Architecture

- `src/domain/`: Pure, zero-I/O, zero-clock TypeScript types, profile validation, defence gap analyzer, EN Waystone parser, W1 elemental hit simulator, deterministic evaluator, and overlay summary whitelist projection.
- `rules/`: Versioned local JSON rule packs (`poe2-1.0.1.en.json`, `poe2-0.1-demo.en.json`).
- `src/main/`: React main window for profile management, Defence Analyzer, manual Paste analysis, detailed breakdowns, settings, and compliance notices.
- `src/overlay/`: Passive click-through, non-focusable React overlay window (receives only whitelisted `OverlaySummary` events; zero clipboard, DB, filesystem, or raw item text access).
- `src-tauri/`: Tauri 2 Rust backend with SQLite persistence (`rusqlite` bundled), backup/restore, ephemeral fallback for newer schemas or read-only directories, GGG-strict global hotkey controller, and Windows 11 Win32 passive overlay flags (`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`, `SW_SHOWNOACTIVATE`).
- `backend/`: Standalone Rust (`axum` + Valkey) server for official GGG Path of Exile 2 OAuth 2.1 callback handling and rate-limit-aware caching, packaged with a production `Dockerfile` and Coolify-ready `docker-compose.yml` (kept completely separate from `src/` and `src-tauri/` so the desktop overlay remains strictly offline under G04). See [backend/README.md](backend/README.md).
- `devkit/`: Unmodified copy of the ExiLense v0.1 specification, backlog, acceptance matrix, and synthetic risk vectors.

## Stack choice

- Uses **Bun** as package manager and script runner with **Tauri 2**, **Vite**, **React**, **TypeScript**, **Rust**, **SQLite**, and **Vitest**.
- **GPUI** was intentionally declined for MVP v0.1 because the spec and `risk-vectors.json` contract center on a pure TS domain + Tauri 2 per-window capabilities, and Tauri 2 WebView2 provides mature Windows 11 click-through overlay and keyboard/form accessibility (`N02`) while meeting `N01`.

## Commands

```bash
bun install
bun run typecheck
bun run test
bun run build
bun run rust:test
bun run check
bun run tauri dev
bun run tauri build
```

## Building and testing on Windows 11 x64

1. Install Bun, Rust (`stable-x86_64-pc-windows-msvc`), and Microsoft Edge WebView2 (preinstalled on Windows 11).
2. Run `bun install` and `bun run check`.
3. Run `bun run tauri dev` alongside Path of Exile 2 in **Borderless Fullscreen** mode.
4. Verify:
   - Passive overlay stays on top without stealing focus or blocking clicks (`QA-18`).
   - Enable hotkey via session consent in Settings; confirm hold/repeat reads clipboard once, conflict disables hotkey, and Paste mode still works (`QA-01..QA-05`).
   - Check 1080p and 1440p at 100%, 125%, and 150% DPI scaling (`QA-23`).
   - Measure 100 warm analyses and 10-minute idle CPU/RAM against `N01` (`QA-24`).
5. GitHub Actions pipelines:
   - `.github/workflows/ci.yml` runs on `push` to `main`, `pull_request`, and manual dispatch on `windows-latest` (typecheck, Vitest, Vite build, Rust unit tests, Windows compile, and G02-G04 compliance audit).
   - `.github/workflows/release.yml` runs automatically via `workflow_run` after `.github/workflows/ci.yml` passes on `main`. For Conventional Commits (`fix:` / `feat:` bump `0.1.x` pre-1.0, breaking changes bump `0.2.0`), it runs `release-please`, auto-merges the pending release PR, updates `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `CHANGELOG.md`, tags `exilense-vX.Y.Z`, creates the GitHub Release, checks out that tag, builds Windows x64 MSI, NSIS `.exe`, `ExiLense-v<version>-windows-x64-portable.zip`, and `SHA256SUMS.txt`, and attaches them automatically. Manual `workflow_dispatch` runs artifact-only builds (with optional `include_macos=true`, or provide `release_tag` to attach built binaries to an existing GitHub Release).

## Collecting real Waystone samples (EX-02)

1. Store raw samples locally under `local-samples/` (gitignored). Never commit clipboard dumps, account names, or chat text.
2. Collect 30 English `Ctrl+C` or `Ctrl+Alt+C` copies of Magic or Rare identified Waystones from the target PoE 2 patch.
3. Reserve 10 for pattern development (`D01-D10`) and hold out 20 for blind validation (`H01-H20`).
4. Annotate expected lines, metadata, modifier IDs, values, and verdicts in `devkit/planning/validation.md` before running the parser.
5. Run `bun run verify:samples` against `local-samples/` (with optional `local-samples/annotations.json`), or `bun run verify:samples -- --demo` to sanity-check the synthetic demo samples without raw clipboard output.
