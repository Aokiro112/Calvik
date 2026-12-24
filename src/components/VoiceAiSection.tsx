export function VoiceAiSection() {
  return (
    <section
      className="section ground-inverse"
      id="voice-ai"
      data-moment="word-highlight"
      aria-labelledby="voice-ai-h"
    >
      <div className="wrap">
        <div className="grid">
          <div className="span-5 stack-6">
            <h2 id="voice-ai-h">Calvik voice bridge for AI agents</h2>
            <p className="t-lead mo-wh__text">
              <strong>LiveKit SIP</strong> terminates carrier audio and streams
              frames over WebSockets to your <strong>Python</strong> agent
              runtime, tracking turn latency, interruptions, and S3 recordings.
            </p>
            <ul className="rows">
              <li>
                <span className="rows__name">Media bridge</span>
                <span className="rows__value">LiveKit SIP</span>
              </li>
              <li>
                <span className="rows__name">Agent runtime</span>
                <span className="rows__value">Python + Speech APIs</span>
              </li>
              <li>
                <span className="rows__name">Telemetry</span>
                <span className="rows__value">OpenTelemetry spans</span>
              </li>
            </ul>
            <p>
              <a className="link" href="#stack">
                Inspect the twelve stack components
              </a>
            </p>
          </div>

          <div className="frame frame--split span-6 start-7">
            <div className="stage stage--fade-br">
              <div
                className="at-rise fit"
                style={{
                  ["--fit-max" as string]: "480px",
                  ["--ax" as string]: "max(24px, 50% - 240px)",
                  ["--ay" as string]: "48px",
                  ["--ay-sm" as string]: "24px",
                }}
              >
                <div className="ui ui-panel ui-term" data-ui="terminal-run">
                  <div className="ui-term__head">
                    <span className="ui-dots" aria-hidden="true">
                      <i />
                      <i />
                      <i />
                    </span>
                    <span className="ui-term__title">calvik/voice-bridge</span>
                    <span className="ui-meta">zsh</span>
                    <span className="ui-spacer" />
                    <span className="ui-chip ui-chip--plain ui-term__branch">
                      <svg
                        viewBox="0 0 16 16"
                        aria-hidden="true"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="1.5"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      >
                        <circle cx="5" cy="3.5" r="1.5" />
                        <circle cx="5" cy="12.5" r="1.5" />
                        <circle cx="11" cy="5.5" r="1.5" />
                        <path d="M5 5v6M11 7c0 2.6-6 1.8-6 4" />
                      </svg>
                      main
                    </span>
                  </div>
                  <div className="ui-term__screen" data-term-screen="">
                    <div className="ui-term__track" data-term-track="">
                      <div className="ui-term__ln ui-term__cmd">
                        <span className="ui-term__cwd">
                          ~/<span className="ui-term__up">calvik/</span>voice
                        </span>
                        <span className="ui-term__sig">$</span>
                        <span className="ui-term__typed" data-term-cmd="">
                          cargo test --workspace
                        </span>
                      </div>
                      <div
                        className="ui-term__ln ui-term__meter"
                        data-term-out=""
                        data-term-meter=""
                      >
                        <span
                          className="ui-term__bar"
                          style={{ ["--p" as string]: 1 }}
                        >
                          <i />
                        </span>
                        <span className="ui-term__count" data-term-count="">
                          4 of 4 crates
                        </span>
                      </div>
                      <div
                        className="ui-term__ln ui-term__log"
                        data-term-out=""
                        data-term-step=""
                      >
                        <svg
                          className="ui-term__tick"
                          viewBox="0 0 16 16"
                          aria-hidden="true"
                        >
                          <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                        </svg>
                        <span className="ui-term__path">
                          gateway/hmac_verify.rs
                        </span>
                        <span className="ui-term__n">18 tests</span>
                        <span className="ui-term__t">142ms</span>
                      </div>
                      <div
                        className="ui-term__ln ui-term__log"
                        data-term-out=""
                        data-term-step=""
                      >
                        <svg
                          className="ui-term__tick"
                          viewBox="0 0 16 16"
                          aria-hidden="true"
                        >
                          <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                        </svg>
                        <span className="ui-term__path">
                          outbox/nats_relay.rs
                        </span>
                        <span className="ui-term__n">24 tests</span>
                        <span className="ui-term__t">310ms</span>
                      </div>
                      <div
                        className="ui-term__ln ui-term__log"
                        data-term-out=""
                        data-term-step=""
                      >
                        <svg
                          className="ui-term__tick"
                          viewBox="0 0 16 16"
                          aria-hidden="true"
                        >
                          <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                        </svg>
                        <span className="ui-term__path">
                          sip/livekit_session.rs
                        </span>
                        <span className="ui-term__n">19 tests</span>
                        <span className="ui-term__t">490ms</span>
                      </div>
                      <div
                        className="ui-term__ln ui-term__log"
                        data-term-out=""
                        data-term-step=""
                      >
                        <svg
                          className="ui-term__tick"
                          viewBox="0 0 16 16"
                          aria-hidden="true"
                        >
                          <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                        </svg>
                        <span className="ui-term__path">
                          ledger/usage_rollup.rs
                        </span>
                        <span className="ui-term__n">27 tests</span>
                        <span className="ui-term__t">215ms</span>
                      </div>
                      <div
                        className="ui-term__ln ui-term__gap"
                        data-term-out=""
                        aria-hidden="true"
                      />
                      <div className="ui-term__ln ui-term__sum" data-term-out="">
                        <span className="ui-term__key">Crates</span>
                        <span className="ui-term__val">4 passed</span>
                        <span className="ui-term__dim">(4)</span>
                      </div>
                      <div className="ui-term__ln ui-term__sum" data-term-out="">
                        <span className="ui-term__key">Tests</span>
                        <span className="ui-term__val">88 passed</span>
                        <span className="ui-term__dim">(88)</span>
                      </div>
                      <div
                        className="ui-term__ln ui-term__done"
                        data-term-out=""
                        data-term-done=""
                      >
                        <span className="ui-term__ok">
                          <svg viewBox="0 0 16 16" aria-hidden="true">
                            <path d="m4.5 8.3 2.4 2.4 4.6-5" />
                          </svg>
                        </span>
                        <b>Done</b>
                        <span className="ui-term__dim">in 1.16s</span>
                      </div>
                    </div>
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
