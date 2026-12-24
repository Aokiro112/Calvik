const LEDGER_DIAGRAM = JSON.stringify({
  layout: "hub",
  ground: "none",
  alt: "Calvik Postgres usage ledger links outbox events, tenant balances, spend caps, and CSV invoices.",
  center: {
    label: "Ledger",
    icon: "postgres",
  },
  spokes: [
    { label: "Outbox", icon: "ui:webhook" },
    { label: "Balances", icon: "ui:database" },
    { label: "Spend caps", icon: "ui:shield-check" },
    { label: "CSV export", icon: "ui:receipt" },
  ],
});

export function FeaturesGrid() {
  return (
    <section
      className="section g2"
      id="features"
      aria-labelledby="features-h"
    >
      <div className="wrap">
        <div className="group">
          <div className="section-head">
            <h2 id="features-h">
              Four Calvik orchestration layers.{" "}
              <span className="muted">Carrier webhooks to AI transcripts.</span>
            </h2>
          </div>

          <div className="grid">
            <article className="card card--row card--open span-6">
              <h3>Routes phone calls to LiveKit Agents</h3>
              <p>
                LiveKit SIP bridges PSTN trunks to Python sessions with S3 audio.
              </p>
              <div
                className="panel"
                data-fx="painterly-landscape"
                data-fx-seed="21"
                data-fx-palette='{"bg":"#d9ccb7","surface":"#e9e0d2","ink":"#2a2622","accent":"#a54e46"}'
                data-fx-params='{"drift":0,"blur":1,"brush":0.35,"slope":0,"hillY":0.3,"horizon":0.62}'
              >
                <div className="stage stage--fade-b">
                  <div
                    className="at-rise fit"
                    style={{
                      ["--fit-max" as string]: "320px",
                      ["--ax" as string]: "max(24px, 50% - 160px)",
                      ["--ay" as string]: "36px",
                      ["--ay-sm" as string]: "20px",
                    }}
                    data-ui-still=""
                  >
                    <div className="ui ui-panel ui-voice" data-ui="voice">
                      <div className="ui-voice__top">
                        <span className="ui-chip ui-chip--ink">Live SIP</span>
                        <span className="ui-spacer" />
                        <span className="ui-voice__time" data-voice-time="">
                          01:42
                        </span>
                      </div>
                      <div className="ui-voice__orb" data-voice-orb="" />
                      <div className="ui-voice__who">
                        <span className="ui-voice__name">Calvik Agent</span>
                        <span className="ui-voice__with">
                          on SIP trunk #4102
                        </span>
                      </div>
                      <div className="ui-voice__cap" data-voice-cap="">
                        Confirming your Friday 10:00 slot and sending an SMS.
                      </div>
                      <div className="ui-voice__bar">
                        <span className="ui-voice__btn" aria-hidden="true">
                          <svg className="ui-icon" viewBox="0 0 16 16">
                            <rect x="6" y="2" width="4" height="8" rx="2" />
                            <path d="M3.5 8a4.5 4.5 0 0 0 9 0M8 12.5V14" />
                          </svg>
                        </span>
                        <span className="ui-voice__wave" aria-hidden="true">
                          <i style={{ ["--h" as string]: 4 }} />
                          <i style={{ ["--h" as string]: 7 }} />
                          <i style={{ ["--h" as string]: 12 }} />
                          <i style={{ ["--h" as string]: 9 }} />
                          <i style={{ ["--h" as string]: 16 }} />
                          <i style={{ ["--h" as string]: 11 }} />
                          <i style={{ ["--h" as string]: 20 }} />
                          <i style={{ ["--h" as string]: 14 }} />
                          <i style={{ ["--h" as string]: 8 }} />
                          <i style={{ ["--h" as string]: 17 }} />
                          <i style={{ ["--h" as string]: 12 }} />
                          <i style={{ ["--h" as string]: 6 }} />
                          <i style={{ ["--h" as string]: 10 }} />
                          <i style={{ ["--h" as string]: 18 }} />
                          <i style={{ ["--h" as string]: 13 }} />
                        </span>
                        <span
                          className="ui-voice__btn ui-voice__end"
                          aria-hidden="true"
                        >
                          <svg className="ui-icon" viewBox="0 0 16 16">
                            <path d="M2.2 9.6c3.4-2.6 8.2-2.6 11.6 0l-1.1 1.9-2.5-.9V8.9a7.5 7.5 0 0 0-4.4 0v1.7l-2.5.9z" />
                          </svg>
                        </span>
                      </div>
                    </div>
                  </div>
                </div>
              </div>
            </article>

            <article className="card card--row card--open span-6">
              <h3>Dispatches events via NATS JetStream</h3>
              <p>
                A PostgreSQL outbox signs, queues, and reconciles every message.
              </p>
              <div
                className="panel"
                data-fx="painterly-landscape"
                data-fx-seed="22"
                data-fx-palette='{"bg":"#c6d3df","surface":"#d6e0e9","ink":"#25303a","accent":"#3f6a92"}'
                data-fx-params='{"drift":0,"blur":1,"brush":0.35,"slope":0,"hillY":0.3,"horizon":0.62}'
              >
                <div className="stage stage--fade-b">
                  <div
                    className="at-rise fit"
                    style={{
                      ["--fit-max" as string]: "420px",
                      ["--ax" as string]: "max(24px, 50% - 210px)",
                      ["--ay" as string]: "32px",
                      ["--ay-sm" as string]: "20px",
                    }}
                    data-ui-loop=""
                  >
                    <div className="ui ui-panel ui-pipe" data-ui="pipeline-board">
                      <div className="ui-pipe__head">
                        <svg
                          className="ui-icon ui-pipe__branch"
                          viewBox="0 0 16 16"
                          aria-hidden="true"
                        >
                          <circle cx="4.5" cy="3.5" r="1.5" />
                          <circle cx="4.5" cy="12.5" r="1.5" />
                          <circle cx="11.5" cy="5" r="1.5" />
                          <path d="M4.5 5v6M11.5 6.5c0 2.6-2.2 3.6-5.6 4.6" />
                        </svg>
                        <span className="ui-pipe__repo">calvik/outbox</span>
                        <i className="ui-pipe__slash">/</i>
                        <code className="ui-pipe__ref">main</code>
                        <span className="ui-pipe__run">#418</span>
                        <span className="ui-spacer" />
                        <span className="ui-pipe__total">
                          <span data-pipe-total="">38 ms</span>
                        </span>
                        <span
                          className="ui-chip ui-chip--ink ui-chip--live ui-pipe__chip"
                          data-pipe-chip=""
                          data-done="Delivered"
                        >
                          Running
                        </span>
                      </div>
                      <ol className="ui-pipe__steps">
                        <li className="ui-pipe__step is-done" data-step="checkout">
                          <span className="ui-pipe__ico">
                            <svg viewBox="0 0 16 16" aria-hidden="true">
                              <path d="m4.5 8.2 2.3 2.3 4.7-5" />
                            </svg>
                          </span>
                          <span className="ui-pipe__name">
                            <span className="ui-pipe__tool" aria-hidden="true">
                              <img src="/assets/icons/rust.svg" alt="" width={13} height={13} loading="lazy" decoding="async" />
                            </span>
                            <span className="ui-pipe__nm">Axum API</span>
                          </span>
                          <code className="ui-pipe__cmd">POST /v1/messages</code>
                          <span className="ui-pipe__time" data-time="">
                            4 ms
                          </span>
                          <span className="ui-pipe__bar">
                            <i />
                          </span>
                        </li>
                        <li className="ui-pipe__step is-done" data-step="install">
                          <span className="ui-pipe__ico">
                            <svg viewBox="0 0 16 16" aria-hidden="true">
                              <path d="m4.5 8.2 2.3 2.3 4.7-5" />
                            </svg>
                          </span>
                          <span className="ui-pipe__name">
                            <span className="ui-pipe__tool" aria-hidden="true">
                              <img src="/assets/icons/postgres.svg" alt="" width={13} height={13} loading="lazy" decoding="async" />
                            </span>
                            <span className="ui-pipe__nm">SQLx Outbox</span>
                          </span>
                          <code className="ui-pipe__cmd">INSERT outbox_row</code>
                          <span className="ui-pipe__time" data-time="">
                            7 ms
                          </span>
                          <span className="ui-pipe__bar">
                            <i />
                          </span>
                        </li>
                        <li
                          className="ui-pipe__step is-run"
                          data-step="test"
                          style={{ ["--k" as string]: 0.6 }}
                        >
                          <span className="ui-pipe__ico">
                            <svg viewBox="0 0 16 16" aria-hidden="true">
                              <path d="m4.5 8.2 2.3 2.3 4.7-5" />
                            </svg>
                          </span>
                          <span className="ui-pipe__name">
                            <span className="ui-pipe__tool" aria-hidden="true">
                              <img src="/assets/icons/nats.svg" alt="" width={13} height={13} loading="lazy" decoding="async" />
                            </span>
                            <span className="ui-pipe__nm">NATS Publish</span>
                          </span>
                          <code className="ui-pipe__cmd">stream.dispatch</code>
                          <span className="ui-pipe__time" data-time="12 ms">
                            9 ms
                          </span>
                          <span className="ui-pipe__bar">
                            <i />
                          </span>
                        </li>
                        <li className="ui-pipe__step" data-step="build">
                          <span className="ui-pipe__ico">
                            <svg viewBox="0 0 16 16" aria-hidden="true">
                              <path d="m4.5 8.2 2.3 2.3 4.7-5" />
                            </svg>
                          </span>
                          <span className="ui-pipe__name">
                            <span className="ui-pipe__tool" aria-hidden="true">
                              <img src="/assets/icons/whatsapp.svg" alt="" width={13} height={13} loading="lazy" decoding="async" />
                            </span>
                            <span className="ui-pipe__nm">Provider</span>
                          </span>
                          <code className="ui-pipe__cmd">carrier.send</code>
                          <span className="ui-pipe__time" data-time="18 ms">
                            Queued
                          </span>
                          <span className="ui-pipe__bar">
                            <i />
                          </span>
                        </li>
                      </ol>
                    </div>
                  </div>
                </div>
              </div>
            </article>
          </div>
        </div>

        <div className="grid">
          <article className="card card--row card--open span-6">
            <h3>Calvik webhook callbacks and DLQ</h3>
            <p>
              Inbound callbacks are HMAC-checked, deduplicated, and replayable.
            </p>
            <div
              className="panel"
              data-fx="painterly-landscape"
              data-fx-seed="23"
              data-fx-palette='{"bg":"#cdd6c6","surface":"#dce3d6","ink":"#262d24","accent":"#6c8e63"}'
              data-fx-params='{"drift":0,"blur":1,"brush":0.35,"slope":0,"hillY":0.3,"horizon":0.62}'
            >
              <div className="stage stage--fade-b">
                <div
                  className="at-rise fit"
                  style={{
                    ["--fit-max" as string]: "320px",
                    ["--ax" as string]: "max(24px, 50% - 160px)",
                    ["--ay" as string]: "36px",
                    ["--ay-sm" as string]: "20px",
                  }}
                >
                  <div className="ui ui-notify" data-ui="notify">
                    <ul className="ui-notify__list" data-notify-list="">
                      <li className="ui-note">
                        <span className="ui-agent ui-note__av" aria-hidden="true" />
                        <span className="ui-note__text">
                          <span className="ui-note__title">
                            DLQ replay done<time>now</time>
                          </span>
                          <span className="ui-note__body">
                            Webhook #cb_412 returned 200 OK
                          </span>
                        </span>
                      </li>
                      <li className="ui-note">
                        <span className="ui-avatar ui-note__av" data-tone="5">
                          HM
                        </span>
                        <span className="ui-note__text">
                          <span className="ui-note__title">
                            HMAC signature matched<time>4m</time>
                          </span>
                          <span className="ui-note__body">
                            X-Calvik-Signature verified on carrier push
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
                            Rate limit enforced<time>12m</time>
                          </span>
                          <span className="ui-note__body">
                            Redis bucket held OTP pumping spike
                          </span>
                        </span>
                      </li>
                    </ul>
                  </div>
                </div>
              </div>
            </div>
          </article>

          <article className="card card--row card--open span-6">
            <h3>Meters AI usage into a Postgres ledger</h3>
            <p>
              Append-only rows compute tenant balances, caps, and CSV invoices.
            </p>
            <div className="panel">
              <div className="dg" data-diagram={LEDGER_DIAGRAM} data-dg-still="" />
            </div>
          </article>
        </div>
      </div>
    </section>
  );
}
