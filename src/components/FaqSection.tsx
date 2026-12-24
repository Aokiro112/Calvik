const FAQ_ITEMS = [
  {
    q: "Does Calvik operate its own telecom carrier network?",
    a: "No. Calvik is a software orchestration layer. You connect licensed SMS, WhatsApp, and SIP trunk providers through isolated per-tenant adapters.",
  },
  {
    q: "How do AI voice agents connect to phone calls?",
    a: "LiveKit SIP bridges inbound or outbound carrier audio to a Python LiveKit Agents runtime over WebSockets, managing speech-to-text, LLM turns, and interruptions.",
  },
  {
    q: "How does Calvik handle failed webhook deliveries?",
    a: "Outbound events write to a PostgreSQL outbox and publish to NATS JetStream. Failed callbacks retry with backoff, move to a dead-letter queue, and replay on demand.",
  },
  {
    q: "Can we self-host the Calvik stack on a Linux VPS?",
    a: "Yes. The Rust Axum gateway, PostgreSQL, Redis, NATS JetStream, LiveKit SIP, and Python workers package into Docker containers for a Linux VPS.",
  },
];

export function FaqSection() {
  return (
    <section
      className="section ground-surface"
      id="faq"
      aria-labelledby="faq-h"
    >
      <div className="wrap">
        <div className="grid">
          <div className="span-5 stack-4">
            <h2 id="faq-h">Questions</h2>
            <p className="t-lead">
              Straight answers on carrier adapters, self-hosting, and usage
              metering.
            </p>
            <p>
              <a className="link" href="#access">
                Contact engineering
              </a>
            </p>
            <div className="ui ui-panel ui-checks" data-ui="checklist" data-ui-still="">
              <div className="ui-checks__head">
                <div className="ui-title">Self-hosting readiness</div>
                <span className="ui-spacer" />
                <div className="ui-meta" data-checks-count="">3 of 3</div>
              </div>
              <div className="ui-checks__bar"><i data-checks-bar="" style={{ ["--k" as string]: 1 }} /></div>
              <ul className="ui-checks__list">
                <li className="ui-check is-done">
                  <span className="ui-check__box"><svg viewBox="0 0 16 16"><path d="m4.5 8.2 2.3 2.3 4.7-5" /></svg></span>
                  <span className="ui-check__label">Apache-2.0 core with BYOC adapters</span>
                </li>
                <li className="ui-check is-done">
                  <span className="ui-check__box"><svg viewBox="0 0 16 16"><path d="m4.5 8.2 2.3 2.3 4.7-5" /></svg></span>
                  <span className="ui-check__label">PostgreSQL FORCE RLS tenant isolation</span>
                </li>
                <li className="ui-check is-done">
                  <span className="ui-check__box"><svg viewBox="0 0 16 16"><path d="m4.5 8.2 2.3 2.3 4.7-5" /></svg></span>
                  <span className="ui-check__label">One-line Linux &amp; Windows CLI setup</span>
                </li>
              </ul>
            </div>
          </div>

          <div className="faq span-6 start-7">
            {FAQ_ITEMS.map((item) => (
              <div className="faq__item" key={item.q}>
                <h3>{item.q}</h3>
                <p>{item.a}</p>
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
