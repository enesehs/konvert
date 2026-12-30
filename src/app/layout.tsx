import type { Metadata, Viewport } from "next";
import localFont from "next/font/local";
import "./globals.css";
import { ThemeProvider } from "@/components/theme-provider";
import { I18nProvider } from "@/lib/i18n";
import { en } from "@/lib/i18n/en";

const monaSans = localFont({
  src: "../../public/MonaSansVF.woff2",
  variable: "--font-mona-sans",
  display: "swap",
});

const basePath = process.env.NEXT_PUBLIC_BASE_PATH || "";
const SITE_URL = "https://enesehs.dev/konvert";
const OG_IMAGE =
  "https://raw.githubusercontent.com/enesehs/konvert/main/docs/media/hero.webp";

export const viewport: Viewport = {
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: "#fafaf8" },
    { media: "(prefers-color-scheme: dark)", color: "#0b0f19" },
  ],
  width: "device-width",
  initialScale: 1,
};

export const metadata: Metadata = {
  metadataBase: new URL("https://enesehs.dev"),
  title: {
    default: "Konvert — Fast Offline Right-Click File Converter for Linux",
    template: "%s | Konvert",
  },
  description:
    "Convert and optimize 35+ image, video, audio, document, and subtitle formats offline from Dolphin, Nautilus, Nemo, and Thunar. Rust-powered, zero idle RAM, 27x faster AVIF in v0.6.3.",
  applicationName: "Konvert",
  category: "utilities",
  keywords: [
    "Konvert",
    "Linux file converter",
    "right click file converter Linux",
    "offline file converter",
    "KDE Dolphin file converter",
    "GNOME Nautilus converter",
    "Cinnamon Nemo action converter",
    "XFCE Thunar converter",
    "batch image converter Linux",
    "WebP AVIF JXL converter Linux",
    "FFmpeg right click GUI",
    "UYAP UDF to PDF Linux",
    "Rust file converter",
    "open source GPLv3",
    "privacy first converter",
    "zero telemetry",
  ],
  authors: [{ name: "Enes Hacısağır", url: "https://enesehs.dev" }],
  creator: "enesehs",
  publisher: "Konvert Project",
  alternates: {
    canonical: `${SITE_URL}/`,
  },
  robots: {
    index: true,
    follow: true,
    googleBot: {
      index: true,
      follow: true,
      "max-image-preview": "large",
      "max-snippet": -1,
      "max-video-preview": -1,
    },
  },
  icons: {
    icon: `${basePath}/konvert.svg`,
    apple: `${basePath}/konvert.svg`,
  },
  openGraph: {
    title: "Konvert — Fast Offline Right-Click File Converter for Linux",
    description:
      "Native, lightweight, 100% offline file converter for Dolphin, Nautilus, Nemo, and Thunar. Powered by Rust + Rayon with zero idle RAM and 27x faster AVIF conversion in v0.6.3.",
    url: `${SITE_URL}/`,
    siteName: "Konvert",
    type: "website",
    locale: "en_US",
    alternateLocale: ["tr_TR", "de_DE"],
    images: [
      {
        url: OG_IMAGE,
        width: 1200,
        height: 630,
        alt: "Konvert — Fast offline right-click file converter for Linux",
      },
    ],
  },
  twitter: {
    card: "summary_large_image",
    title: "Konvert — Fast Offline Right-Click File Converter for Linux",
    description:
      "Convert 35+ formats offline from your Linux file manager context menu. Zero idle RAM, Rust-powered speed, GPL-3.0-or-later.",
    images: [OG_IMAGE],
    creator: "@enesehs",
  },
  other: {
    "darkreader-lock": "true",
  },
};

const jsonLd = {
  "@context": "https://schema.org",
  "@graph": [
    {
      "@type": "WebSite",
      "@id": `${SITE_URL}/#website`,
      url: `${SITE_URL}/`,
      name: "Konvert",
      description:
        "Fast, offline, open-source right-click file converter and optimizer for Linux desktops.",
      inLanguage: ["en", "tr", "de"],
      publisher: {
        "@type": "Person",
        name: "Enes Hacısağır",
        url: "https://enesehs.dev",
      },
    },
    {
      "@type": "SoftwareApplication",
      "@id": `${SITE_URL}/#software`,
      name: "Konvert",
      applicationCategory: "UtilitiesApplication",
      operatingSystem: "Linux",
      softwareVersion: "0.6.3",
      dateModified: "2026-12-30",
      url: `${SITE_URL}/`,
      downloadUrl: "https://github.com/enesehs/konvert/releases/latest",
      codeRepository: "https://github.com/enesehs/konvert",
      license: "https://www.gnu.org/licenses/gpl-3.0.html",
      isAccessibleForFree: true,
      screenshot: OG_IMAGE,
      description:
        "Convert and compress 35+ image, video, audio, document, and subtitle formats offline from Dolphin, Nautilus, Nemo, and Thunar with zero idle RAM.",
      offers: {
        "@type": "Offer",
        price: "0",
        priceCurrency: "USD",
      },
      author: {
        "@type": "Person",
        name: "Enes Hacısağır",
        url: "https://enesehs.dev",
      },
      featureList: [
        "Right-click integration for KDE Dolphin (KF6), GNOME Nautilus, Cinnamon Nemo, and XFCE Thunar",
        "100% offline processing with zero telemetry and 0 MB idle RAM",
        "Multi-threaded Rust + Rayon batch conversion with per-job thread budgeting",
        "Hybrid avifenc fast path for 26.9x faster 1080p AVIF encoding",
        "Direct in-memory BMP, ICO, and JPEG encoding via image-rs",
        "Two-pass target-size video compression for Discord and email",
        "Native PDF merge/split/reorder and Turkish UYAP .udf document conversion",
        "Offline QR code decoding and .srt/.vtt subtitle conversion",
      ],
    },
    {
      "@type": "FAQPage",
      "@id": `${SITE_URL}/#faq`,
      mainEntity: en.faq.items.map((item) => ({
        "@type": "Question",
        name: item.q,
        acceptedAnswer: {
          "@type": "Answer",
          text: item.a,
        },
      })),
    },
  ],
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="en" suppressHydrationWarning className={monaSans.variable}>
      <body
        suppressHydrationWarning
        className="font-sans antialiased bg-background text-foreground min-h-screen flex flex-col overflow-x-clip"
      >
        <script
          type="application/ld+json"
          dangerouslySetInnerHTML={{ __html: JSON.stringify(jsonLd) }}
        />
        <a
          href="#main"
          className="skip-link bg-brand px-4 py-2 text-sm font-medium text-primary-foreground"
        >
          Skip to content
        </a>
        <ThemeProvider>
          <I18nProvider>{children}</I18nProvider>
        </ThemeProvider>
      </body>
    </html>
  );
}
