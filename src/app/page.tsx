import type { Metadata } from "next";
import { AppConsoleSection } from "@/components/AppConsoleSection";
import { ClosingFooter } from "@/components/ClosingFooter";
import { FaqSection } from "@/components/FaqSection";
import { FeaturesGrid } from "@/components/FeaturesGrid";
import { HeroCollage } from "@/components/HeroCollage";
import { InstallSection } from "@/components/InstallSection";
import { JsonLd } from "@/components/JsonLd";
import { Navbar } from "@/components/Navbar";
import { StackIntegrations } from "@/components/StackIntegrations";
import { VoiceAiSection } from "@/components/VoiceAiSection";
import {
  buildHomeJsonLd,
  buildPageMetadata,
  DEFAULT_DESCRIPTION,
  DEFAULT_TITLE,
} from "@/lib/seo";

export const metadata: Metadata = buildPageMetadata({
  title: DEFAULT_TITLE,
  description: DEFAULT_DESCRIPTION,
  path: "/",
  absoluteTitle: true,
});

export default function HomePage() {
  return (
    <>
      <JsonLd data={buildHomeJsonLd()} />
      <Navbar />
      <main id="top">
        <HeroCollage />
        <AppConsoleSection />
        <FeaturesGrid />
        <VoiceAiSection />
        <StackIntegrations />
        <InstallSection />
        <FaqSection />
      </main>
      <ClosingFooter />
    </>
  );
}
