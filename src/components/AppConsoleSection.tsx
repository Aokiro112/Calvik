const SESSION_ROWS = [
  {
    initials: "CB",
    tone: "1",
    who: "Clinic Bot",
    sub: "Inbound LiveKit SIP · trunk #4102",
    status: "Live SIP",
    statusClass: "ui-win__st is-you",
    age: "now",
  },
  {
    initials: "SL",
    tone: "3",
    who: "Support Line",
    sub: "WhatsApp utility · #msg_9042",
    status: "Delivered",
    statusClass: "ui-win__st is-done",
    age: "2m",
  },
  {
    initials: "OR",
    tone: "4",
    who: "Order Desk",
    sub: "Outbound SMS · route #2014",
    status: "Delivered",
    statusClass: "ui-win__st is-done",
    age: "5m",
  },
  {
    initials: "DL",
    tone: "2",
    who: "Billing Sync",
    sub: "Webhook POST · retry attempt 2",
    status: "Retrying",
    statusClass: "ui-win__st",
    age: "9m",
  },
  {
    initials: "VA",
    tone: "5",
    who: "Verify Flow",
    sub: "OTP channel fallback · WhatsApp",
    status: "Verified",
    statusClass: "ui-win__st is-done",
    age: "14m",
  },
  {
    initials: "IV",
    tone: "3",
    who: "IVR Router",
    sub: "DTMF gather · transfer to agent",
    status: "Live SIP",
    statusClass: "ui-win__st is-you",
    age: "18m",
  },
  {
    initials: "S3",
    tone: "1",
    who: "Call Archive",
    sub: "WAV upload · s3://calvik-media/88",
    status: "Stored",
    statusClass: "ui-win__st is-done",
    age: "22m",
  },
  {
    initials: "PG",
    tone: "4",
    who: "Tenant Ledger",
    sub: "Append usage rollup · CSV ready",
    status: "Settled",
    statusClass: "ui-win__st is-done",
    age: "27m",
  },
  {
    initials: "OT",
    tone: "2",
    who: "Trace Export",
    sub: "OpenTelemetry span · 38 ms p95",
    status: "Settled",
    statusClass: "ui-win__st is-done",
    age: "34m",
  },
];

export function AppConsoleSection() {
  return (
    <section className="section" id="console" aria-labelledby="console-h">
      <div className="wrap">
        <div className="grid">
          <div className="span-5">
            <h2 id="console-h">Calvik voice and messaging console</h2>
          </div>
          <div className="span-6 start-7 stack-4">
            <p className="t-lead">
              Every API request writes a durable state transition in PostgreSQL.
              Track carrier callbacks, live SIP calls, and agent transcripts in
              one console.
            </p>
            <p>
              <a className="link" href="#features">
                Explore the four core layers
              </a>
            </p>
          </div>
        </div>

        <div
          className="ui app fill"
          role="img"
          aria-label="Calvik tenant console showing session rows on the left and a live voice agent thread on the right"
          data-ui-pause-host=""
        >
          <div className="app__pane app__pane--list" aria-hidden="true">
            <div
              className="ui ui-panel ui-win"
              data-ui="window"
              data-open="Live SIP"
              data-work="Retrying"
              data-done="Delivered"
            >
              <div className="ui-win__bar">
                <span className="ui-dots" aria-hidden="true">
                  <i />
                  <i />
                  <i />
                </span>
                <span className="ui-win__crumb">
                  Calvik <i>/</i> <b>Sessions</b>
                </span>
                <span className="ui-spacer" />
                <span className="ui-win__search" aria-hidden="true">
                  <svg className="ui-icon" viewBox="0 0 16 16">
                    <circle cx="7" cy="7" r="4.5" />
                    <path d="m10.5 10.5 3 3" />
                  </svg>
                  <span className="ui-win__ph">Search</span>
                  <span className="ui-kbd">/</span>
                </span>
              </div>
              <div className="ui-win__body">
                <nav className="ui-win__side" aria-hidden="true">
                  <span className="ui-win__nav is-on">
                    <svg className="ui-icon" viewBox="0 0 16 16">
                      <path d="M2.5 9h3l1 1.5h3l1-1.5h3" />
                      <path d="M2.5 9 4 3.5h8L13.5 9v3.5h-11z" />
                    </svg>
                    Sessions<em>24</em>
                  </span>
                  <span className="ui-win__nav">
                    <svg className="ui-icon" viewBox="0 0 16 16">
                      <circle cx="8" cy="6" r="2.5" />
                      <path d="M3.5 13.5c.6-2.3 2.4-3.5 4.5-3.5s3.9 1.2 4.5 3.5" />
                    </svg>
                    SIP Calls<em>6</em>
                  </span>
                  <span className="ui-win__nav">
                    <svg className="ui-icon" viewBox="0 0 16 16">
                      <circle cx="8" cy="8" r="5.5" />
                      <path d="M8 5v3l2 1.5" />
                    </svg>
                    Retries<em>3</em>
                  </span>
                  <span className="ui-win__nav">
                    <svg className="ui-icon" viewBox="0 0 16 16">
                      <path d="m3.5 8.4 2.8 2.8 6.2-6.4" />
                    </svg>
                    Settled
                  </span>
                  <span className="ui-win__label">Streams</span>
                  <span className="ui-win__nav">
                    <span className="ui-win__hash">#</span>sip-trunk
                  </span>
                  <span className="ui-win__nav">
                    <span className="ui-win__hash">#</span>webhooks
                  </span>
                </nav>
                <div className="ui-win__main">
                  <div className="ui-win__cols" aria-hidden="true">
                    <span>Tenant</span>
                    <span>Event</span>
                    <span>Status</span>
                    <span>Age</span>
                  </div>
                  <ul className="ui-win__rows">
                    {SESSION_ROWS.map((row) => (
                      <li className="ui-win__row" data-row="" key={row.who}>
                        <span className="ui-avatar" data-tone={row.tone}>
                          {row.initials}
                        </span>
                        <span className="ui-win__who">{row.who}</span>
                        <span className="ui-win__sub">{row.sub}</span>
                        <span className={row.statusClass} data-st="">
                          {row.status}
                        </span>
                        <span className="ui-win__age">{row.age}</span>
                      </li>
                    ))}
                  </ul>
                </div>
              </div>
            </div>
          </div>

          <div className="app__pane app__pane--open" aria-hidden="true">
            <div className="ui ui-panel ui-chat" data-ui="chat">
              <div className="ui-head">
                <span className="ui-agent" aria-hidden="true" />
                <div className="ui-title">Clinic Agent · SIP #call_418</div>
                <span className="ui-chat__online">Live</span>
                <span className="ui-spacer" />
              </div>
              <div className="ui-chat__body">
                <div className="ui-chat__day">Today, 14:12 IST</div>
                <div className="ui-msg ui-msg--me" data-chat-q="">
                  <span className="ui-msg__text">
                    Move my Friday check-up to 10:00 and text me the gate code.
                  </span>
                </div>
                <div className="ui-msg ui-msg--bot" data-chat-a="">
                  <span className="ui-agent ui-msg__av" aria-hidden="true" />
                  <span className="ui-msg__col">
                    <span className="ui-chat__typing" aria-hidden="true">
                      <i />
                      <i />
                      <i />
                    </span>
                    <span className="ui-chat__answer">
                      Rescheduled to Friday at <b>10:00</b>. Confirmation SMS
                      queued via message <b>#msg_9042</b>.
                    </span>
                    <span className="ui-chat__srcs">
                      <span className="ui-chat__src">
                        <img
                          src="/assets/icons/livekit.svg"
                          alt=""
                          width={13}
                          height={13}
                          loading="lazy"
                          decoding="async"
                          style={{ width: "13px", height: "13px" }}
                        />
                        LiveKit SIP
                      </span>
                      <span className="ui-chat__src">
                        <img
                          src="/assets/icons/rust.svg"
                          alt=""
                          width={13}
                          height={13}
                          loading="lazy"
                          decoding="async"
                          style={{ width: "13px", height: "13px" }}
                        />
                        Axum /v1/messages
                      </span>
                    </span>
                  </span>
                </div>
                <div className="ui-msg ui-msg--me">
                  <span className="ui-msg__text">
                    Got the SMS confirmation for Friday at 10:00, thank you.
                  </span>
                </div>
              </div>
              <div className="ui-chat__input">
                <span className="ui-chat__ph">Send event or test prompt</span>
                <span className="ui-chat__send" aria-hidden="true">
                  <svg viewBox="0 0 16 16" width="14" height="14">
                    <path
                      d="M8 13V3.5M3.8 7.5 8 3.3l4.2 4.2"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="1.7"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    />
                  </svg>
                </span>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
