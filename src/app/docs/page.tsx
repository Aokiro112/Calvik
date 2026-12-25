import type { Metadata } from "next";
import { ClosingFooter } from "@/components/ClosingFooter";
import { DocsGuide } from "@/components/DocsGuide";
import { JsonLd } from "@/components/JsonLd";
import { Navbar } from "@/components/Navbar";
import { buildDocsJsonLd, buildPageMetadata } from "@/lib/seo";

export const metadata: Metadata = buildPageMetadata({
  title: "Installation & Run Guide",
  description:
    "Step-by-step instructions to install Calvik with one command, launch the Rust API, infrastructure, and Developer Console, and run CLI operations.",
  path: "/docs",
});

export default function DocsPage() {
  return (
    <>
      <JsonLd data={buildDocsJsonLd()} />
      <Navbar />
      <main id="top">
        <DocsGuide />
      </main>
      <ClosingFooter />
    </>
  );
}
