import type { Metadata } from "next";
import { SiteHeader } from "@/components/site/site-header";
import { RoadmapContent } from "@/components/site/roadmap-content";
import { SiteFooter } from "@/components/site/site-footer";
import { MobileCta } from "@/components/site/mobile-cta";

const ROADMAP_URL = "https://enesehs.dev/konvert/roadmap";

export const metadata: Metadata = {
  title: "Roadmap",
  description:
    "Explore Konvert's shipped v0.6.3 release (26.9x faster AVIF, 9-language parity, comment-preserving TOML) and planned v0.7.0 milestones.",
  alternates: {
    canonical: ROADMAP_URL,
  },
  openGraph: {
    title: "Roadmap — Konvert",
    description:
      "Track Konvert releases from v0.6.3 performance & security milestones to planned v0.7.0 pipeline presets, clipboard/drop-zone, and Flathub publishing.",
    url: ROADMAP_URL,
    siteName: "Konvert",
    type: "website",
  },
  twitter: {
    card: "summary_large_image",
    title: "Roadmap — Konvert",
    description:
      "Track Konvert releases from v0.6.3 performance milestones to planned v0.7.0 features.",
  },
};

const breadcrumbJsonLd = {
  "@context": "https://schema.org",
  "@type": "BreadcrumbList",
  itemListElement: [
    {
      "@type": "ListItem",
      position: 1,
      name: "Konvert",
      item: "https://enesehs.dev/konvert/",
    },
    {
      "@type": "ListItem",
      position: 2,
      name: "Roadmap",
      item: ROADMAP_URL,
    },
  ],
};

export default function RoadmapPage() {
  return (
    <>
      <script
        type="application/ld+json"
        dangerouslySetInnerHTML={{ __html: JSON.stringify(breadcrumbJsonLd) }}
      />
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
