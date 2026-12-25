# Calvik — Independent API-Free QA & Testing Audit (`qa(test).md`)

**Audit Date:** 2026-12-25  
**Audit Mode:** **STRICT READ-ONLY MODE** — Zero existing project files were modified, created (other than this single `qa(test).md` report), or fixed.  
**External API Keys Used:** None (0 paid or external credentials used).  
**Stack Tested Locally:**
- `calvik-api` (Rust / Axum) on `http://127.0.0.1:8080`
- `calvik-worker` (Rust / NATS JetStream + PostgreSQL Outbox worker)
- `calvik-console` (Next.js 15.5.31) on `http://127.0.0.1:3002`
- `calvik` CLI (`./target/debug/calvik`)
- `services/ai-agent` (Python 3.12 + pytest)
- Docker infrastructure: PostgreSQL 16 (`127.0.0.1:55432`), Redis 7 (`127.0.0.1:56379`), NATS 2.10 JetStream (`127.0.0.1:54222` / `58222`), SeaweedFS S3 (`127.0.0.1:59000`), LiveKit (`127.0.0.1:57880`)

---

## 1. Executive Summary & Overall Assessment

### Verdict: **Core Platform & Persistence Strong; Live-Only Carrier/AI Coupling Blocks API-Free Carrier Execution & 5 Security/Vault/Readiness Bugs Found**

Calvik's core control-plane architecture — multi-tenant PostgreSQL Row-Level Security (RLS), append-only immutable billing ledger triggers, AES-256-GCM + AAD envelope encryption, transactional outbox durability, idempotency keys, Redis per-tenant rate limiting, E.164 / GSM-7 / UCS-2 telecom validation, and Next.js Developer Console — works reliably when executed locally against real PostgreSQL, Redis, and NATS.

However, **in the current repository state**, `crates/calvik-adapters/src/sandbox.rs` has been deleted and `LiveCarrierRegistry` (`crates/calvik-adapters/src/providers.rs`) as well as `services/ai-agent/providers.py` hardcode external HTTPS endpoints (`https://api.telnyx.com`, `https://api.twilio.com`, `https://graph.facebook.com`, `https://lookups.twilio.com`, `https://api.deepgram.com`, `https://api.openai.com`, `https://api.elevenlabs.io`) with **no sandbox/mock adapter and no configurable base URL**. Under the strict read-only audit constraint, **live-carrier dispatch, SIP call answering, live lookup, and live AI STT/LLM/TTS turns cannot succeed without external API keys or modifying the codebase to add a local mock provider registry**.

### High-Level Audit Totals

| Metric | Count / Result |
|---|---:|
| Existing Rust Workspace Tests (`cargo test --workspace`) | **14 passed, 0 failed** (9 `calvik-core` unit + 5 `calvik-db` integration) |
| Existing Python AI Agent Tests (`pytest`) | **2 passed, 0 failed** |
| Live API + DB + Security + Concurrency Checks Executed | **81 checks** (76 PASS, 5 FAIL) |
| Frontend Routes Tested (Playwright Chromium) | **25 routes** |
| Interactive Controls Discovered Across Routes | **730 controls** (buttons, links, inputs, selects, textareas) |
| Console Buttons Exercised End-to-End | **41 clicked** (40 PASS, 1 test-assertion tenant-scope mismatch on `/audit-logs`) |
| Console JS `pageerror` / Unhandled Exceptions | **0** |
| Responsive Viewports Tested (`1440x900`, `768x1024`, `390x844`) | **3 / 3 PASS** (`horizontalOverflow: false`, mobile drawer opens) |
| CLI Commands Tested | **8 executed** (`--help`, `init`, `status`, `doctor`, `logs`, `webhook listen`, `dlq replay`, `keys rotate`) |
| Chaos / Failure Scenarios Executed | **5 executed** (Redis stop/start, NATS stop/start, Worker kill/recover, Postgres stop/start, Invalid DB credentials) |
| Bugs Discovered (Unfixed per Read-Only Rule) | **9 bugs** (2 Critical/High Security, 4 Medium Functional/Data, 3 Low/UX) |
| Blocked Items (`BLOCKED — READ-ONLY CONSTRAINT` / Platform) | **12 areas** (Mock Provider System, Test Control Centre, Live Carrier E2E, Windows/macOS installers, etc.) |

---

## 2. Execution Mode Classification (Actual vs. Simulated vs. Blocked)

| Capability Area | Classification | Details |
|---|---|---|
| Auth, Orgs, Projects, API Keys, Scopes | **Actual Local Execution** | Real `calvik-api` + PostgreSQL + Argon2 + JWT + SHA-256 API keys |
| Billing Wallet, Ledger Immutability, Idempotency, Refunds, Invoices, CSV | **Actual Local Execution** | Real `tenant_balances`, `ledger_entries` triggers, `reverses_entry_id` dedup |
| PostgreSQL RLS & Envelope Encryption (DEK/KEK) | **Actual Local Execution** | Verified with `SET ROLE calvik_app`, `rotate-dek`, `rotate-kek` |
| Transactional Outbox + NATS JetStream + Worker Retry/DLQ | **Actual Local Execution** | Real worker claiming leases, signing HMAC webhooks, moving failures to retry |
| Inbound Messaging (`STOP`/`START` opt-outs) & Inbound Carrier Callbacks | **Simulated (Built-in Endpoints)** | Tested via `POST /v1/messages/inbound` and `POST /webhooks/inbound/{provider}` |
| Voice Relay WebSocket & Python VAD Barge-In | **Simulated** | Real WS handshake/echo (`/v1/voice/relay`); synthetic PCM16 frames in `test_agent.py` |
| Outbound SMS/WhatsApp Carrier Delivery, SIP Trunk Call Answer, Number Lookup | **Partially Executed / External Blocked** | API queuing, validation, segmentation, balance checks, and worker dispatch executed locally; external carrier HTTP step fails `401` with dummy credentials (`BLOCKED — READ-ONLY CONSTRAINT` for local HTTP mock adapter) |
| AI Voice STT / LLM / TTS Inference | **Blocked (No Live Keys)** | `POST /v1/agents/{id}/test` and `VoiceAgentSession` explicitly reject missing `OPENAI_API_KEY`/`DEEPGRAM_API_KEY`/`ELEVENLABS_API_KEY`; adding local adapters is `BLOCKED — READ-ONLY CONSTRAINT` |
| Local Test Control Centre UI | **BLOCKED — READ-ONLY CONSTRAINT** | Cannot add new UI routes/simulation switches without modifying `apps/console` |
| Windows (`install.ps1`) & macOS (`install.sh`) Installers | **BLOCKED — PLATFORM UNAVAILABLE** | Audited on Linux `x86_64` (`install.sh --check-only` passed); Windows/macOS hosts unavailable |

---

## 3. Automated Test Suites (Existing Baseline)

### 3.1 Rust Workspace (`cargo test --workspace`)
- **`calvik-core` (9/9 PASS):**
  - `domain::tests::sip_failover_crankback_rules` — PASS
  - `domain::tests::monotonic_call_state_blocks_regression` — PASS
  - `domain::tests::monotonic_message_state_blocks_regression` — PASS
  - `crypto::tests::webhook_dual_secret_verification` — PASS
  - `crypto::tests::kek_dek_aad_and_rotation_roundtrip` — PASS
  - `id::tests::canonical_key_is_deterministic` — PASS
  - `telecom::tests::e164_validation_works` — PASS
  - `telecom::tests::sms_segmentation_handles_gsm7_and_ucs2` — PASS
  - `security::tests::ssrf_blocks_loopback_metadata_and_private_ranges` — PASS
- **`calvik-db` Integration Tests (`tests/db_integration.rs`, 5/5 PASS against live PostgreSQL):**
  - `postgres_rls_isolates_cross_tenant_queries` — PASS
  - `voice_hold_settlement_and_monotonic_call_fsm` — PASS
  - `kek_and_dek_rotation_preserves_and_reencrypts_secrets` — PASS
  - `spend_cap_enforced_and_refund_is_idempotent` — PASS
  - `duplicate_billing_charge_prevented_concurrently` — PASS
- **Other crates (`calvik-adapters`, `calvik-api`, `calvik-cli`, `calvik-worker`):** 0 unit tests defined.

### 3.2 Python AI Agent (`services/ai-agent/.venv/bin/pytest -v services/ai-agent/test_agent.py`)
- `TestVoiceAiRuntime::test_missing_provider_keys_raise_explicitly` — **PASS**
- `TestVoiceAiRuntime::test_vad_detects_barge_in_when_agent_speaking` — **PASS**

---

## 4. Complete Feature, API, Database & Security Test Results

### 4.1 API & Backend Verification Matrix

| Test ID | Module | User / API Action | Expected Result | Actual Result | DB / UI Verify | Status | Bug |
|---|---|---|---|---|---|---|---|
| API-001 | Health | `GET /healthz` | `200 {"status":"ok"}` | `200 {"status":"ok","service":"calvik-api"}` | N/A | **PASS** | — |
| API-002 | Health | `GET /readyz` (all infra up) | `200 ready` (`pg,redis,nats=true`) | `200 {"nats":true,"postgres":true,"redis":true,"status":"ready"}` | N/A | **PASS** | — |
| AUTH-001 | Auth | `POST /auth/register` invalid payload | `400 validation_error` | `400` | No row inserted | **PASS** | — |
| AUTH-002 | Auth | `POST /auth/register` valid user | `201` + JWT + default tenant | `201` + `token` + `default_tenant` + DEK v1 | DB rows verified | **PASS** | — |
| AUTH-003 | Auth | `POST /auth/register` duplicate email | `409 Conflict` | `409` | Unique email enforced | **PASS** | — |
| AUTH-004 | Auth | `POST /auth/login` wrong password | `401 Unauthorized` | `401` | N/A | **PASS** | — |
| AUTH-005 | Auth | `POST /auth/login` valid creds | `200` + JWT | `200` + JWT | N/A | **PASS** | — |
| AUTH-006 | Auth | `GET /auth/me` unauthenticated | `401 Unauthorized` | `401` | N/A | **PASS** | — |
| AUTH-007 | Auth | `GET /auth/me` valid JWT | `200` user, orgs, tenants | `200` | Matches DB | **PASS** | — |
| AUTH-008 | Auth | `POST /auth/logout` | `200 ok` | `200 {"ok":true}` | Stateless JWT | **PASS** | — |
| ORG-001 | Orgs | `POST /console/orgs` | `201 Created` | `201` | Persisted | **PASS** | — |
| ORG-002 | Orgs | `GET /console/orgs` | `200` list >= 2 | `200 count=2` | Persisted | **PASS** | — |
| PRJ-001 | Projects | `POST /console/projects` (`mode=sandbox`) | `201 Created` | `201` | Persisted + DEK v1 | **PASS** | — |
| PRJ-002 | Projects | `PATCH /console/projects/{id}` | `200` updated name/RPM | `200` (`Sandbox Renamed`, `rate_limit_rpm=450`) | Persisted | **PASS** | — |
| SEC-001 | Security | Cross-tenant `PATCH /console/projects/{ten_b}` | `403 Forbidden` | `403` | Blocked | **PASS** | — |
| SEC-002 | Security | Cross-tenant `X-Tenant-Id: {ten_b}` on `/v1/overview` | `403 Forbidden` | `403` | Blocked | **PASS** | — |
| SEC-003 | Security | API key on `/auth/me` | `403 Forbidden` | `403` | Blocked | **PASS** | — |
| SEC-004 | Security | Read-only API key (`ledger:read`) on `POST /v1/messages` | `403 Forbidden` | `403` | Blocked | **PASS** | — |
| SEC-005 | Security | Invalid API key `ck_live_invalid_000000` | `401 Unauthorized` | `401` | Blocked | **PASS** | — |
| SEC-006 | Security | SSRF: webhook URL `127.0.0.1` & `169.254.169.254` | `400` rejected | Both `400` | Rejected | **PASS** | — |
| SEC-007 | Security | `WS /v1/voice/relay` without any auth | Should reject unauthenticated | Connected and echoed `setup` + `tts.delta` | No auth check | **FAIL** | **BUG-002** |
| KEY-001 | API Keys | `POST /v1/keys` (full scopes) | `201` + `ck_live_...` | `201 prefix=ck_live_8f5706a7` | Hashed in DB + audit | **PASS** | — |
| KEY-002 | API Keys | `POST /v1/keys` (`ledger:read`) | `201` | `201` | Persisted | **PASS** | — |
| KEY-003 | API Keys | `DELETE /v1/keys/{id}` then reuse key | `401 Unauthorized` | `401` | `revoked_at` set | **PASS** | — |
| PROV-001 | Providers | `POST /v1/providers` (`telnyx` `sms`) | `201` AES-GCM encrypted | `201` | Encrypted blob in DB | **PASS** | — |
| PROV-002 | Providers | `POST /v1/providers` (`meta_whatsapp`) | `201` | `201` | Encrypted blob in DB | **PASS** | — |
| ENC-001 | Encryption | `POST /v1/keys/rotate-dek` | `200`, `dek_version=2`, reencrypted>=3 | `200`, `new_dek_version=2`, `reencrypted_secrets=3` | DB updated (see BUG-004 on `prev_secret`) | **PASS** | **BUG-004** |
| ENC-002 | Encryption | `POST /v1/keys/rotate-kek` (single KEK `v1` in `.env`) | Rewrap non-`v1` DEKs | `200 rewrapped_deks=0` (expected with single KEK) | All DEKs already `v1` | **PASS** | — |
| BILL-001 | Billing | `GET /v1/billing/wallet` initial | `200 available_micros=0` | `200 available=0` | Verified | **PASS** | — |
| BILL-002 | Billing | Send SMS with `0` balance | `402 InsufficientBalance` | `402` | Balance unchanged | **PASS** | — |
| BILL-003 | Billing | `POST /v1/billing/topup` negative amount | `400 Validation` | `400` | Balance unchanged | **PASS** | — |
| BILL-004 | Billing | Topup `5,000,000` + Idempotency-Key replay | Both `200`, single credit | `5,000,000` after both; 5 concurrent requests -> single credit | Verified in `tenant_balances` | **PASS** | — |
| BILL-005 | Billing | Failed carrier SMS dispatch | No balance deduction | Wallet remained `5,000,000` | No charge row | **PASS** | — |
| BILL-006 | Billing | Failed SIP dial hold rollback | `reserved_micros == 0` | `reserved_micros=0` | Hold rolled back | **PASS** | — |
| BILL-007 | Billing | `POST /v1/billing/invoices` | `201 issued` | `201` | Row in `invoices` | **PASS** | — |
| BILL-008 | Billing | `GET /v1/billing/export.csv` | `200 text/csv` | `200 text/csv; charset=utf-8` | Matches ledger | **PASS** | — |
| BILL-009 | Billing | `POST /v1/billing/refund` + duplicate refund | 1st credits back, 2nd `inserted=false` | 1st `inserted=true` (`1,000,000`), 2nd `inserted=false` | `reverses_entry_id` unique | **PASS** | — |
| DB-001 | Database | Direct `UPDATE ledger_entries` | Trigger raises exception | `ERROR: ledger_entries is append-only` | Immutable | **PASS** | — |
| DB-002 | Database | Direct `DELETE FROM ledger_entries` | Trigger raises exception | `ERROR: ledger_entries is append-only` | Immutable | **PASS** | — |
| DB-003 | Database | `SET ROLE calvik_app` cross-tenant SELECT | Returns `0` rows | `0` | RLS enforced | **PASS** | — |
| MSG-001 | Messaging | Invalid E.164 (`14155550100`) | `400 Validation` | `400` | Rejected | **PASS** | — |
| MSG-002 | Messaging | GSM-7 161-char SMS | `202` `encoding=GSM-7`, `segments=2` | `202 GSM-7 seg=2` | Persisted | **PASS** | — |
| MSG-003 | Messaging | Idempotency replay & payload mismatch | Replay same ID; mismatch `409` | Same ID; mismatch `409` | Verified | **PASS** | — |
| MSG-004 | Messaging | UCS-2 multi-segment (`नमस्ते` x12) | `202` `encoding=UCS-2`, `segments=2` | `202 UCS-2 seg=2` | Persisted | **PASS** | — |
| MSG-005 | Messaging | Worker dispatches queued SMS with dummy key | Transitions to `failed` cleanly | `status=failed` (`telnyx HTTP 401`) | Outbox marked published | **PASS** | — |
| MSG-006 | Messaging | `POST /v1/messages/inbound` (`STOP`) | `201 opt_action=opted_out` | `201 opted_out` | Row in `opt_outs` | **PASS** | — |
| MSG-007 | Messaging | `GET /v1/opt-outs` | Lists `+14155550188` | `count=1` | Persisted | **PASS** | — |
| MSG-008 | Messaging | Outbound SMS to opted-out recipient | `400` blocked | `400` | Blocked | **PASS** | — |
| MSG-009 | Messaging | `POST /v1/messages/inbound` (`START`) | `201 opt_action=opted_in` | `201 opted_in` | Removed from `opt_outs` | **PASS** | — |
| WA-001 | WhatsApp | `POST /v1/messages` (`channel=whatsapp`) | `202 queued` | `202 queued` (then fails dummy Graph API) | Template/media fields absent (see gaps) | **PASS** | — |
| WH-IN-001 | Webhooks | `POST /webhooks/inbound/telnyx` **without** `x-calvik-signature` | Should reject unsigned callback | `200 {"deduplicated":false,"ok":true,"state_updated":true}` | Mutated message state without auth | **FAIL** | **BUG-001** |
| WH-IN-002 | Webhooks | Duplicate `event_id` on `/webhooks/inbound/telnyx` | `deduplicated=true` | `{"deduplicated":true,"ok":true}` | `inbound_webhook_dedup` worked | **PASS** | — |
| WH-IN-003 | Webhooks | Out-of-order callback `delivered -> sent` | `state_updated=false` | `{"deduplicated":false,"ok":true,"state_updated":false}` | Monotonic FSM held | **PASS** | — |
| WH-001 | Webhooks | `POST /v1/webhooks/endpoints` | `201` + `whsec_` | `201` | Encrypted in DB | **PASS** | — |
| WH-002 | Webhooks | `POST /v1/webhooks/endpoints/{id}/rotate-secret` | `200` + `dual_signing_until` | `200` | Grace window stored | **PASS** | — |
| WH-003 | Webhooks | `POST /v1/webhooks/endpoints/{id}/test` | `202 delivery_id` | `202` | Enqueued in outbox | **PASS** | — |
| WH-004 | Webhooks | `GET /v1/webhooks/deliveries` | Shows failed attempt (`webhook.invalid`) | `count=3` (`retry_scheduled`) | Persisted | **PASS** | — |
| WH-005 | Webhooks | `POST /v1/webhooks/deliveries/{id}/replay` | `200 requeued` | `200` | Reset to `pending` | **PASS** | — |
| WH-006 | Webhooks | `POST /v1/webhooks/dlq/replay-all` | `200` | `200 {"ok":true,"requeued_count":0}` | Verified | **PASS** | — |
| VOICE-001 | Numbers | `POST /v1/numbers` | `201 Created` | `201` | Persisted | **PASS** | — |
| VOICE-002 | Numbers | `PATCH /v1/numbers/{id}` | `200 Updated` | `200` | Persisted | **PASS** | — |
| VOICE-003 | SIP Trunks | `POST /v1/sip-trunks` | `201 Created` | `201` | Persisted | **PASS** | — |
| VOICE-004 | SIP Trunks | `POST /v1/sip-trunks/{id}/reset` | `200 closed` | `200` | Reset circuit | **PASS** | — |
| VOICE-005 | Voice | `POST /v1/voice/token` | `200` + LiveKit JWT | `200` + JWT | Valid LiveKit token | **PASS** | — |
| VOICE-006 | Voice | `POST /v1/calls` with `sms` + `voice` Telnyx creds | Uses `voice` cred (`connection_id`) | `502 missing telnyx connection_id` because `vault.rs` picked `sms` cred | Credential channel ignored! | **FAIL** | **BUG-003** |
| AI-001 | AI Agents | `POST /v1/agents` | `201 Created` | `201` | Persisted | **PASS** | — |
| AI-002 | AI Agents | `POST /v1/agents/{id}/test` without OpenAI key | `502` explicit missing key | `502` (`no 'openai' API key configured`) | Handled cleanly | **PASS** | — |
| LK-001 | Lookup | `POST /v1/lookup` with dummy Telnyx key | Explicit carrier error (`401`) | `502 telnyx lookup HTTP 401` | Cache never checked first (BUG-005) | **PASS** | **BUG-005** |
| VER-001 | Verify | `POST /v1/verify/start` | `201 pending` | `201` + queued SMS | Row in `verifications` | **PASS** | — |
| VER-002 | Verify | `POST /v1/verify/check` 6 wrong attempts | Lockout on attempt 6 | Attempts 1–5 `valid:false` (`200`); attempt 6 `400 max attempts exceeded` (not `429`) | `status='failed'` | **PASS** | **BUG-008** |
| VER-003 | Verify | `POST /v1/verify/check` valid code + reuse check | `200 approved` (`-50k` micros), reuse `409` | `200 approved`, wallet `950,000`, reuse `409` | Ledger charged once | **PASS** | — |
| RL-001 | Rate Limit | `rate_limit_rpm=3`, send 5 rapid requests | 3x `200`, 2x `429` | `[200, 200, 200, 429, 429]` | Redis counter verified | **PASS** | — |
| CON-001..4 | Console API | `GET /v1/overview`, `/usage/summary`, `/audit-logs`, `/security/status` | `200` | All `200` | Verified | **PASS** | — |

---

## 5. Frontend Browser Audit (`apps/console` via Playwright)

Playwright (headless Chromium `1259`) walked through **all 25 console routes** at desktop (`1440x900`), tablet (`768x1024`), and mobile (`390x844`) viewports, performing a complete customer registration, login, project creation, top-up, provider setup, key management, messaging, verify, voice, agents, webhooks, billing, security, and API playground flow.

### 5.1 Routes & Discovered Interactive Controls (730 Total Controls Across 25 Routes)

| Route | Buttons | Links | Inputs | Selects | Textareas | Total Controls | Status |
|---|---:|---:|---:|---:|---:|---:|---|
| `/` (redirects to `/login`) | 1 | 2 | 2 | 0 | 0 | 5 | **PASS** |
| `/register` | 1 | 1 | 4 | 0 | 0 | 6 | **PASS** |
| `/login` | 1 | 2 | 2 | 0 | 0 | 5 | **PASS** |
| `/overview` | 3 | 28 | 0 | 1 | 0 | 32 | **PASS** |
| `/orgs` | 3 | 25 | 1 | 1 | 0 | 30 | **PASS** |
| `/projects` | 6 | 25 | 2 | 3 | 0 | 36 | **PASS** |
| `/keys` | 3 | 25 | 7 | 1 | 0 | 36 | **PASS** |
| `/numbers` | 3 | 25 | 2 | 1 | 0 | 31 | **PASS** |
| `/messages` | 7 | 25 | 4 | 4 | 1 | 41 | **PASS** |
| `/lookup` | 3 | 25 | 1 | 1 | 0 | 30 | **PASS** |
| `/verify` | 4 | 25 | 3 | 2 | 0 | 34 | **PASS** |
| `/voice` | 4 | 25 | 4 | 3 | 0 | 36 | **PASS** |
| `/agents` | 3 | 25 | 3 | 4 | 1 | 36 | **PASS** |
| `/calls/active` | 3 | 25 | 2 | 1 | 0 | 31 | **PASS** |
| `/calls` | 3 | 25 | 0 | 2 | 0 | 30 | **PASS** |
| `/webhooks` | 3 | 25 | 2 | 1 | 0 | 31 | **PASS** |
| `/webhooks/deliveries` | 4 | 25 | 0 | 2 | 0 | 31 | **PASS** |
| `/webhooks/dlq` | 4 | 25 | 0 | 1 | 0 | 30 | **PASS** |
| `/providers` | 3 | 25 | 3 | 3 | 0 | 34 | **PASS** |
| `/usage` | 3 | 25 | 0 | 1 | 0 | 29 | **PASS** |
| `/billing` | 3 | 25 | 1 | 1 | 0 | 30 | **PASS** |
| `/invoices` | 4 | 25 | 0 | 1 | 0 | 30 | **PASS** |
| `/audit-logs` | 3 | 25 | 1 | 1 | 0 | 30 | **PASS** |
| `/security` | 4 | 25 | 0 | 1 | 0 | 30 | **PASS** |
| `/playground` | 7 | 25 | 2 | 2 | 0 | 36 | **PASS** |
| **TOTAL** | **86** | **578** | **46** | **38** | **2** | **730** | **25/25 Loaded** |

### 5.2 Buttons Tested via Playwright (41 Clicked)

- **40 PASS:**
  - `/register` `Create workspace` -> created account & redirected to `/overview`
  - `/overview` `Refresh`, `Log out` -> redirected to `/login`
  - `/login` `Sign in` -> authenticated and redirected to `/overview`
  - `/orgs` `Create organization` -> persisted new org
  - `/projects` `Create`, `Toggle mode`, `Select` -> created sandbox project, toggled mode to `live`, switched active project in sidebar
  - `/billing` `Add credit` -> `$25.0000` persisted in wallet & sidebar
  - `/providers` `Save encrypted` -> saved Telnyx SMS credential
  - `/keys` `Generate API key`, `Copy key`, `Revoke` -> all persisted & revoked cleanly
  - `/numbers` `Provision number` -> `+14155550142` persisted
  - `/messages` `Send message`, `Trigger inbound STOP`, `Clear opt-out`, `Refresh + Filter` -> persisted and filtered
  - `/lookup` `Run lookup` -> displayed live carrier `401` error cleanly (backend returned `502`, 0 UI crash)
  - `/verify` `Start OTP`, `Verify code` -> started challenge and checked code
  - `/voice` `Add SIP trunk`, `Reset circuit`, `Place call` -> added trunk, reset breaker, handled carrier `502` error cleanly
  - `/agents` `Create Voice Agent`, `Test Agent` -> created agent, displayed explicit missing OpenAI key error
  - `/calls/active` `Refresh`, `/calls` `Refresh` -> loaded cleanly
  - `/webhooks` `Add webhook endpoint`, `Send test ping`, `Rotate secret` -> created endpoint, queued ping, rotated secret
  - `/webhooks/deliveries` `Refresh`, `Replay`, `/webhooks/dlq` `Refresh` -> loaded and replayed delivery
  - `/usage` `Refresh`, `/invoices` `Generate Statement`, `Export CSV` -> generated invoice and triggered CSV download
  - `/security` `Rotate Tenant DEK`, `Re-wrap DEKs under Active KEK` -> rotated DEK to `v2` in UI
  - `/playground` `Execute API Call` -> executed authenticated request and rendered JSON response
- **1 Script Assertion Note (`/audit-logs` `Refresh`):** `Refresh` executed `GET /v1/audit-logs` (`200`), and failed only the Playwright script's check for `auth.register` because the active project had been switched to the newly created `UI Sandbox` project (whose audit log starts at `project.create`, while `auth.register` belongs to `Default Project`).
- **Untested Interactive Buttons (`NOT TESTED` in UI):** Destructive `Delete` buttons on `/providers`, `/numbers`, `/voice`, `/agents`, `/webhooks`, `/projects` `Spend cap` modal click (handler wired, skipped during main pass after project switch), and active-call control buttons (`DTMF`, `Mute`, `Hold`, `Transfer`, `Hangup`) on `/calls/active` (no live answered call possible without real SIP trunk).
- **Console / Network Observations:** `0` uncaught JS `pageerror` exceptions; `2` expected browser console network errors (`502 Bad Gateway`) when clicking `Run lookup` and `Place call` without real Telnyx credentials.
- **Responsive Layout:** `0` horizontal overflow (`scrollWidth <= innerWidth`) on Desktop (`1440x900`), Tablet (`768x1024`), and Mobile (`390x844`); mobile `Menu` toggle opened sidebar cleanly.

---

## 6. CLI & Installer Test Results

### 6.1 `calvik` CLI (`./target/debug/calvik`)

| Command | Executed? | Result | Notes |
|---|---|---|---|
| `calvik --help` | Yes | **PASS** | Lists all 11 subcommands accurately |
| `calvik init --dir /tmp/calvik_cli_qa` | Yes | **PASS** | Generated fresh KEK, JWT, Postgres, S3, LiveKit secrets; refuses overwrite without `--force` |
| `calvik status` | Yes | **PASS** | Ran `docker compose ps` + checked `http://127.0.0.1:8080/readyz` (`ready`) |
| `calvik doctor` | Yes | **PASS** | Verified Docker v29.10.2, Compose v5.8.1, `calvik-api /readyz`, NATS `:58222` |
| `calvik logs nats` (2s timeout) | Yes | **PASS** | Streamed real NATS JetStream logs |
| `calvik webhook listen --port 19099` | Yes | **PASS** | Bound `127.0.0.1:19099`, received POST, printed `Event-Id`, `Signature`, and `Body` |
| `calvik dlq replay --key <key>` | Yes | **PASS** | Called `POST /v1/webhooks/dlq/replay-all`, returned `{"ok":true,"requeued_count":0}` |
| `calvik keys rotate --scope dek` & `kek` | Yes | **PASS** | `dek` incremented `new_dek_version: 2`; `kek` returned `rewrapped_deks: 0` |
| `calvik up` / `calvik down` / `calvik update` / `calvik uninstall` | Code-audited only | **NOT EXECUTED** | Not run to avoid tearing down/mutating running local Docker stack under read-only constraints |

### 6.2 Installers (`install/install.sh`, `install/install.ps1`)
- **`install/install.sh --check-only`:** **PASS** on Linux `amd64` (`Docker Engine & Compose v2 ready`).
- **Full `install.sh` / `install.ps1` execution:** **BLOCKED — READ-ONLY / PLATFORM CONSTRAINT** (Windows and macOS hosts unavailable; full installer modifies `$HOME/.calvik` and shell RC files).
- **Code Inspection Finding (BUG-009):** In `install/install.sh` line 183, the pure-Docker fallback shim calls `curl -fsS http://127.0.0.1:8080/readyz`, which assumes default port `8080` even if `CALVIK_HTTP_PORT` in `.env` was customized, and only works if `--full` profile is running.

---

## 7. Chaos, Failure Recovery & Performance Results

### 7.1 Chaos & Failure Tests Executed

| Scenario | Action Taken | Observed Behavior | Status |
|---|---|---|---|
| **Redis Shutdown & Restart** | `docker stop calvik-redis-1` -> `/readyz` -> `docker start calvik-redis-1` -> `/readyz` | `/readyz` reported `{"nats":true,"postgres":true,"redis":false,"status":"degraded"}` (`200`); API rate limiter degraded gracefully (logged warning, didn't block requests); recovered to `ready` within 2s of restart. | **PASS** |
| **NATS Shutdown & Restart** | `docker stop calvik-nats-1` -> `/readyz` | `/readyz` STILL returned `{"nats":true,"postgres":true,"redis":true,"status":"ready"}` (`200`) while NATS container was completely stopped! | **FAIL (BUG-006)** |
| **Worker Termination & Outbox Durability** | Killed `calvik-worker`, sent SMS via API, waited, restarted `calvik-worker` | SMS stayed `queued` in DB & `outbox_events` while worker was down; within 2s of worker restart, `outbox_relay_loop` drained and processed the queued message cleanly. | **PASS** |
| **PostgreSQL Shutdown & Recovery** | `docker stop calvik-postgres-1` -> `/readyz` & `POST /auth/login` -> `docker start` | `/readyz` returned `503 {"postgres":false,"status":"unavailable"}`; `/auth/login` returned `500` (`pool timed out`) without crashing `calvik-api`; recovered to `200 ready` after restart. | **PASS** |
| **Invalid Database Credentials** | Launched `calvik-api` with `postgres://invalid_user:wrong_pw@127.0.0.1:55432/calvik` | Exited immediately with `exit code 1` and explicit `password authentication failed for user "invalid_user"`. | **PASS** |

### 7.2 Performance Observations (Localhost `127.0.0.1`)
- `GET /healthz` (20 sequential requests): **min `0.37 ms`, median `0.40 ms`, max `2.44 ms`**
- `GET /v1/overview` (20 sequential authenticated requests with JWT + Redis rate limit + PostgreSQL RLS transaction + 6 aggregate queries): **min `2.85 ms`, median `3.55 ms`, max `38.18 ms`**

---

## 8. Discovered Bugs & Recommended Fixes (NOT Fixed — Read-Only Audit)

### BUG-001 [CRITICAL / SECURITY]: `inbound_carrier_webhook` Skips Signature Verification When Header Is Omitted
- **Location:** `crates/calvik-api/src/routes_webhooks.rs:402-430`
- **Reproduce:** Send `POST /webhooks/inbound/telnyx` with JSON `{"event_id":"ev_1","message_id":"<any-uuid>","status":"delivered"}` and **no** `x-calvik-signature` header.
- **Expected Behaviour:** Unauthenticated/unsigned inbound carrier callbacks must be rejected (`401 Unauthorized`), or require a configured `CALVIK_CARRIER_WEBHOOK_SECRET` / provider-specific signature verification.
- **Actual Behaviour:** `if !sig_hdr.is_empty()` is skipped when the header is missing, returning `200 OK` and mutating `messages.status` via `begin_system_tx` across any tenant by `message_id`.
- **Root Cause:** Signature verification is gated on `!sig_hdr.is_empty()` instead of requiring the signature header whenever carrier webhooks are enabled.
- **Recommended Fix:** Reject requests lacking valid provider/HMAC signatures when `CALVIK_ENV != development` (or always require `CALVIK_CARRIER_WEBHOOK_SECRET` / Twilio `X-Twilio-Signature` / Telnyx Ed25519 signature).

### BUG-002 [HIGH / SECURITY]: `WS /v1/voice/relay` WebSocket Endpoint Has No Authentication
- **Location:** `crates/calvik-api/src/routes_voice.rs:1148-1155`
- **Reproduce:** Connect via WebSocket client to `ws://127.0.0.1:8080/v1/voice/relay` with zero headers/tokens and send `{"text":"hello"}`.
- **Expected Behaviour:** Reject unauthenticated WebSocket upgrades with `401 Unauthorized`.
- **Actual Behaviour:** Upgrades immediately and responds with `calvik.voice.relay.v1` `setup` and `tts.delta` frames.
- **Root Cause:** `voice_relay_ws` takes `State(_state)` without calling `authenticate_tenant` or validating a signed relay/LiveKit token.
- **Recommended Fix:** Require `X-Calvik-Key` or Bearer/query JWT validation before `ws.on_upgrade(...)`.

### BUG-003 [HIGH / FUNCTIONAL]: `get_active_provider_credentials` Ignores `channel` When `provider` Is Supplied, Breaking Multi-Channel Tenants
- **Location:** `crates/calvik-db/src/vault.rs:313-336`, called by `crates/calvik-api/src/routes_voice.rs:637`
- **Reproduce:** Store a `telnyx` `sms` credential (`{"api_key":"..."}`) and a `telnyx` `voice` credential (`{"api_key":"...","connection_id":"..."}`). If the `sms` row has a newer `updated_at` (e.g., added after `voice`), call `POST /v1/calls`.
- **Expected Behaviour:** `initiate_call` should load the `telnyx` credential where `channel = 'voice'`.
- **Actual Behaviour:** `initiate_call` passes `channel = None, provider = Some("telnyx")`, and `get_active_provider_credentials` queries `WHERE tenant_id = $1 AND provider = $2 ... ORDER BY updated_at DESC LIMIT 1`, returning the `sms` credential and failing with `missing telnyx connection_id in voice credentials` (`502`).
- **Root Cause:** `if let Some(prov) = provider` ignores `channel` completely.
- **Recommended Fix:** Filter by `($channel::text IS NULL OR channel = $channel)` AND `($provider::text IS NULL OR provider = $provider)`, and pass `Some("voice")` in `initiate_call`.

### BUG-004 [MEDIUM / CRYPTO]: `rotate_tenant_dek` Fails to Re-Encrypt `prev_secret_enc` on `webhook_endpoints`
- **Location:** `crates/calvik-db/src/vault.rs:259-290`
- **Reproduce:** Rotate a webhook endpoint's signing secret (`POST /v1/webhooks/endpoints/{id}/rotate-secret`) to populate `prev_secret_enc` with a 24-hour dual-signing window, then run `POST /v1/keys/rotate-dek`.
- **Expected Behaviour:** Both `secret_enc` and `prev_secret_enc` are re-encrypted under the new active DEK version.
- **Actual Behaviour:** `rotate_tenant_dek` only selects and re-encrypts `secret_enc`/`secret_nonce`, updates `dek_version` to `next_ver`, and retires `old_ver` — leaving `prev_secret_enc` encrypted with the old DEK/AAD while `dek_version` points to `next_ver`, breaking dual-secret webhook signing during the 24-hour grace period.
- **Root Cause:** `prev_secret_enc` / `prev_secret_nonce` were omitted from the `webhook_endpoints` rotation loop.
- **Recommended Fix:** Select `prev_secret_enc, prev_secret_nonce` in `rotate_tenant_dek` and re-encrypt them under `new_dek` with `new_aad` whenever present.

### BUG-005 [MEDIUM / FUNCTIONAL & COST]: `lookup_number` Never Reads `lookup_cache` (Cache Misses 100% of the Time)
- **Location:** `crates/calvik-api/src/routes_verify_billing.rs:53-112`
- **Reproduce:** Call `POST /v1/lookup` twice for the same E.164 number.
- **Expected Behaviour:** Check `lookup_cache` (with TTL) before calling external carrier API and charging the tenant again, or expose cache hit/miss behavior.
- **Actual Behaviour:** `lookup_number` unconditionally calls `adapter.lookup_number(...)` and only upserts `lookup_cache` afterward (`INSERT ... ON CONFLICT DO UPDATE`).
- **Root Cause:** No `SELECT ... FROM lookup_cache` exists prior to calling the external adapter.
- **Recommended Fix:** Query `lookup_cache` with a freshness TTL (e.g., 24h) before invoking the live carrier lookup provider.

### BUG-006 [MEDIUM / OBSERVABILITY]: `GET /readyz` Reports `nats: true` Even When NATS Server Is Stopped
- **Location:** `crates/calvik-api/src/routes_console.rs:84-91`
- **Reproduce:** Stop `calvik-nats-1` (`docker stop calvik-nats-1`) and call `GET /readyz`.
- **Expected Behaviour:** `nats: false`, `status: "degraded"`.
- **Actual Behaviour:** Returns `{"nats":true,"postgres":true,"redis":true,"status":"ready"}`.
- **Root Cause:** `readyz` only checks `g.is_some()` on the cached `async_nats::Client` without testing `client.connection_state()` or calling `flush()`.
- **Recommended Fix:** Check `conn.connection_state() == async_nats::connection::State::Connected` (and optionally `flush()` with a short timeout); clear the cached client if disconnected.

### BUG-007 [MEDIUM / SECURITY]: `POST /v1/billing/topup` Allows Self-Service Unlimited Credit Minting
- **Location:** `crates/calvik-api/src/routes_verify_billing.rs:369-388`
- **Reproduce:** Any registered console user can `POST /v1/billing/topup` with `{"amount_micros": 9999999999}` and credit their own wallet without payment verification.
- **Expected Behaviour:** In production (`CALVIK_ENV=production`), wallet top-ups should require a verified payment gateway webhook/intent or platform super-admin privilege rather than any tenant user session.
- **Actual Behaviour:** Any tenant `console_user` or `admin`-scoped API key can mint arbitrary credits.
- **Root Cause:** `topup` only checks `authenticate_tenant(..., "admin")`, and all `console_user` sessions hold `scopes: ["*"]`.
- **Recommended Fix:** Restrict `/v1/billing/topup` to `sandbox`/`development` mode or require an internal operator secret / Stripe-verified webhook in production.

### BUG-008 [LOW / API CONTRACT]: OTP `max_attempts` Exceeded Returns HTTP `400` Instead of `429`
- **Location:** `crates/calvik-api/src/routes_verify_billing.rs:249-280`
- **Reproduce:** Submit 6 wrong OTP codes to `POST /v1/verify/check`.
- **Expected Behaviour:** HTTP `429 Too Many Requests` (the helper is even named `TooManyRequests_or_Locked`).
- **Actual Behaviour:** Returns HTTP `400 Bad Request` (`validation_error`).
- **Root Cause:** `TooManyRequests_or_Locked` maps to `CalvikError::Validation(...)`.
- **Recommended Fix:** Map to `CalvikError::RateLimited { retry_after_secs: 600 }` or add a dedicated `CalvikError::Locked` variant returning `429`.

### BUG-009 [LOW / INCOMPLETE FEATURES vs. SPEC]: Missing Local Simulation & Feature Gaps
- **Missing Local Mock Provider Registry:** `sandbox.rs` was removed, so API-free SMS/WhatsApp/Voice/Lookup/AI carrier testing is blocked without external API keys.
- **WhatsApp Templates & Media:** `SendMessageReq` only supports `{channel, from, to, body, status_callback_url}`; template names/categories/media attachments are not implemented in `POST /v1/messages` or `MetaWhatsappMessaging`.
- **OTP Channel Fallback & Velocity Limits:** `POST /v1/verify/start` has no WhatsApp-to-SMS-to-Voice fallback and no per-destination anti-abuse velocity limit.
- **Conference Calls & Local SIPp Loopback:** `call_action` supports `dtmf`, `mute`, `unmute`, `hold`, `resume`, `transfer`, `hangup` (and DB state updates), but no `conference` action or local SIPp/RTP media loopback exists.
- **`audit_logs` Table Missing RLS:** `0002_rls_and_ledger_triggers.sql` does not enable RLS on `audit_logs`; tenant scoping relies solely on `WHERE tenant_id = $1` in `routes_console.rs`.
- **`install.sh` Fallback Shim Port:** Assumes `127.0.0.1:8080` even if `CALVIK_HTTP_PORT` differs.

---

## 9. Blocked & Untested Features Summary

| Feature / Requirement | Status | Reason |
|---|---|---|
| Live SMS/WhatsApp/Voice/Lookup Provider Adapters (with real delivery, 429/500, delayed callbacks, trunk failover) | **BLOCKED — READ-ONLY CONSTRAINT** | `LiveCarrierRegistry` hardcodes live HTTPS URLs (`telnyx.com`, `twilio.com`, `graph.facebook.com`) and `sandbox.rs` was removed; cannot add mock adapters or base-URL overrides without modifying source code. |
| AI Voice E2E Turn Execution (STT -> LLM -> TTS -> Transcripts) | **BLOCKED — NO API KEYS / READ-ONLY CONSTRAINT** | `services/ai-agent/providers.py` and `routes_voice.rs::test_agent_turn` require live `OPENAI_API_KEY` / `DEEPGRAM_API_KEY` / `ELEVENLABS_API_KEY`. |
| Dedicated Local Test Control Centre UI | **BLOCKED — READ-ONLY CONSTRAINT** | Cannot add new pages/simulation toggles to `apps/console`. |
| Live SIPp / RTP Media Loopback & Call Recording S3 Audio Download | **BLOCKED — TOOLING / LIVE TRUNK** | `sipp` binary is not installed; no call enters live RTP recording upload without an answered SIP call. |
| Windows (`install.ps1`) & macOS (`install.sh`) Installers | **BLOCKED — PLATFORM UNAVAILABLE** | Audited on Linux host only. |
| `calvik up` / `calvik down` / `calvik update` / `calvik uninstall` | **NOT TESTED** | Avoided tearing down or mutating shared running Docker containers in read-only audit. |

---

*End of Independent QA Audit Report (`qa(test).md`).*
