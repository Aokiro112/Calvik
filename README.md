# Calvik

Open-source, self-hostable AI communications & mini-CPaaS orchestration layer (**Rust + Axum + PostgreSQL RLS + NATS JetStream + LiveKit SIP + Python Agents + Next.js**).

Read [ARCHITECTURE.md](./ARCHITECTURE.md) for the full system design, database schema, duplicate-proof ledger invariants, envelope encryption key rotation, SIP crankback failover, and [QA_REPORT.md](./QA_REPORT.md) for verified checks.

## One-Command Installer

- **Linux / macOS (works right now directly from GitHub):**
  ```sh
  curl -fsSL https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.sh | bash
  ```
  When hosted on your custom domain (e.g. Cloudflare Pages / Vercel / Caddy), the short extensionless endpoints also serve directly:
  ```sh
  curl -fsSL https://calvik.dev/install | bash
  # or versioned: curl -fsSL https://calvik.dev/v1/install | bash
  ```
- **Windows (PowerShell):**
  ```powershell
  irm https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.ps1 | iex
  ```

## Local Development Quickstart

```bash
cp .env.example .env
docker compose up -d postgres redis nats minio livekit

# Rust API & Worker
cargo run --bin calvik-api
cargo run --bin calvik-worker

# Landing Website & Developer Console
npm install && npm run build && python3 -m http.server 3001 --bind 127.0.0.1 --directory out
cd apps/console && npm install && npm run dev
```

## CLI Commands

```bash
cargo run -p calvik-cli -- --help
# init | up | down | status | logs | doctor | webhook listen | dlq replay | keys rotate | update | uninstall
```
