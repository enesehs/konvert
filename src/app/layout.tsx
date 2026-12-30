import type { Metadata, Viewport } from "next";
import localFont from "next/font/local";
import "./globals.css";
import { ThemeProvider } from "@/components/theme-provider";
import { I18nProvider } from "@/lib/i18n";
import { VersionProvider } from "@/lib/version";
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
    "CloudConvert offline alternative",
    "Convertio alternative Linux",
    "KDE Dolphin file converter",
    "GNOME Nautilus converter",
    "Cinnamon Nemo action converter",
    "XFCE Thunar converter",
    "HEIC to JPG Linux",
    "HEIC to PNG offline",
    "HEIC to PDF Linux",
    "WebP to PNG converter",
    "WebP to JPG offline",
    "PNG to WebP batch",
    "PNG to AVIF fast",
    "PNG to JXL lossless",
    "MKV to MP4 Linux",
    "MOV to MP4 offline",
    "AVI to MP4 FFmpeg",
    "MP4 to WebM",
    "MP4 to GIF Linux",
    "MP4 to MP3 extract audio",
    "compress video for Discord Linux",
    "WAV to MP3 Linux",
    "FLAC to MP3 batch",
    "WAV to Opus",
    "PDF compress offline Linux",
    "PDF merge split Linux",
    "PDF to PNG",
    "DOCX to PDF Linux",
    "UYAP UDF to PDF Linux",
    "UDF PDF çevirme",
    "SRT to VTT converter",
    "SRT to TXT offline",
    "FFmpeg right click GUI",
    "ImageMagick GUI Linux",
    "Rust file converter",
    "open source GPLv3",
    "privacy first converter",
    "zero telemetry",
  ],
  authors: [{ name: "Enes Hacısağır", url: "https://enesehs.dev" }],
  creator: "enesehs",
  publisher: "Konvert Project",
  manifest: `${basePath}/manifest.webmanifest`,
  alternates: {
    canonical: `${SITE_URL}/`,
    types: {
      "text/plain": `${SITE_URL}/llms.txt`,
    },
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
        "100% offline processing with zero telemetry and 0 MB idle RAM (CloudConvert / Convertio offline alternative)",
        "HEIC to JPG/PNG/PDF, WebP to PNG/JPG, PNG to WebP/AVIF/JXL, JPG to PDF, SVG to PNG, PNG to ICO",
        "MKV/MOV/AVI to MP4, MP4 to WebM/GIF/MP3, two-pass Discord and 25 MB email video compression, lossless mute",
        "WAV/FLAC/M4A to MP3/Opus/FLAC/WAV with EBU R128 loudness normalization",
        "PDF compress/merge/split/reorder/to-PNG, DOCX to PDF, and Turkish UYAP .udf to PDF/TXT",
        "SRT/VTT subtitle conversion and offline QR code decoding",
        "Hybrid avifenc fast path for 26.9x faster 1080p AVIF encoding and in-memory BMP/ICO/JPEG via image-rs",
      ],
      knowsAbout: [
        "HEIC to JPG",
        "WebP to PNG",
        "PNG to AVIF",
        "PNG to JXL",
        "MKV to MP4",
        "MOV to MP4",
        "MP4 to GIF",
        "FLAC to MP3",
        "PDF Compression",
        "UYAP UDF to PDF",
        "FFmpeg",
        "ImageMagick",
        "KDE Dolphin",
      ],
    },
    {
      "@type": "HowTo",
      "@id": `${SITE_URL}/#howto`,
      name: "How to convert files offline by right-clicking on Linux",
      description:
        "Install Konvert and convert images, videos, audio, PDF, or UYAP UDF files directly from Dolphin, Nautilus, Nemo, or Thunar.",
      step: [
        {
          "@type": "HowToStep",
          position: 1,
          name: "Install Konvert",
          text: "Install konvert-bin from AUR, download the .deb/.rpm release package, or run the SHA-256 verified web-install.sh script.",
        },
        {
          "@type": "HowToStep",
          position: 2,
          name: "Verify tools and right-click menus",
          text: "Run konvert --doctor (and konvert --install-all if needed) to verify FFmpeg, ImageMagick, libjxl, Ghostscript, and file manager plugins.",
        },
        {
          "@type": "HowToStep",
          position: 3,
          name: "Right-click and convert offline",
          text: "Select one or more files in Dolphin, Nautilus, Nemo, or Thunar, open the Konvert menu, and pick the target format or compression preset.",
        },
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
          <VersionProvider>
            <I18nProvider>{children}</I18nProvider>
          </VersionProvider>
        </ThemeProvider>
      </body>
    </html>
  );
}
