# Calvik Independent QA Test Inventory

> Fresh, independent verification inventory produced during Pass 2 Audit (`2026-12-25`).
> Status values strictly follow: `PASS`, `FAIL`, `BLOCKED`, `NOT TESTED`.

## 1. Surface Summary Counts

- **Public Website Pages Discovered:** 4 (`/`, `/docs`, `/privacy`, `/terms`), with 55 interactive JSX tags across `src/` (`10` buttons, `45` nav/CTA/footer links; 4 core pages tested across `1440x900` and `390x844`).
- **Developer Console Pages Discovered:** 24 distinct screens + root `/` redirect (`/login`, `/register`, `/overview`, `/orgs`, `/projects`, `/keys`, `/numbers`, `/messages`, `/lookup`, `/verify`, `/voice`, `/calls/active`, `/calls`, `/agents`, `/webhooks`, `/webhooks/deliveries`, `/webhooks/dlq`, `/providers`, `/usage`, `/billing`, `/invoices`, `/audit-logs`, `/security`, `/playground`), with 144 interactive JSX tags across `apps/console/src/` plus 22 `ConsoleShell` sidebar links.
- **Interactive Controls Exercised Live via Playwright:** **122** interactive controls clicked, typed, selected, toggled, copied, confirmed, or downloaded (`TEST_EVIDENCE/qa_results.json`).
- **API Endpoints Registered (`crates/calvik-api/src/main.rs`):** 56 Axum routes.
- **CLI Subcommands (`crates/calvik-cli/src/main.rs`):** 11 (`init`, `up`, `down`, `status`, `logs`, `doctor`, `webhook listen`, `dlq replay`, `keys rotate`, `update`, `uninstall`).

---

## 2. Public Website Inventory (`http://127.0.0.1:3001`)

| Test ID | Feature | Route | Exact Test Action | Expected Result | Actual Result | Status | Evidence |
|---|---|---|---|---|---|---|---|
| `SITE-01` | Landing Hero, Walkthrough, Stack, FAQ, Footer | `/` | Load at `1440x900`, inspect DOM, layout overflow & console | Hero visible, zero overflow, 0 errors | `h1="Voice and messaging API for AI"`, `overflow=false` | PASS | `TEST_EVIDENCE/site-desktop-home.png` |
| `SITE-02` | One-Command Install Tabs & Copy | `/#install` | Click `Windows` tab, verify `.ps1` command, click `Copy command` | Switches snippet cleanly to `install.ps1` | `cmdIncludesPs1=true` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `SITE-03` | Install & Run Guide | `/docs` | Load `/docs.html`, click `Windows PowerShell` tab, inspect CLI/ports | Guide renders Linux/Windows commands + CLI ref | `h1="How to install and run Calvik"`, `hasPs1=true` | PASS | `TEST_EVIDENCE/site-desktop-docs.png` |
| `SITE-04` | Privacy Policy Page | `/privacy` | Load `/privacy.html`, check heading & nav | Renders policy cleanly with shared Navbar | `h1="Privacy policy"` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `SITE-05` | Terms of Service Page | `/terms` | Load `/terms.html`, check heading & nav | Renders terms cleanly with shared Navbar | `h1="Terms of service"` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `SITE-MOB-01` | Mobile Hamburger Menu & Accordion | `/` (`390x844`) | Click `Menu` toggle -> `Show Product links` -> close toggle | Drawer opens/expands/closes with 0 overflow | `drawerOpen=true, subExpanded=true, overflow=false` | PASS | `TEST_EVIDENCE/site-mobile-menu.png` |
| `SITE-ERRORS` | Runtime Console & Network | All Public | Monitor `console.error` & `requestfailed` | 0 console errors, 0 failed network requests | `consoleErrors=0, failedReqs=0` | PASS | `TEST_EVIDENCE/qa_results.json` |

---

## 3. Developer Console Inventory (`http://127.0.0.1:3002`)

| Test ID | Feature | Page | Exact Test Action | Expected Result | Actual Result | Status | Evidence |
|---|---|---|---|---|---|---|---|
| `CON-AUTH-01` | Logged-out Redirect Guard | `/overview` | Visit `/overview` unauthenticated | Redirects to `/login` | Redirected to `http://127.0.0.1:3002/login` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-AUTH-02` | Invalid Login Feedback | `/login` | Submit non-existent email & bad password | Shows error banner without redirect | Displayed `"invalid email or password"` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-REG-01` | Workspace Registration & Persistence | `/register` -> `/overview` | Fill `#reg-name`, `#reg-org`, `#reg-email`, `#reg-pw`, submit, reload `/overview` | Creates tenant/DEK/$10 balance, persists on reload | `url=/overview`, metrics loaded | PASS | `TEST_EVIDENCE/console-overview.png` |
| `CON-A11Y-01` | Keyboard Navigation | `/overview` | Focus `Refresh metrics` button and press `Enter` | Keyboard triggers data refresh | Refresh executed via keyboard | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-AUTH-03` | Logout & Login | `/login` | Click `Log out`, sign back in with registered user | Clears token, re-authenticates cleanly | Redirected back to `/overview` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-ORGS-01` | Organizations | `/orgs` | Create org, reload page | Org persists in PostgreSQL | `persisted=true` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-PRJ-01` | Projects, Mode & Spend Cap | `/projects` | Create `live` project (`120` RPM), `Toggle mode`, `Set cap` (`$25.00`) | Mode flips to `sandbox`, spend cap updates to `$25.0000` | All 3 persisted cleanly | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-KEYS-01` | Scoped API Keys | `/keys` | Uncheck all scopes (verify disabled tooltip), re-check, generate, `Copy key`, create & `Revoke` (confirm) | Disabled reason shown, key minted once & revoked | `tooltip="Select at least one permission scope"`, `revBtnDisabled=true` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-PROV-01` | Provider Vault | `/providers` | Save encrypted `telnyx` credential, delete with confirm | Encrypted under tenant DEK+AAD and deleted cleanly | Saved & deleted | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-AGENTS-01` | Voice AI Agents | `/agents` | Create `Appointment Triage Bot`, create & delete `Temp Delete Bot` | Agents persisted & deleted cleanly | Created & deleted | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-NUM-01` | Phone Numbers & Agent Binding | `/numbers` | Provision DID, bind AI agent via `<select>`, provision & `Release` temp DID | Persists DID & agent assignment cleanly | Provisioned, bound, released | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-MSG-01` | SMS, WhatsApp & Opt-out Guard | `/messages` | Send SMS (`Idempotency-Key`), send WhatsApp, filter channel, `Simulate inbound STOP`, verify send blocked, `Clear opt-out`, `Refresh` | SMS+WA delivered, `STOP` blocks send with red alert, clear restores | All actions verified | PASS | `TEST_EVIDENCE/console-messages.png` |
| `CON-WH-01` | Webhooks, 500 Retry & DLQ Replay | `/webhooks`, `/deliveries`, `/dlq` | Register local sink, `Send test ping` (HMAC valid), inject HTTP `500`, check `retry_scheduled` in `/deliveries`, recover `200`, click `Replay`, `Rotate secret`, check `/dlq` tooltip, `Delete` endpoint | `500` records `retry_scheduled`; `Replay` recovers `200` with identical `X-Calvik-Event-Id` & valid HMAC | `hmacOk1=true, retryRow=true, recoveredHmacOk=true` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-VOICE-01` | SIP Failover, Controls, Transcripts & WAV | `/voice`, `/calls/active`, `/calls` | Add `fail503` (pri `0`) + `BackupHealthy` (pri `1`), dial call, `Reset circuit`, `Delete` trunk; run `Send DTMF`, `Mute`, `Hold`, `Transfer`, `Hangup & Settle`; filter & `Inspect` in `/calls`, download `.wav` | 2 SIP leg attempts (`503 -> 200`), monotonic settle, WAV > 44 bytes | `failoverOk=true, wavSize=16044` | PASS | `TEST_EVIDENCE/console-calls.png` |
| `CON-VOICE-WS` | Inbound Call & WebSocket Relay | `/v1/calls` + `/v1/voice/relay` | Initiate `direction="inbound"` call & open WS relay sending `tts.delta` | Receives `setup` + echoed `tts.delta` JSON | `inboundStatus=201, wsOk=true` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-LOOK-01` | Number Lookup | `/lookup` | Submit `+919876543210` | Renders country/carrier/risk JSON & charges once | Lookup JSON rendered | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-VER-01` | OTP Verification | `/verify` | Start OTP, submit wrong code `000000`, submit valid sandbox OTP | Wrong code shows red error alert; valid approves & bills | `wrongIsRed=true`, approved | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-USE-01` | Usage Analytics | `/usage` | Load & `Refresh usage` | Renders `sms.segment` + `voice.minute` ledger totals | `hasVoiceUnit=true` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-BILL-01` | Billing Wallet & Compensating Refund | `/billing` | `Add credit` (`$2.00`), click `Refund` on charge row, verify disabled `Refunded` state | Credits wallet, appends `adjustment` row, blocks duplicate refund | `hasAdjRow=true, refundedDisabled=true` | PASS | `TEST_EVIDENCE/console-billing.png` |
| `CON-INV-01` | Invoices & CSV Export | `/invoices` | Click `Generate Statement` + `Download CSV Ledger Export` | Issues statement & downloads CSV containing `charge` & `adjustment` rows | `hasCsvHeader=true, hasAdj=true` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-AUD-01` | Audit Logs | `/audit-logs` | Filter `billing.refund`, clear, click `Refresh` | Shows audit entries accurately | Audit event verified | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-SEC-01` | Security & Key Rotation | `/security` | Verify `FORCE ENABLED`, click `Rotate Tenant DEK` & `Re-wrap DEKs` | Rotates tenant DEK to `v2`, re-wraps under active KEK | Rotation verified | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-PLAY-01` | API Playground | `/playground` | Click preset `POST /v1/lookup`, pass `ck_` key, click `Execute API Call` | Executes authenticated call & prints `HTTP 200` JSON | `HTTP 200` JSON output | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-MOB-01` | Mobile Console Viewport | `/overview` (`390x844`) | Open mobile `Menu` drawer & verify horizontal fit | Drawer opens, zero overflow | `navVisible=true, overflow=false` | PASS | `TEST_EVIDENCE/console-mobile.png` |
| `CON-TAB-01` | Tablet Console Viewport | `/billing` (`768x1024`) | Render ledger table at `768px` width | Zero horizontal page overflow | `overflow=false` | PASS | `TEST_EVIDENCE/qa_results.json` |
| `CON-ERR-01` | Browser Runtime Stability | All 24 routes | Check `pageerror`, unexpected `console.error`, `404`s, `5xx`s | 0 runtime errors across all routes | `pageErrors=0, consoleErrors=0, failed5xx=0` | PASS | `TEST_EVIDENCE/qa_results.json` |

---

## 4. Security, Database, Performance, CLI, Chaos & External Integration Checks

| Test ID | Category | Target | Action & Verification | Result | Status |
|---|---|---|---|---|---|
| `SEC-SSRF-1..5` | Security | Webhook & `status_callback_url` | Submit `127.0.0.1`, `169.254.169.254`, `[::1]`, `10.0.0.5` under strict env | All 5 blocked with HTTP `400` | PASS |
| `SEC-SCOPE-1..2` | Security | Scoped `ck_` API Keys | Call `/v1/calls` & `/v1/keys` using `messages:write`-only key | Both rejected HTTP `403 Forbidden` | PASS |
| `SEC-JWT-1` | Security | Auth Tampering | Send invalid JWT signature to `/v1/overview` | Rejected HTTP `401 Unauthorized` | PASS |
| `NEG-OVERSIZE` | Validation | `POST /v1/messages` | Send 1605-character message body | Rejected HTTP `400 Validation` | PASS |
| `BILL-CAP-01` | Billing | `tenants.spend_cap_micros` | Send `8000`-micro SMS under `5000`-micro cap | Rejected HTTP `402` | PASS |
| `DB-INT-1..5` | Database | `calvik-db` Integration Suite | Run `cargo test --offline -p calvik-db --test db_integration -- --test-threads=1` | 5/5 passed (concurrent charge dedup, RLS, KEK/DEK rotation, spend cap & refund, voice hold/FSM) | PASS |
| `CORE-1..9` | Unit | `calvik-core` | Run `cargo test -p calvik-core` | 9/9 passed | PASS |
| `PERF-LOAD-1` | Performance | `POST /v1/messages` + Worker | Fire 30 concurrent SMS requests to same tenant & verify worker drain | `30/30` HTTP `202`, `0` 5xx, `p50=225.3ms`, `p95=290.5ms`, `101.3 req/s`, balance exact (`9,693,000`) | PASS |
| `CHAOS-REDIS-1` | Resilience | Redis Container | `docker compose stop redis` -> `/readyz` -> `start redis` -> `/readyz` | Degrades to `redis:false, status:"degraded"`, auto-recovers to `"ready"` | PASS |
| `AI-LIVE-1` | Voice AI | `services/ai-agent` | Run `test_agent.py` + live `VoiceAgentSession` turn w/ loud PCM & transcript POST | `barge_in=True`, `stt=42ms, ttft=95ms, tts=65ms`, 2 transcripts persisted in DB | PASS |
| `CLI-1..3` | CLI | `./target/debug/calvik` | Run `--help`, `status`, `doctor` against live stack | All 11 subcommands listed; `doctor` `[PASS]` across Docker/API/NATS | PASS |
| `INST-LINUX-1` | Installer | `install/install.sh` | Clean temp `CALVIK_HOME=/tmp/calvik-clean-test`: `--check-only` & `--no-start` | Detects `linux/amd64`, generates `.env` secrets, builds `6.6MB` release `calvik` binary | PASS |
| `EXT-CARRIERS` | External | Telnyx / Twilio / Meta WA | Live external SMS/WhatsApp dispatch without vendor keys | Sandbox adapter verified; live carrier HTTP requests unverified without keys | BLOCKED |
| `EXT-SPEECH-LLM` | External | Deepgram / OpenAI / ElevenLabs | Live streaming audio/LLM without paid vendor API keys | Deterministic simulated adapter verified; external endpoints unverified | BLOCKED |
| `INST-WIN-MAC` | OS Install | `install/install.ps1` & macOS | Native PowerShell & macOS execution | Linux host only (`windows`/`darwin` hosts unavailable) | BLOCKED |
