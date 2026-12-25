# ExiLense · Validation Log

Copy this sheet for each build evaluated. Use ISO 8601 dates, commit hashes, and sanitized evidence only.

Last updated: `2026-12-25` (build target: `v0.1.2` + post-`v0.1.2` parser hardening & EX-15 verifier, rule pack `0.1-demo`, status `unverified_demo`).

## EX-01 · Access Boundaries (Automated Audit on macOS Dev Host)

| ID | Minimum evidence | Check result |
| --- | --- | --- |
| G01 | GGG review date (`2026-12-24`), session consent modal (`CONSENT_VERSION = "2026-12-24.v1"`), hotkey OFF on every start (no `hotkey_enabled` DB column) | Automated pass (`hotkey::tests::disabled_hotkey_performs_zero_reads_qa01`); live Windows test pending |
| G02 | Physical key-down edge reads once, repeats/releases ignored, zero retries on failure | Automated pass (`hotkey::tests::press_hold_repeat_release_press_reads_at_most_once_per_press_qa02`, `locked_clipboard_fails_once_without_retry_or_leak_qa03`) |
| G03 | Explicit command allowlist in `src-tauri/src/commands.rs`, no `read_clipboard` command, no clipboard/shell plugins, no `SendInput`/`keybd_event` | Automated audit pass (`rg` found 0 forbidden APIs); Windows runtime audit pending |
| G04 | Offline CSP `connect-src 'none'`, no `fetch`/`XMLHttpRequest`/`WebSocket` in `src/` | Automated audit pass (`rg` found 0 forbidden APIs); network monitor check pending on Windows (`QA-21`) |
| G05 | Independence notice in `AboutPanel.tsx` and root `README.md` | Pass (present in UI About tab and README) |

## EX-02 · Waystone Samples

Not yet collected. `rules/poe2-0.1-demo.en.json` (`0.1-demo`) is synthetic only (`unverified_demo`). Selecting `PoE 2 1.0.1 EN (Unverified)` routes valid Waystone inputs to `REVIEW` without a score.

| Anonymous ID | Group | Patch / locale | Tier / rarity | Metadata lines | Line, mod ID, value | Issue | Expected | Actual |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| D01-D10 | Development | Pending | Pending | | | | | |
| H01-H20 | Holdout | Pending | Pending | | | | | |
| X01+ | Synthetic malformed & edge cases | `0.1-demo` EN | Mixed | Verified in `tests/domain/parser.test.ts` (including `Revives Available: <n> (augmented)` metadata and nested-brace header rejection) | Covered | `UNKNOWN_MOD`, `DUPLICATE_MOD`, `AMBIGUOUS_MOD`, `OUT_OF_DOMAIN_VALUE`, `UNIDENTIFIED`, `TRUNCATED`, `NO_MODS` | `REVIEW` / rejection | Pass (Vitest) |

## EX-03 · Platform Decision

| Parameter | Notes |
| --- | --- |
| Dev host | macOS 27.3 (`arm64`), Node v24.23.0, Bun 1.4.5, Rust 1.100.1 |
| Target play OS | **Windows 11 x64**, Path of Exile 2 **Borderless Fullscreen** (not yet tested live on PC) |
| Stack | Bun + Tauri 2 + Vite 8 + React 19 + TypeScript 7 + Rust + SQLite (`rusqlite` bundled) + Vitest 5 |
| GPUI evaluation | Declined for MVP v0.1 in favor of Tauri 2 (matches TS domain + `risk-vectors.json` + per-window capabilities + mature Windows WebView2 click-through overlay and form accessibility) |
| Passive overlay flags | Cross-platform `set_ignore_cursor_events(true)`, `set_always_on_top(true)`, `set_focusable(false)`; Windows `#[cfg(target_os = "windows")]` adds `WS_EX_NOACTIVATE \| WS_EX_TRANSPARENT \| WS_EX_TOPMOST \| WS_EX_TOOLWINDOW` and `SW_SHOWNOACTIVATE` |
| Unproven on Windows 11 | Win32 `#[cfg(target_os = "windows")]` compilation/runtime, overlay click-through over PoE 2 DX12 borderless, global hotkey registration & conflicts on Windows, DPI 100/125/150% visual check, `N01` RAM/CPU/p95 measurement |

## Automated Evidence Snapshot (`2026-12-25`)

| Check | Result |
| --- | --- |
| `bun run typecheck` | Pass (0 errors; includes `src`, `tests`, `scripts`) |
| `bun run test` | Pass: 7 test files, 51 tests (24 in `risk-vectors.test.ts`, 10 in `parser.test.ts`, 3 in `sampleVerifier.test.ts`, 4 in `workflow.test.tsx`) |
| `bun run build` | Pass: `dist/index.html` and `dist/overlay.html` built in 53 ms |
| `cargo test --manifest-path src-tauri/Cargo.toml` | Pass: 11 passed, 0 failed (`db`, `hotkey`, `overlay` suites) |
| `bun run verify:samples -- --demo` | Pass: `total=6 complete=4 review=1 error=1 unsafeLow=0 mismatches=0` (sanitized EX-15/QA-22 verifier) |
| Compliance `rg` audit | Pass: 0 forbidden APIs (`read_clipboard`, `plugin-clipboard`, `plugin-shell`, `fetch(`, `XMLHttpRequest`, `WebSocket`, `SendInput`, `keybd_event`) |
| WCAG AA/AAA contrast check | Pass: minimum `7.48:1 >= 4.5:1` (`danger` on `danger-bg`) across 18 UI/overlay color pairs |

## Pending Release Gates (EX-15 through EX-18)

| Check | Status |
| --- | --- |
| EX-02 real PoE 2 1.0.1 EN Waystone copies (30 total, 20 holdout) | Pending user samples |
| Windows 11 x64 compile + NSIS/MSI build | Automated CI passed on `v0.1.2` via `.github/workflows/ci.yml` and `.github/workflows/release.yml` (local Windows PC live check still pending) |
| `QA-18` overlay focus/click-through over live PoE 2 borderless | Pending Windows PC |
| `QA-21` OS-level network & file access monitoring | Pending Windows PC |
| `QA-23` visual keyboard/contrast/DPI check (1080p/1440p at 100/125/150%) | Pending Windows PC |
| `QA-24` warm p50/p95 latency & 10-minute idle CPU/RAM (`N01`) | Pending Windows PC |
| `QA-25` 20-decision pilot (`N03`) | Pending user playtest |
| Release decision | Prototype ready for Windows testing (NOT released as verified 1.0.1 build) |
