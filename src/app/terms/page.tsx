import type { Metadata } from "next";
import Link from "next/link";
import { Navbar } from "@/components/Navbar";
import { buildPageMetadata } from "@/lib/seo";

export const metadata: Metadata = buildPageMetadata({
  title: "Terms of Service",
  description:
    "Carrier compliance, sender registration, and metered usage terms for the Calvik orchestration software.",
  path: "/terms",
});

export default function TermsPage() {
  return (
    <>
      <Navbar />
      <main id="top">
        <section className="section" aria-labelledby="terms-h">
          <div className="wrap">
            <div className="section-head measure">
              <h1 id="terms-h">Terms of service</h1>
              <p className="t-lead">
                Calvik provides communications orchestration software and developer APIs layered over licensed carrier and speech providers.
              </p>
            </div>
            <div className="stack-5 measure">
              <h2>Carrier compliance and sender registration</h2>
              <p>
                Tenants are responsible for local sender registration, opt-out handling, call recording consent, and compliance rules required by their destination telecom jurisdictions.
              </p>
              <h2>Metered usage and spend limits</h2>
              <p>
                Usage is recorded in an append-only tenant ledger by message segment, call minute, and verification event. Spend caps and rate limits enforce configured workspace thresholds.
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
