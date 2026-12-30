"use client";

import * as React from "react";
import { Check, Copy, FileAudio, FileImage, FileText, FileVideo, Search, X } from "lucide-react";
import { Container, Section } from "./section";
import { Reveal } from "./reveal";
import { useI18n } from "@/lib/i18n";

const CATEGORIES = [
  {
    key: "images" as const,
    icon: FileImage,
    items: [
      { label: "HEIC → JPG", cmd: "konvert -t jpg photo.heic", keywords: "iphone apple photo" },
      { label: "HEIC → PNG", cmd: "konvert -t png photo.heic", keywords: "iphone apple lossless" },
      { label: "HEIC → PDF", cmd: "konvert -t pdf photo.heic", keywords: "iphone document" },
      { label: "WebP → PNG", cmd: "konvert -t png image.webp", keywords: "browser web" },
      { label: "WebP → JPG", cmd: "konvert -t jpg image.webp", keywords: "browser web" },
      { label: "PNG → WebP", cmd: "konvert -t webp image.png", keywords: "optimize compress web" },
      { label: "JPG → WebP", cmd: "konvert -t webp photo.jpg", keywords: "optimize compress web" },
      { label: "PNG → AVIF", cmd: "konvert -t avif image.png", keywords: "avifenc 77ms fast nextgen" },
      { label: "PNG → JXL", cmd: "konvert -t jxl --lossless image.png", keywords: "jpeg xl lossless cjxl" },
      { label: "PNG → JPG", cmd: "konvert -t jpg image.png", keywords: "jpeg flatten" },
      { label: "PNG → BMP", cmd: "konvert -t bmp image.png", keywords: "bitmap in-memory 20ms" },
      { label: "JPG → PDF", cmd: "konvert --merge-pdf a.jpg b.jpg", keywords: "merge document" },
      { label: "PNG → ICO", cmd: "konvert -t ico icon.png", keywords: "favicon icon 22ms" },
      { label: "SVG → PNG", cmd: "konvert -t png vector.svg", keywords: "vector render" },
    ],
  },
  {
    key: "video" as const,
    icon: FileVideo,
    items: [
      { label: "MKV → MP4", cmd: "konvert -t mp4 movie.mkv", keywords: "ffmpeg remux h264" },
      { label: "MOV → MP4", cmd: "konvert -t mp4 clip.mov", keywords: "apple quicktime iphone" },
      { label: "AVI → MP4", cmd: "konvert -t mp4 video.avi", keywords: "legacy video" },
      { label: "MP4 → WebM", cmd: "konvert -t webm clip.mp4", keywords: "vp9 html5 web" },
      { label: "MP4 → GIF", cmd: "konvert -t gif clip.mp4", keywords: "animation loop palette" },
      { label: "MP4 → MP3", cmd: "konvert -t mp3 video.mp4", keywords: "extract audio sound" },
      { label: "Discord Compress", cmd: "konvert -t discord clip.mp4", keywords: "10mb 8mb 20mb 2-pass size" },
      { label: "Email 25 MB", cmd: "konvert -t email_25mb clip.mp4", keywords: "attachment 2-pass size" },
      { label: "Mute Video", cmd: "konvert -t remove-audio clip.mp4", keywords: "silent strip audio lossless" },
    ],
  },
  {
    key: "audio" as const,
    icon: FileAudio,
    items: [
      { label: "WAV → MP3", cmd: "konvert -t mp3 track.wav", keywords: "audio music" },
      { label: "FLAC → MP3", cmd: "konvert -t mp3 track.flac", keywords: "lossless audio music" },
      { label: "WAV → Opus", cmd: "konvert -t opus voice.wav", keywords: "voice discord web" },
      { label: "FLAC → WAV", cmd: "konvert -t wav track.flac", keywords: "uncompressed pcm" },
      { label: "M4A → MP3", cmd: "konvert -t mp3 audio.m4a", keywords: "aac apple audio" },
      { label: "R128 Normalize", cmd: "konvert -t normalize podcast.wav", keywords: "loudnorm volume podcast" },
    ],
  },
  {
    key: "docs" as const,
    icon: FileText,
    items: [
      { label: "PDF Compress", cmd: "konvert -t compress file.pdf", keywords: "ghostscript shrink size" },
      { label: "PDF Merge", cmd: "konvert --merge-pdf 1.pdf 2.pdf", keywords: "combine join" },
      { label: "PDF Split", cmd: "konvert --split-pdf file.pdf", keywords: "pages separate qpdf" },
      { label: "PDF → PNG", cmd: "konvert -t png file.pdf", keywords: "pdftoppm render pages" },
      { label: "DOCX → PDF", cmd: "konvert -t pdf report.docx", keywords: "word office libreoffice" },
      { label: "UDF → PDF (UYAP)", cmd: "konvert -t pdf dilekce.udf", keywords: "uyap turkiye hukuk mahkeme" },
      { label: "UDF → TXT", cmd: "konvert -t txt dilekce.udf", keywords: "uyap text xml" },
      { label: "SRT → VTT", cmd: "konvert -t vtt subs.srt", keywords: "subtitle webvtt caption" },
      { label: "SRT / VTT → TXT", cmd: "konvert -t txt subs.srt", keywords: "subtitle plain text transcript" },
    ],
  },
];

export function PopularConversions() {
  const { t } = useI18n();
  const [copiedCmd, setCopiedCmd] = React.useState<string | null>(null);
  const [query, setQuery] = React.useState<string>("");

  const handleCopy = (cmd: string) => {
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      navigator.clipboard.writeText(cmd).catch(() => {});
    }
    setCopiedCmd(cmd);
    setTimeout(() => {
      setCopiedCmd((prev) => (prev === cmd ? null : prev));
    }, 1500);
  };

  const normalizedQuery = query.trim().toLowerCase();

  const filteredCategories = React.useMemo(() => {
    if (!normalizedQuery) return CATEGORIES;
    return CATEGORIES.map((cat) => ({
      ...cat,
      items: cat.items.filter((item) =>
        `${item.label} ${item.cmd} ${item.keywords}`.toLowerCase().includes(normalizedQuery)
      ),
    })).filter((cat) => cat.items.length > 0);
  }, [normalizedQuery]);

  const totalMatches = filteredCategories.reduce((acc, c) => acc + c.items.length, 0);

  return (
    <Section id="donusumler" className="relative border-b border-border bg-transparent">
      <Container>
        <Reveal>
          <div className="flex flex-col justify-between gap-5 lg:flex-row lg:items-end">
            <div className="max-w-[720px]">
              <p className="font-mono text-[11px] font-semibold tracking-widest text-brand-strong uppercase">
                05 / {t.popularConversions.badge}
              </p>
              <h2 className="mt-3 font-heading font-heading-expanded text-[1.95rem] font-bold tracking-tight text-foreground sm:text-[2.35rem]">
                {t.popularConversions.title}
              </h2>
              <p className="mt-3 font-sans text-[15.5px] leading-relaxed text-muted-foreground">
                {t.popularConversions.subtitle}
              </p>
            </div>

            {/* Instant Search Filter */}
            <div className="relative w-full lg:w-[320px] shrink-0">
              <Search
                className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-muted-foreground"
                aria-hidden="true"
              />
              <input
                type="search"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={t.popularConversions.searchPlaceholder}
                aria-label={t.popularConversions.searchPlaceholder}
                className="h-10 w-full rounded-[5px] border border-border bg-card pl-9 pr-16 font-sans text-[13.5px] text-foreground placeholder:text-muted-foreground/80 focus:border-brand focus:outline-none focus:ring-2 focus:ring-brand/25 transition-colors"
              />
              <div className="absolute right-2.5 top-1/2 flex -translate-y-1/2 items-center gap-1.5">
                {normalizedQuery && (
                  <>
                    <span className="rounded-[3px] bg-muted px-1.5 py-0.5 font-mono text-[10.5px] font-semibold text-foreground tabular-nums">
                      {totalMatches}
                    </span>
                    <button
                      type="button"
                      onClick={() => setQuery("")}
                      aria-label="Clear search"
                      className="rounded-[3px] p-0.5 text-muted-foreground hover:bg-muted hover:text-foreground cursor-pointer"
                    >
                      <X className="h-3.5 w-3.5" aria-hidden="true" />
                    </button>
                  </>
                )}
              </div>
            </div>
          </div>
        </Reveal>

        {filteredCategories.length === 0 ? (
          <div className="surface-card mt-8 rounded-[6px] p-8 text-center">
            <p className="font-sans text-[14.5px] text-muted-foreground">
              {t.popularConversions.noResults}
            </p>
          </div>
        ) : (
          <div className="mt-10 grid grid-cols-1 gap-5 md:grid-cols-2">
            {filteredCategories.map((cat, idx) => {
              const Icon = cat.icon;
              return (
                <Reveal key={cat.key} delay={0.04 * idx}>
                  <div className="surface-card h-full rounded-[6px] p-6">
                    <div className="flex items-center gap-2 border-b border-border pb-3">
                      <Icon className="h-4 w-4 text-brand-strong" aria-hidden="true" />
                      <h3 className="font-sans text-[14.5px] font-semibold text-foreground">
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
                            className="group inline-flex items-center gap-1.5 rounded-[4px] border border-border bg-background/80 px-3 py-1.5 font-mono text-[12px] font-medium text-foreground transition-colors hover:border-brand/60 hover:bg-brand/10 cursor-pointer"
                          >
                            <span>{item.label}</span>
                            {isCopied ? (
                              <Check className="h-3.5 w-3.5 text-emerald-500" aria-hidden="true" />
                            ) : (
                              <Copy
                                className="h-3 w-3 text-muted-foreground opacity-75 transition-opacity group-hover:text-brand-strong group-hover:opacity-100"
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
        )}

        <p className="mt-5 font-sans text-[13px] text-muted-foreground">
          {t.popularConversions.footnote}
        </p>
      </Container>
    </Section>
  );
}
