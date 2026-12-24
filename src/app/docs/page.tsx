import type { Metadata } from "next";
import { ClosingFooter } from "@/components/ClosingFooter";
import { DocsGuide } from "@/components/DocsGuide";
import { Navbar } from "@/components/Navbar";

export const metadata: Metadata = {
  title: "Calvik — Installation & Run Guide",
  description:
    "Step-by-step instructions to install Calvik with one command, launch the Rust API, infrastructure, and Developer Console, and run CLI operations.",
};

export default function DocsPage() {
  return (
    <>
      <Navbar />
      <main id="top">
        <DocsGuide />
      </main>
      <ClosingFooter />
    </>
  );
}
