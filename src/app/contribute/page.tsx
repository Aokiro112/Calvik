import type { Metadata } from "next";
import { ClosingFooter } from "@/components/ClosingFooter";
import { ContributeGuide } from "@/components/ContributeGuide";
import { JsonLd } from "@/components/JsonLd";
import { Navbar } from "@/components/Navbar";
import { buildContributeJsonLd, buildPageMetadata } from "@/lib/seo";

export const metadata: Metadata = buildPageMetadata({
  title: "Contribute & GitHub Repository",
  description:
    "Access the Calvik open-source GitHub repository, fork the codebase, run Rust, Next.js Console, and Python agent tests locally, and submit pull requests.",
  path: "/contribute",
});

export default function ContributePage() {
  return (
    <>
      <JsonLd data={buildContributeJsonLd()} />
      <Navbar />
      <main id="top">
        <ContributeGuide />
      </main>
      <ClosingFooter />
    </>
  );
}
