# Calvik — Bug Remediation, Feature Completion & Final Regression Report (`qa-remediation.md`)

**Date:** 2026-12-25  
**Historical Baseline Preserved:** `qa(test).md` (unchanged)  
**Test Execution Environment:** Real `calvik-api` (`127.0.0.1:8080`), `calvik-worker`, `calvik-console` (Next.js 15 on `127.0.0.1:3002`), PostgreSQL 16 (`55432`), Redis 7 (`56379`), NATS 2.10 JetStream (`54222`), SeaweedFS S3 (`59000`), LiveKit (`57880`), plus explicit non-production `mock` provider adapters (`CALVIK_ENABLE_MOCK_PROVIDERS=true` in `.env`, disabled automatically when `CALVIK_ENV=production`).

---

## 1. Executive Summary & Readiness Assessment

All **9 bugs** identified in `qa(test).md` have been **fixed, regression-tested, and verified**, and the missing local simulation & core product features (`mock` provider registry for SMS/WhatsApp/Lookup/SIP/AI, WhatsApp templates & media & read receipts, OTP `WhatsApp -> SMS -> Voice` fallback & velocity limits, Conference Calling, local UDP SIP UAS testing, `audit_logs` PostgreSQL RLS, and custom HTTP port in `install.sh`) have been implemented and verified end-to-end without external API keys.

### Final Acceptance Totals

| Category | Result |
|---|---|
| **Original 9 Bugs Status** | **9 / 9 FIXED & VERIFIED** |
| **Rust Workspace Tests (`cargo test --workspace`)** | **24 passed, 0 failed** (`calvik-core`: 9, `calvik-db`: 8, `calvik-adapters`: 3, `calvik-cli`: 2, `calvik-api`: 1, `calvik-worker`: 1) |
| **Python AI Agent Tests (`pytest`)** | **3 passed, 0 failed** (VAD barge-in, explicit missing live key error, mock STT/LLM/TTS tool+handoff+termination) |
| **Next.js Console Build (`apps/console`)** | **PASS** (all 25 routes compiled cleanly) |
| **Live E2E Remediation & Mock/UDP SIP/Chaos Suite** | **18 / 18 PASS** |
| **Playwright E2E Customer UI Remediation Suite** | **23 / 23 PASS** (`pageErrors=0`, `consoleErrors=1` from expected live top-up `403` test) |
| **CLI Commands Tested (`calvik`)** | **11 / 11 PASS** (`init`, `up`, `down`, `status`, `logs`, `doctor`, `webhook listen`, `dlq replay`, `keys rotate`, `update`, `uninstall --purge`) |
| **Installers Tested** | Linux `install/install.sh` **PASS** (`--check-only` + full `--dir /tmp/calvik_inst_qa --no-start` build); Windows/macOS **BLOCKED** (Linux host only) |
| **External Live Carrier / Paid AI Integration** | **BLOCKED — NO EXTERNAL API KEYS** (live Telnyx, Twilio, Meta, OpenAI, Deepgram, ElevenLabs APIs require real credentials; local simulation is clearly labeled `simulated` and never replaces live carrier verification) |

---

## 2. Original 9 Bugs — Root Cause, Changes Implemented & Verification

| Bug ID | Severity | Final Status | Root Cause | Changes Implemented | Regression Test & Evidence |
|---|---|---|---|---|---|
| **BUG-001** | Critical | **FIXED** | `inbound_carrier_webhook` gated HMAC check on `!sig_hdr.is_empty()`, allowing unsigned requests and cross-tenant message mutation. | `crates/calvik-api/src/routes_webhooks.rs`: mandatory signature verification (`x-calvik-signature` with `CALVIK_CARRIER_WEBHOOK_SECRET` for live or `CALVIK_MOCK_WEBHOOK_SECRET` for mock when allowed, or `x-hub-signature-256` for Meta), cross-tenant `tenant_id` check, and live-vs-mock cross-mutation guard before dedup/DB writes. | `api_regression_security_billing_lookup_and_otp` (`calvik-api`); `REM-BUG001-1/2/3` (`401` unsigned, `403` cross-tenant, `200` signed `delivered -> read`). |
| **BUG-002** | High | **FIXED** | `voice_relay_ws` upgraded any WebSocket without auth and extracted `WebSocketUpgrade` before handler logic. | `crates/calvik-core/src/crypto.rs` (`VoiceRelayClaims`, `issue_voice_relay_token`, `verify_voice_relay_token`), `crates/calvik-api/src/routes_voice.rs` (`POST /v1/voice/relay-token`, `voice_relay_ws` authenticating JWT/API key + active tenant + non-terminal call + room prefix BEFORE `WebSocketUpgrade::from_request`). | `api_regression_security_billing_lookup_and_otp` (`401` unauthenticated); `REM-BUG002-1` (WS rejected `HTTP 401`), `REM-BUG002-2` (scoped relay token connects & exchanges `setup`/`tts.delta`). |
| **BUG-003** | High | **FIXED** | `get_active_provider_credentials` ignored `channel` whenever `provider` was passed; `initiate_call` passed `channel=None`. | `crates/calvik-db/src/vault.rs`: SQL now filters `($2::text IS NULL OR channel = $2) AND ($3::text IS NULL OR provider = $3)`. `crates/calvik-api/src/routes_voice.rs`: `initiate_call` passes `Some("voice")`. | `bug003_channel_aware_credential_selection` (`calvik-db`); live E2E call dial with multiple channels configured. |
| **BUG-004** | Medium | **FIXED** | `rotate_tenant_dek` re-encrypted `secret_enc` on `webhook_endpoints` but omitted `prev_secret_enc` / `prev_secret_nonce`. | `crates/calvik-db/src/vault.rs`: `rotate_tenant_dek` selects and re-encrypts both active `secret_enc` and grace-window `prev_secret_enc` under `new_dek` and `new_aad`. | `bug004_dek_rotation_reencrypts_previous_webhook_secret` (`calvik-db`) verifies both active and previous secrets decrypt under DEK v2. |
| **BUG-005** | Medium | **FIXED** | `lookup_number` never queried `lookup_cache` before calling external adapters and billing. | `crates/calvik-api/src/routes_verify_billing.rs`: queries `lookup_cache` with configurable TTL (`CALVIK_LOOKUP_CACHE_TTL_SECS`, default 86400s) and `force_refresh` flag; returns `source_mode: "cache_hit", cached: true` without provider call or extra charge. | `api_regression_security_billing_lookup_and_otp` (`calvik-api`); `REM-BUG005` confirms 2nd lookup returns `cached: true` with zero balance deduction. |
| **BUG-006** | Medium | **FIXED** | `GET /readyz` checked `g.is_some()` on cached `async_nats::Client` without verifying connection liveness. | `crates/calvik-api/src/routes_console.rs`: checks `conn.connection_state() == State::Connected` and bounded 700ms `conn.flush()`, clearing stale client on failure. | `REM-BUG006`: `docker stop calvik-nats-1` -> `/readyz` returns `nats: false, status: "degraded"`; `docker start` -> recovers to `nats: true, status: "ready"`. |
| **BUG-007** | Medium | **FIXED** | `POST /v1/billing/topup` allowed any tenant admin/user to mint arbitrary credits in live/prod tenants. | `crates/calvik-api/src/routes_verify_billing.rs`: blocks self-service top-up (`403`) on `live` tenants or when `CALVIK_ENV=production` unless authorized via `X-Calvik-Operator-Secret`; caps sandbox top-ups; added HMAC-signed idempotent `POST /v1/billing/payment-webhook`. | `api_regression_security_billing_lookup_and_otp`; `REM-BUG007-1/2/3` (`403` live, `200` sandbox, idempotent payment webhook); Playwright `/billing` live (`403`) vs sandbox (`200`). |
| **BUG-008** | Low | **FIXED** | `verify_check` returned HTTP `400` (`Validation`) on `attempts >= max_attempts`. | `crates/calvik-api/src/routes_verify_billing.rs` & `crates/calvik-api/src/error.rs`: returns `CalvikError::RateLimited { retry_after_secs: 600 }` (HTTP `429` + `Retry-After: 600` header). | `api_regression_security_billing_lookup_and_otp` verifies HTTP `429` on 6th attempt. |
| **BUG-009** | Low–Med | **FIXED** | Missing local mock adapters, WhatsApp templates/media, OTP fallback, conference calling, local SIP testing, `audit_logs` RLS, and `install.sh` custom port. | See Section 3 below. | See Section 3 & Section 4 below. |

---

## 3. Completed Features & Local Simulation Infrastructure (BUG-009 Remediation)

1. **Local Mock Provider Registry (`crates/calvik-adapters/src/mock.rs`, `providers.rs`, `services/ai-agent/providers.py`):**
   - Explicitly gated behind `!is_production() && CALVIK_ENABLE_MOCK_PROVIDERS=true` (verified blocked when disabled in `mock_providers_blocked_when_disabled`).
   - **Mock SMS & WhatsApp:** Simulates success, handset failure (`[SIM_FAIL]` / `*9999`), artificial delay (`[SIM_DELAY:ms]`), timeouts (`[SIM_TIMEOUT]`), HTTP `400`, `429`, `500`, connection reset, and WhatsApp template/media validation (`delivery_mode: "simulated"`).
   - **Mock Lookup:** Deterministic E.164 fixture enrichment (`US`, `GB`, `IN`, `DE`, `invalid`, `toll_free`, `mobile`, `landline`) + failure modes.
   - **Mock SIP / Voice & Local UDP SIP UAS:** Simulates `200 OK`, `486 Busy`, `480 No Answer`, `404 Invalid`, `408 Timeout`, `503 Service Unavailable` (with crankback failover), plus real RFC 3261 UDP `INVITE -> 180 -> 200 -> ACK` exchange when `sip_uri` targets `127.0.0.1:<port>`.
   - **Mock Python AI (`SttAdapter`, `LlmAdapter`, `TtsAdapter`):** Deterministic STT, LLM (tool calls, agent handoff, termination), synthetic PCM16 WAV TTS output, and `POST /v1/agents/{id}/test` simulated mode.
2. **WhatsApp Templates, Media & Read Receipts:**
   - Added `template_name`, `template_category` (`UTILITY|AUTHENTICATION|MARKETING`), `template_variables`, `media_url`, `media_type`, `media_filename` to `SendMessageReq`, `messages.metadata_json` (migration `0003`), `MetaWhatsappMessaging`, `MockMessagingProvider`, and `/messages` UI; added `MessageStatus::Read` (`delivered -> read`).
   - *Note:* `template_name` validation against the mock catalog runs in the worker during dispatch (`202` queued -> `failed` without charging), whereas `template_category` and `media_type`/`media_url` validate synchronously at `POST /v1/messages` (`400`).
3. **OTP Channel Fallback & Velocity Guard:**
   - Added `channel: "auto"` (`whatsapp -> sms -> voice`), `POST /v1/verify/{id}/fallback`, `attempted_channels` tracking (migration `0003`), Redis per-destination velocity guard (`ck:otp:vel:{tenant}:{e164}`), and Console UI `Fallback` button on `/verify`.
4. **Conference Calling:**
   - Added `conferences` & `conference_participants` tables with `FORCE ROW LEVEL SECURITY` (migration `0003`), `POST/GET /v1/conferences`, `GET /v1/conferences/{id}`, `POST /participants`, `POST /participants/{pid}/mute`, `DELETE /participants/{pid}`, `POST /end`, and `conference` action in `POST /v1/calls/{id}/actions`.
5. **PostgreSQL RLS on `audit_logs`:**
   - Enabled & forced RLS in `crates/calvik-db/migrations/0003_audit_rls_and_features.sql` and updated `list_audit_logs` (`routes_console.rs`) to run inside `begin_tenant_tx`; verified via `bug009_audit_logs_rls_isolates_tenants`.
6. **Installer Custom HTTP Port (`install/install.sh`):**
   - Fallback CLI `doctor` reads `CALVIK_HTTP_PORT` from `$HOME_DIR/.env` instead of hardcoding `:8080`.

---

## 4. Retested & Previously Untested Features Verification

- **Frontend UI (Playwright `23/23 PASS`, `pageErrors=0`):**
  - Verified `/billing` live-project `403` block vs. sandbox `$50.00` top-up.
  - Verified `/projects` `Set cap` modal (`$80.00`), `Select` project switcher.
  - Verified `/providers` `mock` provider creation + `Delete` button.
  - Verified `/numbers` DID provisioning + `Release` button.
  - Verified `/messages` Mock SMS delivery + Mock WhatsApp template/media delivery.
  - Verified `/lookup` Mock UK number enrichment.
  - Verified `/verify` `auto` OTP + `Fallback` button (`whatsapp -> sms`).
  - Verified `/agents` Mock STT/LLM/TTS creation, `Test AI` simulated tool response, and `Delete`.
  - Verified `/voice` Mock SIP trunk + `Place call` (`in_progress`) + `Delete` trunk.
  - Verified `/calls/active` `Send DTMF` (`123#`), `Mute`, `Hold`, `Transfer` (`+14155550888`), and `Hangup & Settle`, followed by `/calls` `Inspect` showing leg attempts and DTMF transcript.
  - Verified `/webhooks` `Delete` endpoint and `/audit-logs` `Refresh` on active project.
- **CLI Commands (`11/11 PASS`):**
  - Tested `init`, `up`, `status`, `down`, `uninstall --purge` against an isolated disposable Compose project (`calvik_disp_qa`); tested `update` against disposable `redis:7-alpine` Compose; `logs`, `doctor`, `webhook listen`, `dlq replay`, `keys rotate` verified against local stack.
- **Linux Installer:**
  - `install/install.sh --dir /tmp/calvik_inst_qa --no-modify-path --no-start` succeeded cleanly (generated `.env`, copied manifests, built release `calvik` binary).

---

## 5. Remaining Limitations & Blocked External Integrations

| Item | Status | Reason / Limitation |
|---|---|---|
| Real PSTN SMS/WhatsApp/Voice/Lookup Carrier Delivery (Telnyx, Twilio, Meta) | **BLOCKED — NO API KEYS** | Requires live third-party carrier accounts/credentials; only local `mock` simulation and local UDP SIP UAS signaling were executed. |
| Real Paid Speech/LLM Inference (OpenAI, Deepgram, ElevenLabs) | **BLOCKED — NO API KEYS** | Requires live API keys; tested deterministic `mock` STT/LLM/TTS + VAD barge-in locally. |
| Real RTP Media Audio Recording Upload to S3 (`GET /v1/calls/{id}/recording`) | **BLOCKED — NO LIVE SIP-TO-LIVEKIT MEDIA BRIDGE** | Call orchestrator, S3 container (`calvik-minio-1`), and recording endpoint exist, but no live PSTN RTP audio stream is bridged without live SIP trunk + `livekit-sip`. |
| Windows (`install.ps1`) & macOS (`install.sh`) Installation | **BLOCKED — PLATFORM UNAVAILABLE** | Executed on Linux `x86_64` host only. |
| Dedicated UI Test Control Centre & Conference Console Tab | **PARTIAL** | Mock providers and WhatsApp template/media fields are wired into `/providers`, `/messages`, `/verify`, `/agents`, `/voice`; Conference API endpoints (`/v1/conferences/*`) are tested via REST, while a dedicated Conference UI tab in `/voice` was not added. |

---

*End of Remediation & Final Regression Report (`qa-remediation.md`).*
