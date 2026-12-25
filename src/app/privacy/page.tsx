import type { Metadata } from "next";
import Link from "next/link";
import { Navbar } from "@/components/Navbar";
import { buildPageMetadata } from "@/lib/seo";

export const metadata: Metadata = buildPageMetadata({
  title: "Privacy Policy",
  description:
    "How self-hosted Calvik stores tenant API keys, routing metadata, recordings, and usage ledger entries.",
  path: "/privacy",
});

export default function PrivacyPage() {
  return (
    <>
      <Navbar />
      <main id="top">
        <section className="section" aria-labelledby="privacy-h">
          <div className="wrap">
            <div className="section-head measure">
              <h1 id="privacy-h">Privacy policy</h1>
              <p className="t-lead">
                Calvik stores only tenant API keys, routing metadata, delivery state logs, and usage ledger entries required to dispatch communications and reconcile billing.
              </p>
            </div>
            <div className="stack-5 measure">
              <h2>Operational data and retention</h2>
              <p>
                Message payloads, call recordings, and transcripts remain inside your configured PostgreSQL database and S3 object bucket. Webhook delivery logs retain status codes and retry counters for debugging.
              </p>
              <h2>Third-party telecom and speech providers</h2>
              <p>
                When you route traffic through external SMS, WhatsApp, SIP trunk, or speech-to-text providers, payloads pass to those licensed providers under your configured provider credentials and retention terms.
              </p>
              <p>
                <Link className="link" href="/">
                  Return to Calvik overview
                </Link>
              </p>
            </div>
          </div>
        </section>
      </main>
    </>
  );
}
