"use client";

import Link from "next/link";
import { useState } from "react";

const PLATFORM_TABS = {
  linux: {
    label: "Linux / macOS",
    ext: "SH",
    installCmd:
      "curl -fsSL https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.sh | bash",
    domainCmd: "curl -fsSL https://calvik.dev/install | bash",
    runFull: "calvik up --full",
    verifyCmd: "calvik doctor && calvik status",
    reloadShell: "source ~/.bashrc   # or restart terminal",
  },
  windows: {
    label: "Windows PowerShell",
    ext: "PS1",
    installCmd:
      "irm https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.ps1 | iex",
    domainCmd: "irm https://calvik.dev/install.ps1 | iex",
    runFull: "calvik up --full",
    verifyCmd: "calvik doctor; calvik status",
    reloadShell: "# Open a new PowerShell window to load PATH",
  },
} as const;

const CLI_REFERENCE = [
  {
    cmd: "calvik init [--dir .] [--force]",
    desc: "Generate cryptographic KEK, JWT, Postgres, and LiveKit secrets in .env.",
  },
  {
    cmd: "calvik up",
    desc: "Start core infra containers (PostgreSQL, Redis, NATS JetStream, S3, LiveKit).",
  },
  {
    cmd: "calvik up --full [--with-observability]",
    desc: "Build and run the full stack: calvik-api (:8080), worker, Python AI agent, and Console (:3002).",
  },
  {
    cmd: "calvik doctor",
    desc: "Verify Docker Engine, Compose v2, API /readyz, PostgreSQL RLS, and NATS health.",
  },
  {
    cmd: "calvik status | calvik logs [service]",
    desc: "Inspect container health and stream real-time logs for any Calvik service.",
  },
  {
    cmd: "calvik webhook listen [--port 9099]",
    desc: "Start a local HTTP receiver to inspect HMAC-signed webhook payloads live.",
  },
  {
    cmd: "calvik dlq replay --key <API_KEY>",
    desc: "Replay dead-lettered webhook deliveries for a tenant.",
  },
  {
    cmd: "calvik keys rotate --scope dek|kek --key <API_KEY>",
    desc: "Trigger zero-downtime envelope encryption key rotation.",
  },
  {
    cmd: "calvik down | calvik uninstall [--purge]",
    desc: "Stop containers cleanly while keeping ./.calvik-data intact (unless --purge).",
  },
] as const;

const PORTS = [
  { service: "calvik-api (REST + WS)", port: "127.0.0.1:8080", role: "Core gateway, auth, messaging, voice, webhooks, ledger" },
  { service: "Developer Console", port: "127.0.0.1:3002", role: "22-screen Next.js tenant dashboard & API playground" },
  { service: "PostgreSQL 16 (RLS)", port: "127.0.0.1:55432", role: "Tenant-isolated state, SQLx outbox, append-only ledger" },
  { service: "Redis 7", port: "127.0.0.1:56379", role: "Rate limits, distributed locks, ephemeral call state" },
  { service: "NATS JetStream", port: "127.0.0.1:54222 / :58222", role: "Durable event queues, retries, DLQ & HTTP monitoring" },
  { service: "SeaweedFS (S3)", port: "127.0.0.1:59000 / :59001", role: "Call recordings and media objects" },
  { service: "LiveKit SIP / RTC", port: "127.0.0.1:57880 / :57881", role: "Real-time telephony media & Python voice AI bridge" },
] as const;

export function DocsGuide() {
  const [os, setOs] = useState<"linux" | "windows">("linux");
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const current = PLATFORM_TABS[os];

  async function copyText(id: string, text: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedId(id);
      setTimeout(() => setCopiedId((prev) => (prev === id ? null : prev)), 1800);
    } catch {
      setCopiedId(null);
    }
  }

  return (
    <div id="docs-guide">
      <section className="section bg-dots" aria-labelledby="docs-h">
        <div className="wrap">
          <div className="section-head measure">
            <p className="t-label">Installation &amp; Runbook</p>
            <h1 id="docs-h">How to install and run Calvik</h1>
            <p className="t-lead">
              Install Calvik with one command on Linux, macOS, or Windows, start
              the full API and Developer Console stack, and run your first
              verified health check.
            </p>
            <div className="btn-row">
              <a className="btn btn--primary" href="#step-install">
                One-command install
              </a>
              <a className="btn btn--secondary" href="#step-run">
                Run full stack
              </a>
              <a className="btn btn--secondary" href="#step-local">
                Local source dev
              </a>
            </div>
          </div>
        </div>
      </section>

      <section className="section ground-surface" id="step-install" aria-labelledby="install-guide-h">
        <div className="wrap">
          <div className="grid">
            <div className="span-5 stack-4">
              <p className="t-label">Step 1 &amp; 2</p>
              <h2 id="install-guide-h">Prerequisites &amp; installation</h2>
              <p className="t-lead">
                The installer checks your OS/architecture and Docker setup,
                generates cryptographic secrets in <code>~/.calvik/.env</code>,
                downloads Calvik, and installs the <code>calvik</code> CLI into
                your <code>PATH</code>.
              </p>
              <div className="btn-row" role="tablist" aria-label="Operating system">
                <button
                  type="button"
                  role="tab"
                  aria-selected={os === "linux"}
                  className={os === "linux" ? "btn btn--primary" : "btn btn--secondary"}
                  onClick={() => setOs("linux")}
                >
                  Linux / macOS
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={os === "windows"}
                  className={os === "windows" ? "btn btn--primary" : "btn btn--secondary"}
                  onClick={() => setOs("windows")}
                >
                  Windows PowerShell
                </button>
              </div>
              <ul className="rows">
                <li>
                  <span className="rows__name">Supported OS</span>
                  <span className="rows__value">Linux (x64/arm64), macOS, Windows 64-bit</span>
                </li>
                <li>
                  <span className="rows__name">Required runtime</span>
                  <span className="rows__value">Docker Engine &amp; Docker Compose v2</span>
                </li>
                <li>
                  <span className="rows__name">Install home</span>
                  <span className="rows__value">~/.calvik (override with CALVIK_HOME)</span>
                </li>
                <li>
                  <span className="rows__name">Installer flags</span>
                  <span className="rows__value">--check-only · --no-start · --dir &lt;path&gt;</span>
                </li>
              </ul>
            </div>

            <div className="span-6 start-7 stack-4">
              <div className="ui ui-panel ui-code" data-ui="code" data-ui-still="">
                <div className="ui-code__tabs">
                  <span className="ui-code__tab is-on">
                    <i className="ui-code__lang">{current.ext}</i>
                    {current.label} — Install now
                  </span>
                  <span className="ui-spacer" />
                  <button
                    type="button"
                    className="ui-chip ui-chip--plain ui-code__chip"
                    onClick={() => copyText("install-cmd", current.installCmd)}
                  >
                    {copiedId === "install-cmd" ? "Copied" : "Copy command"}
                  </button>
                </div>
                <pre className="ui-code__pre">
                  <code>
                    <span className="ui-code__ln is-mark" data-n="1">
                      {current.installCmd}
                    </span>
                    <span className="ui-code__ln" data-n="2">
                      # Custom domain shortcut (when DNS is pointed):
                    </span>
                    <span className="ui-code__ln" data-n="3">
                      {current.domainCmd}
                    </span>
                  </code>
                </pre>
              </div>

              <div className="card">
                <h3>What happens automatically during install</h3>
                <p>
                  By default, the installer boots the 5 infrastructure containers
                  first (PostgreSQL, Redis, NATS JetStream, SeaweedFS S3, and
                  LiveKit) so setup completes quickly. Next, run{" "}
                  <code>calvik up --full</code> to start the Rust API, background
                  workers, AI voice agent, and Developer Console.
                </p>
              </div>
            </div>
          </div>
        </div>
      </section>

      <section className="section" id="step-run" aria-labelledby="run-guide-h">
        <div className="wrap">
          <div className="grid">
            <div className="span-5 stack-4">
              <p className="t-label">Step 3</p>
              <h2 id="run-guide-h">Start the program &amp; open Console</h2>
              <p className="t-lead">
                Once the installer finishes, reload your shell and start the
                full application profile from any directory.
              </p>
              <ul className="rows">
                <li>
                  <span className="rows__name">Developer Console</span>
                  <span className="rows__value">http://127.0.0.1:3002</span>
                </li>
                <li>
                  <span className="rows__name">REST &amp; WS API</span>
                  <span className="rows__value">http://127.0.0.1:8080</span>
                </li>
                <li>
                  <span className="rows__name">Health probe</span>
                  <span className="rows__value">GET http://127.0.0.1:8080/readyz</span>
                </li>
              </ul>
              <p className="t-small muted">
                Need observability? Pass <code>calvik up --full --with-observability</code>{" "}
                to also start the OpenTelemetry collector on ports 54317 / 54318.
              </p>
            </div>

            <div className="span-6 start-7 stack-4">
              <div className="ui ui-panel ui-code" data-ui="code" data-ui-still="">
                <div className="ui-code__tabs">
                  <span className="ui-code__tab is-on">
                    <i className="ui-code__lang">{current.ext}</i>
                    Boot full Calvik stack
                  </span>
                  <span className="ui-spacer" />
                  <button
                    type="button"
                    className="ui-chip ui-chip--plain ui-code__chip"
                    onClick={() =>
                      copyText("run-full", `${current.runFull}\n${current.verifyCmd}`)
                    }
                  >
                    {copiedId === "run-full" ? "Copied" : "Copy commands"}
                  </button>
                </div>
                <pre className="ui-code__pre">
                  <code>
                    <span className="ui-code__ln" data-n="1">
                      {current.reloadShell}
                    </span>
                    <span className="ui-code__ln is-mark" data-n="2">
                      {current.runFull}
                    </span>
                    <span className="ui-code__ln is-mark" data-n="3">
                      {current.verifyCmd}
                    </span>
                  </code>
                </pre>
              </div>

              <div className="ui ui-panel ui-term" data-ui="terminal-run" data-ui-still="">
                <div className="ui-term__head">
                  <span className="ui-dots" aria-hidden="true">
                    <i />
                    <i />
                    <i />
                  </span>
                  <span className="ui-term__title">calvik doctor</span>
                  <span className="ui-spacer" />
                  <span className="ui-chip ui-chip--plain ui-term__branch">
                    Ready
                  </span>
                </div>
                <div className="ui-term__screen">
                  <div className="ui-term__track">
                    <div className="ui-term__ln ui-term__cmd">
                      <span className="ui-term__cwd">~</span>
                      <span className="ui-term__sig">$</span>
                      <span className="ui-term__typed">calvik doctor</span>
                    </div>
                    <div className="ui-term__ln ui-term__log">
                      <svg className="ui-term__tick" viewBox="0 0 16 16" aria-hidden="true">
                        <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                      </svg>
                      <span className="ui-term__path">[PASS] Docker daemon &amp; Compose</span>
                      <span className="ui-term__t">OK</span>
                    </div>
                    <div className="ui-term__ln ui-term__log">
                      <svg className="ui-term__tick" viewBox="0 0 16 16" aria-hidden="true">
                        <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                      </svg>
                      <span className="ui-term__path">[PASS] calvik-api /readyz</span>
                      <span className="ui-term__t">:8080</span>
                    </div>
                    <div className="ui-term__ln ui-term__log">
                      <svg className="ui-term__tick" viewBox="0 0 16 16" aria-hidden="true">
                        <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                      </svg>
                      <span className="ui-term__path">[PASS] NATS JetStream</span>
                      <span className="ui-term__t">:58222</span>
                    </div>
                    <div className="ui-term__ln ui-term__done">
                      <span className="ui-term__ok">
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                          <path d="m4.5 8.3 2.4 2.4 4.6-5" />
                        </svg>
                      </span>
                      <b>Console ready</b>
                      <span className="ui-term__dim">http://127.0.0.1:3002</span>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>

      <section className="section ground-surface" id="step-local" aria-labelledby="local-dev-h">
        <div className="wrap">
          <div className="grid">
            <div className="span-5 stack-4">
              <p className="t-label">Step 4</p>
              <h2 id="local-dev-h">Run from source (contributors)</h2>
              <p className="t-lead">
                Prefer running Rust binaries and Next.js directly on your host
                machine while Docker runs only Postgres, Redis, NATS, S3, and
                LiveKit? Use the source quickstart.
              </p>
              <p className="t-small">
                Requirements: <code>rustup</code> / Cargo 1.80+, Node.js 20+, and
                Python 3.11+ (optional, for Voice AI worker).
              </p>
            </div>

            <div className="span-6 start-7 stack-4">
              <div className="ui ui-panel ui-code" data-ui="code" data-ui-still="">
                <div className="ui-code__tabs">
                  <span className="ui-code__tab is-on">
                    <i className="ui-code__lang">SH</i>
                    Source development workflow
                  </span>
                  <span className="ui-spacer" />
                  <button
                    type="button"
                    className="ui-chip ui-chip--plain ui-code__chip"
                    onClick={() =>
                      copyText(
                        "src-dev",
                        "git clone https://github.com/Aokiro112/Calvik.git && cd Calvik\ncp .env.example .env\ndocker compose up -d postgres redis nats minio livekit\ncargo run --bin calvik-api\ncargo run --bin calvik-worker\ncd apps/console && npm install && npm run dev"
                      )
                    }
                  >
                    {copiedId === "src-dev" ? "Copied" : "Copy workflow"}
                  </button>
                </div>
                <pre className="ui-code__pre">
                  <code>
                    <span className="ui-code__ln" data-n="1">
                      git clone https://github.com/Aokiro112/Calvik.git &amp;&amp; cd Calvik
                    </span>
                    <span className="ui-code__ln" data-n="2">
                      cargo run -p calvik-cli -- init --force
                    </span>
                    <span className="ui-code__ln" data-n="3">
                      docker compose up -d postgres redis nats minio livekit
                    </span>
                    <span className="ui-code__ln is-mark" data-n="4">
                      cargo run --bin calvik-api   # :8080 REST/WS API + SQLx migrations
                    </span>
                    <span className="ui-code__ln" data-n="5">
                      cargo run --bin calvik-worker # Outbox, webhooks, DLQ, billing, SIP reconciler
                    </span>
                    <span className="ui-code__ln" data-n="6">
                      cd apps/console &amp;&amp; npm install &amp;&amp; npm run dev -- -p 3002
                    </span>
                  </code>
                </pre>
              </div>
            </div>
          </div>
        </div>
      </section>

      <section className="section" id="cli-reference" aria-labelledby="cli-ref-h">
        <div className="wrap">
          <div className="grid">
            <div className="span-5 stack-4">
              <p className="t-label">Step 5</p>
              <h2 id="cli-ref-h">CLI commands &amp; service ports</h2>
              <p className="t-lead">
                Every management command works directly from the{" "}
                <code>calvik</code> CLI once installed.
              </p>
              <ul className="rows">
                {PORTS.map((item) => (
                  <li key={item.service}>
                    <span className="rows__name">{item.service}</span>
                    <span className="rows__value">{item.port}</span>
                  </li>
                ))}
              </ul>
              <p className="t-small">
                <Link className="link" href="/">
                  Back to overview
                </Link>
              </p>
            </div>

            <div className="faq span-6 start-7">
              {CLI_REFERENCE.map((item) => (
                <div className="faq__item" key={item.cmd}>
                  <h3>
                    <code>{item.cmd}</code>
                  </h3>
                  <p>{item.desc}</p>
                </div>
              ))}
            </div>
          </div>
        </div>
      </section>
    </div>
  );
}
