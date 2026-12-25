# Calvik: Open-Source AI Communications & Mini-CPaaS System Architecture

> **Positioning:** An open-source, self-hostable developer communications & Voice AI orchestration layer (**Rust + Axum + LiveKit SIP + NATS JetStream + PostgreSQL + Python Agents + Next.js**) built on top of licensed telecom carriers and speech/LLM APIs.
>
> **Origin:** Designed directly from the teardown insights in the Twilio Product Teardown Report (Section 10: *Practical V1: A focused mini-CPaaS for AI products*), avoiding the impossible trap of rebuilding the PSTN while owning every high-value software primitive: API gateway, provider abstraction, idempotent transactional outbox, HMAC-signed webhook engine, real-time WebSocket Voice AI bridge, auditable usage ledger, and developer console.

---

## 1. Product Philosophy & Hosting Flow

Calvik operates as **one open-source project** with two clean deployment surfaces:

1. **Public Project Website (`calvik.dev` / Static Next.js Export `out/`)**
   - **Landing Hero** (`/`): Value proposition (*"Every Conversation. One Powerful API."*), primary CTA, and architecture link.
   - **Product Walkthrough Sections**: Interactive Console preview (`#console`), 4 Core Orchestration Layers (`#features`), LiveKit SIP & AI Voice Bridge (`#voice-ai`), 6-Layer Tech Stack (`#stack`), Pricing & Deployment (`#pricing`), API Access & Quickstart (`#access`), and Licensing/Carrier FAQ (`#faq`).
   - **One-Command Open-Source Installer (`#install`)**: Tabbed copy-paste command for **Linux/macOS (`curl | sh`)** and **Windows PowerShell (`irm | iex`)**, plus Docker Compose & CLI quick verification commands.
2. **Self-Hosted Runtime Stack (Localhost Dev & Linux VPS Production)**
   - Everything (`calvik-api`, `calvik-worker`, `calvik-console`, `calvik-ai`, `postgres`, `redis`, `nats`, `livekit`, `livekit-sip`, `minio/s3`) boots from a single installer command via the `calvik` CLI + Docker Compose.

---

## 2. Complete Feature Inventory (What Calvik Builds)

### A. Control Plane, Multi-Tenant Isolation & Key Rotation (`calvik-api`)
- **Tenants & Subaccounts (Strict 3-Layer Isolation):** Isolated workspaces (`tenants`) enforced at the API auth boundary, PostgreSQL **Row-Level Security (`FORCE ROW LEVEL SECURITY`)**, and S3/LiveKit/NATS namespace scoping.
- **Auth & Scoped API Keys:** Prefix-typed keys (`ck_live_...`, `ck_test_...`), stored as SHA-256 / Argon2id hashes with granular scopes (`messages:write`, `calls:write`, `ledger:read`, `admin`).
- **Sandbox Evaluation Mode:** Bounded test environment (e.g., 100 test messages, 75 evaluation voice minutes, verified destination allowlist) so developers test safely before enabling live carrier billing.
- **Envelope-Encrypted BYOC Vault + Zero-Downtime Key Rotation:** Bring-Your-Own-Carrier & AI keys encrypted per-tenant with a **KEK -> Per-Tenant DEK -> AES-256-GCM Ciphertext (AAD-bound)** hierarchy supporting online KEK re-wrapping and progressive DEK rotation (`calvik keys rotate`).
- **Rate Limits & Spend Caps:** Redis sliding-window rate limits per tenant/key + atomic pre-flight reservation/deduction guard against `tenant_balances`.

### B. Programmable Messaging & Transactional Outbox (`SMS · WhatsApp`)
- **Unified Messaging Endpoint (`POST /v1/messages`):** Single normalized payload across SMS, WhatsApp templates/session messages, and media attachments.
- **Strict Payload-Hashed Idempotency:** Required/optional `Idempotency-Key` enforces `request_hash` verification (`409` on payload mismatch, exact replay on retry, `in_progress` lock against concurrent duplicates).
- **PostgreSQL Transactional Outbox:** Every accepted API write atomically commits the message row + an `outbox_events` row in one ACID transaction, then relays reliably into **NATS JetStream** so no messages are lost even if the broker restarts.
- **Sender Pools & Smart Routing:** Trait-based provider adapter registry with sticky sender mapping, channel fallback, country compliance metadata (e.g., DLT template IDs / Meta template categories), and automatic GSM-7/UCS-2 segment calculation.
- **Opt-Out Compliance:** Automated handling of `STOP` / `UNSUBSCRIBE` / `START` inbound keywords at the gateway before dispatch.

### C. Programmable Voice, SIP Failover & Call Reconciliation (`LiveKit SIP + Python Agents`)
- **Call Control API (`POST /v1/calls`, `POST /v1/calls/{id}/actions`):** Outbound dialing, inbound routing, call transfer, DTMF capture, mute/hold, hangup, and conference bridges.
- **Priority-Weighted SIP Trunk Failover:** Multi-trunk routing pool with Redis health circuit breakers (`closed -> open -> half_open`) and strict pre-answer crankback rules (failover only on `502/503/504/408/480` or SIP setup timeout, never on `486 Busy` or post-answer media).
- **Distributed Call Lifecycle Reconciler:** Monotonic state-machine transitions + heartbeat sweep (`15s` interval) querying LiveKit RoomService & SIP carrier APIs so crashed workers or missed BYE callbacks never leave zombie calls or unbilled sessions.
- **Voice WebSocket Relay (`wss://.../v1/voice/relay`):** Developer-facing Conversation Relay protocol streaming normalized JSON events (`setup`, `transcript.partial`, `transcript.final`, `interruption`, `dtmf`, `tts.delta`, `handoff`) so external bots work purely with text/JSON or custom audio.
- **Native Python Agent Worker (`calvik-ai`):** Built on `livekit-agents` with configurable STT -> LLM -> TTS pipeline, Voice Activity Detection (Silero VAD), barge-in interruption cancellation, function/tool execution against tenant APIs, and structured call summary extraction.
- **Media Recording & Transcripts:** Dual-channel call audio archived to tenant-prefixed S3/MinIO (`tenants/{tenant_id}/calls/...`) with per-turn timestamped transcripts stored in PostgreSQL.

### D. Verify (Managed OTP) & Lookup Primitives
- **Verify Service (`POST /v1/verify/start`, `POST /v1/verify/check`):** OTP generation, expiry tracking in Redis, automatic channel selection (WhatsApp -> SMS -> Voice call fallback), attempt throttling, and pumping-fraud velocity guards.
- **Number Lookup & Hygiene:** E.164 normalization, country/prefix parsing, and pluggable carrier/line-type enrichment with Redis caching.

### E. Production-Safe Inbound & Outbound Webhook Engine
- **Inbound Carrier Dedup:** Carrier callbacks persist `(provider, provider_event_id)` in `inbound_webhook_dedup` inside the same transaction as state updates, guaranteeing idempotent ingestion.
- **Signed Callbacks (`X-Calvik-Signature`) + Dual-Secret Grace Window:** Outbound webhooks include `X-Calvik-Event-Id` (stable across all retries/replays), `X-Calvik-Delivery-Attempt`, and `t=<ts>,v1=<hmac_sha256>` (plus secondary signature during webhook secret rotation).
- **Fenced Claim-Lease Retries, Circuit Breakers & SSRF Guard:** Workers acquire conditional DB leases (`locked_until`) so parallel workers never double-fire; jittered exponential backoff (`2s..6h`), per-endpoint circuit breaker, DNS-level private-IP SSRF blocking, and 1-click DLQ replay.
- **Out-of-Order Event Reconciliation:** Carrier status callbacks reconcile monotonically via a finite state machine (`queued -> dispatching -> sent -> delivered | undelivered | failed`) so delayed carrier webhooks never overwrite terminal states.

### F. Duplicate-Proof Append-Only Billing Ledger
- **At-Most-Once Charging Constraints:** `ledger_entries` enforces `UNIQUE (tenant_id, idempotency_key)` derived canonically from `(resource_type, resource_id, billable_phase, unit_index)` so retried NATS jobs or duplicate carrier callbacks can never double-bill.
- **Atomic Balance Deduction & Holds:** `tenant_balances` updates atomically inside the same ACID transaction (`WHERE available_micros >= $charge`) only when a new ledger row actually inserts; active voice calls reserve pre-auth holds settled once upon terminal call reconciliation.
- **Immutability Trigger, Alerts & Exports:** DB trigger blocks `UPDATE`/`DELETE` on `ledger_entries` (corrections append with `reverses_entry_id UNIQUE`), threshold alerts fire at 75%/90%/100%, and deterministic CSV/JSON invoices export per period.

### G. Developer Console (`calvik-console`) & OpenTelemetry
- **Operator & Tenant UI (Next.js + TypeScript + Tailwind):**
  - **Live Traffic Timeline:** Filterable feed of messages, SIP calls, and webhook attempts with request/response JSON inspection.
  - **Outbox & DLQ Inspector:** Pause, inspect headers/payloads, and replay dead-lettered webhooks or stuck outbox events.
  - **Live SIP Monitor & Transcripts:** Real-time active rooms, turn-by-turn latency (`STT ms`, `LLM TTFT ms`, `TTS ms`), and S3 recording playback.
  - **API Keys, Numbers & Provider Vault:** Manage secrets, verify test numbers, and test webhooks locally.
- **End-to-End Observability:** W3C `traceparent` propagated from HTTP API -> PostgreSQL Outbox -> NATS header -> Python AI Agent -> Webhook callback, exported via **OpenTelemetry (OTLP)**.

### H. Cross-Platform `calvik` CLI & One-Command Installer
- Single compiled Rust binary (`calvik` / `calvik.exe`) distributed via GitHub Releases.
- Subcommands: `calvik init`, `calvik up`, `calvik down`, `calvik status`, `calvik logs`, `calvik doctor`, `calvik webhook listen`, `calvik dlq replay`, `calvik update`, `calvik uninstall`.

---

## 3. High-Level System Architecture

```mermaid
flowchart TD
    UserApp["Customer App / AI Backend"] -->|"HTTPS REST + Idempotency-Key"| Proxy["Reverse Proxy (Caddy / Nginx + TLS)"]
    BrowserUI["Developer Console (Next.js 15)"] -->|"HTTPS + Session / JWT"| Proxy
    Proxy --> ApiGw["calvik-api (Rust · Axum · Tokio)"]
    Proxy --> VoiceWs["calvik-voice-ws (WebSocket Relay)"]
    Proxy --> ConsoleSrv["calvik-console (Next.js)"]

    ApiGw -->|"ACID Write + Outbox (SQLx)"| PG[("PostgreSQL 16")]
    ApiGw -->|"Rate Limits / OTP / Cache"| Redis[("Redis 7")]
    ApiGw -->|"OTLP Spans"| OTel["OpenTelemetry Collector"]

    OutboxRelay["calvik-outbox-relay (Rust Worker)"] -->|"SKIP LOCKED Poll / LISTEN"| PG
    OutboxRelay -->|"Publish Durable Events"| NATS[("NATS JetStream")]

    NATS -->|"calvik.msg.dispatch"| MsgWorker["calvik-msg-worker (Trait Adapters)"]
    NATS -->|"calvik.webhook.deliver"| WhWorker["calvik-webhook-worker (HMAC-SHA256 + DLQ)"]
    NATS -->|"calvik.usage.meter"| LedgerWorker["calvik-ledger-worker (Append-Only Ledger)"]

    MsgWorker -->|"SMS / WhatsApp APIs"| Telecom["External Telecom & WhatsApp Providers"]
    Telecom -->|"Delivery Callbacks (HTTPS)"| ApiGw
    WhWorker -->|"Signed Webhook POST"| UserApp

    PSTN["PSTN / SIP Trunk Providers"] <-->|"SIP + RTP"| LKSip["LiveKit SIP Bridge"]
    LKSip <-->|"WebRTC Audio Tracks"| LKServer["LiveKit Media Server"]
    LKServer <-->|"Agent Room Session"| PyAgent["calvik-ai-agent (Python · LiveKit Agents)"]
    PyAgent <-->|"Events / Handoff / State"| VoiceWs
    PyAgent <-->|"Audio Streams & Text"| SpeechLLM["External STT / LLM / TTS APIs"]
    LKServer -->|"Egress Recordings"| S3[("S3 / MinIO Object Storage")]
    LedgerWorker -->|"Immutable Ledger Rows"| PG
```

### Key Sequence Flows

#### Flow 1: Guaranteed Outbound Message + Webhook Lifecycle
```mermaid
sequenceDiagram
    participant App as Customer App
    participant API as calvik-api (Axum)
    participant DB as PostgreSQL (Outbox)
    participant NATS as NATS JetStream
    participant Worker as Msg/Webhook Workers
    participant Carrier as SMS/WA Provider

    App->>API: POST /v1/messages (Idempotency-Key)
    API->>DB: BEGIN -> INSERT message (queued) + INSERT outbox_events -> COMMIT
    API-->>App: 202 Accepted { id, status: "queued" }
    loop Outbox Relay
        DB-->>NATS: Publish calvik.msg.dispatch (with traceparent)
    end
    NATS->>Worker: Deliver job
    Worker->>Carrier: Send via Provider Adapter Trait
    Carrier-->>Worker: 200 OK { provider_sid }
    Worker->>DB: UPDATE message -> sent + INSERT outbox (webhook + usage)
    Carrier->>API: POST /webhooks/inbound/{provider} (delivered)
    API->>DB: Reconcile state -> delivered + Enqueue webhook + ledger unit
    NATS->>Worker: Dispatch webhook to Customer App
    Worker->>App: POST callback + X-Calvik-Signature (HMAC-SHA256)
```

#### Flow 2: Inbound AI Voice Call via LiveKit SIP
```mermaid
sequenceDiagram
    participant Caller as Caller (PSTN)
    participant SIP as LiveKit SIP
    participant LK as LiveKit Room
    participant Agent as Python Agent Worker
    participant API as calvik-api
    participant S3 as S3 / MinIO

    Caller->>SIP: SIP INVITE (+number)
    SIP->>API: Internal webhook resolve tenant & agent config
    API-->>SIP: Return room name + tenant dispatch rules
    SIP->>LK: Join SIP participant to room
    LK->>Agent: Dispatch Python LiveKit Agent
    loop Real-Time Turn Loop
        Caller->>LK: Speech audio
        Agent->>Agent: Silero VAD + STT -> LLM -> TTS (barge-in safe)
        Agent->>LK: Synthesized audio reply
        Agent->>API: Stream transcript/turn telemetry over internal WS/NATS
    end
    LK->>S3: Upload call recording (.ogg/.mp4)
    Agent->>API: Call ended -> trigger calvik.usage.meter & HMAC webhook
```

---

## 4. Open-Source Repository Layout (Monorepo)

Every module in the entire program maps cleanly to a deterministic workspace tree:

```text
calvik/
├── ARCHITECTURE.md                  # System design, schemas, flows & roadmap
├── LICENSE                          # Apache-2.0 / MIT dual or permissive OSS license
├── README.md                        # Quickstart, one-line install commands, architecture overview
├── Cargo.toml                       # Rust workspace manifest
├── docker-compose.yml               # Production & local full-stack container topology
├── docker-compose.dev.yml           # Hot-reload infra (Postgres, Redis, NATS, LiveKit, MinIO)
├── .env.example                     # Annotated configuration template
│
├── install/                         # Cross-platform one-command installers (hosted on calvik.dev)
│   ├── install.sh                   # Linux & macOS one-line installer (curl -fsSL ... | sh)
│   └── install.ps1                  # Windows PowerShell installer (irm ... | iex)
│
├── apps/
│   ├── site/                        # Public landing & docs site (current Next.js static export)
│   │   ├── public/                  # Static design system kit, icons, share card
│   │   └── src/
│   │       ├── app/                 # page.tsx, privacy/, terms/, layout.tsx
│   │       └── components/          # Hero, Console, Features, VoiceAI, Stack, Install, Pricing, Access, FAQ
│   └── console/                     # Self-hosted Operator & Developer Dashboard (Next.js + TS + Tailwind)
│       └── src/
│           ├── app/                 # /overview, /messages, /calls, /webhooks, /ledger, /keys, /providers
│           └── lib/                 # Typed REST + WebSocket SDK client
│
├── crates/                          # Core Rust backend workspace
│   ├── calvik-core/                 # Domain models, state machines, IDs, errors, crypto (HMAC/AES-GCM)
│   ├── calvik-db/                   # SQLx migrations, connection pools, outbox & ledger repositories
│   ├── calvik-adapters/             # Provider traits: SMS, WhatsApp, SIP Trunk, Lookup (Telnyx/Twilio/Meta/SIP)
│   ├── calvik-api/                  # Axum HTTP REST API + Conversation Relay WebSocket server + auth middleware
│   ├── calvik-worker/               # Outbox poller, NATS consumers (dispatch, webhooks, DLQ, usage metering)
│   └── calvik-cli/                  # Cross-platform `calvik` CLI binary (installer target for Linux/Win/macOS)
│
├── services/
│   └── ai-agent/                    # Python Voice AI runtime (pyproject.toml / uv)
│       ├── agent.py                 # LiveKit Agents entrypoint, VAD, barge-in, tool dispatch
│       ├── relay_client.py          # Connects room turns/transcripts back to calvik-api WebSocket/NATS
│       └── providers/               # Pluggable STT (Deepgram), LLM (OpenAI/Gemini), TTS (Cartesia/11Labs)
│
└── deploy/
    ├── caddy/                       # Automatic HTTPS Caddyfile for custom domains on Linux VPS
    ├── livekit/                     # livekit.yaml & sip.yaml baseline configs
    └── otel/                        # OpenTelemetry collector pipeline config
```

---

## 5. Core Database Schema (PostgreSQL 16 + SQLx)

All tenant-owned tables enforce `tenant_id` (UUIDv7) + **PostgreSQL Row-Level Security (`FORCE ROW LEVEL SECURITY`)**.

| Table | Key Columns & Constraints | Purpose |
|---|---|---|
| `tenants` | `id`, `slug`, `name`, `mode` (`sandbox` \| `live`), `spend_cap_micros`, `active_dek_version`, `status`, `created_at` | Workspace boundary & active DEK pointer |
| `tenant_balances` | `tenant_id` (`PK`), `available_micros`, `reserved_micros`, `version` (`BIGINT`), `updated_at` | Atomic concurrency-safe spend balance & holds |
| `tenant_data_keys` | `id`, `tenant_id`, `dek_version`, `kek_id`, `wrapped_dek`, `nonce`, `state` (`active`\|`decrypt_only`\|`retired`), `UNIQUE(tenant_id, dek_version)` | Per-tenant DEKs wrapped by active KEK |
| `api_keys` | `id`, `tenant_id`, `key_prefix`, `key_hash`, `scopes[]`, `last_used_at`, `revoked_at` | Scoped auth without storing plaintext keys |
| `provider_credentials` | `id`, `tenant_id`, `provider`, `channel`, `dek_version`, `encrypted_blob`, `nonce`, `aad_tag`, `is_active` | AAD-bound encrypted carrier & AI keys |
| `phone_numbers` | `id`, `tenant_id`, `e164_number`, `capabilities[]`, `sip_trunk_pool_id`, `voice_agent_id`, `monthly_cost_micros` | Number inventory & inbound routing target |
| `sip_trunks` | `id`, `tenant_id`, `pool_id`, `provider`, `priority`, `weight`, `sip_uri`, `region`, `max_cps`, `health_state`, `is_active` | Ordered SIP carrier trunks for failover |
| `idempotency_keys` | `tenant_id`, `scope`, `client_key`, `request_hash`, `state` (`in_progress`\|`completed`), `http_status`, `response_json`, `expires_at`, `PRIMARY KEY(tenant_id, scope, client_key)` | API write deduplication & payload mismatch guard |
| `messages` | `id`, `tenant_id`, `idempotency_key`, `channel`, `direction`, `from_addr`, `to_addr`, `body_json`, `segments`, `status`, `provider_sid`, `error_code`, `created_at` | Unified SMS/WhatsApp resource log |
| `outbox_events` | `id`, `tenant_id`, `subject`, `payload_json`, `traceparent`, `status`, `published_at`, `created_at` | Guaranteed ACID-to-NATS delivery bridge |
| `inbound_webhook_dedup` | `provider`, `provider_event_id`, `tenant_id`, `received_at`, `PRIMARY KEY(provider, provider_event_id)` | Idempotent carrier callback ingestion |
| `calls` | `id`, `tenant_id`, `idempotency_key`, `direction`, `from_addr`, `to_addr`, `livekit_room`, `active_trunk_id`, `sip_call_id`, `status`, `last_heartbeat_at`, `answered_at`, `ended_at`, `terminal_source`, `duration_sec`, `recording_s3_key` | Monotonic voice state, heartbeats & reconciler closure |
| `call_leg_attempts` | `id`, `call_id`, `tenant_id`, `attempt_no`, `trunk_id`, `sip_status`, `q850_cause`, `failover_reason`, `setup_latency_ms`, `created_at` | SIP failover & carrier crankback trace |
| `call_transcripts` | `id`, `call_id`, `tenant_id`, `speaker`, `text`, `stt_ms`, `llm_ttft_ms`, `tts_ms`, `seq_no`, `created_at` | Turn-level AI telemetry & transcripts |
| `webhook_endpoints` | `id`, `tenant_id`, `url`, `events[]`, `dek_version`, `secret_enc`, `prev_secret_enc`, `prev_secret_expires_at`, `circuit_state`, `is_active` | Registered callbacks + dual-secret rotation + circuit state |
| `webhook_deliveries` | `id`, `event_id` (`UUIDv7`), `endpoint_id`, `tenant_id`, `event_type`, `payload_json`, `status`, `attempt`, `locked_until`, `lease_owner`, `http_status`, `next_retry_at`, `in_dlq` | Claim-leased retry queue & DLQ store |
| `ledger_entries` | `id`, `tenant_id`, `idempotency_key`, `reverses_entry_id` (`UNIQUE`), `resource_type`, `resource_id`, `unit_type`, `units`, `carrier_cost_micros`, `fee_micros`, `balance_after_micros`, `created_at`, `UNIQUE(tenant_id, idempotency_key)` | Immutable, duplicate-proof append-only billing ledger |
| `ledger_holds` | `id`, `tenant_id`, `resource_type`, `resource_id`, `held_micros`, `state` (`active`\|`settled`\|`released`), `expires_at`, `UNIQUE(tenant_id, resource_type, resource_id)` | Voice pre-auth spend holds settled on call end |
| `verifications` | `id`, `tenant_id`, `target_addr`, `channel`, `code_hash`, `attempts`, `expires_at`, `status` | Verify OTP state & anti-abuse counters |
| `audit_logs` | `id`, `tenant_id`, `actor_type`, `actor_id`, `action`, `diff_json`, `ip_addr`, `created_at` | Immutable security, key rotation & DLQ replay trail |

---

## 6. NATS JetStream Subjects & Retry Policy

| Stream | Subject Pattern | Retention / Consumers | Failure Handling |
|---|---|---|---|
| `CALVIK_DISPATCH` | `calvik.msg.dispatch.{channel}` | WorkQueue, AckWait `30s`, MaxDeliver `5` | Exponential backoff (`2s, 10s, 30s, 120s`), then `messages.status = 'failed'` + webhook emit |
| `CALVIK_WEBHOOKS` | `calvik.webhook.deliver.{tenant_id}` | WorkQueue, AckWait `15s`, MaxDeliver `8` | DB claim lease (`locked_until`) prevents duplicate concurrent POSTs; exhausted -> `in_dlq = true` |
| `CALVIK_VOICE` | `calvik.voice.events.{tenant_id}` | Limits (24h retention) | Streams SIP crankback legs, heartbeats, recordings & reconciled completions |
| `CALVIK_USAGE` | `calvik.usage.meter` | WorkQueue, deduplicated by NATS `Msg-Id` | Backed by DB `UNIQUE(tenant_id, idempotency_key)` so redeliveries never double-charge |

---

## 6A. Production Hardening Blueprint (The 4 Core Guarantees)

### 1. Duplicate-Charging Protection in Billing
1. **Canonical Billing Idempotency Key:** Every metered event generates an invariant key:
   - Messaging: `msg:{message_id}:seg:{segment_index}`
   - Voice: `call:{call_id}:settlement` (never billed twice across LiveKit webhooks, carrier CDRs, or reconciler sweeps)
   - Verify: `verify:{verification_id}:success`
2. **Single-Transaction Claim + Atomic Balance Deduction (PostgreSQL):**
   ```sql
   WITH inserted AS (
     INSERT INTO ledger_entries (
       id, tenant_id, idempotency_key, resource_type, resource_id,
       unit_type, units, carrier_cost_micros, fee_micros, balance_after_micros
     )
     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9,
       (SELECT available_micros - ($8 + $9) FROM tenant_balances WHERE tenant_id = $2 FOR UPDATE)
     )
     ON CONFLICT (tenant_id, idempotency_key) DO NOTHING
     RETURNING id, (carrier_cost_micros + fee_micros) AS total_charge
   )
   UPDATE tenant_balances b
   SET available_micros = b.available_micros - i.total_charge,
       version = b.version + 1,
       updated_at = now()
   FROM inserted i
   WHERE b.tenant_id = $2;
   ```
3. **Immutability & Compensating Adjustments Only:** A PostgreSQL `BEFORE UPDATE OR DELETE` trigger rejects modifications on `ledger_entries`. Refunds/disputes insert a compensating credit entry with `reverses_entry_id UNIQUE`, preventing duplicate credits as well.
4. **Active Voice Holds:** Long calls acquire/renew a `ledger_holds` reservation every 60s and atomically release + settle actual duration at `calls.terminal_source` finality.

### 2. Production-Safe Webhook Retries & Idempotency
1. **Inbound Request & Carrier Deduplication:**
   - API clients supply `Idempotency-Key`: middleware hashes `(method, path, raw_body)`. Matching key + same hash replays saved `(http_status, response_json)`; different hash returns `409 Conflict`; concurrent `in_progress` returns `409` with `Retry-After: 1`.
   - Carrier status webhooks pass provider HMAC verification, then insert `(provider, provider_event_id)` into `inbound_webhook_dedup` inside the state-update transaction; duplicate carrier retries immediately ACK `200 OK` without spawning outbox events.
2. **Lease-Fenced Outbound Retries (`locked_until`):**
   - Workers claim a delivery using `UPDATE webhook_deliveries SET locked_until = now() + interval '30 seconds', lease_owner = $worker WHERE id = $1 AND status IN ('pending','retry_scheduled') AND (locked_until IS NULL OR locked_until < now()) RETURNING *`. If zero rows return, NATS redelivery is silently acked, eliminating parallel duplicate HTTP POSTs.
   - Stable `X-Calvik-Event-Id` persists across all automated retries and manual DLQ replays so customer receivers deduplicate cleanly.
3. **Jittered Backoff, Circuit Breakers & SSRF Defense:**
   - Backoff schedule `[2s, 10s, 30s, 2m, 10m, 30m, 2h, 6h]` + +/-20% jitter; per-endpoint circuit breaker trips after 10 consecutive `5xx`/timeouts (`open` for 5m) so one offline customer URL cannot starve other tenants; HTTP `410 Gone` disables the endpoint.
   - Resolver validates non-private IP before opening TCP connection (blocks `127.0.0.0/8`, `10.0.0.0/8`, `169.254.0.0/16`, `fc00::/7`), disables HTTP redirects, and enforces a 10s end-to-end timeout.

### 3. Strengthened Tenant Isolation & Encryption Key Rotation
1. **PostgreSQL Forced Row-Level Security (RLS):**
   - Every tenant-scoped table enables `ALTER TABLE ... ENABLE ROW LEVEL SECURITY; ALTER TABLE ... FORCE ROW LEVEL SECURITY;` with policy `USING (tenant_id = current_setting('app.current_tenant_id', true)::uuid)`.
   - `calvik-db` repository checkout executes `SELECT set_config('app.current_tenant_id', $1, true)` inside every SQLx transaction (`is_local = true` automatically clears on `COMMIT`/`ROLLBACK`, preventing PgBouncer/SQLx pool bleed).
2. **Namespace & Queue Isolation:**
   - S3 recordings enforce `tenants/{tenant_id}/calls/{yyyy}/{mm}/{call_id}.ogg` with per-tenant IAM/presigned GET scoping.
   - LiveKit rooms embed `calvik_{tenant_id}_{call_id}` and short-lived room-pinned JWTs; Redis keys use `ck:t:{tenant_id}:...` namespaces; NATS dispatch enforces per-tenant max in-flight concurrency caps.
3. **Envelope Encryption Hierarchy (`KEK -> Tenant DEK -> AAD-Bound Secret`):**
   - **Master KEK Keyring (`env` or KMS):** Supports multiple active decryption keys (`CALVIK_KEKS="v1:<b64>,v2:<b64>"`) and one active wrapping key (`CALVIK_ACTIVE_KEK_ID=v2`).
   - **Per-Tenant DEK (`tenant_data_keys`):** Unique 256-bit key per tenant (`dek_version`), encrypted with AES-256-GCM by the active KEK.
   - **AAD Binding:** All secrets (`provider_credentials`, `webhook_endpoints`) seal with `AAD = "{tenant_id}:{table}:{record_id}:v{dek_version}"`, making cross-tenant ciphertext swapping cryptographically impossible.
4. **Zero-Downtime Key Rotation (`calvik keys rotate`):**
   - *KEK rotation (`--scope kek`):* Adds `v2`, re-wraps only `tenant_data_keys.wrapped_dek` online in milliseconds per tenant; `v1` stays readable until verification completes.
   - *DEK rotation (`--scope dek --tenant ...`):* Inserts `dek_version = N+1` (`active`), flips `N` to `decrypt_only`, background worker batch re-encrypts secrets to `N+1` with zero downtime, verifies tag checks, then retires `N`.
   - *Webhook Secret Rotation:* Sets `prev_secret_enc` with a 24h grace TTL and dual-signs outbound requests (`v1=<new>,v1=<prev>`) during cutover.

### 4. SIP Provider Failover & Call Lifecycle Reconciliation
1. **Priority-Weighted SIP Trunk Pool + Crankback State Machine:**
   ```mermaid
   flowchart LR
       Dial["Outbound Call Request"] --> Pick["Pick Highest Priority Healthy Trunk (Redis CB)"]
       Pick --> Attempt["SIP INVITE via LiveKit SIP (T1 Timer: 2.5s)"]
       Attempt -->|"200 OK / 183 Early Media"| Active["Call Connected (Lock Trunk)"]
       Attempt -->|"502 / 503 / 504 / 408 / 480 / Timeout"| LogFail["Record call_leg_attempts + Trip CB Threshold"]
       LogFail -->|"More Trunks?"| Pick
       LogFail -->|"Pool Exhausted"| Failed["State -> failed + Webhook"]
       Attempt -->|"486 Busy / 603 Decline / 404 Invalid"| Terminal["Terminal Callee Reject (NO Failover)"]
   ```
   - Failover **only** executes on pre-answer infrastructure errors (`502/503/504/408/480` or SIP setup timeout), preventing duplicate ringing once media or caller rejection occurs.
   - Healthy trunk selection updates a Redis sliding failure window (`>= 5` infra errors in `30s` opens circuit for `60s`, then probes single calls in `half_open`).
2. **Monotonic Call State Machine & Three-Source Reconciler (`calvik-voice-reconciler`):**
   - Legal transitions: `initiated -> dialing -> ringing -> early_media -> in_progress -> transferring -> terminating -> (completed | busy | no_answer | failed | canceled)`.
   - DB guards enforce monotonic updates (`WHERE id = $1 AND status = ANY($valid_previous)`) so out-of-order LiveKit vs SIP BYE events cannot regress a `completed` call back to `ringing` or `in_progress`.
   - **Zombie & Orphan Sweep (`every 15s`):** Active calls update `last_heartbeat_at` every `10s`. Any active call stale past `45s` or exceeding `max_duration_sec` triggers the reconciler:
     1. Polls **LiveKit `RoomService::ListParticipants`** and **Carrier Call Status REST API**.
     2. If both show no live participants (or carrier confirms hung up), force-closes LiveKit room, marks `terminal_source = 'reconciler_sweep'`, computes final duration from `answered_at..min(ended_at, last_heartbeat_at)`, settles `ledger_holds` once via `call:{id}:settlement`, and dispatches `call.completed`.

---

## 7. Cross-Platform One-Command Installation Architecture (Linux + Windows)

Users must be able to install and boot the entire open-source system with **one command** on both Linux/macOS and Windows.

### How the Installer Works Under the Hood

1. **Bootstrap Script (`install.sh` / `install.ps1`):**
   - **OS & Arch Detection:** Detects `linux/amd64`, `linux/arm64`, `darwin/arm64`, or `windows/amd64`.
   - **Container Runtime Verification:** Checks `docker` + `docker compose version` availability.
     - *Linux:* If Docker is missing on Debian/Ubuntu/RHEL, prompts (or passes `--yes`) to run the official Docker convenience installation and adds the user to the `docker` group.
     - *Windows:* Checks Docker Desktop + WSL2 backend (`wsl --status`). If missing, invokes `winget install -e --id Docker.DockerDesktop` (or gives a single clear elevation prompt) before continuing.
   - **CLI Binary Install:** Downloads the pre-built `calvik` binary (`tar.gz` on Linux/macOS to `~/.local/bin/calvik`, `.zip` on Windows to `%USERPROFILE%\.calvik\bin\calvik.exe` + updates User `PATH`).
   - **Zero-Touch Secrets & Config (`calvik init`):** Creates `~/.calvik/` (`%USERPROFILE%\.calvik\` on Windows), generates cryptographic secrets (`CALVIK_MASTER_KEY`, `JWT_SECRET`, `NATS_AUTH_TOKEN`, `LIVEKIT_API_KEY`, `LIVEKIT_API_SECRET`), pulls `docker-compose.yml` & `livekit.yaml`.
   - **Boot & Health Check (`calvik up`):** Pulls container images, runs SQLx PostgreSQL migrations automatically, waits until `GET http://localhost:8080/healthz` and `http://localhost:3000` return `200 OK`, and prints the initial admin credentials + sample `curl` SMS/Voice command.

### Exact User-Facing One-Line Commands

| Platform | One-Line Install Command | Post-Install Output |
|---|---|---|
| **Linux / macOS (bash / zsh)** | `curl -fsSL https://calvik.dev/install.sh \| sh` | Installs `calvik` CLI, starts stack on `http://localhost:3000` (Console) & `http://localhost:8080` (API) |
| **Windows (PowerShell 5.1 / 7+)** | `irm https://calvik.dev/install.ps1 \| iex` | Installs `calvik.exe`, verifies Docker/WSL2, starts stack on `http://localhost:3000` & `http://localhost:8080` |
| **Direct Docker (Any OS, zero installer script)** | `git clone https://github.com/calvik-dev/calvik.git && cd calvik && cp .env.example .env && docker compose up -d` | Runs full stack directly from source/compose |

### Production VPS Mode (Same CLI)
```bash
# Single Linux VPS deployment with automatic Let's Encrypt HTTPS via Caddy
calvik up --prod --domain api.yourdomain.com --email ops@yourdomain.com
```

---

## 8. Site & Product Hosting Topology

To match your planned launch sequence (**Landing Page -> Product Sections -> Installation Command -> Live Open-Source Platform**):

1. **Tier 1: Marketing Site & Installer Endpoint (`https://calvik.dev`):**
   - Built from `apps/site` (`next.config.ts` with `output: "export"` -> static `out/`).
   - Hosted free/fast on Cloudflare Pages, Vercel, or any Nginx/Caddy server.
   - Section order:
     1. **Hero** (`Every Conversation. One Powerful API.`)
     2. **`#console`**: Live Tenant Gateway preview
     3. **`#features`**: 4 Orchestration Layers (Messaging Outbox, LiveKit Voice Bridge, HMAC Webhooks, Usage Ledger)
     4. **`#voice-ai`**: Real-Time Speech-to-LLM WebSocket Bridge
     5. **`#stack`**: 6-Layer Modular Stack Architecture
     6. **`#install`**: Cross-platform One-Command Install (`Linux` / `Windows` tabs + Docker quickstart)
     7. **`#pricing`**: Cloud Sandbox vs Self-Hosted Linux VPS (Open-Source)
     8. **`#access`**: API Access Request & Send Snippet
     9. **`#faq`**: Carriers, Licensing & Open-Source FAQ
   - Serves `/install.sh` (`text/plain`) and `/install.ps1` (`text/plain`) directly from `public/` so both `curl` and `irm` work immediately once hosted.
2. **Tier 2: Self-Hosted Calvik Engine (`calvik up`):**
   - Runs locally on **Windows/Linux** (`http://localhost:3000` Console, `http://localhost:8080` Rust API, `ws://localhost:7880` LiveKit) or on a customer's **Linux VPS** behind Caddy HTTPS.

---

## 9. Security & Trust Boundaries

1. **Non-Zero-Knowledge Telecom Reality:** Like Twilio, Calvik is an operational communications router: message payloads and voice audio pass through licensed carriers and speech/LLM providers configured by the tenant.
2. **Envelope Encryption & Online Key Rotation:** Tenant credentials (`provider_credentials`) and webhook signing secrets are sealed using KEK-wrapped per-tenant DEKs (AES-256-GCM + tenant/column AAD binding), rotatable online via `calvik keys rotate` without downtime.
3. **Database-Enforced Multi-Tenancy:** PostgreSQL `FORCE ROW LEVEL SECURITY` scoped per-transaction via `SET LOCAL app.current_tenant_id` backs up API auth middleware against cross-tenant data leaks.
4. **Webhook Authenticity & SSRF Defense:** Inbound carrier callbacks verify signatures + persist dedup keys; outbound webhooks dual-sign during secret rotation (`X-Calvik-Signature` HMAC-SHA256 + `X-Calvik-Event-Id`) and block private/loopback IP targets at DNS resolution.
5. **Network Isolation:** PostgreSQL, Redis, and NATS listen strictly on the internal Docker bridge network (`calvik_net`) and are never exposed to the public internet in production.

---

## 10. Phased Implementation Plan

| Phase | Scope | Key Deliverables |
|---|---|---|
| **Phase 0 (Current)** | Landing Site + Installer Spec | Complete & gate-pass `apps/site` landing page, add `#install` Linux/Windows section, add `install/install.sh` & `install/install.ps1` |
| **Phase 1** | Control Plane, RLS, Key Vault & Messaging | `calvik-core` (KEK/DEK AES-GCM), `calvik-db` (RLS + SQLx migrations + `idempotency_keys`), `calvik-api`, transactional outbox -> NATS -> SMS/WhatsApp adapter |
| **Phase 2** | Production-Safe Webhooks, DLQ & Verify | Inbound dedup table, fenced `locked_until` webhook worker, per-endpoint circuit breaker, SSRF guard, dual-secret signing, `POST /v1/verify/*`, Console Replay UI |
| **Phase 3** | SIP Failover & Call Reconciler | Multi-trunk `sip_trunks` priority pool + Redis CB, pre-answer crankback, monotonic `calls` FSM, 15s `calvik-voice-reconciler` sweep, LiveKit SIP + Python `livekit-agents` worker |
| **Phase 4** | Duplicate-Proof Ledger, CLI & OSS Release | `ledger_entries` unique charge-key + `tenant_balances` atomic update + `ledger_holds`, immutability triggers, `calvik keys rotate`, cross-platform `calvik` CLI binaries |
