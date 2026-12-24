# Calvik

Open-source, self-hostable AI communications & mini-CPaaS platform inspired by Twilio (**Rust + Axum + PostgreSQL FORCE RLS + Redis + NATS JetStream + LiveKit SIP + Python Agents + Next.js**).

- **Architecture & Invariants:** [ARCHITECTURE.md](./ARCHITECTURE.md)
- **QA & Verification Ledger:** [QA_REPORT.md](./QA_REPORT.md)
- **Interactive Web Guide:** `/docs` on the hosted website

---

## 1. Prerequisites

| Requirement | Linux / macOS | Windows |
| --- | --- | --- |
| OS / Arch | Linux (`x86_64` / `arm64`), macOS | 64-bit Windows (`amd64`) |
| Container Runtime | Docker Engine + Docker Compose v2 | Docker Desktop (WSL2 backend) |
| Tools (Installer) | `curl`, `tar`, `bash` | PowerShell 5.1 / 7+ |
| Local Source Dev *(optional)* | Rust `1.80+`, Node.js `20+`, Python `3.11+` | Rust `1.80+`, Node.js `20+`, Python `3.11+` |

---

## 2. One-Command Installation

### Linux / macOS
```bash
curl -fsSL https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.sh | bash
```

When hosted on your custom domain (or Cloudflare Workers URL):
```bash
curl -fsSL https://calvik.dev/install | bash
# versioned path:
curl -fsSL https://calvik.dev/v1/install | bash
```

**Installer flags:**
```bash
curl -fsSL https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.sh | bash -s -- --check-only
# Available options: --version <tag> | --dir <path> | --no-modify-path | --no-start | --check-only
```

### Windows (PowerShell)
```powershell
irm https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.ps1 | iex
```

**What the installer does automatically:**
1. Verifies OS, CPU architecture, and running Docker + Docker Compose v2.
2. Creates `~/.calvik` (override with `CALVIK_HOME`) and generates fresh cryptographic secrets in `~/.calvik/.env` (`CALVIK_KEKS`, `CALVIK_JWT_SECRET`, Postgres password, LiveKit secret).
3. Downloads the repository runtime into `~/.calvik/`.
4. Installs the `calvik` CLI binary to `~/.calvik/bin/calvik` (prebuilt SHA-256 verified release binary if tagged, local `cargo build --release -p calvik-cli`, or Docker CLI wrapper fallback) and adds it to `PATH`.
5. Boots the core infrastructure containers (`postgres`, `redis`, `nats`, `minio`, `livekit`).

---

## 3. How to Run the Full Program

After installation, reload your shell (`source ~/.bashrc` / open a new terminal) and start the complete Calvik stack (API + Background Worker + AI Voice Agent + Developer Console):

```bash
# 1. Start the full application stack (builds & boots API, Worker, AI Agent, Console)
calvik up --full

# Optional: include OpenTelemetry collector (:54317 / :54318)
calvik up --full --with-observability

# 2. Verify all services and API readiness
calvik doctor
calvik status
```

Once healthy:
- **Developer Console:** `http://127.0.0.1:3002`
- **Core REST & WebSocket API:** `http://127.0.0.1:8080`
- **API Readiness Probe:** `GET http://127.0.0.1:8080/readyz`

---

## 4. Run from Source (Local Development)

If you want to hack on the Rust API, workers, or frontend directly without building application Docker images:

```bash
git clone https://github.com/Aokiro112/Calvik.git
cd Calvik

# Generate fresh cryptographic secrets in .env (or copy .env.example -> .env)
cargo run -p calvik-cli -- init --force

# Boot infrastructure dependencies in Docker
docker compose up -d postgres redis nats minio livekit

# Terminal 1 — Rust REST/WS API gateway (:8080, runs SQLx migrations automatically)
cargo run --bin calvik-api

# Terminal 2 — Rust background worker (outbox, webhooks, DLQ, billing rollup, SIP reconciler)
cargo run --bin calvik-worker

# Terminal 3 — Developer Console (:3002)
cd apps/console && npm install && npm run dev -- -p 3002

# Terminal 4 (optional) — Public Landing & Docs site (:3000)
npm install && npm run dev
```

*(Optional Voice AI runtime in `services/ai-agent`: configure Python 3.11+ venv with `pip install -r services/ai-agent/requirements.txt` and run `python services/ai-agent/main.py`.)*

---

## 5. CLI Reference (`calvik`)

`calvik` automatically detects `./docker-compose.yml` in the current directory or falls back to `$CALVIK_HOME` (`~/.calvik`).

| Command | Purpose |
| --- | --- |
| `calvik init [--dir .] [--force]` | Generate fresh KEK, JWT, Postgres, and LiveKit secrets in `.env` |
| `calvik up` | Start core infra containers (`postgres`, `redis`, `nats`, `minio`, `livekit`) |
| `calvik up --full [--with-observability]` | Start full stack (`calvik-api`, `calvik-worker`, `calvik-ai`, `calvik-console`) |
| `calvik status` | Show container status and probe `GET /readyz` |
| `calvik logs [service]` | Tail container logs (`--tail 100 -f`) |
| `calvik doctor` | Check Docker daemon, Compose v2, `calvik-api /readyz`, and NATS `:58222` |
| `calvik webhook listen [--port 9099]` | Start local webhook inspector printing `x-calvik-signature` & body |
| `calvik dlq replay --key <API_KEY>` | Trigger `POST /v1/webhooks/dlq/replay-all` |
| `calvik keys rotate --scope dek\|kek --key <API_KEY>` | Trigger zero-downtime key rotation (`dek` or `kek`) |
| `calvik down [--purge-volumes]` | Stop containers cleanly |
| `calvik update` | Pull updated Docker images |
| `calvik uninstall [--purge]` | Stop stack cleanly while preserving `./.calvik-data` unless purged |

---

## 6. Service Ports

| Service | Default Local Address | Role |
| --- | --- | --- |
| `calvik-api` | `http://127.0.0.1:8080` | Auth, Messaging, Voice, Webhooks, Ledger, Key Vault |
| `calvik-console` | `http://127.0.0.1:3002` | 22-screen Next.js Developer Console & API Playground |
| `postgres` | `127.0.0.1:55432` | PostgreSQL 16 with `FORCE ROW LEVEL SECURITY` |
| `redis` | `127.0.0.1:56379` | Rate limits, locks, active call state |
| `nats` | `127.0.0.1:54222` (`:58222` HTTP) | JetStream queues, retries, DLQ |
| `minio` (SeaweedFS) | `127.0.0.1:59000` (`:59001` UI) | S3-compatible call recordings |
| `livekit` | `127.0.0.1:57880` / `:57881` | LiveKit SIP & WebRTC room bridge |
| `otel-collector` *(optional)* | `127.0.0.1:54317` / `:54318` | OpenTelemetry traces (`--with-observability`) |

---

## 7. Quick API Smoke Test

```bash
# 1. Check API readiness
curl -fsS http://127.0.0.1:8080/readyz

# 2. Send a message (after creating an org/project/key in Console at :3002)
curl -X POST http://127.0.0.1:8080/v1/messages \
  -H "Content-Type: application/json" \
  -H "X-Calvik-Key: YOUR_API_KEY" \
  -H "Idempotency-Key: msg-001" \
  -d '{"channel":"sms","to":"+14155550199","body":"Hello from Calvik"}'
```

---

## License

Licensed under **Apache-2.0** ([LICENSE](./LICENSE)).
