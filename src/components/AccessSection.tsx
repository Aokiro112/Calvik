export function AccessSection() {
  return (
    <section className="section" id="access" aria-labelledby="access-h">
      <div className="wrap">
        <div className="grid">
          <div className="span-5 stack-5">
            <h2 id="access-h">Request Calvik API access</h2>
            <p className="t-lead">
              Share your target channel and deployment setup. Sandbox keys and
              Docker installation notes go out within one business day.
            </p>
            <ul className="rows">
              <li>
                <span className="rows__name">API interface</span>
                <span className="rows__value">REST + WebSockets</span>
              </li>
              <li>
                <span className="rows__name">Webhook signing</span>
                <span className="rows__value">HMAC-SHA256</span>
              </li>
              <li>
                <span className="rows__name">Target runtime</span>
                <span className="rows__value">Linux VPS · Docker</span>
              </li>
            </ul>
            <div className="ui ui-panel ui-code" data-ui="code" data-ui-still="">
              <div className="ui-code__tabs">
                <span className="ui-code__tab is-on"><i className="ui-code__lang">TS</i>send.ts</span>
                <span className="ui-spacer" />
                <span className="ui-chip ui-chip--plain ui-code__chip" data-code-chip="">v1 API</span>
              </div>
              <pre className="ui-code__pre"><code>
                <span className="ui-code__ln" data-n="1"><span className="k">const</span> res = <span className="k">await</span> <span className="f">fetch</span>(<span className="s">&quot;/v1/messages&quot;</span>, {"{"}</span>
                <span className="ui-code__ln is-mark" data-n="2">  method: <span className="s">&quot;POST&quot;</span>,</span>
                <span className="ui-code__ln" data-n="3">  headers: {"{"}</span>
                <span className="ui-code__ln" data-n="4">    <span className="s">&quot;X-Calvik-Key&quot;</span>: key,</span>
                <span className="ui-code__ln" data-n="5">    <span className="s">&quot;Idempotency-Key&quot;</span>: <span className="s">&quot;ord_42&quot;</span></span>
                <span className="ui-code__ln" data-n="6">  {"}"},</span>
                <span className="ui-code__ln" data-n="7">  body: <span className="f">JSON.stringify</span>({"{"} channel: <span className="s">&quot;sms&quot;</span> {"}"})</span>
                <span className="ui-code__ln" data-n="8">{"}"});</span>
              </code></pre>
            </div>
          </div>

          <div className="span-6 start-7 access-card">
            <form
              className="form"
              action="mailto:hello@calvik.example"
              method="post"
              encType="text/plain"
              data-endpoint=""
              data-sent="Your API access request is in. We reply within one business day."
              noValidate
            >
              <div className="field">
                <label htmlFor="f-name">Name</label>
                <input
                  id="f-name"
                  name="name"
                  type="text"
                  autoComplete="name"
                  required
                  aria-describedby="f-name-err"
                />
                <p className="field__error" id="f-name-err" hidden>
                  Write your name so we know who to address.
                </p>
              </div>
              <div className="field">
                <label htmlFor="f-email">Work email</label>
                <input
                  id="f-email"
                  name="email"
                  type="email"
                  autoComplete="email"
                  inputMode="email"
                  required
                  aria-describedby="f-email-err"
                />
                <p className="field__error" id="f-email-err" hidden>
                  Write a work email address with an @ symbol.
                </p>
              </div>
              <div className="field">
                <label htmlFor="f-deploy">Deployment target</label>
                <input
                  id="f-deploy"
                  name="deployment"
                  type="text"
                  autoComplete="off"
                  required
                  aria-describedby="f-deploy-err"
                />
                <p className="field__error" id="f-deploy-err" hidden>
                  Write Cloud Sandbox or Dedicated Linux VPS.
                </p>
              </div>
              <div className="field">
                <label htmlFor="f-workload">Primary workload</label>
                <input
                  id="f-workload"
                  name="workload"
                  type="text"
                  autoComplete="off"
                  required
                  aria-describedby="f-workload-err"
                />
                <p className="field__error" id="f-workload-err" hidden>
                  Write the main channel you need, such as voice SIP or SMS.
                </p>
              </div>
              <div className="field">
                <label htmlFor="f-volume">Monthly volume estimate</label>
                <input
                  id="f-volume"
                  name="volume"
                  type="text"
                  inputMode="numeric"
                  autoComplete="off"
                  required
                  aria-describedby="f-volume-err"
                />
                <p className="field__error" id="f-volume-err" hidden>
                  Write an approximate monthly call or message count.
                </p>
              </div>
              <div className="btn-row">
                <button className="btn btn--primary" type="submit">
                  Request API access
                </button>
              </div>
              <p className="form__status" role="status" data-form-status="" />
              <p className="t-small muted">
                We reply within one business day.
              </p>
            </form>
          </div>
        </div>
      </div>
    </section>
  );
}
