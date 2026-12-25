# ExiLense PoE 2 OAuth & Caching Backend (`exilense-backend`)

Standalone Rust (`axum` + `tokio`) backend service for official **Grinding Gear Games (GGG) Path of Exile 2 OAuth 2.1** integration, designed to deploy as a single Coolify Docker Compose stack bundled with a persistent **Valkey 8** store.

> **Architecture isolation:** This service lives completely outside `src/` and `src-tauri/` so the ExiLense desktop overlay preserves its offline G04 compliance (`connect-src 'none'`).

---

## Features & GGG Compliance

* **Standby mode before GGG approval:** Boots cleanly without `POE_CLIENT_ID` / `POE_CLIENT_SECRET`, serving live public pages (`/`, `/privacy`, `/healthz`, `/readyz`) on your HTTPS domain so GGG reviewers can inspect your callback host and privacy notice before issuing OAuth credentials.
* **Official OAuth 2.1 Confidential Client contract:**
  * Rejects non-HTTPS, `localhost`, or raw IP `POE_REDIRECT_URI` values in `production` (matching GGG Confidential Client policy).
  * Single-use CSRF `state` stored atomically in Valkey (`GETDEL`, 10-minute TTL), bound to the initiating browser via an `HttpOnly` transaction cookie (`exilense_session_oauth_tx`, preventing Login CSRF), plus PKCE `S256` (`POE_USE_PKCE=true`).
  * Requires a uniquely resolved GGG account UUID (`sub` or `/profile` `uuid`) before creating a session so accounts can never collide in cache or singleflight keys.
  * Form-encoded `POST /oauth/token` (`authorization_code` + automatic `refresh_token`) and best-effort `POST /oauth/token/revoke` on logout.
  * Mandatory GGG `User-Agent` format: `OAuth {client_id}/{version} (contact: {contact_email})`.
* **Encrypted sessions & browser-cache isolation:** GGG `access_token` and `refresh_token` are encrypted using **AES-256-GCM** before persisting to Valkey, and authenticated API responses emit `Cache-Control: private, no-store` with `Vary: Cookie, Authorization` (keeping all caching isolated server-side in Valkey so logout/account switching never serves stale cross-account data).

---

## 4-Layer Caching & Rate-Limit Strategy

Designed specifically to minimize traffic to `https://api.pathofexile.com` and avoid triggering GGG penalty lockouts:

| Layer | Mechanism | Default |
| --- | --- | --- |
| **1. Tiered Fresh TTL + Jitter** | Per-account hashed Valkey keys (`poe2:cache:v1:{sha256(sub)}:{resource}`), ±10% jitter | **30m** (`profile`, `leagues`), **15m** (`characters`, `character/{name}`) |
| **2. Force-Refresh Cooldown** | Guards `?refresh=true` so clients cannot spam-bypass cache | Min **120s** between forced refreshes |
| **3. Shared Valkey Rate-Limit Gate** | Parses `X-Rate-Limit-Policy`, `X-Rate-Limit-Rules`, `X-Rate-Limit-{Rule}`, `X-Rate-Limit-{Rule}-State`, and `Retry-After`; backs off proactively at `limit - 1` and honors active lockouts across requests | Distributed global (`Ip`/`Client`) & per-account (`Account`) cooldowns |
| **4. Singleflight + Stale-If-Error** | Concurrent cold requests coalesce into **1** upstream GGG call; upstream `429`/`5xx` serves cached data (`X-Cache: STALE`, `Warning: 110`) | **4h** stale fallback window (`CACHE_STALE_WINDOW_SECS=14400`) |

Valkey is configured with **AOF (`appendonly yes`) + RDB snapshots** on a persistent named volume (`valkey_data:/data`) and `--maxmemory-policy volatile-ttl` so short-lived cache keys are evicted before 90-day OAuth sessions.

---

## API Endpoints

| Method & Path | Description | Upstream GGG Endpoint |
| --- | --- | --- |
| `GET /` | Public status & GGG independence notice (HTML) | — |
| `GET /privacy` | Privacy & data handling policy (HTML) | — |
| `GET /healthz` | Liveness probe + OAuth standby/active status (JSON) | — |
| `GET /readyz` | Readiness probe verifying Valkey `PING` (JSON) | — |
| `GET /api/v1/auth/login` | Starts OAuth 2.1 flow (`302` redirect or `?mode=json`) | `GET /oauth/authorize` |
| `GET /api/v1/auth/callback` | Official GGG OAuth 2.1 callback URI | `POST /oauth/token` |
| `GET /api/v1/auth/session` | Current authenticated session metadata (no raw tokens) | — |
| `POST /api/v1/auth/logout` | Revokes token (if `oauth:revoke`), purges user cache, clears session | `POST /oauth/token/revoke` |
| `GET /api/v1/poe2/profile` | Cached account profile (`30m` TTL) | `GET /profile` |
| `GET /api/v1/poe2/characters` | Cached PoE 2 character list (`15m` TTL) | `GET /character/poe2` |
| `GET /api/v1/poe2/characters/{name}` | Cached PoE 2 character details (`15m` TTL) | `GET /character/poe2/{name}` |
| `GET /api/v1/poe2/leagues` | Cached PoE 2 account leagues (`30m` TTL) | `GET /account/leagues/poe2` |

All `/api/v1/poe2/*` responses include diagnostic cache headers: `X-Cache` (`HIT` / `MISS` / `REFRESHED` / `STALE`), `X-Cache-Age`, `X-Cache-TTL-Remaining`, and `Cache-Control`.

---

## Deploying to Coolify (Before Emailing GGG)

1. In Coolify, create a **New Resource → Git Repository (Docker Compose)** pointing to `deneuv34/exilense`.
2. Set:
   * **Base Directory:** `/backend`
   * **Docker Compose Location:** `/docker-compose.yml`
3. Attach your public HTTPS domain to the **`backend`** service on port **`8080`** (for example `https://api.yourdomain.com`). Coolify automatically supplies TLS and populates `SERVICE_FQDN_BACKEND_8080`.
4. Add the required Environment Variables in Coolify (see [`.env.example`](./.env.example)):
   * `VALKEY_PASSWORD` — strong random password (`openssl rand -hex 32`)
   * `SESSION_ENCRYPTION_KEY` — 64-char hex key (`openssl rand -hex 32`)
   * `PUBLIC_BASE_URL` — `https://api.yourdomain.com` (optional if using Coolify's `SERVICE_FQDN_BACKEND_8080`)
   * Leave `POE_CLIENT_ID` and `POE_CLIENT_SECRET` blank for now.
5. Deploy and verify:
   * `https://api.yourdomain.com/` shows the ExiLense landing page (`Standby — Awaiting GGG OAuth Credentials`) and your advertised callback URL `https://api.yourdomain.com/api/v1/auth/callback`.
   * `https://api.yourdomain.com/privacy` renders the privacy policy.
   * `https://api.yourdomain.com/readyz` returns `{"status":"ready","store":"ok","oauth_configured":false}`.
6. Send your OAuth registration email to `oauth@grindinggear.com` referencing:
   * **Homepage URL:** `https://api.yourdomain.com`
   * **Redirect URI:** `https://api.yourdomain.com/api/v1/auth/callback`
   * **Client Type:** Confidential Client (`authorization_code` + `refresh_token`, PKCE `S256`)
   * **Scopes:** `account:profile account:characters` (add `account:leagues` / `oauth:revoke` if desired)
7. Once GGG issues your credentials, set `POE_CLIENT_ID`, `POE_CLIENT_SECRET`, and `POE_CONTACT_EMAIL` in Coolify and redeploy.

---

## Local Development & Contract Testing

```bash
# Run unit tests + GGG PoE 2 API contract tests (wiremock)
cargo test --manifest-path backend/Cargo.toml

# Optional: include live Valkey integration test
TEST_VALKEY_URL=redis://127.0.0.1:6379/0 cargo test --manifest-path backend/Cargo.toml

# Lint & formatting
cargo fmt --manifest-path backend/Cargo.toml -- --check
cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings
```
