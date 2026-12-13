import type { Metadata } from "next";
import { SiteHeader } from "@/components/site/site-header";
import { RoadmapContent } from "@/components/site/roadmap-content";
import { SiteFooter } from "@/components/site/site-footer";
import { MobileCta } from "@/components/site/mobile-cta";

export const metadata: Metadata = {
  title: "Roadmap — Konvert",
  description:
    "Explore Konvert's shipped v0.6.0 features, v0.6.1 security & reliability hardening, and v0.7.0 planned milestones.",
};

export default function RoadmapPage() {
  return (
    <>
      <SiteHeader />
      <main id="main" className="relative flex-1">
        <div className="pointer-events-none absolute inset-0 -z-10 overflow-hidden">
          <div className="absolute top-0 left-1/2 -translate-x-1/2 h-[640px] w-full max-w-[1240px] bg-[radial-gradient(ellipse_75%_50%_at_50%_0%,rgba(0,126,191,0.12),rgba(107,74,255,0.04)_50%,transparent_75%)] dark:bg-[radial-gradient(ellipse_75%_50%_at_50%_0%,rgba(0,126,191,0.22),rgba(107,74,255,0.07)_50%,transparent_75%)]" />
          <div className="absolute inset-0 [background-image:linear-gradient(to_right,rgba(0,0,0,0.035)_1px,transparent_1px),linear-gradient(to_bottom,rgba(0,0,0,0.035)_1px,transparent_1px)] dark:[background-image:linear-gradient(to_right,rgba(255,255,255,0.025)_1px,transparent_1px),linear-gradient(to_bottom,rgba(255,255,255,0.025)_1px,transparent_1px)] [background-size:48px_48px] [mask-image:radial-gradient(ellipse_85%_75%_at_50%_35%,black_40%,transparent_90%)]" />
        </div>
        <RoadmapContent />
      </main>
      <SiteFooter />
      <MobileCta />
    </>
  );
}
