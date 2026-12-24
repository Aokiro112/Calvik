import { AppConsoleSection } from "@/components/AppConsoleSection";
import { ClosingFooter } from "@/components/ClosingFooter";
import { FaqSection } from "@/components/FaqSection";
import { FeaturesGrid } from "@/components/FeaturesGrid";
import { HeroCollage } from "@/components/HeroCollage";
import { InstallSection } from "@/components/InstallSection";
import { Navbar } from "@/components/Navbar";
import { StackIntegrations } from "@/components/StackIntegrations";
import { VoiceAiSection } from "@/components/VoiceAiSection";

export default function HomePage() {
  return (
    <>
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
