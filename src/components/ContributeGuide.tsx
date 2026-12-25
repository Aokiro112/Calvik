"use client";

import Link from "next/link";
import { useState } from "react";

const REPO_URL = "https://github.com/Aokiro112/Calvik";

const WORKFLOW_SNIPPETS = {
  clone: `git clone ${REPO_URL}.git\ncd Calvik\ngit checkout -b feat/your-change`,
  verify: `cargo clippy --workspace --all-targets -- -D warnings\ncargo test --workspace\nnpm --prefix apps/console run build\npytest -v services/ai-agent/test_agent.py`,
} as const;

const WORKSPACE_MAP = [
  {
    area: "crates/calvik-core",
    tag: "Rust",
    role: "Crypto (KEK/DEK AES-256-GCM, JWT, HMAC), E.164/GSM-7 telecom & SSRF guards",
  },
  {
    area: "crates/calvik-db",
    tag: "SQL / Rust",
    role: "SQLx PostgreSQL 16 migrations, FORCE RLS tenant scoping, outbox & billing ledger",
  },
  {
    area: "crates/calvik-adapters",
    tag: "Rust",
    role: "Carrier adapter traits (Twilio, Telnyx, Meta WhatsApp, SIP/RTP local simulator)",
  },
  {
    area: "crates/calvik-api",
    tag: "Axum",
    role: "Axum REST API & Conversation Relay WebSocket gateway (:8080)",
  },
  {
    area: "crates/calvik-worker",
    tag: "NATS / Rust",
    role: "Outbox poller, NATS JetStream consumers, webhook DLQ retries & call reconciler",
  },
  {
    area: "crates/calvik-cli",
    tag: "Rust CLI",
    role: "Cross-platform calvik CLI binary (init, up, doctor, webhook listen, keys rotate)",
  },
  {
    area: "services/ai-agent",
    tag: "Python",
    role: "Python Voice AI runtime (VAD barge-in, Deepgram/OpenAI/ElevenLabs & local models)",
  },
  {
    area: "apps/console",
    tag: "Next.js 15",
    role: "Next.js 15 Developer Console (26 routes for messaging, voice, conferences & vault)",
  },
] as const;

const CONTRIBUTION_IDEAS = [
  {
    title: "Carrier & Channel Adapters",
    desc: "Add new SMS, MMS, RCS, or SIP trunk providers implementing MessagingProvider, SipTrunkProvider, and LookupProvider in crates/calvik-adapters.",
  },
  {
    title: "Client & Server SDKs",
    desc: "Generate typed TypeScript, Python, or Go client SDKs from Calvik's REST endpoints and /v1/voice/relay WebSocket protocol.",
  },
  {
    title: "LiveKit Media & Egress",
    desc: "Extend multi-participant SIP conference recording via LiveKit Egress and add voice quality telemetry panels in apps/console.",
  },
  {
    title: "Docs, Installers & Tests",
    desc: "Improve Linux/macOS/Windows setup guides, add edge-case regression tests, or enhance the Developer Console UX.",
  },
] as const;

export function ContributeGuide() {
  const [copiedId, setCopiedId] = useState<string | null>(null);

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
    <div id="contribute-guide">
      <section className="section bg-dots" aria-labelledby="contribute-h">
        <div className="wrap">
          <div className="section-head measure">
            <p className="t-label">Open Source · Apache-2.0</p>
            <h1 id="contribute-h">Contribute to Calvik on GitHub</h1>
            <p className="t-lead">
              Calvik is an open-source, self-hostable AI communications and
              mini-CPaaS platform. Clone the repository, run the full stack
              locally, and submit pull requests directly on GitHub.
            </p>
            <div className="btn-row">
              <a
                className="btn btn--primary"
                href={REPO_URL}
                target="_blank"
                rel="noopener noreferrer"
              >
                Open GitHub Repository
                <svg className="m-arrow" viewBox="0 0 12 12" aria-hidden="true">
                  <path className="m-arrow__stem" d="M1 6h8" />
                  <path className="m-arrow__head" d="M4.5 2.5 8 6l-3.5 3.5" />
                </svg>
              </a>
              <a
                className="btn btn--secondary"
                href={`${REPO_URL}/issues`}
                target="_blank"
                rel="noopener noreferrer"
              >
                Browse Issues
              </a>
              <a
                className="btn btn--secondary"
                href={`${REPO_URL}/pulls`}
                target="_blank"
                rel="noopener noreferrer"
              >
                Pull Requests
              </a>
            </div>
          </div>
        </div>
      </section>

      <section
        className="section ground-surface"
        id="repo-setup"
        aria-labelledby="repo-setup-h"
      >
        <div className="wrap">
          <div className="grid">
            <div className="span-5 stack-4">
              <p className="t-label">Repository Access</p>
              <h2 id="repo-setup-h">Fork, clone, and run checks</h2>
              <p className="t-lead">
                Every pull request runs cross-platform verification across
                Linux, macOS, and Windows via GitHub Actions.
              </p>
              <ul className="rows">
                <li>
                  <span className="rows__name">Repository</span>
                  <span className="rows__value">
                    <a
                      className="link"
                      href={REPO_URL}
                      target="_blank"
                      rel="noopener noreferrer"
                    >
                      github.com/Aokiro112/Calvik
                    </a>
                  </span>
                </li>
                <li>
                  <span className="rows__name">License</span>
                  <span className="rows__value">Apache-2.0</span>
                </li>
                <li>
                  <span className="rows__name">Default branch</span>
                  <span className="rows__value">main</span>
                </li>
                <li>
                  <span className="rows__name">CI runners</span>
                  <span className="rows__value">ubuntu-latest · macos-latest · windows-latest</span>
                </li>
              </ul>
              <p className="t-small">
                Need local environment setup instructions first?{" "}
                <Link className="link" href="/docs#step-local">
                  Read the local dev guide
                </Link>
                .
              </p>
            </div>

            <div className="span-6 start-7 stack-4">
              <div className="ui ui-panel ui-code" data-ui="code" data-ui-still="">
                <div className="ui-code__tabs">
                  <span className="ui-code__tab is-on">
                    <i className="ui-code__lang">SH</i>
                    1. Clone &amp; create a feature branch
                  </span>
                  <span className="ui-spacer" />
                  <button
                    type="button"
                    className="ui-chip ui-chip--plain ui-code__chip"
                    onClick={() => copyText("clone-cmd", WORKFLOW_SNIPPETS.clone)}
                  >
                    {copiedId === "clone-cmd" ? "Copied" : "Copy"}
                  </button>
                </div>
                <pre className="ui-code__pre">
                  <code>
                    <span className="ui-code__ln is-mark" data-n="1">
                      git clone https://github.com/Aokiro112/Calvik.git
                    </span>
                    <span className="ui-code__ln" data-n="2">
                      cd Calvik
                    </span>
                    <span className="ui-code__ln" data-n="3">
                      git checkout -b feat/your-change
                    </span>
                  </code>
                </pre>
              </div>

              <div className="ui ui-panel ui-code" data-ui="code" data-ui-still="">
                <div className="ui-code__tabs">
                  <span className="ui-code__tab is-on">
                    <i className="ui-code__lang">SH</i>
                    2. Verify Rust, Console &amp; AI Agent tests before PR
                  </span>
                  <span className="ui-spacer" />
                  <button
                    type="button"
                    className="ui-chip ui-chip--plain ui-code__chip"
                    onClick={() => copyText("verify-cmd", WORKFLOW_SNIPPETS.verify)}
                  >
                    {copiedId === "verify-cmd" ? "Copied" : "Copy"}
                  </button>
                </div>
                <pre className="ui-code__pre">
                  <code>
                    <span className="ui-code__ln" data-n="1">
                      cargo clippy --workspace --all-targets -- -D warnings
                    </span>
                    <span className="ui-code__ln is-mark" data-n="2">
                      cargo test --workspace
                    </span>
                    <span className="ui-code__ln" data-n="3">
                      npm --prefix apps/console run build
                    </span>
                    <span className="ui-code__ln" data-n="4">
                      pytest -v services/ai-agent/test_agent.py
                    </span>
                  </code>
                </pre>
              </div>
            </div>
          </div>
        </div>
      </section>

      <section className="section" id="workspace-map" aria-labelledby="workspace-map-h">
        <div className="wrap">
          <div className="grid">
            <div className="span-5 stack-4">
              <p className="t-label">Codebase Structure</p>
              <h2 id="workspace-map-h">Where to make changes</h2>
              <p className="t-lead">
                Calvik is organized as a clean Rust Cargo workspace alongside a
                Next.js Console and Python Voice AI runtime.
              </p>
              <div className="btn-row">
                <a
                  className="btn btn--primary"
                  href={`${REPO_URL}/fork`}
                  target="_blank"
                  rel="noopener noreferrer"
                >
                  Fork on GitHub
                </a>
                <a
                  className="btn btn--secondary"
                  href={`${REPO_URL}/blob/main/ARCHITECTURE.md`}
                  target="_blank"
                  rel="noopener noreferrer"
                >
                  Read ARCHITECTURE.md
                </a>
              </div>
            </div>

            <div className="span-6 start-7 stack-4">
              <ul className="rows">
                {WORKSPACE_MAP.map((item) => (
                  <li key={item.area}>
                    <span className="rows__name">
                      <code>{item.area}</code>
                    </span>
                    <span className="rows__value">{item.tag}</span>
                    <p>{item.role}</p>
                  </li>
                ))}
              </ul>
            </div>
          </div>
        </div>
      </section>

      <section
        className="section ground-surface"
        id="ideas"
        aria-labelledby="ideas-h"
      >
        <div className="wrap">
          <div className="section-head measure">
            <p className="t-label">Good First Areas</p>
            <h2 id="ideas-h">High-impact ways to contribute</h2>
          </div>
          <div className="grid" style={{ marginTop: "var(--s-6)" }}>
            {CONTRIBUTION_IDEAS.map((idea) => (
              <div key={idea.title} className="span-6 card">
                <h3>{idea.title}</h3>
                <p>{idea.desc}</p>
              </div>
            ))}
          </div>
        </div>
      </section>
    </div>
  );
}
