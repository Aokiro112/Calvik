"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";

export function Navbar() {
  const [menuOpen, setMenuOpen] = useState(false);
  const [productExpanded, setProductExpanded] = useState(false);
  const navRef = useRef<HTMLElement | null>(null);
  const toggleRef = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    document.body.classList.toggle("nav-locked", menuOpen);
    return () => {
      document.body.classList.remove("nav-locked");
    };
  }, [menuOpen]);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.key !== "Escape") return;
      if (menuOpen) {
        setMenuOpen(false);
        toggleRef.current?.focus();
      } else if (navRef.current?.contains(document.activeElement)) {
        (document.activeElement as HTMLElement | null)?.blur();
      }
    }
    const mq = window.matchMedia("(min-width: 1024px)");
    function onMediaChange(e: MediaQueryListEvent) {
      if (e.matches) {
        setMenuOpen(false);
        setProductExpanded(false);
      }
    }
    document.addEventListener("keydown", onKeyDown);
    mq.addEventListener("change", onMediaChange);
    return () => {
      document.removeEventListener("keydown", onKeyDown);
      mq.removeEventListener("change", onMediaChange);
    };
  }, [menuOpen]);

  function handleNavClick(e: React.MouseEvent<HTMLElement>) {
    if (!menuOpen) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("a[href]")) {
      setMenuOpen(false);
    }
  }

  return (
    <header
      ref={navRef}
      className={`nav${menuOpen ? " is-open" : ""}`}
      data-nav-managed="react"
      onClick={handleNavClick}
    >
      <div className="wrap nav__bar">
        <a className="skip-link" href="#top">
          Skip to content
        </a>
        <Link className="nav__logo" href="/">
          <span className="mark" data-mark="arc" aria-hidden="true" />
          Calvik
        </Link>
        <nav className="nav__links" aria-label="Main">
          <div className={`nav__item${productExpanded ? " is-expanded" : ""}`}>
            <Link className="nav__link" href="/#console">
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
            </Link>
            <button
              className="nav__expand"
              type="button"
              aria-label="Show Product links"
              aria-expanded={productExpanded}
              onClick={() => setProductExpanded((prev) => !prev)}
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path
                  d="M4 6l4 4 4-4"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.6"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
              </svg>
            </button>
            <div className="nav__menu">
              <div className="wrap grid">
                <div className="menu-col span-3">
                  <p className="t-label">Orchestration</p>
                  <Link href="/#console">
                    Tenant console
                    <span>Sessions, calls, and callbacks</span>
                  </Link>
                  <Link href="/#features">
                    Outbox and queues
                    <span>NATS JetStream retries and DLQ</span>
                  </Link>
                  <Link href="/#voice-ai">
                    LiveKit SIP bridge
                    <span>PSTN calls to Python agents</span>
                  </Link>
                </div>
                <div className="menu-col span-3">
                  <p className="t-label">Governance</p>
                  <Link href="/#features">
                    Usage ledger
                    <span>Append-only metering and caps</span>
                  </Link>
                  <Link href="/#stack">
                    Tech stack
                    <span>Rust, PostgreSQL, Next.js, Docker</span>
                  </Link>
                  <Link href="/docs">
                    Install &amp; run guide
                    <span>One-line CLI, Docker &amp; source dev</span>
                  </Link>
                  <Link href="/contribute">
                    Contribute &amp; GitHub
                    <span>Source repo, tests &amp; pull requests</span>
                  </Link>
                </div>
                <Link className="menu-card span-3 start-10" href="/#features">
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
                </Link>
              </div>
            </div>
          </div>
          <div className="nav__item">
            <Link className="nav__link" href="/#stack">
              Stack
            </Link>
          </div>
          <div className="nav__item">
            <Link className="nav__link" href="/#install">
              Install
            </Link>
          </div>
          <div className="nav__item">
            <Link className="nav__link" href="/docs">
              Docs
            </Link>
          </div>
          <div className="nav__item">
            <Link className="nav__link" href="/contribute">
              Contribute
            </Link>
          </div>
          <div className="nav__item">
            <Link className="nav__link" href="/#faq">
              Questions
            </Link>
          </div>
        </nav>
        <div className="nav__actions">
          <a
            className="nav__link"
            href="https://github.com/Aokiro112/Calvik"
            target="_blank"
            rel="noopener noreferrer"
          >
            GitHub
          </a>
          <a
            className="nav__link"
            href={process.env.NEXT_PUBLIC_CONSOLE_URL || "http://127.0.0.1:3002"}
          >
            Console
          </a>
          <Link className="btn btn--primary" href="/docs">
            Install &amp; Run
          </Link>
        </div>
        <button
          ref={toggleRef}
          className="nav__toggle"
          type="button"
          aria-expanded={menuOpen}
          aria-label="Menu"
          onClick={() => setMenuOpen((prev) => !prev)}
        >
          {menuOpen ? (
            <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
              <path
                d="M4 4l10 10M14 4L4 14"
                stroke="currentColor"
                strokeWidth="1.6"
                strokeLinecap="round"
              />
            </svg>
          ) : (
            <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
              <path
                d="M2 5h14M2 13h14"
                stroke="currentColor"
                strokeWidth="1.6"
                strokeLinecap="round"
              />
            </svg>
          )}
        </button>
      </div>
    </header>
  );
}
