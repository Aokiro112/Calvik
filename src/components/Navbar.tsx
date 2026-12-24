export function Navbar() {
  return (
    <header className="nav">
      <div className="wrap nav__bar">
        <a className="skip-link" href="#top">
          Skip to content
        </a>
        <a className="nav__logo" href="#top">
          <span className="mark" data-mark="arc" aria-hidden="true" />
          Calvik
        </a>
        <nav className="nav__links" aria-label="Main">
          <div className="nav__item">
            <a className="nav__link" href="#console">
              Product{" "}
              <svg className="chev" viewBox="0 0 12 12" aria-hidden="true">
                <path
                  d="M3 4.5l3 3 3-3"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.5"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
              </svg>
            </a>
            <div className="nav__menu">
              <div className="wrap grid">
                <div className="menu-col span-3">
                  <p className="t-label">Orchestration</p>
                  <a href="#console">
                    Tenant console
                    <span>Sessions, calls, and callbacks</span>
                  </a>
                  <a href="#features">
                    Outbox and queues
                    <span>NATS JetStream retries and DLQ</span>
                  </a>
                  <a href="#voice-ai">
                    LiveKit SIP bridge
                    <span>PSTN calls to Python agents</span>
                  </a>
                </div>
                <div className="menu-col span-3">
                  <p className="t-label">Governance</p>
                  <a href="#features">
                    Usage ledger
                    <span>Append-only metering and caps</span>
                  </a>
                  <a href="#stack">
                    Tech stack
                    <span>Rust, PostgreSQL, Next.js, Docker</span>
                  </a>
                  <a href="#pricing">
                    Deployment modes
                    <span>Cloud sandbox or Linux VPS</span>
                  </a>
                </div>
                <a className="menu-card span-3 start-10" href="#features">
                  <div className="panel">
                    <div className="stage stage--fade-br">
                      <div
                        className="at-corner"
                        style={{ ["--ax" as string]: "20px", ["--ay" as string]: "20px" }}
                      >
                        <div className="ui ui-notify" data-ui="notify">
                          <ul className="ui-notify__list" data-notify-list>
                            <li className="ui-note">
                              <span className="ui-agent ui-note__av" aria-hidden="true" />
                              <span className="ui-note__text">
                                <span className="ui-note__title">
                                  Webhook HMAC verified<time>now</time>
                                </span>
                                <span className="ui-note__body">
                                  POST /callbacks/sms status 200
                                </span>
                              </span>
                            </li>
                            <li className="ui-note">
                              <span className="ui-note__ico">
                                <svg className="ui-icon" viewBox="0 0 16 16">
                                  <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                                </svg>
                              </span>
                              <span className="ui-note__text">
                                <span className="ui-note__title">
                                  DLQ replay finished<time>3m</time>
                                </span>
                                <span className="ui-note__body">
                                  14 queued callbacks reconciled
                                </span>
                              </span>
                            </li>
                          </ul>
                        </div>
                      </div>
                    </div>
                  </div>
                  <span className="t-card">Idempotent webhooks</span>
                  <span className="t-small muted">HMAC-signed delivery and DLQ replay</span>
                </a>
              </div>
            </div>
          </div>
          <div className="nav__item">
            <a className="nav__link" href="#stack">
              Stack
            </a>
          </div>
          <div className="nav__item">
            <a className="nav__link" href="#install">
              Install
            </a>
          </div>
          <div className="nav__item">
            <a className="nav__link" href="#pricing">
              Deployment
            </a>
          </div>
          <div className="nav__item">
            <a className="nav__link" href="#faq">
              Questions
            </a>
          </div>
        </nav>
        <div className="nav__actions">
          <a
            className="nav__link"
            href={process.env.NEXT_PUBLIC_CONSOLE_URL || "http://127.0.0.1:3002"}
          >
            Console
          </a>
          <a className="btn btn--primary" href="#access">
            Request API access
          </a>
        </div>
        <button
          className="nav__toggle"
          type="button"
          aria-expanded="false"
          aria-label="Menu"
        >
          <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
            <path
              d="M2 5h14M2 13h14"
              stroke="currentColor"
              strokeWidth="1.6"
              strokeLinecap="round"
            />
          </svg>
        </button>
      </div>
    </header>
  );
}
