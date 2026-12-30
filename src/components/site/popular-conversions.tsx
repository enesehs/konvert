"use client";

import * as React from "react";
import { Check, Copy, FileAudio, FileImage, FileText, FileVideo } from "lucide-react";
import { Container, Section } from "./section";
import { Reveal } from "./reveal";
import { useI18n } from "@/lib/i18n";

const CATEGORIES = [
  {
    key: "images" as const,
    icon: FileImage,
    items: [
      { label: "HEIC → JPG", cmd: "konvert -t jpg photo.heic" },
      { label: "HEIC → PNG", cmd: "konvert -t png photo.heic" },
      { label: "HEIC → PDF", cmd: "konvert -t pdf photo.heic" },
      { label: "WebP → PNG", cmd: "konvert -t png image.webp" },
      { label: "WebP → JPG", cmd: "konvert -t jpg image.webp" },
      { label: "PNG → WebP", cmd: "konvert -t webp image.png" },
      { label: "JPG → WebP", cmd: "konvert -t webp photo.jpg" },
      { label: "PNG → AVIF", cmd: "konvert -t avif image.png" },
      { label: "PNG → JXL", cmd: "konvert -t jxl --lossless image.png" },
      { label: "PNG → JPG", cmd: "konvert -t jpg image.png" },
      { label: "JPG → PDF", cmd: "konvert --merge-pdf a.jpg b.jpg" },
      { label: "PNG → ICO", cmd: "konvert -t ico icon.png" },
      { label: "SVG → PNG", cmd: "konvert -t png vector.svg" },
    ],
  },
  {
    key: "video" as const,
    icon: FileVideo,
    items: [
      { label: "MKV → MP4", cmd: "konvert -t mp4 movie.mkv" },
      { label: "MOV → MP4", cmd: "konvert -t mp4 clip.mov" },
      { label: "AVI → MP4", cmd: "konvert -t mp4 video.avi" },
      { label: "MP4 → WebM", cmd: "konvert -t webm clip.mp4" },
      { label: "MP4 → GIF", cmd: "konvert -t gif clip.mp4" },
      { label: "MP4 → MP3", cmd: "konvert -t mp3 video.mp4" },
      { label: "Discord Compress", cmd: "konvert -t discord clip.mp4" },
      { label: "Email 25 MB", cmd: "konvert -t email_25mb clip.mp4" },
      { label: "Mute Video", cmd: "konvert -t remove-audio clip.mp4" },
    ],
  },
  {
    key: "audio" as const,
    icon: FileAudio,
    items: [
      { label: "WAV → MP3", cmd: "konvert -t mp3 track.wav" },
      { label: "FLAC → MP3", cmd: "konvert -t mp3 track.flac" },
      { label: "WAV → Opus", cmd: "konvert -t opus voice.wav" },
      { label: "FLAC → WAV", cmd: "konvert -t wav track.flac" },
      { label: "M4A → MP3", cmd: "konvert -t mp3 audio.m4a" },
      { label: "R128 Normalize", cmd: "konvert -t normalize podcast.wav" },
    ],
  },
  {
    key: "docs" as const,
    icon: FileText,
    items: [
      { label: "PDF Compress", cmd: "konvert -t compress file.pdf" },
      { label: "PDF Merge", cmd: "konvert --merge-pdf 1.pdf 2.pdf" },
      { label: "PDF Split", cmd: "konvert --split-pdf file.pdf" },
      { label: "PDF → PNG", cmd: "konvert -t png file.pdf" },
      { label: "DOCX → PDF", cmd: "konvert -t pdf report.docx" },
      { label: "UDF → PDF (UYAP)", cmd: "konvert -t pdf dilekce.udf" },
      { label: "UDF → TXT", cmd: "konvert -t txt dilekce.udf" },
      { label: "SRT → VTT", cmd: "konvert -t vtt subs.srt" },
      { label: "SRT / VTT → TXT", cmd: "konvert -t txt subs.srt" },
    ],
  },
];

export function PopularConversions() {
  const { t } = useI18n();
  const [copiedCmd, setCopiedCmd] = React.useState<string | null>(null);

  const handleCopy = (cmd: string) => {
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      navigator.clipboard.writeText(cmd).catch(() => {});
    }
    setCopiedCmd(cmd);
    setTimeout(() => {
      setCopiedCmd((prev) => (prev === cmd ? null : prev));
    }, 1500);
  };

  return (
    <Section id="donusumler" className="relative border-b border-border bg-transparent">
      <Container>
        <Reveal>
          <div className="max-w-[760px]">
            <p className="font-mono text-[11px] font-semibold tracking-widest text-brand-strong uppercase">
              05 / {t.popularConversions.badge}
            </p>
            <h2 className="mt-3 font-heading font-heading-expanded text-[1.95rem] font-bold tracking-tight text-foreground sm:text-[2.35rem]">
              {t.popularConversions.title}
            </h2>
            <p className="mt-3 text-[15px] leading-relaxed text-muted-foreground sm:text-base">
              {t.popularConversions.subtitle}
            </p>
          </div>
        </Reveal>

        <div className="mt-10 grid grid-cols-1 gap-6 md:grid-cols-2">
          {CATEGORIES.map((cat, idx) => {
            const Icon = cat.icon;
            return (
              <Reveal key={cat.key} delay={0.04 * idx}>
                <div className="h-full rounded-[2px] border border-border bg-card p-6">
                  <div className="flex items-center gap-2 border-b border-border pb-3">
                    <Icon className="h-4 w-4 text-brand-strong" aria-hidden="true" />
                    <h3 className="font-mono text-[12.5px] font-semibold uppercase tracking-wide text-foreground">
                      {t.popularConversions.categories[cat.key]}
                    </h3>
                  </div>
                  <div className="mt-4 flex flex-wrap gap-2">
                    {cat.items.map((item) => {
                      const isCopied = copiedCmd === item.cmd;
                      return (
                        <button
                          key={item.label}
                          type="button"
                          onClick={() => handleCopy(item.cmd)}
                          title={`${t.popularConversions.copyHint}: ${item.cmd}`}
                          className="group inline-flex items-center gap-1.5 rounded-[2px] border border-border bg-background/70 px-2.5 py-1.5 font-mono text-[11.5px] text-foreground transition-colors hover:border-brand/50 hover:bg-muted"
                        >
                          <span>{item.label}</span>
                          {isCopied ? (
                            <Check className="h-3 w-3 text-emerald-500" aria-hidden="true" />
                          ) : (
                            <Copy
                              className="h-3 w-3 text-muted-foreground/60 opacity-70 transition-opacity group-hover:opacity-100"
                              aria-hidden="true"
                            />
                          )}
                        </button>
                      );
                    })}
                  </div>
                </div>
              </Reveal>
            );
          })}
        </div>

        <p className="mt-5 font-mono text-[11px] text-muted-foreground">
          {t.popularConversions.footnote}
        </p>
      </Container>
    </Section>
  );
}
