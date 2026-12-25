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
              Run the full self-hosted communications stack on Linux, macOS, or
              Windows with one command.
            </p>
          </div>
          <Link className="btn btn--primary btn--xl btn--wide" href="/docs">
            Read Install &amp; Run Guide
            <svg className="m-arrow" viewBox="0 0 12 12" aria-hidden="true">
              <path className="m-arrow__stem" d="M1 6h8" />
              <path className="m-arrow__head" d="M4.5 2.5 8 6l-3.5 3.5" />
            </svg>
          </Link>
        </div>

        <div className="closing__links">
          <div className="grid">
            <div className="span-4 stack-4">
              <Link className="nav__logo" href="/">
                <span className="mark" data-mark="arc" aria-hidden="true" />
                Calvik
              </Link>
              <p className="footer__lede">
                Voice and messaging orchestration for AI products.
              </p>
            </div>
            <div className="span-2 footer__col">
              <h3>Product</h3>
              <ul>
                <li>
                  <Link href="/#console">Console</Link>
                </li>
                <li>
                  <Link href="/#features">Four layers</Link>
                </li>
                <li>
                  <Link href="/#voice-ai">Voice AI</Link>
                </li>
              </ul>
            </div>
            <div className="span-2 footer__col">
              <h3>Stack</h3>
              <ul>
                <li>
                  <Link href="/#stack">Core backend</Link>
                </li>
                <li>
                  <Link href="/#stack">Infrastructure</Link>
                </li>
                <li>
                  <Link href="/#stack">LiveKit SIP</Link>
                </li>
              </ul>
            </div>
            <div className="span-2 footer__col">
              <h3>Deployment</h3>
              <ul>
                <li>
                  <Link href="/docs">Install &amp; Run Guide</Link>
                </li>
                <li>
                  <Link href="/#install">One-line install</Link>
                </li>
                <li>
                  <Link href="/#faq">Carrier &amp; licensing</Link>
                </li>
              </ul>
            </div>
            <div className="span-2 footer__col">
              <h3>Open Source</h3>
              <ul>
                <li>
                  <Link href="/contribute">Contribute guide</Link>
                </li>
                <li>
                  <a
                    href="https://github.com/Aokiro112/Calvik"
                    target="_blank"
                    rel="noopener noreferrer"
                  >
                    GitHub repository
                  </a>
                </li>
                <li>
                  <a
                    href="https://github.com/Aokiro112/Calvik/issues"
                    target="_blank"
                    rel="noopener noreferrer"
                  >
                    Issues &amp; PRs
                  </a>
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
