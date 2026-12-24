import Link from "next/link";

export function ClosingFooter() {
  return (
    <footer
      className="footer closing footer--dark ground-inverse"
      id="contact"
      aria-labelledby="close-h"
    >
      <div className="wrap">
        <div className="closing__cta close--type">
          <div className="section-head">
            <h2 id="close-h">Deploy Calvik on your stack</h2>
            <p>
              Start in the evaluation sandbox or request the Docker bundle for
              your Linux VPS.
            </p>
          </div>
          <a className="btn btn--primary btn--xl btn--wide" href="#access">
            Request API access
            <svg className="m-arrow" viewBox="0 0 12 12" aria-hidden="true">
              <path className="m-arrow__stem" d="M1 6h8" />
              <path className="m-arrow__head" d="M4.5 2.5 8 6l-3.5 3.5" />
            </svg>
          </a>
        </div>

        <div className="closing__links">
          <div className="grid">
            <div className="span-4 stack-4">
              <a className="nav__logo" href="#top">
                <span className="mark" data-mark="arc" aria-hidden="true" />
                Calvik
              </a>
              <p className="footer__lede">
                Voice and messaging orchestration for AI products.
              </p>
            </div>
            <div className="span-2 footer__col">
              <h3>Product</h3>
              <ul>
                <li>
                  <a href="#console">Console</a>
                </li>
                <li>
                  <a href="#features">Four layers</a>
                </li>
                <li>
                  <a href="#voice-ai">Voice AI</a>
                </li>
              </ul>
            </div>
            <div className="span-2 footer__col">
              <h3>Stack</h3>
              <ul>
                <li>
                  <a href="#stack">Core backend</a>
                </li>
                <li>
                  <a href="#stack">Infrastructure</a>
                </li>
                <li>
                  <a href="#stack">LiveKit SIP</a>
                </li>
              </ul>
            </div>
            <div className="span-2 footer__col">
              <h3>Deployment</h3>
              <ul>
                <li>
                  <a href="#install">One-line install</a>
                </li>
                <li>
                  <a href="#pricing">Cloud Sandbox</a>
                </li>
                <li>
                  <a href="#pricing">Linux VPS</a>
                </li>
                <li>
                  <a href="#access">API access</a>
                </li>
              </ul>
            </div>
            <div className="span-2 footer__col">
              <h3>Company</h3>
              <ul>
                <li>
                  <a href="#faq">Questions</a>
                </li>
                <li>
                  <a href="#contact">Contact</a>
                </li>
              </ul>
            </div>
          </div>

          <div className="footer__legal">
            <span className="footer__copy-links">
              <span>&copy; 2026 Calvik</span>
              <Link href="/privacy">Privacy</Link>
              <Link href="/terms">Terms</Link>
            </span>
            <div className="socials" />
            <span className="credits">
              Product names and logos are trademarks of their owners.
            </span>
          </div>
        </div>
      </div>
    </footer>
  );
}
