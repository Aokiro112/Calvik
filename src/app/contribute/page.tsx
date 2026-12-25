import type { Metadata } from "next";
import { ClosingFooter } from "@/components/ClosingFooter";
import { ContributeGuide } from "@/components/ContributeGuide";
import { Navbar } from "@/components/Navbar";

export const metadata: Metadata = {
  title: "Calvik — Contribute & GitHub Repository",
  description:
    "Access the Calvik open-source GitHub repository, fork the codebase, run tests locally, and submit pull requests.",
};

export default function ContributePage() {
  return (
    <>
      <Navbar />
      <main id="top">
        <ContributeGuide />
      </main>
      <ClosingFooter />
    </>
  );
}
