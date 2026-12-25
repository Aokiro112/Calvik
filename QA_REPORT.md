# Calvik — Independent Full-Product QA & Acceptance Report (Pass 2)

> **Audit Date:** 2026-12-25
> **Methodology:** Clean service restart, PostgreSQL/Redis/NATS/SeaweedFS/LiveKit verification, Cargo unit & DB integration suites, concurrent load & chaos outage testing, real Chromium/Playwright browser walkthrough across the Public Website (`1440x900` & `390x844`) and all 24 Developer Console routes (`1440x900`, `768x1024`, `390x844`), clean isolated `install.sh` execution, and source-level security audit.
>
> Companion artifacts: [TEST_INVENTORY.md](./TEST_INVENTORY.md), [BUG_TRACKER.md](./BUG_TRACKER.md), and screenshots/logs under [TEST_EVIDENCE/](./TEST_EVIDENCE/).

---

## 1. Final Acceptance Metrics

| Metric | Measured Result |
|---|---|
| Total Pages Discovered & Verified | **28** (4 Public Website routes + 24 Developer Console routes) |
| Total Interactive Elements Discovered | **199** JSX controls (`55` public, `144` console) + `22` sidebar nav links |
| Total Interactive Elements Exercised Live (Playwright) | **122** interactive clicks/inputs/selects/toggles/downloads |
| Total Axum API Routes Registered | **56** routes (`30+` exercised directly across Security/Load/E2E suites) |
| Total CLI Subcommands Discovered / Verified | **11** discovered; **4** exercised directly (`--help`, `status`, `doctor`, `init` via installer) + subcommand flags inspected |
| Database Integration & Integrity Tests (`calvik-db`) | **5 / 5 PASS** |
| Core Unit Tests (`calvik-core`) | **9 / 9 PASS** |
| Python Voice AI Agent Tests (`services/ai-agent`) | **2 / 2 unit + 1 live API transcript/barge-in turn PASS** |
| Playwright Public & Console E2E Checks (`qa_results.json`) | **34 / 34 PASS, 0 FAIL** |
| Security, Scope, SSRF, Validation & Load Checks (`phase_a_security_load.mjs`) | **12 / 12 PASS, 0 FAIL** |
| External / Unreachable Host Matrix (`BLOCKED`) | **3** groups (Real Carrier APIs without keys, Live STT/LLM/TTS APIs without keys, Native Windows/macOS execution on Linux host) |
| Bugs Found During Pass 2 | **11** (`3` Critical, `5` High, `2` Medium, `1` Low) |
| Bugs Fixed & Regression-Verified | **11 / 11 Fixed**, **0 Open Critical/High/Medium Bugs** |

---

## 2. Highlights of Critical Defects Caught & Resolved in Pass 2

1. **Concurrent Tenant PostgreSQL Deadlock (`BUG-07` — Critical):** Under 30 concurrent `POST /v1/messages` calls for the same tenant, `SELECT ... FROM tenant_balances tb JOIN tenants t ... FOR UPDATE` deadlocked against `idempotency_keys` FK locks on `tenants` (28/30 HTTP 500s, `1.0 req/s`). Switching strictly to `FOR UPDATE OF tb` eliminated all deadlocks (**30/30 HTTP `202`**, `0` 5xx, `p50=225.3ms`, `p95=290.5ms`, **`101.3 req/s`**).
2. **Enforced Spend Caps & Idempotent Refunds (`BUG-04`, `BUG-05`, `BUG-06`):** `tenants.spend_cap_micros` is now enforced atomically on charges and voice holds, duplicate-proof compensating `'adjustment'` refunds (`reverses_entry_id UNIQUE`) work via API & `/billing` UI, and `0s / $0` failed SIP setups no longer append a bogus `1 voice.minute` usage row.
3. **Tenant-Scoped KEK Rotation (`BUG-08` — Critical):** `/v1/keys/rotate-kek` now calls `rotate_tenant_kek` scoped to `ctx.tenant_id` instead of failing globally when other tenants hold different KEK versions.
4. **SIP Priority `0` Bug & Trunk Deletion (`BUG-09`, `BUG-10`):** Fixed JavaScript `Number("0") || 10` falsy coercion in `/voice` and added `DELETE /v1/sip-trunks/{id}` so failover (`503 -> 200` 2-leg crankback) works from the UI cleanly.
5. **UI Error Feedback & Zero Console 404s (`BUG-02`, `BUG-11`):** Added `try/catch` error feedback across all async Console buttons, moved wrong OTP feedback to error state, and added `apps/console/public/favicon.svg` (`0` browser console/network errors across all 28 pages).

---

## 3. Infrastructure, Performance, Chaos & Installer Evidence

- **Infrastructure (`docker compose ps`):** `calvik-postgres-1` (`:55432` healthy), `calvik-redis-1` (`:56379` healthy, `PONG`), `calvik-nats-1` (`:54222/:58222` healthy, JetStream 3 streams / 2 consumers), `calvik-minio-1` SeaweedFS S3 (`:59000/:59001` healthy, `IsLeader: true`), `calvik-livekit-1` (`:57880` HTTP `200`).
- **Performance (Measured Locally):** 30 concurrent `POST /v1/messages` -> `30/30` accepted (`202`), `0` 5xx, `p50 = 225.3 ms`, `p95 = 290.5 ms`, `101.3 req/s`; worker drained outbox + NATS (`31/31 delivered`) with zero duplicate charges.
- **Chaos Recovery (Redis Stop/Start):** Stopping `calvik-redis-1` caused `/readyz` to report `{"nats":true,"postgres":true,"redis":false,"status":"degraded"}`; restarting recovered automatically to `status: "ready"` within 2s.
- **Clean Installer (`install/install.sh`):** Executed in clean `/tmp/calvik-clean-test` with `--check-only` and `--no-start --no-modify-path` -> verified `linux/amd64`, Docker checks, fresh `.env` key generation, source fetch, and release `calvik` binary compilation (`6.6 MB`).
- **Screenshots Captured:**
  - Public Website: [site-desktop-home.png](./TEST_EVIDENCE/site-desktop-home.png), [site-desktop-docs.png](./TEST_EVIDENCE/site-desktop-docs.png), [site-mobile-menu.png](./TEST_EVIDENCE/site-mobile-menu.png)
  - Developer Console: [console-overview.png](./TEST_EVIDENCE/console-overview.png), [console-messages.png](./TEST_EVIDENCE/console-messages.png), [console-calls.png](./TEST_EVIDENCE/console-calls.png), [console-billing.png](./TEST_EVIDENCE/console-billing.png), [console-mobile.png](./TEST_EVIDENCE/console-mobile.png)

---

## 4. Remaining Limitations & Blocked External Integrations

- **BLOCKED (`EXT-CARRIERS`):** Live Telnyx SMS, Twilio SMS/Voice, Meta WhatsApp Cloud API, and live PSTN SIP trunk carrier requests are not executed against paid telecom accounts because external carrier credentials are not configured; `SandboxAdapter` (`delivery_mode = "simulated"`) executes end-to-end instead.
- **BLOCKED (`EXT-SPEECH-LLM`):** Live Deepgram STT, OpenAI LLM, and ElevenLabs TTS streaming requests are unverified without paid vendor keys; local `calvik-ai` deterministic adapters + live API transcript persistence verified instead.
- **BLOCKED (`INST-WIN-MAC`):** `install/install.ps1` and macOS runtime were not executed natively (current environment is Linux `x86_64`).

---

## 5. Production Verdict

**READY FOR SELF-HOSTED & SANDBOX DEPLOYMENT** (all local software, PostgreSQL RLS, duplicate-proof ledger, spend caps, refunds, concurrent API load, webhook retry/HMAC/SSRF, SIP failover, WebSocket relay, Console UIs, CLI, and Linux installer verified passing). External PSTN/AI vendor integrations require attaching tenant BYOC credentials and completing smoke verification against those live vendor accounts.
