import Link from "next/link";

export function HeroCollage() {
  return (
    <section
      className="hero hero--statement bg-dots"
      data-enter=""
      aria-labelledby="hero-h"
    >
      <div className="wrap">
        <div className="hero-text hero__in hero-centred">
          <div>
            <p className="hero-notice">
              Every Conversation. One Powerful API.
            </p>
            <h1 id="hero-h" suppressHydrationWarning>
              Voice and messaging API for AI
            </h1>
            <p className="hero__lead">
              Calvik routes SMS, WhatsApp, and SIP calls to your AI agents over
              WebSockets with a Postgres ledger.
            </p>
            <div className="btn-row">
              <Link className="btn btn--primary" href="/docs">
                Install &amp; Run Guide
                <svg className="m-arrow" viewBox="0 0 12 12" aria-hidden="true">
                  <path className="m-arrow__stem" d="M1 6h8" />
                  <path className="m-arrow__head" d="M4.5 2.5 8 6l-3.5 3.5" />
                </svg>
              </Link>
              <a className="btn btn--secondary" href="#stack">
                See architecture
              </a>
            </div>
            <p className="hero__proof">
              Deploys in Docker on a Linux VPS with OpenTelemetry tracing.
            </p>
          </div>
        </div>
      </div>
    </section>
  );
}
