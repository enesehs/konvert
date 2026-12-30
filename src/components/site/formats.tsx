"use client";

import * as React from "react";
import {
  FileAudio,
  FileImage,
  FileText,
  FileVideo,
  Captions,
  ArrowRight,
  Cpu,
  Layers,
  Workflow,
} from "lucide-react";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Container, Section } from "./section";
import { Reveal } from "./reveal";
import { useI18n } from "@/lib/i18n";

type CategoryKey = "image" | "video" | "audio" | "doc" | "subtitles";

export function Formats() {
  const { t } = useI18n();

  const categories: Array<{
    id: CategoryKey;
    icon: React.ComponentType<{ className?: string }>;
    engineTitle: string;
    engineDetails: string;
    conversions: Array<{
      from: string;
      to: string;
      engine: string;
      speed: string;
      param: string;
    }>;
  }> = [
    {
      id: "image",
      icon: FileImage,
      engineTitle: "image-rs, avifenc, ImageMagick, libjxl & rqrr",
      engineDetails: t.formats.engineDetails.image,
      conversions: [
        { from: "PNG", to: "AVIF", engine: "avifenc (-j threaded)", speed: "77ms (26.9×)", param: t.formats.params.hdrDecode },
        { from: "PNG", to: "BMP", engine: "image-rs (in-memory)", speed: "20ms", param: t.formats.params.losslessRgba },
        { from: "PNG", to: "ICO", engine: "image-rs (in-memory)", speed: "22ms", param: t.formats.params.extractMultiRes },
        { from: "PNG", to: "JPG", engine: "image-rs JpegEncoder", speed: "43ms", param: t.formats.params.exifStrip },
        { from: "PNG", to: "JXL", engine: "cjxl (libjxl)", speed: "64ms/img", param: t.formats.params.jxlNextGen },
        { from: "PNG", to: "WEBP", engine: "cwebp -mt / libwebp", speed: "89ms", param: t.formats.params.webOptimize },
        { from: "JPG", to: "JXL", engine: "cjxl (libjxl)", speed: "64ms/img", param: t.formats.params.jxlLossless },
        { from: "WEBP", to: "PNG", engine: "image-rs", speed: "~28ms", param: t.formats.params.losslessRgba },
        { from: "JPG", to: "WEBP", engine: "cwebp / libwebp", speed: "~75ms", param: t.formats.params.saving60 },
        { from: "SVG", to: "PNG", engine: "ImageMagick / rsvg-convert", speed: "~35ms", param: t.formats.params.dpiRender },
        { from: "HEIC", to: "JPG", engine: "ImageMagick (libheif)", speed: "~65ms", param: t.formats.params.appleDecode },
        { from: "GIF", to: "WEBP", engine: "ImageMagick", speed: "~55ms", param: t.formats.params.animatedFrames },
        { from: "JXL", to: "PNG", engine: "djxl / image-rs", speed: "~40ms", param: t.formats.params.losslessRgba },
        { from: "QR", to: "TXT", engine: "rqrr (Pure Rust)", speed: "~6ms", param: t.formats.params.qrDecodeOffline },
      ],
    },
    {
      id: "video",
      icon: FileVideo,
      engineTitle: "FFmpeg (CPU / VA-API / NVENC / SVT-AV1)",
      engineDetails: t.formats.engineDetails.video,
      conversions: [
        { from: "MP4", to: "WEBM", engine: "libvpx-vp9 / VA-API", speed: "~1.2s", param: t.formats.params.crf30Html5 },
        { from: "MKV", to: "MP4", engine: "libx264 / NVENC", speed: "~850ms", param: t.formats.params.universalH264 },
        { from: "MOV", to: "MP4", engine: "libx264 / VA-API", speed: "~850ms", param: t.formats.params.universalH264 },
        { from: "MP4", to: "3GP", engine: "libx264 baseline / AAC", speed: "~420ms", param: t.formats.params.threeGpMobile },
        { from: "MP4", to: "GIF", engine: "ffmpeg palettegen", speed: "~620ms", param: t.formats.params.fpsLoop },
        { from: "AVI", to: "MP4", engine: "libx264", speed: "~950ms", param: t.formats.params.modernMp4Container },
        { from: "MKV", to: "AV1", engine: "libsvtav1 / AV1 NVENC", speed: "~1.8s", param: t.formats.params.av1Opus },
        { from: "MP4", to: "MUTE", engine: "ffmpeg stream copy", speed: "~35ms", param: t.formats.params.muteStreamCopy },
      ],
    },
    {
      id: "audio",
      icon: FileAudio,
      engineTitle: "FFmpeg (LAME / libopus / FLAC / loudnorm)",
      engineDetails: t.formats.engineDetails.audio,
      conversions: [
        { from: "MP4", to: "MP3", engine: "libmp3lame", speed: "~110ms", param: t.formats.params.cbr320 },
        { from: "WAV", to: "MP3", engine: "libmp3lame", speed: "~85ms", param: t.formats.params.vbrV0 },
        { from: "FLAC", to: "MP3", engine: "libmp3lame", speed: "~120ms", param: t.formats.params.mobileCompatible },
        { from: "WAV", to: "FLAC", engine: "flac", speed: "~90ms", param: t.formats.params.bitPerfect },
        { from: "M4A", to: "MP3", engine: "libmp3lame", speed: "~75ms", param: t.formats.params.aacToMp3 },
        { from: "OGG", to: "MP3", engine: "libmp3lame", speed: "~65ms", param: t.formats.params.universalPlayer },
        { from: "MP3", to: "OPUS", engine: "libopus", speed: "~55ms", param: t.formats.params.opusUltraClear },
        { from: "AUDIO", to: "NORM", engine: "ffmpeg loudnorm", speed: "~95ms", param: t.formats.params.ebuR128Norm },
      ],
    },
    {
      id: "doc",
      icon: FileText,
      engineTitle: "Poppler, Ghostscript, qpdf & LibreOffice",
      engineDetails: t.formats.engineDetails.doc,
      conversions: [
        { from: "PDF", to: "PNG", engine: "pdftoppm", speed: `~65ms${t.formats.perPage}`, param: t.formats.params.antiAliased300 },
        { from: "PDF", to: "JPG", engine: "pdftoppm", speed: `~50ms${t.formats.perPage}`, param: t.formats.params.pageByPage },
        { from: "PDF", to: "SPLIT", engine: "qpdf / pdfseparate / gs", speed: "~40ms", param: t.formats.params.pdfSplitReorder },
        { from: "DOCX", to: "PDF", engine: "LibreOffice soffice", speed: "~180ms", param: t.formats.params.layoutPreserve },
        { from: "DOCX", to: "TXT", engine: "Native ZIP/XML", speed: "~5ms", param: t.formats.params.plainTextUtf8 },
        { from: "UDF", to: "PDF", engine: "Native XML + soffice", speed: "~90ms", param: t.formats.params.udfToPdf },
        { from: "UDF", to: "TXT", engine: "Native ZIP/XML", speed: "~5ms", param: t.formats.params.plainTextUtf8 },
      ],
    },
    {
      id: "subtitles",
      icon: Captions,
      engineTitle: "Pure Rust Subtitle Engine",
      engineDetails: t.formats.engineDetails.subtitles,
      conversions: [
        { from: "SRT", to: "TXT", engine: "Pure Rust parser", speed: "~2ms", param: t.formats.params.srtToTxt },
        { from: "VTT", to: "TXT", engine: "Pure Rust parser", speed: "~2ms", param: t.formats.params.srtToTxt },
        { from: "SRT", to: "VTT", engine: "Pure Rust parser", speed: "~2ms", param: t.formats.params.srtToVtt },
        { from: "VTT", to: "SRT", engine: "Pure Rust parser", speed: "~2ms", param: t.formats.params.vttToSrt },
      ],
    },
  ];

  return (
    <Section id="formatlar" className="relative border-b border-border bg-transparent">
      <Container>
        <Reveal>
          <div className="max-w-[720px]">
            <p className="font-mono text-[11px] font-semibold tracking-widest text-brand-strong uppercase">
              03 / {t.formats.badge}
            </p>
            <h2 className="mt-3 font-heading font-heading-expanded text-[1.95rem] font-bold tracking-tight text-foreground sm:text-[2.35rem]">
              {t.formats.title}
            </h2>
            <p className="mt-3 text-[15px] leading-relaxed text-muted-foreground sm:text-base">
              {t.formats.subtitle}
            </p>
          </div>
        </Reveal>
        <div className="mt-10">
          <Tabs defaultValue="image" className="w-full">
            <Reveal delay={0.05}>
              <TabsList className="flex h-auto w-full flex-wrap justify-start gap-1 rounded-[5px] border border-border bg-muted/50 p-1">
                {categories.map((cat) => {
                  const Icon = cat.icon;
                  return (
                    <TabsTrigger
                      key={cat.id}
                      value={cat.id}
                      className="flex items-center gap-2 rounded-[4px] px-3.5 py-1.5 font-sans text-[13px] font-medium transition-colors data-[state=active]:bg-brand data-[state=active]:text-white"
                    >
                      <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                      <span>{t.formats.tabs[cat.id]}</span>
                    </TabsTrigger>
                  );
                })}
              </TabsList>
            </Reveal>

            {categories.map((cat) => (
              <TabsContent key={cat.id} value={cat.id} className="mt-5 focus-visible:outline-none">
                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2 rounded-[5px] border border-border bg-muted/50 px-4 py-3 text-[13px]">
                  <div className="flex items-center gap-2 font-mono text-[12px] text-foreground font-semibold">
                    <Cpu className="h-3.5 w-3.5 text-brand-strong shrink-0" aria-hidden="true" />
                    <span>{t.formats.engineTag}: {cat.engineTitle}</span>
                  </div>
                  <span className="font-sans text-[13px] text-muted-foreground">
                    {cat.engineDetails}
                  </span>
                </div>
                <div className="mt-3 grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-2 gap-2.5">
                  {cat.conversions.map((conv) => (
                    <div
                      key={`${conv.from}-${conv.to}`}
                      className="surface-card flex items-center justify-between gap-2 rounded-[5px] px-4 py-3"
                    >
                      <div className="flex items-center gap-2 font-mono text-[12.5px] font-semibold">
                        <span className="text-foreground">{conv.from}</span>
                        <ArrowRight className="h-3 w-3 text-brand-strong" aria-hidden="true" />
                        <span className="text-brand-strong">{conv.to}</span>
                      </div>
                      <div className="flex items-center gap-3 text-[12px] text-muted-foreground">
                        <span className="font-sans">{conv.param}</span>
                        <span className="shrink-0 rounded-[3px] border border-border bg-muted px-2 py-0.5 font-mono text-[11px] font-medium text-foreground">
                          {conv.speed}
                        </span>
                      </div>
                    </div>
                  ))}
                </div>
              </TabsContent>
            ))}
          </Tabs>
        </div>

        <div className="mt-12 border-t border-border pt-8">
          <div className="flex items-center justify-between font-mono text-[11px] font-semibold text-brand-strong uppercase">
            <span className="flex items-center gap-1.5">
              <Layers className="h-3.5 w-3.5" aria-hidden="true" />
              {t.formats.profilesTitle}
            </span>
            <span className="text-muted-foreground/70 font-normal">
              CLI: --quality / --crf / --lossless
            </span>
          </div>

          <div className="mt-4 grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-4">
            {t.formats.profiles.map((profile) => (
              <div key={profile.name} className="surface-card flex flex-col justify-between rounded-[6px] p-5">
                <div>
                  <span className="font-mono text-[10.5px] font-semibold text-brand-strong uppercase tracking-wider">
                    {profile.label}
                  </span>
                  <h3 className="mt-2 font-sans text-[15.5px] font-semibold text-foreground">
                    {profile.name}
                  </h3>
                  <p className="mt-2 font-sans text-[13.5px] leading-relaxed text-muted-foreground">
                    {profile.desc}
                  </p>
                </div>
                <div className="mt-4 border-t border-border pt-2.5 font-mono text-[10.5px] text-muted-foreground">
                  {t.formats.defaultRayon}
                </div>
              </div>
            ))}
          </div>
        </div>

        <div className="mt-10 border-t border-border pt-8">
          <div className="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between font-mono text-[11px] font-semibold text-brand-strong uppercase">
            <span className="flex items-center gap-1.5">
              <Workflow className="h-3.5 w-3.5" aria-hidden="true" />
              {t.formats.capabilitiesTitle}
            </span>
            <span className="text-muted-foreground font-normal">
              {t.formats.capabilitiesTag}
            </span>
          </div>

          <div className="mt-4 grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
            {t.formats.capabilities.map((cap) => (
              <div key={cap.name} className="surface-card flex flex-col justify-between rounded-[6px] p-5">
                <div>
                  <span className="inline-block rounded-[3px] border border-border bg-muted px-2 py-0.5 font-mono text-[11px] font-semibold text-brand-strong">
                    {cap.flag}
                  </span>
                  <h3 className="mt-2.5 font-sans text-[15.5px] font-semibold text-foreground">
                    {cap.name}
                  </h3>
                  <p className="mt-2 font-sans text-[13.5px] leading-relaxed text-muted-foreground">
                    {cap.desc}
                  </p>
                </div>
              </div>
            ))}
          </div>
        </div>
      </Container>
    </Section>
  );
}
