export function PricingSection() {
  return (
    <section className="section" id="pricing" aria-labelledby="pricing-h">
      <div className="wrap">
        <div className="grid">
          <div className="span-4 stack-5">
            <h2 id="pricing-h">Pricing and deployment</h2>
            <p className="t-lead">
              Start in a bounded evaluation sandbox or run the full stack on
              your own Linux VPS.
            </p>
            <p>
              Both include HMAC-signed webhooks, idempotent retries,
              PostgreSQL state logs, and OpenTelemetry spans.
            </p>
            <div className="ui ui-panel ui-checks" data-ui="checklist" data-ui-still="">
              <div className="ui-checks__head">
                <div className="ui-title">Included baseline</div>
                <span className="ui-spacer" />
                <div className="ui-meta" data-checks-count="">3 of 3</div>
              </div>
              <div className="ui-checks__bar"><i data-checks-bar="" style={{ ["--k" as string]: 1 }} /></div>
              <ul className="ui-checks__list">
                <li className="ui-check is-done">
                  <span className="ui-check__box"><svg viewBox="0 0 16 16"><path d="m4.5 8.2 2.3 2.3 4.7-5" /></svg></span>
                  <span className="ui-check__label">HMAC-SHA256 webhook verification</span>
                </li>
                <li className="ui-check is-done">
                  <span className="ui-check__box"><svg viewBox="0 0 16 16"><path d="m4.5 8.2 2.3 2.3 4.7-5" /></svg></span>
                  <span className="ui-check__label">PostgreSQL transactional outbox</span>
                </li>
                <li className="ui-check is-done">
                  <span className="ui-check__box"><svg viewBox="0 0 16 16"><path d="m4.5 8.2 2.3 2.3 4.7-5" /></svg></span>
                  <span className="ui-check__label">OpenTelemetry span export</span>
                </li>
              </ul>
            </div>
            <p>
              <a className="link" href="#faq">
                Read carrier and licensing answers
              </a>
            </p>
          </div>

          <article className="card card--plan m-nolift span-4 start-5">
            <h3>Cloud Sandbox</h3>
            <p>
              For teams testing AI voice and messaging flows before rollout.
            </p>
            <div className="price">Evaluation quota</div>
            <p className="t-small muted">30-day test window, verified numbers</p>
            <a className="btn btn--secondary btn--wide" href="#access">
              Request API access
            </a>
            <ul className="rows">
              <li>
                <span className="rows__name">
                  100 sandbox SMS and WhatsApp units
                </span>
              </li>
              <li>
                <span className="rows__name">
                  75 evaluation voice call minutes
                </span>
              </li>
              <li>
                <span className="rows__name">
                  Console message and webhook logs
                </span>
              </li>
              <li>
                <span className="rows__name">
                  LiveKit SIP test room endpoint
                </span>
              </li>
            </ul>
          </article>

          <article className="card card--plan is-featured m-nolift span-4 start-9">
            <div className="card__head">
              <h3>Dedicated Linux VPS</h3>
              <span className="badge">Self-hosted</span>
            </div>
            <p>
              For production products bringing licensed telecom and speech
              keys.
            </p>
            <div className="price">Price on request</div>
            <p className="t-small muted">
              Pass-through carrier rates, zero markup
            </p>
            <a className="btn btn--primary btn--wide" href="#access">
              Request API access
            </a>
            <ul className="rows">
              <li>
                <span className="rows__name">Docker bundle for Linux VPS</span>
              </li>
              <li>
                <span className="rows__name">
                  Rust Axum API and NATS JetStream
                </span>
              </li>
              <li>
                <span className="rows__name">
                  PostgreSQL, Redis, and S3 adapters
                </span>
              </li>
              <li>
                <span className="rows__name">
                  LiveKit SIP and Python Agents bridge
                </span>
              </li>
              <li>
                <span className="rows__name">
                  Append-only ledger and CSV invoices
                </span>
              </li>
            </ul>
          </article>
        </div>
      </div>
    </section>
  );
}
