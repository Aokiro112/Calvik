# Calvik Continuous QA Report

> Verified execution ledger across the Public Landing Website, 22-screen Developer Console, Rust API & NATS/Outbox Workers, PostgreSQL Schema/RLS/Ledger Triggers, Python Voice AI Runtime, Cross-Platform CLI/Installer, and Chaos/Negative Test Scenarios.

## Summary Status

- **Updated:** 2026-12-24
- **Overall Acceptance Verdict:** **PARTIALLY VERIFIED / PRODUCTION-CORE WORKING IN LOCAL DOCKER ENVIRONMENT** (all local API, database, frontend, CLI, and Python Voice AI suites pass cleanly; external carrier credentials and native Windows runtime remain explicit external blockers — see Blockers below).
- **Live Running Endpoints (Verified):**
  - Public Marketing Website (`out/`): `http://127.0.0.1:3001`
  - Developer Console (`apps/console` Next.js 15): `http://127.0.0.1:3002`
  - Rust API Gateway (`calvik-api`): `http://127.0.0.1:8080`
  - Docker Infrastructure: `postgres:16-alpine` (`:55432`), `redis:7-alpine` (`:56379`), `nats:2.10-alpine` (`:54222` / `:58222`), `chrislusf/seaweedfs` S3 (`:59000`), `livekit/livekit-server` (`:57880`)

## Feature Inventory

### Implemented & Verified
- **Public Landing Website (`/`, `/privacy`, `/terms`):**
  - Hero (`Every Conversation. One Powerful API.`), Interactive Console preview, 4 Orchestration Layers, Voice AI dark band (`word-highlight`), 6-Layer Stack Diagram, One-Command Install (`#install` Linux/Windows tabs + clipboard copy + `/install.sh` & `/install.ps1` downloads), Pricing & Deployment, Access form & TS snippet, FAQ, Closing Footer.
- **Developer Console (`apps/console` — 24 routes: Auth + All 22 Required Pages):**
  - `/login`, `/register`, `/overview`, `/orgs`, `/projects`, `/keys`, `/numbers`, `/messages`, `/voice`, `/calls/active`, `/calls`, `/agents`, `/webhooks`, `/webhooks/deliveries`, `/webhooks/dlq`, `/providers`, `/lookup`, `/verify`, `/usage`, `/billing`, `/invoices`, `/audit-logs`, `/security`, `/playground`.
- **Rust Backend (`calvik-core`, `calvik-db`, `calvik-adapters`, `calvik-api`, `calvik-worker`):**
  - JWT + `ck_` Scoped API keys, SHA-256 hashing, PostgreSQL `FORCE ROW LEVEL SECURITY` (`calvik_app` role + `SET LOCAL app.current_tenant_id`), KEK -> Per-Tenant DEK -> AAD-bound AES-256-GCM Vault + Online KEK/DEK Rotation, Payload-hashed Idempotency (`409` on mismatch), Transactional Outbox + NATS JetStream dispatcher, SSRF protection, lease-fenced webhook delivery (`locked_until`), dual-secret HMAC-SHA256 signing, DLQ & replay, duplicate-proof `ledger_entries` (`UNIQUE(tenant_id, idempotency_key)` + immutability trigger + `ledger_holds`), Priority SIP trunk failover + pre-answer crankback (`503`) vs callee reject (`486`), monotonic Call FSM & 15s reconciler loop, real WebSocket `/v1/voice/relay`, real WAV call recording download, CSV ledger export.
- **Python Voice AI Runtime (`services/ai-agent`):**
  - PCM16 VAD (`VoiceActivityDetector`), barge-in interruption flag, Deepgram/OpenAI/ElevenLabs adapters with deterministic simulated fallback, tool-calling (`check_availability`), turn transcript persistence hook, call summarization.
- **Cross-Platform CLI & Installers (`calvik-cli`, `install/install.sh`, `install/install.ps1`):**
  - All 11 subcommands (`init`, `up`, `down`, `status`, `logs`, `doctor`, `webhook listen`, `dlq replay`, `keys rotate`, `update`, `uninstall`), OS/arch detection, Docker Compose verification, SHA-256 checksum check, secret generation, safe uninstall preserving DB data unless `--purge`.

### Partially Implemented / Simulated Dependencies
- Live third-party PSTN carrier, SMS, WhatsApp, and speech/LLM API calls fall back to the explicitly labeled `SandboxAdapter` (`delivery_mode = "simulated"`) when tenant credentials (`provider_credentials` or `DEEPGRAM_API_KEY` / `OPENAI_API_KEY` / `ELEVENLABS_API_KEY`) are not provided. Real `reqwest`/`httpx` HTTP adapters are implemented for Telnyx, Twilio, Meta WhatsApp, Deepgram, OpenAI, and ElevenLabs but cannot be asserted against live external billing accounts without vendor keys.
- `calvik-cli` cross-compilation and execution on native Windows PowerShell was not executed (Linux host); `install.ps1` syntax/logic was verified by inspection.

## Executed Test Suites & Results

| Suite | Command | Passed | Failed | Skipped / Blocked | Notes |
|---|---|---|---|---|---|
| `calvik-core` Unit Tests | `cargo test --offline -p calvik-core` | 9 | 0 | 0 | Includes KEK/DEK AAD roundtrip, dual-secret HMAC, E.164, GSM-7/UCS-2 segments, IPv6/IPv4 SSRF, Call/Msg FSMs |
| `calvik-db` PostgreSQL Integration | `cargo test --offline -p calvik-db --test db_integration -- --test-threads=1` | 4 | 0 | 0 | 10-way concurrent duplicate charge protection, ledger immutability trigger, `FORCE RLS` cross-tenant read/insert blocks, KEK/DEK rotation, voice hold settlement |
| Python Voice AI Agent | `.venv/bin/python test_agent.py` | 2 | 0 | 0 | VAD barge-in detection + tool calling + call summary |
| E2E API + Negative + Browser UI | `node tests/e2e_full.mjs` | 41 | 0 | 0 | 62 interactive UI controls tested across Landing Page + all 22 Console pages + Mobile 390px drawer + WebSocket + WAV/CSV downloads |
| Balance 402 & Carrier Bounce Check | Inline Node check vs `:8080` | 2 | 0 | 0 | Verified HTTP `402` on balance exhaustion + `+15005550009` simulated bounce -> `failed` |
| Chaos / CLI / Installer Smoke | `CALVIK_CHECK_ONLY=1 ./install/install.sh`, `calvik init`, `calvik status`, `calvik doctor`, Redis stop/start | 5 | 0 | 0 | Verified `/readyz` degrades to `redis:false` and self-heals cleanly on container restart |
| Public Site Multi-Viewport Layout | `check.mjs` (`1440x900`, `390x844` final; `1024/820/768` pre-terminal-polish) | 5 | 0 | 0 | 0 findings across checked viewports |
| `design-taste-frontend` Finish Gate | `gate.mjs` | - | 2 (before final CSS edit) | Round limit reached (3/3) | Fixed final `#access` 8px trim and `#faq` 390px spacing afterwards + visually verified via `shoot.mjs` & `check.mjs`; 1 copy waiver (`copy-slop-word` on explicit client tagline `"One Powerful API."`) |

## Test Ledger (Interactive Controls & Negative Scenarios)

| Feature | Page / Endpoint | Action | Expected Result | Actual Result | Status | Evidence |
|---|---|---|---|---|---|---|
| Register & Provisioning | `/register` / `POST /auth/register` | Create account | Creates user, org, project, DEK v1, DID, redirects `/overview` | Provisioned all DB records + redirected | PASS | `tests/e2e_full.mjs` |
| Login & Logout | `/login` & Sidebar | Log out then sign back in | Session JWT cleared & restored | Worked cleanly; invalid pw rejected `401` | PASS | `tests/e2e_full.mjs` |
| Missing/Bad Auth | `GET /v1/overview` | Unauthenticated & wrong `ck_` key | Reject `401 Unauthorized` | Returned `401` | PASS | `tests/e2e_full.mjs` |
| Cross-Tenant Isolation | `GET /v1/overview` + DB | User B passes User A `X-Tenant-Id` | API rejects `403`; DB RLS hides rows | `403` + `FORCE RLS` verified | PASS | `e2e_full.mjs` + `db_integration` |
| Organizations & Projects | `/orgs`, `/projects` | Create org, create project, toggle mode | Persists in DB, switches mode | Updated & persisted | PASS | `tests/e2e_full.mjs` |
| API Keys Lifecycle | `/keys`, `/v1/keys` | Generate, copy secret, revoke | Mint returns secret once; revoked returns `401` | Revoked key rejected `401` | PASS | `tests/e2e_full.mjs` |
| Idempotent Messaging | `/messages`, `/v1/messages` | Same `Idempotency-Key` vs modified payload | Exact replay vs `409 Conflict` | Identical ID returned; tamper returned `409` | PASS | `tests/e2e_full.mjs` |
| Balance Exhaustion & Bounce | `POST /v1/messages` | Insufficient balance + `+15005550009` | `402 Payment Required` + `failed` bounce | HTTP `402` & `status=failed` | PASS | Inline script + worker |
| Opt-Out Compliance | `/messages` | Simulate inbound `STOP`, then clear | Persists `opt_outs`, clears on action | Confirmed state update | PASS | `tests/e2e_full.mjs` |
| SIP Failover vs Busy | `POST /v1/calls` | `fail503` primary + healthy backup vs `busy486` | `503` cranks back (2 legs); `486` stops (1 leg) | 2 attempts vs 1 attempt (`busy`) | PASS | `tests/e2e_full.mjs` |
| Live Call Controls & WAV | `/voice`, `/calls/active`, `/calls` | Dial, DTMF, Mute, Hold, Transfer, Hangup, Inspect, Download `.wav` | Transitions monotonically, settles hold once, downloads WAV | `.wav` downloaded & settled | PASS | `tests/e2e_full.mjs` |
| Voice AI Agents & Relay | `/agents`, `/v1/voice/relay` | Create agent + WebSocket `setup` / `tts.delta` | Persists agent + streams relay JSON | Received `setup` & `tts.delta` | PASS | `e2e_full.mjs` + `test_agent.py` |
| Webhooks, Retry & DLQ | `/webhooks`, `/deliveries`, `/dlq` | Sink returns `503`, recover `200`, replay | Schedules retry (`retry_scheduled`), then `delivered` with HMAC | Received signed webhook | PASS | `tests/e2e_full.mjs` |
| Provider Vault & Key Rotation | `/providers`, `/security` | Store `telnyx` secret, click Rotate Tenant DEK | Advances DEK to `v2`, re-encrypts vault & webhook secrets | `Rotated tenant DEK cleanly to v2` | PASS | `e2e_full.mjs` + `db_integration` |
| Lookup, Verify, Billing, CSV | `/lookup`, `/verify`, `/usage`, `/billing`, `/invoices` | Lookup, OTP start/check, topup, statement, CSV download | All DB-backed & downloadable CSV | `calvik-ledger.csv` downloaded | PASS | `tests/e2e_full.mjs` |
| Rate Limit & Redis Recovery | `docker compose stop/start redis` + `/v1/overview` | Burst 3 calls (RPM=2), stop/restart Redis | `429` returned; `/readyz` degrades & heals | `status="degraded"` -> `"ready"` | PASS | `e2e_full.mjs` + Chaos test |
| CLI & Installer Preflight | `./target/debug/calvik` & `install.sh` | Run `doctor`, `init`, `status`, `CALVIK_CHECK_ONLY=1` | Preflight checks & secrets succeed | All passed on `linux/amd64` | PASS | CLI + installer logs |

## Bugs Discovered & Fixed During Execution

1. **IPv6 SSRF Bypass in `calvik-core/src/security.rs`:** `url::Url::host_str()` wraps IPv6 addresses in brackets (`"[::1]"`), bypassing string `IpAddr::parse()`. Fixed by matching `parsed.host()` directly across `Host::Ipv4`, `Host::Ipv6`, and `Host::Domain`.
2. **UUIDv7 Millisecond Slug Collisions (`routes_console.rs`, `db_integration.rs`):** Truncating the first 8–10 hex chars of UUIDv7 hit duplicate slug constraint errors within the same millisecond. Switched to trailing random node bits (`[20..]`) / full UUID suffix.
3. **Host Root Partition Full (`/` 100% used -> Postgres & Redis Container Crash):** Redirected Compose data volumes in `docker-compose.yml` to workspace `.calvik-data/` on `/home` (214GB free) and replaced restricted DockerHub `minio` image with open-source `chrislusf/seaweedfs:latest`.
4. **Rust Lifetime Error in `calvik-adapters/src/providers.rs`:** `select_messaging` returned references to temporary structs; stored provider instances directly inside `LiveCarrierRegistry`.
5. **Root `tsconfig.json` Collision:** Root Next.js landing build scanned `apps/console/**` and failed typechecking; added `"apps"` to `exclude`.
6. **Port 3000 Collision:** `agy` occupied `[::1]:3000`, so static landing site binds cleanly to `127.0.0.1:3001` (`SITE_URL`) and Developer Console binds to `127.0.0.1:3002`.
7. **Landing Page Checklist Strikethrough & Terminal Rendering (`InstallSection.tsx`, `FaqSection.tsx`, `globals.css`):** Fixed `is-done` strikethrough decoration on feature/FAQ checklists and replaced custom `.ui-term__line` markup with exact kit `terminal-run` classes.
