# Calvik Production Operations & Telecom Compliance Checklist

## 1. Environment & Secret Isolation
- Set `CALVIK_ENV=production` on both `calvik-api` and `calvik-worker`.
- Ensure `CALVIK_ENABLE_MOCK_PROVIDERS=false` (hard-enforced in `calvik-adapters::MockProviderRegistry` and startup config).
- Ensure `CALVIK_ALLOW_PRIVATE_WEBHOOKS=false` to block SSRF to RFC-1918, loopback, and cloud IMDS (`169.254.169.254`) endpoints.
- Store `CALVIK_KEKS`, `CALVIK_JWT_SECRET`, `CALVIK_TWILIO_AUTH_TOKEN`, `CALVIK_TELNYX_PUBLIC_KEY`, `CALVIK_META_APP_SECRET`, and S3 credentials in a secret manager (Vault, AWS Secrets Manager, or encrypted Compose secrets).
- Rotate tenant DEKs regularly via `calvik keys rotate` and preserve prior KEK entries in `CALVIK_KEKS` (e.g., `v2:...,v1:...`) until all envelopes are re-wrapped.

## 2. Database, S3 & Upgrade Strategy
- Enable TLS on PostgreSQL (`?sslmode=require`) and point-in-time recovery (WAL archiving).
- Run `deploy/prod/backup-postgres.sh` on a daily schedule and verify monthly restores into staging via `deploy/prod/restore-postgres.sh`.
- Apply SQLx migrations atomically during rolling deploys before starting new worker replicas.
- Configure S3 bucket lifecycle retention policies on `S3_BUCKET` (e.g., expire temporary recordings after tenant-configured retention window) and restrict bucket IAM access strictly to the Calvik API/Egress service principal.
- Keep graceful shutdown (`stop_grace_period: 30s`) so in-flight HTTP requests and JetStream deliveries drain before SIGKILL.

## 3. Health, Readiness, Metrics & Alerting
- Liveness probe: `GET /healthz` (`200 OK`).
- Readiness probe: `GET /readyz` (validates PostgreSQL query, Redis `PING`, and active NATS `jetstream::new` connection check with timeout; returns `503` on outage).
- Telemetry: Set `OTEL_EXPORTER_OTLP_ENDPOINT` pointing to `deploy/otel/otel-collector-config.yaml` and alert on:
  - `/readyz != 200`
  - NATS consumer lag / DLQ growth (`/v1/webhooks/dlq`)
  - SIP trunk circuit-breaker state `open` (`consecutive_failures >= 3`)
  - Recording S3 upload/delete errors in `audit_logs`

## 4. Mandatory External Telecom & Regulatory Compliance (Required Before Live Traffic)
Calvik software handles carrier APIs, webhook cryptography, E.164 normalization, STOP/START opt-out enforcement, and usage billing, **but commercial operation additionally requires operator-owned carrier accounts and regulatory approvals:**

1. **United States Messaging (A2P 10DLC / Toll-Free / Short Code):**
   - Register brand and campaign use-cases with The Campaign Registry (TCR) via Twilio or Telnyx before sending A2P SMS to US recipients.
   - Honor opt-out keywords (`STOP`, `UNSUBSCRIBE`, `CANCEL`, `END`, `QUIT`) and opt-in (`START`) — enforced locally by Calvik opt-out lists and mirrored at carrier level.
2. **India Messaging (TRAI DLT):**
   - Register Entity ID, Header (Sender ID), and pre-approved Content Templates on an approved DLT portal before dispatching domestic India SMS.
3. **Meta WhatsApp Business Platform:**
   - Complete Meta Business Verification and submit Utility/Marketing/Authentication templates for Meta approval (`CALVIK_META_APP_SECRET` + `CALVIK_META_VERIFY_TOKEN` configured for webhook verification).
   - Respect 24-hour customer service windows for free-form session messages and approved templates outside session windows.
4. **Voice Calling & Caller ID Trust (STIR/SHAKEN, TCPA, Emergency E911):**
   - Obtain A/B attestation certificates or signed SIP Identity headers via your SIP trunk carrier (`Twilio` / `Telnyx`).
   - Provision E911 emergency calling addresses for DID numbers supporting outbound PSTN emergency dialing, or explicitly restrict outbound trunks if non-emergency only.
   - Comply with TCPA / GDPR / Do-Not-Call calling-hour and recording consent announcements (`This call may be recorded...`).
