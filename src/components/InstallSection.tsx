"use client";

import Link from "next/link";
import { useState } from "react";

const INSTALL_TARGETS = {
  linux: {
    label: "Linux / macOS",
    shell: "bash · zsh · sh",
    command:
      "curl -fsSL https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.sh | bash",
    verify: "calvik doctor && curl -fsSL https://calvik.dev/install | bash",
    notes:
      "Single-command OpenCode-style setup: verifies Docker, fetches release or repo manifests, generates .env keys, adds calvik to PATH, and boots services.",
  },
  windows: {
    label: "Windows PowerShell",
    shell: "PowerShell 5.1 / 7+",
    command:
      "irm https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.ps1 | iex",
    verify: "calvik up; calvik doctor",
    notes:
      "Checks 64-bit Windows and Docker Desktop (WSL2), verifies release checksum, adds calvik to PATH, and generates local secrets.",
  },
} as const;

export function InstallSection() {
  const [os, setOs] = useState<"linux" | "windows">("linux");
  const [copied, setCopied] = useState(false);
  const current = INSTALL_TARGETS[os];

  async function handleCopy() {
    try {
      await navigator.clipboard.writeText(current.command);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      setCopied(false);
    }
  }

  return (
    <section
      className="section ground-surface"
      id="install"
      aria-labelledby="install-h"
    >
      <div className="wrap">
        <div className="grid">
          <div className="span-5 stack-5">
            <h2 id="install-h">Calvik CLI installation</h2>
            <p className="t-lead">
              Install Calvik locally or on a Linux VPS with a single command.
              Pre-flight checks verify Docker, secrets, and database health.
            </p>
            <div className="btn-row" role="tablist" aria-label="Operating system">
              <button
                type="button"
                role="tab"
                aria-selected={os === "linux"}
                className={os === "linux" ? "btn btn--primary" : "btn btn--secondary"}
                onClick={() => {
                  setOs("linux");
                  setCopied(false);
                }}
              >
                Linux / macOS
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={os === "windows"}
                className={os === "windows" ? "btn btn--primary" : "btn btn--secondary"}
                onClick={() => {
                  setOs("windows");
                  setCopied(false);
                }}
              >
                Windows
              </button>
            </div>
            <p className="t-small">{current.notes}</p>
            <ul className="rows">
              <li>
                <span className="rows__name">Shell target</span>
                <span className="rows__value">{current.shell}</span>
              </li>
              <li>
                <span className="rows__name">Included services</span>
                <span className="rows__value">
                  Axum API · PostgreSQL · Redis · NATS · LiveKit · Console
                </span>
              </li>
              <li>
                <span className="rows__name">CLI operations</span>
                <span className="rows__value">
                  status · logs · webhook listen · dlq replay · keys rotate
                </span>
              </li>
              <li>
                <span className="rows__name">Safe teardown</span>
                <span className="rows__value">
                  calvik uninstall (preserves DB data)
                </span>
              </li>
            </ul>
            <p className="t-small">
              <Link className="link" href="/docs">
                Read full install &amp; run guide
              </Link>
              {" · "}
              <Link className="link" href="/contribute">
                Contribute on GitHub
              </Link>
              {" · "}
              <a className="link" href="/install" download="calvik-install.sh">
                Download install
              </a>
              {" · "}
              <a className="link" href="/install.ps1" download="calvik-install.ps1">
                Download install.ps1
              </a>
            </p>
          </div>

          <div className="span-6 start-7 stack-4">
            <div className="ui ui-panel ui-code" data-ui="code" data-ui-still="">
              <div className="ui-code__tabs">
                <span className="ui-code__tab is-on">
                  <i className="ui-code__lang">{os === "linux" ? "SH" : "PS1"}</i>
                  {current.label}
                </span>
                <span className="ui-spacer" />
                <button
                  type="button"
                  className="ui-chip ui-chip--plain ui-code__chip"
                  data-code-chip=""
                  onClick={handleCopy}
                >
                  {copied ? "Copied" : "Copy command"}
                </button>
              </div>
              <pre className="ui-code__pre">
                <code>
                  <span className="ui-code__ln is-mark" data-n="1">
                    {current.command}
                  </span>
                  <span className="ui-code__ln" data-n="2">
                    # Then verify health &amp; services:
                  </span>
                  <span className="ui-code__ln" data-n="3">
                    {current.verify}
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
                <span className="ui-term__title">calvik/doctor</span>
                <span className="ui-meta">{os === "linux" ? "bash" : "pwsh"}</span>
                <span className="ui-spacer" />
                <span className="ui-chip ui-chip--plain ui-term__branch">
                  Healthy
                </span>
              </div>
              <div className="ui-term__screen">
                <div className="ui-term__track">
                  <div className="ui-term__ln ui-term__cmd">
                    <span className="ui-term__cwd">~/calvik</span>
                    <span className="ui-term__sig">$</span>
                    <span className="ui-term__typed">calvik doctor</span>
                  </div>
                  <div className="ui-term__ln ui-term__log">
                    <svg className="ui-term__tick" viewBox="0 0 16 16" aria-hidden="true">
                      <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                    </svg>
                    <span className="ui-term__path">Docker Engine &amp; Compose v2</span>
                    <span className="ui-term__t">PASS</span>
                  </div>
                  <div className="ui-term__ln ui-term__log">
                    <svg className="ui-term__tick" viewBox="0 0 16 16" aria-hidden="true">
                      <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                    </svg>
                    <span className="ui-term__path">PostgreSQL RLS + SQLx migrations</span>
                    <span className="ui-term__t">PASS</span>
                  </div>
                  <div className="ui-term__ln ui-term__log">
                    <svg className="ui-term__tick" viewBox="0 0 16 16" aria-hidden="true">
                      <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                    </svg>
                    <span className="ui-term__path">NATS JetStream + Redis + LiveKit</span>
                    <span className="ui-term__t">PASS</span>
                  </div>
                  <div className="ui-term__ln ui-term__done">
                    <span className="ui-term__ok">
                      <svg viewBox="0 0 16 16" aria-hidden="true">
                        <path d="m4.5 8.3 2.4 2.4 4.6-5" />
                      </svg>
                    </span>
                    <b>Ready</b>
                    <span className="ui-term__dim">:8080 API · :3002 Console</span>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
