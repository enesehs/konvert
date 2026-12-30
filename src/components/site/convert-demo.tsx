"use client";

import * as React from "react";
import {
  BadgeCheck,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  Columns2,
  Copy,
  Download,
  FileText,
  Film,
  Folder,
  FolderPlus,
  Globe,
  Home,
  Image as ImageIcon,
  Layers,
  LayoutGrid,
  Loader2,
  Menu,
  Minimize2,
  Monitor,
  Music,
  Pencil,
  RotateCcw,
  RotateCw,
  Scissors,
  Search,
  Share2,
  Shield,
  SlidersHorizontal,
  Trash2,
  User,
  VolumeX,
  X,
  Zap,
} from "lucide-react";
import { cn } from "@/lib/utils";
import { LogoMark } from "./logo-mark";

type ItemId = "folder" | "image" | "video";
type SubGroup = "convert" | "compress" | "tools" | null;
type Phase = "idle" | "converting" | "done";

interface DolphinItem {
  id: ItemId;
  name: string;
  shortName: string;
  mimeLabel: string;
  sizeLabel: string;
  openWith: string;
}

interface ActionSpec {
  id: string;
  label: string;
  extLabel?: string;
  outName: string;
  outSize: string;
  savedPct: number;
  time: string;
  engine: string;
}

const ITEMS: DolphinItem[] = [
  {
    id: "folder",
    name: "Batch Konvert",
    shortName: "Batch Konvert",
    mimeLabel: "Folder (8 PNG images)",
    sizeLabel: "19.2 MiB",
    openWith: "Open in New Tab",
  },
  {
    id: "image",
    name: "image_compressed.webp",
    shortName: "image_comp…\n.webp",
    mimeLabel: "WebP image, 1920×1080",
    sizeLabel: "2.4 MiB",
    openWith: "Open with Gwenview",
  },
  {
    id: "video",
    name: "beach_sunset.mp4",
    shortName: "beach_sun…\n.mp4",
    mimeLabel: "MPEG-4 video, 1080p",
    sizeLabel: "42.8 MiB",
    openWith: "Open with Haruna",
  },
];

const ACTIONS_BY_ITEM: Record<
  ItemId,
  {
    convert: ActionSpec[];
    compress: ActionSpec[];
    tools: ActionSpec[];
    quickAction: ActionSpec;
    directAction: { label: string; icon: "monitor" | "mute"; spec: ActionSpec };
  }
> = {
  image: {
    quickAction: {
      id: "img-avif",
      label: "AVIF",
      extLabel: ".avif",
      outName: "image_compressed.avif",
      outSize: "380 KiB",
      savedPct: 84,
      time: "77ms",
      engine: "avifenc",
    },
    convert: [
      {
        id: "img-avif",
        label: "Convert to AVIF",
        extLabel: "77ms",
        outName: "image_compressed.avif",
        outSize: "380 KiB",
        savedPct: 84,
        time: "77ms",
        engine: "avifenc",
      },
      {
        id: "img-jxl",
        label: "Convert to JXL",
        extLabel: "64ms",
        outName: "image_compressed.jxl",
        outSize: "520 KiB",
        savedPct: 78,
        time: "64ms",
        engine: "cjxl",
      },
      {
        id: "img-jpg",
        label: "Convert to JPG",
        extLabel: "43ms",
        outName: "image_compressed.jpg",
        outSize: "740 KiB",
        savedPct: 69,
        time: "43ms",
        engine: "image-rs",
      },
      {
        id: "img-png",
        label: "Convert to PNG",
        extLabel: "12ms",
        outName: "image_compressed.png",
        outSize: "1.6 MiB",
        savedPct: 33,
        time: "12ms",
        engine: "image-rs",
      },
      {
        id: "img-ico",
        label: "Convert to ICO",
        extLabel: "22ms",
        outName: "image_compressed.ico",
        outSize: "96 KiB",
        savedPct: 96,
        time: "22ms",
        engine: "image-rs",
      },
    ],
    compress: [
      {
        id: "img-web",
        label: "Web Optimize",
        extLabel: "89ms",
        outName: "image_compressed_web.webp",
        outSize: "410 KiB",
        savedPct: 83,
        time: "89ms",
        engine: "libwebp",
      },
      {
        id: "img-discord",
        label: "Discord Target (10 MB)",
        extLabel: "43ms",
        outName: "image_compressed_discord.jpg",
        outSize: "620 KiB",
        savedPct: 74,
        time: "43ms",
        engine: "image-rs",
      },
    ],
    tools: [
      {
        id: "img-strip",
        label: "Strip EXIF Metadata",
        extLabel: "8ms",
        outName: "image_compressed_clean.webp",
        outSize: "2.3 MiB",
        savedPct: 4,
        time: "8ms",
        engine: "magick",
      },
      {
        id: "img-pdf",
        label: "Merge to PDF",
        extLabel: "11ms",
        outName: "image_compressed.pdf",
        outSize: "890 KiB",
        savedPct: 63,
        time: "11ms",
        engine: "konvert",
      },
    ],
    directAction: {
      label: "Resize to 1080p",
      icon: "monitor",
      spec: {
        id: "img-1080p",
        label: "Resize to 1080p",
        outName: "image_compressed_1080p.webp",
        outSize: "690 KiB",
        savedPct: 71,
        time: "84ms",
        engine: "magick",
      },
    },
  },
  video: {
    quickAction: {
      id: "vid-discord",
      label: "Discord 10 MB",
      outName: "beach_sunset_discord.mp4",
      outSize: "9.4 MiB",
      savedPct: 78,
      time: "1.4s",
      engine: "ffmpeg · 2-pass",
    },
    convert: [
      {
        id: "vid-webm",
        label: "Convert to WebM",
        extLabel: "VP9",
        outName: "beach_sunset.webm",
        outSize: "14.2 MiB",
        savedPct: 67,
        time: "1.8s",
        engine: "ffmpeg",
      },
      {
        id: "vid-gif",
        label: "Convert to GIF",
        extLabel: "15fps",
        outName: "beach_sunset.gif",
        outSize: "4.8 MiB",
        savedPct: 89,
        time: "620ms",
        engine: "ffmpeg",
      },
      {
        id: "vid-mp3",
        label: "Extract Audio (MP3)",
        extLabel: "192k",
        outName: "beach_sunset.mp3",
        outSize: "1.9 MiB",
        savedPct: 95,
        time: "79ms",
        engine: "ffmpeg",
      },
    ],
    compress: [
      {
        id: "vid-discord",
        label: "Discord Target (10 MB)",
        extLabel: "2-pass",
        outName: "beach_sunset_discord.mp4",
        outSize: "9.4 MiB",
        savedPct: 78,
        time: "1.4s",
        engine: "ffmpeg · 2-pass",
      },
      {
        id: "vid-email",
        label: "Email Limit (25 MB)",
        extLabel: "2-pass",
        outName: "beach_sunset_email.mp4",
        outSize: "23.1 MiB",
        savedPct: 46,
        time: "1.1s",
        engine: "ffmpeg · 2-pass",
      },
    ],
    tools: [
      {
        id: "vid-strip",
        label: "Strip Container Tags",
        extLabel: "copy",
        outName: "beach_sunset_clean.mp4",
        outSize: "42.7 MiB",
        savedPct: 1,
        time: "76ms",
        engine: "ffmpeg · copy",
      },
    ],
    directAction: {
      label: "Remove Audio (Lossless)",
      icon: "mute",
      spec: {
        id: "vid-mute",
        label: "Remove Audio",
        outName: "beach_sunset_muted.mp4",
        outSize: "39.1 MiB",
        savedPct: 9,
        time: "74ms",
        engine: "ffmpeg · -c:v copy",
      },
    },
  },
  folder: {
    quickAction: {
      id: "batch-avif",
      label: "Batch AVIF (8×)",
      outName: "8 files → .avif",
      outSize: "3.1 MiB total",
      savedPct: 84,
      time: "257ms",
      engine: "rayon -j 4 · avifenc",
    },
    convert: [
      {
        id: "batch-avif",
        label: "Batch → AVIF (8×)",
        extLabel: "257ms",
        outName: "8 files → .avif",
        outSize: "3.1 MiB total",
        savedPct: 84,
        time: "257ms",
        engine: "rayon -j 4 · avifenc",
      },
      {
        id: "batch-webp",
        label: "Batch → WebP (8×)",
        extLabel: "189ms",
        outName: "8 files → .webp",
        outSize: "3.9 MiB total",
        savedPct: 80,
        time: "189ms",
        engine: "rayon -j 4 · libwebp",
      },
      {
        id: "batch-bmp",
        label: "Batch → BMP (8×)",
        extLabel: "41ms",
        outName: "8 files → .bmp",
        outSize: "47.4 MiB total",
        savedPct: 0,
        time: "41ms",
        engine: "rayon -j 4 · image-rs",
      },
    ],
    compress: [
      {
        id: "batch-web",
        label: "Web Optimize All (8×)",
        extLabel: "189ms",
        outName: "8 files optimized",
        outSize: "3.4 MiB total",
        savedPct: 82,
        time: "189ms",
        engine: "rayon -j 4",
      },
    ],
    tools: [
      {
        id: "batch-pdf",
        label: "Merge All to PDF",
        extLabel: "48ms",
        outName: "Batch_Konvert.pdf",
        outSize: "4.6 MiB",
        savedPct: 76,
        time: "48ms",
        engine: "konvert",
      },
    ],
    directAction: {
      label: "Resize All to 1080p",
      icon: "monitor",
      spec: {
        id: "batch-1080p",
        label: "Resize All to 1080p",
        outName: "8 files resized",
        outSize: "5.2 MiB total",
        savedPct: 73,
        time: "290ms",
        engine: "rayon -j 4",
      },
    },
  },
};

function FolderThumbnail() {
  return (
    <div className="relative mx-auto h-[58px] w-[66px]">
      <svg viewBox="0 0 66 58" className="h-full w-full drop-shadow-[0_3px_6px_rgba(0,0,0,0.45)]" aria-hidden="true">
        <path
          d="M4 10 C4 7.5 6 6 8.5 6 L24 6 L29 11 L57.5 11 C60 11 62 13 62 15.5 L62 50 C62 52.5 60 54 57.5 54 L8.5 54 C6 54 4 52.5 4 50 Z"
          fill="#2d8ad6"
        />
        <rect x="6" y="15" width="54" height="37" rx="3" fill="#3daee9" />
        {/* Mini photo collage preview like Dolphin folder thumbnails */}
        <rect x="9" y="17" width="22" height="15" rx="1.5" fill="#d8c3a5" />
        <rect x="11" y="21" width="6" height="11" fill="#493b33" />
        <rect x="19" y="19" width="9" height="13" fill="#705849" />
        <rect x="34" y="18" width="23" height="14" rx="1.5" fill="#89a8bf" />
        <path d="M34 28 L42 23 L50 27 L57 24 L57 32 L34 32 Z" fill="#3a5166" />
        <rect x="10" y="34" width="20" height="15" rx="1.5" fill="#c72a23" />
        <circle cx="20" cy="40" r="3" fill="#181b20" />
        <rect x="33" y="34" width="23" height="15" rx="1.5" fill="#6d8ea8" />
        <path d="M33 44 Q44 41 56 45 L56 49 L33 49 Z" fill="#2a3d4f" />
      </svg>
    </div>
  );
}

function PhotoThumbnail({ converted }: { converted?: boolean }) {
  return (
    <div
      className={cn(
        "relative mx-auto h-[62px] w-[52px] overflow-hidden rounded-[2px] border shadow-[0_3px_10px_rgba(0,0,0,0.5)] transition-all",
        converted ? "border-emerald-400/70" : "border-white/15"
      )}
    >
      {/* Warm Mediterranean stone facade echoing the real Dolphin screenshot */}
      <div className="absolute inset-0 bg-gradient-to-b from-[#b98a52] via-[#9a6b3b] to-[#4c3420]" />
      <div className="absolute inset-y-0 left-0 w-[34%] bg-[#2d2118]/85" />
      <div className="absolute top-[7px] left-[22px] h-[22px] w-[14px] rounded-t-[2px] bg-[#2a1f17] border border-[#6e4e2d]" />
      <div className="absolute top-[11px] left-[24px] h-[15px] w-[4px] bg-[#523924]" />
      <div className="absolute top-[11px] left-[30px] h-[15px] w-[4px] bg-[#523924]" />
      <div className="absolute bottom-0 left-[18px] h-[24px] w-[20px] rounded-t-[8px] bg-[#1d150f] border-t border-[#855e35]" />
      <div className="absolute top-[30px] right-[4px] h-[6px] w-[9px] rounded-full bg-[#3a2a1d]" />
      {converted && (
        <div className="absolute top-1 right-1 flex h-4 w-4 items-center justify-center rounded-full bg-emerald-500 text-white shadow">
          <Check className="h-2.5 w-2.5" strokeWidth={3} />
        </div>
      )}
    </div>
  );
}

function VideoThumbnail() {
  return (
    <div className="relative mx-auto flex h-[62px] w-[44px] items-stretch overflow-hidden rounded-[2px] bg-[#121417] border border-white/10 shadow-[0_3px_10px_rgba(0,0,0,0.5)]">
      {/* Left sprocket holes */}
      <div className="flex w-[6px] flex-col justify-between py-1 px-[1.5px] bg-[#111316]">
        {Array.from({ length: 7 }).map((_, i) => (
          <span key={i} className="block h-[4px] w-[3px] rounded-[0.5px] bg-[#d4d8df]/80" />
        ))}
      </div>
      {/* Sunset beach frame */}
      <div className="relative flex-1 bg-gradient-to-b from-[#6a7c8d] via-[#d7c0a3] to-[#595048]">
        <div className="absolute inset-x-0 top-[44%] h-[16%] bg-[#b89774]/70" />
        <div className="absolute inset-x-0 bottom-0 h-[36%] bg-gradient-to-b from-[#7a6b59] to-[#2e2924]" />
        <div className="absolute bottom-[11px] left-[5px] h-[7px] w-[8px] rounded-[1px] bg-[#a06d38]/80" />
        <div className="absolute bottom-[10px] right-[5px] h-[7px] w-[8px] rounded-[1px] bg-[#8d5c2c]/80" />
      </div>
      {/* Right sprocket holes */}
      <div className="flex w-[6px] flex-col justify-between py-1 px-[1.5px] bg-[#111316]">
        {Array.from({ length: 7 }).map((_, i) => (
          <span key={i} className="block h-[4px] w-[3px] rounded-[0.5px] bg-[#d4d8df]/80" />
        ))}
      </div>
    </div>
  );
}

export function ConvertDemo() {
  const frameRef = React.useRef<HTMLDivElement>(null);
  const [selectedId, setSelectedId] = React.useState<ItemId>("image");
  const [menuOpen, setMenuOpen] = React.useState<boolean>(true);
  const [konvertOpen, setKonvertOpen] = React.useState<boolean>(true);
  const [subGroup, setSubGroup] = React.useState<SubGroup>("convert");
  const [phase, setPhase] = React.useState<Phase>("idle");
  const [lastAction, setLastAction] = React.useState<ActionSpec | null>(null);
  const [pointerInside, setPointerInside] = React.useState<boolean>(false);
  const timerRef = React.useRef<ReturnType<typeof setTimeout> | null>(null);

  React.useEffect(() => {
    return () => {
      if (timerRef.current) clearTimeout(timerRef.current);
    };
  }, []);

  const selectedItem = ITEMS.find((item) => item.id === selectedId) ?? ITEMS[1];
  const itemActions = ACTIONS_BY_ITEM[selectedId];

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = frameRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    el.style.setProperty("--mx", `${e.clientX - rect.left}px`);
    el.style.setProperty("--my", `${e.clientY - rect.top}px`);
  };

  const selectFile = (id: ItemId, openMenu = true) => {
    if (timerRef.current) clearTimeout(timerRef.current);
    setSelectedId(id);
    setPhase("idle");
    setLastAction(null);
    setMenuOpen(openMenu);
    setKonvertOpen(openMenu);
    setSubGroup("convert");
  };

  const runAction = (spec: ActionSpec) => {
    if (phase === "converting") return;
    setLastAction(spec);
    setPhase("converting");
    setMenuOpen(false);
    setKonvertOpen(false);
    setSubGroup(null);

    const reduce =
      typeof window !== "undefined" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    if (timerRef.current) clearTimeout(timerRef.current);
    timerRef.current = setTimeout(() => {
      setPhase("done");
    }, reduce ? 120 : 620);
  };

  const resetDemo = () => {
    if (timerRef.current) clearTimeout(timerRef.current);
    setPhase("idle");
    setLastAction(null);
    setMenuOpen(true);
    setKonvertOpen(true);
    setSubGroup("convert");
  };

  const placesItems = [
    { label: "Home", icon: Home, active: false },
    { label: "Desktop", icon: Monitor, active: false },
    { label: "Documents", icon: FileText, active: false },
    { label: "Downloads", icon: Download, active: true },
    { label: "Pictures", icon: ImageIcon, active: false },
    { label: "Music", icon: Music, active: false },
    { label: "Videos", icon: Film, active: false },
    { label: "Trash", icon: Trash2, active: false },
  ];

  const activeSubActions =
    subGroup === "convert"
      ? itemActions.convert
      : subGroup === "compress"
        ? itemActions.compress
        : subGroup === "tools"
          ? itemActions.tools
          : [];

  return (
    <div
      ref={frameRef}
      onPointerMove={handlePointerMove}
      onPointerEnter={() => setPointerInside(true)}
      onPointerLeave={() => setPointerInside(false)}
      onContextMenu={(e) => {
        e.preventDefault();
        setMenuOpen(true);
        setKonvertOpen(true);
      }}
      data-busy={phase === "converting" ? "true" : "false"}
      className="dolphin-canvas group/win relative w-full select-none rounded-[10px] p-[1px]"
      style={
        {
          "--mx": "50%",
          "--my": "45%",
          background: pointerInside
            ? "radial-gradient(460px circle at var(--mx) var(--my), rgba(61,174,233,0.75), rgba(56,189,248,0.18) 42%, rgba(255,255,255,0.10) 72%)"
            : "linear-gradient(145deg, rgba(61,174,233,0.34), rgba(255,255,255,0.10) 45%, rgba(255,255,255,0.06))",
        } as React.CSSProperties
      }
    >
      {/* Subtle outer ambient aura on hover */}
      <div
        aria-hidden="true"
        className={cn(
          "pointer-events-none absolute -inset-2 -z-10 rounded-[14px] blur-2xl transition-opacity duration-300",
          pointerInside ? "opacity-100" : "opacity-40"
        )}
        style={{
          background:
            "radial-gradient(360px circle at var(--mx) var(--my), rgba(61,174,233,0.22), transparent 72%)",
        }}
      />

      {/* Authentic KDE Plasma 6 Breeze Dark Dolphin Window */}
      <div className="relative overflow-hidden rounded-[9px] bg-[#1b1e23] text-[#eff0f1] shadow-[0_24px_60px_-18px_rgba(0,0,0,0.75)]">
        {/* Mouse-tracking inner glass highlight */}
        <div
          aria-hidden="true"
          className={cn(
            "pointer-events-none absolute inset-0 z-10 transition-opacity duration-200",
            pointerInside ? "opacity-100" : "opacity-0"
          )}
          style={{
            background:
              "radial-gradient(320px circle at var(--mx) var(--my), rgba(61,174,233,0.09), transparent 65%)",
          }}
        />

        {/* Breeze Dark Titlebar */}
        <div className="flex h-8 items-center justify-between border-b border-[#2b2f37] bg-[#202328] px-3 text-[11.5px] text-[#cfd4dc]">
          <div className="flex items-center gap-1.5">
            <span className="inline-flex h-4 w-4 items-center justify-center rounded-[3px] bg-[#2b313a] text-[#3daee9]">
              <Folder className="h-2.5 w-2.5" aria-hidden="true" />
            </span>
          </div>
          <span className="font-sans text-[12px] font-medium tracking-[-0.01em] text-[#e3e6eb]">
            Downloads — Dolphin
          </span>
          <div className="flex items-center gap-2 text-[#9ea6b2]">
            <ChevronDown className="h-3 w-3" aria-hidden="true" />
            <ChevronUp className="h-3 w-3" aria-hidden="true" />
            <X className="h-3 w-3 hover:text-red-400" aria-hidden="true" />
          </div>
        </div>

        {/* Breeze Dark Toolbar */}
        <div className="flex h-9 items-center justify-between border-b border-[#2b2f37] bg-[#23262c] px-2.5 text-[12px] text-[#cfd4dc]">
          <div className="flex items-center gap-1.5">
            <ChevronLeft className="h-3.5 w-3.5 text-[#7f8794]" aria-hidden="true" />
            <ChevronRight className="h-3.5 w-3.5 text-[#58606d]" aria-hidden="true" />
            <div className="ml-1 flex items-center gap-0.5 rounded-[4px] bg-[#2c3038] px-1.5 py-1 text-[#d8dde6]">
              <LayoutGrid className="h-3.5 w-3.5" aria-hidden="true" />
              <ChevronDown className="h-2.5 w-2.5 text-[#9ea6b2]" aria-hidden="true" />
            </div>
            <div className="ml-1.5 flex items-center gap-1 font-sans text-[12px]">
              <ChevronRight className="h-3 w-3 text-[#7f8794]" aria-hidden="true" />
              <span className="font-semibold text-[#eff0f1]">Downloads</span>
            </div>
          </div>

          <div className="flex items-center gap-2.5 text-[#b5bcc7]">
            <span className="hidden items-center gap-1 text-[11.5px] sm:inline-flex">
              <Columns2 className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Split</span>
            </span>
            <Search className="h-3.5 w-3.5" aria-hidden="true" />
            <Menu className="h-3.5 w-3.5" aria-hidden="true" />
          </div>
        </div>

        {/* Main Body: Places Sidebar + Icon Grid */}
        <div className="relative flex min-h-[395px] sm:min-h-[415px]">
          {/* Progress bar on active conversion */}
          {phase === "converting" && (
            <div
              className="bar-fill absolute inset-x-0 top-0 z-40 h-[2.5px] bg-[#3daee9]"
              aria-hidden="true"
            />
          )}

          {/* Left Places Sidebar (matches real Dolphin) */}
          <aside className="hidden w-[114px] shrink-0 border-r border-[#2b2f37] bg-[#1c1f24] px-1.5 py-2 text-[11px] sm:block">
            <p className="px-1.5 pb-1 text-[10px] font-medium text-[#7c8491]">Places</p>
            <ul className="space-y-0.5">
              {placesItems.map((place) => {
                const Icon = place.icon;
                return (
                  <li
                    key={place.label}
                    className={cn(
                      "flex items-center gap-1.5 rounded-[4px] px-1.5 py-[3px] font-sans",
                      place.active
                        ? "bg-[#2e333c] text-[#f3f5f8] font-medium"
                        : "text-[#aeb5c0]"
                    )}
                  >
                    <Icon
                      className={cn(
                        "h-3 w-3 shrink-0",
                        place.active ? "text-[#3daee9]" : "text-[#87909e]"
                      )}
                      aria-hidden="true"
                    />
                    <span className="truncate">{place.label}</span>
                  </li>
                );
              })}
            </ul>

            <p className="mt-2.5 px-1.5 pb-1 text-[10px] font-medium text-[#7c8491]">Remote</p>
            <ul className="space-y-0.5 text-[#9ca4b0]">
              <li className="flex items-center gap-1.5 px-1.5 py-[2.5px]">
                <Globe className="h-3 w-3 text-[#7e8795]" aria-hidden="true" />
                <span>Network</span>
              </li>
              <li className="flex items-center gap-1.5 px-1.5 py-[2.5px]">
                <User className="h-3 w-3 text-[#7e8795]" aria-hidden="true" />
                <span>admin</span>
              </li>
            </ul>
          </aside>

          {/* Thin Breeze scrollbar divider */}
          <div className="hidden w-[6px] shrink-0 border-r border-[#262a31] bg-[#181b20] py-2 sm:flex justify-center">
            <span className="h-40 w-[3px] rounded-full bg-[#383e48]" />
          </div>

          {/* Main File Grid Canvas */}
          <div
            className="relative flex flex-1 flex-col justify-between bg-[#171a1f]"
            onClick={(e) => {
              if (e.target === e.currentTarget) {
                setMenuOpen(false);
                setKonvertOpen(false);
              }
            }}
          >
            {/* Files Grid */}
            <div className="grid grid-cols-3 gap-2 p-3.5 sm:flex sm:flex-wrap sm:items-start sm:gap-3">
              {ITEMS.map((item) => {
                const isSelected = selectedId === item.id;
                const isBusy = isSelected && phase === "converting";

                return (
                  <button
                    key={item.id}
                    type="button"
                    data-dolphin-action="true"
                    onClick={() => selectFile(item.id, true)}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      selectFile(item.id, true);
                    }}
                    className={cn(
                      "group/item relative flex w-full sm:w-[92px] flex-col items-center rounded-[5px] border px-1.5 py-2 text-center transition-all",
                      isSelected
                        ? "border-[#5d6676]/80 bg-[#2d323b]/85 shadow-[inset_0_0_0_1px_rgba(61,174,233,0.18)]"
                        : "border-transparent hover:border-white/10 hover:bg-white/[0.04]"
                    )}
                  >
                    {isBusy && (
                      <div className="absolute inset-0 z-10 flex items-center justify-center rounded-[5px] bg-[#171a1f]/70 backdrop-blur-[1px]">
                        <Loader2 className="h-5 w-5 animate-spin text-[#3daee9]" />
                      </div>
                    )}
                    {item.id === "folder" && <FolderThumbnail />}
                    {item.id === "image" && <PhotoThumbnail />}
                    {item.id === "video" && <VideoThumbnail />}
                    <span className="mt-1.5 block w-full break-words font-sans text-[11px] leading-[1.25] text-[#e3e6eb]">
                      {item.name}
                    </span>
                  </button>
                );
              })}

              {/* Newly Converted Output Item */}
              {phase === "done" && lastAction && (
                <div className="toast-in flex w-full sm:w-[96px] flex-col items-center rounded-[5px] border border-emerald-400/55 bg-emerald-500/12 px-1.5 py-2 text-center shadow-[0_0_18px_rgba(16,185,129,0.18)]">
                  {selectedId === "video" ? (
                    <VideoThumbnail />
                  ) : (
                    <PhotoThumbnail converted />
                  )}
                  <span className="mt-1.5 block w-full break-words font-sans text-[11px] font-medium leading-[1.25] text-emerald-300">
                    {lastAction.outName}
                  </span>
                  <span className="mt-0.5 font-mono text-[9.5px] text-emerald-400">
                    {lastAction.outSize}
                  </span>
                </div>
              )}
            </div>

            {/* Authentic KDE Breeze Dark Context Menu + Cascading Konvert Submenu */}
            {menuOpen && phase === "idle" && (
              <div className="relative z-30 mx-2.5 mb-2.5 flex flex-col gap-1.5 sm:pointer-events-auto sm:absolute sm:left-[72px] sm:top-[68px] sm:m-0 sm:flex-row sm:items-end sm:gap-0">
                {/* Primary Dolphin Context Menu */}
                <div
                  role="menu"
                  aria-label="Dolphin context menu"
                  className="w-full sm:w-[178px] rounded-[6px] border border-[#3a404b] bg-[#1e2127]/98 py-1 text-[11px] text-[#dde1e7] shadow-[0_14px_34px_rgba(0,0,0,0.68)] backdrop-blur-md"
                >
                  <div className="hidden sm:block">
                    <div className="flex items-center justify-between px-2.5 py-[3.5px] text-[#cfd4dc] hover:bg-white/[0.06]">
                      <span className="flex items-center gap-2 truncate">
                        <span className="h-2.5 w-2.5 rounded-full bg-pink-400/80 ring-2 ring-pink-300/30" />
                        <span className="truncate">{selectedItem.openWith}</span>
                      </span>
                    </div>
                    <div className="flex items-center justify-between px-2.5 py-[3.5px] text-[#b4bcc8] hover:bg-white/[0.06]">
                      <span className="flex items-center gap-2">
                        <LayoutGrid className="h-3 w-3 text-[#8a93a2]" />
                        <span>Open With</span>
                      </span>
                      <ChevronRight className="h-3 w-3 text-[#7e8795]" />
                    </div>
                    <div className="my-1 border-t border-[#2f343e]" />
                    <div className="flex items-center justify-between px-2.5 py-[3px] text-[#b4bcc8] hover:bg-white/[0.06]">
                      <span className="flex items-center gap-2">
                        <Scissors className="h-3 w-3 text-[#8a93a2]" />
                        <span>Cut</span>
                      </span>
                      <span className="font-mono text-[9.5px] text-[#7c8491]">Ctrl+X</span>
                    </div>
                    <div className="flex items-center justify-between px-2.5 py-[3px] text-[#b4bcc8] hover:bg-white/[0.06]">
                      <span className="flex items-center gap-2">
                        <Copy className="h-3 w-3 text-[#8a93a2]" />
                        <span>Copy</span>
                      </span>
                      <span className="font-mono text-[9.5px] text-[#7c8491]">Ctrl+C</span>
                    </div>
                    <div className="flex items-center justify-between px-2.5 py-[3px] text-[#b4bcc8] hover:bg-white/[0.06]">
                      <span className="flex items-center gap-2">
                        <Pencil className="h-3 w-3 text-[#8a93a2]" />
                        <span>Rename…</span>
                      </span>
                      <span className="font-mono text-[9.5px] text-[#7c8491]">F2</span>
                    </div>
                    <div className="my-1 border-t border-[#2f343e]" />
                    <div className="flex items-center justify-between px-2.5 py-[3px] text-[#b4bcc8] hover:bg-white/[0.06]">
                      <span className="flex items-center gap-2">
                        <Trash2 className="h-3 w-3 text-[#8a93a2]" />
                        <span>Move to Trash</span>
                      </span>
                      <span className="font-mono text-[9.5px] text-[#7c8491]">Del</span>
                    </div>
                    <div className="my-1 border-t border-[#2f343e]" />
                    <div className="flex items-center justify-between px-2.5 py-[3px] text-[#b4bcc8] hover:bg-white/[0.06]">
                      <span className="flex items-center gap-2">
                        <FolderPlus className="h-3 w-3 text-[#8a93a2]" />
                        <span>Move to New Folder…</span>
                      </span>
                    </div>
                    <div className="flex items-center justify-between px-2.5 py-[3px] text-[#b4bcc8] hover:bg-white/[0.06]">
                      <span className="flex items-center gap-2">
                        <Share2 className="h-3 w-3 text-[#8a93a2]" />
                        <span>Share</span>
                      </span>
                      <ChevronRight className="h-3 w-3 text-[#7e8795]" />
                    </div>
                  </div>

                  {/* Highlighted Konvert Trigger Row (exact match to screenshot) */}
                  <button
                    type="button"
                    role="menuitem"
                    data-dolphin-action="true"
                    onMouseEnter={() => setKonvertOpen(true)}
                    onClick={() => setKonvertOpen(true)}
                    className={cn(
                      "mx-1 flex w-[calc(100%-8px)] items-center justify-between rounded-[4px] border px-2 py-[4.5px] font-sans text-[11.5px] font-medium transition-colors",
                      konvertOpen
                        ? "border-[#3daee9]/55 bg-[#293545] text-white shadow-[0_0_12px_rgba(61,174,233,0.22)]"
                        : "border-transparent text-[#e3e6eb] hover:bg-[#2a313c]"
                    )}
                  >
                    <span className="flex items-center gap-2">
                      <LogoMark className="h-3.5 w-3.5 shrink-0" />
                      <span>Konvert</span>
                    </span>
                    <ChevronRight className="h-3 w-3 text-[#3daee9]" />
                  </button>

                  <div className="hidden sm:block">
                    <div className="my-1 border-t border-[#2f343e]" />
                    <div className="flex items-center justify-between px-2.5 py-[3px] text-[#a7b0bd] hover:bg-white/[0.06]">
                      <span className="flex items-center gap-2">
                        <SlidersHorizontal className="h-3 w-3 text-[#8a93a2]" />
                        <span>Properties</span>
                      </span>
                      <span className="font-mono text-[9.5px] text-[#7c8491]">Alt+Return</span>
                    </div>
                  </div>
                </div>

                {/* Cascading Konvert Submenu (exact mirror of KDE KF6 plugin) */}
                {konvertOpen && (
                  <div
                    role="menu"
                    aria-label="Konvert actions"
                    className="relative sm:-ml-1 sm:mb-1 w-full sm:w-[196px] rounded-[6px] border border-[#3c4350] bg-[#1e2127]/98 py-1 text-[11px] text-[#e3e6eb] shadow-[0_16px_38px_rgba(0,0,0,0.72)] backdrop-blur-md"
                  >
                    <button
                      type="button"
                      role="menuitem"
                      data-dolphin-action="true"
                      onMouseEnter={() => setSubGroup(null)}
                      onClick={() => runAction(itemActions.quickAction)}
                      className="flex w-full items-center gap-2 px-2.5 py-[4.5px] text-left transition-colors hover:bg-[#293545] hover:text-white"
                    >
                      <LogoMark className="h-3.5 w-3.5 shrink-0" />
                      <span className="truncate">Convert with Options…</span>
                    </button>

                    <button
                      type="button"
                      role="menuitem"
                      data-dolphin-action="true"
                      onMouseEnter={() => setSubGroup(null)}
                      onClick={() => runAction(itemActions.quickAction)}
                      className="flex w-full items-center gap-2 px-2.5 py-[4.5px] text-left text-[#cfd4dc] transition-colors hover:bg-[#293545] hover:text-white"
                    >
                      <Layers className="h-3.5 w-3.5 shrink-0 text-[#9aa4b2]" />
                      <span className="truncate">Add to Batch Queue</span>
                    </button>

                    <div className="my-1 border-t border-[#2f343e]" />

                    {/* Convert > */}
                    <button
                      type="button"
                      role="menuitem"
                      data-dolphin-action="true"
                      onMouseEnter={() => setSubGroup("convert")}
                      onClick={() => setSubGroup(subGroup === "convert" ? null : "convert")}
                      className={cn(
                        "mx-1 flex w-[calc(100%-8px)] items-center justify-between rounded-[4px] px-2 py-[4.5px] text-left transition-colors",
                        subGroup === "convert"
                          ? "bg-[#293545] text-white"
                          : "text-[#dde1e7] hover:bg-[#293545] hover:text-white"
                      )}
                    >
                      <span className="flex items-center gap-2">
                        <Zap className="h-3.5 w-3.5 text-[#3daee9]" />
                        <span className="font-medium">Convert</span>
                      </span>
                      <ChevronRight className="h-3 w-3 text-[#3daee9]" />
                    </button>

                    {/* Compress > */}
                    <button
                      type="button"
                      role="menuitem"
                      data-dolphin-action="true"
                      onMouseEnter={() => setSubGroup("compress")}
                      onClick={() => setSubGroup(subGroup === "compress" ? null : "compress")}
                      className={cn(
                        "mx-1 flex w-[calc(100%-8px)] items-center justify-between rounded-[4px] px-2 py-[4.5px] text-left transition-colors",
                        subGroup === "compress"
                          ? "bg-[#293545] text-white"
                          : "text-[#cfd4dc] hover:bg-[#293545] hover:text-white"
                      )}
                    >
                      <span className="flex items-center gap-2">
                        <Minimize2 className="h-3.5 w-3.5 text-[#9aa4b2]" />
                        <span>Compress</span>
                      </span>
                      <ChevronRight className="h-3 w-3 text-[#8a93a2]" />
                    </button>

                    {/* Rotate & Flip (image only) */}
                    {selectedId === "image" && (
                      <button
                        type="button"
                        role="menuitem"
                        data-dolphin-action="true"
                        onMouseEnter={() => setSubGroup(null)}
                        onClick={() =>
                          runAction({
                            id: "img-rot90",
                            label: "Rotate 90°",
                            outName: "image_compressed_rot90.webp",
                            outSize: "2.4 MiB",
                            savedPct: 0,
                            time: "2ms",
                            engine: "image-rs",
                          })
                        }
                        className="flex w-full items-center justify-between px-2.5 py-[4.5px] text-left text-[#cfd4dc] transition-colors hover:bg-[#293545] hover:text-white"
                      >
                        <span className="flex items-center gap-2">
                          <RotateCw className="h-3.5 w-3.5 text-[#9aa4b2]" />
                          <span>Rotate &amp; Flip</span>
                        </span>
                        <ChevronRight className="h-3 w-3 text-[#8a93a2]" />
                      </button>
                    )}

                    {/* Direct Action (Resize to 1080p / Remove Audio) */}
                    <button
                      type="button"
                      role="menuitem"
                      data-dolphin-action="true"
                      onMouseEnter={() => setSubGroup(null)}
                      onClick={() => runAction(itemActions.directAction.spec)}
                      className="flex w-full items-center gap-2 px-2.5 py-[4.5px] text-left text-[#cfd4dc] transition-colors hover:bg-[#293545] hover:text-white"
                    >
                      {itemActions.directAction.icon === "mute" ? (
                        <VolumeX className="h-3.5 w-3.5 text-[#9aa4b2]" />
                      ) : (
                        <Monitor className="h-3.5 w-3.5 text-[#9aa4b2]" />
                      )}
                      <span className="truncate">{itemActions.directAction.label}</span>
                    </button>

                    {/* Tools > */}
                    <button
                      type="button"
                      role="menuitem"
                      data-dolphin-action="true"
                      onMouseEnter={() => setSubGroup("tools")}
                      onClick={() => setSubGroup(subGroup === "tools" ? null : "tools")}
                      className={cn(
                        "mx-1 flex w-[calc(100%-8px)] items-center justify-between rounded-[4px] px-2 py-[4.5px] text-left transition-colors",
                        subGroup === "tools"
                          ? "bg-[#293545] text-white"
                          : "text-[#cfd4dc] hover:bg-[#293545] hover:text-white"
                      )}
                    >
                      <span className="flex items-center gap-2">
                        <Shield className="h-3.5 w-3.5 text-[#9aa4b2]" />
                        <span>Tools</span>
                      </span>
                      <ChevronRight className="h-3 w-3 text-[#8a93a2]" />
                    </button>

                    <div className="my-1 border-t border-[#2f343e]" />

                    {/* Inline expandable format strip so it stays inside frame cleanly */}
                    {subGroup && activeSubActions.length > 0 && (
                      <div className="mx-1 mb-1 rounded-[4px] border border-[#3daee9]/30 bg-[#15181e] p-1 space-y-0.5">
                        {activeSubActions.map((act) => (
                          <button
                            key={act.id}
                            type="button"
                            role="menuitem"
                            data-dolphin-action="true"
                            onClick={() => runAction(act)}
                            className="flex w-full items-center justify-between rounded-[3px] px-2 py-[4px] text-left text-[11px] text-[#e7ebf0] transition-colors hover:bg-[#0284c7] hover:text-white"
                          >
                            <span className="truncate font-medium">{act.label}</span>
                            {act.extLabel && (
                              <span className="ml-2 shrink-0 font-mono text-[9.5px] text-[#7ecaf6]">
                                {act.extLabel}
                              </span>
                            )}
                          </button>
                        ))}
                      </div>
                    )}

                    <div className="flex items-center gap-2 px-2.5 py-[4px] text-[#9ea6b2]">
                      <LogoMark className="h-3.5 w-3.5 shrink-0 opacity-75" />
                      <span>Konvert Settings</span>
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* KDE Plasma 6 Notification Toast after conversion */}
            {phase === "done" && lastAction && (
              <div
                role="status"
                aria-live="polite"
                className="toast-in absolute bottom-9 right-3 z-40 w-[290px] max-w-[calc(100%-24px)] rounded-[7px] border border-[#3daee9]/40 bg-[#1d222b]/98 p-3 text-[#eff0f1] shadow-[0_14px_34px_rgba(0,0,0,0.7)] backdrop-blur-md"
              >
                <div className="flex items-start gap-2.5">
                  <BadgeCheck className="mt-0.5 h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center justify-between font-mono text-[10px] text-[#9aa4b2]">
                      <span>KONVERT · {lastAction.engine.toUpperCase()}</span>
                      <span className="font-semibold text-emerald-400">{lastAction.time}</span>
                    </div>
                    <p className="mt-0.5 font-sans text-[12.5px] font-semibold text-white">
                      {lastAction.outName}
                    </p>
                    <p className="mt-0.5 font-mono text-[11px] text-[#b8c1ce]">
                      {lastAction.outSize}
                      {lastAction.savedPct > 0 ? ` · -${lastAction.savedPct}%` : ""} · 0 MB idle RAM
                    </p>
                    <button
                      type="button"
                      data-dolphin-action="true"
                      onClick={resetDemo}
                      className="mt-2 inline-flex items-center gap-1.5 rounded-[4px] border border-white/15 bg-white/8 px-2.5 py-1 font-mono text-[10.5px] font-medium text-white transition-colors hover:bg-[#0284c7] hover:border-[#3daee9]"
                    >
                      <RotateCcw className="h-3 w-3" aria-hidden="true" />
                      <span>Reset</span>
                    </button>
                  </div>
                </div>
              </div>
            )}

            {/* Authentic Dolphin Bottom Status Bar */}
            <div className="flex h-7 items-center justify-between border-t border-[#2b2f37] bg-[#1e2127] px-3 font-sans text-[11px] text-[#a7b0bd]">
              <span className="truncate">
                {phase === "converting" && lastAction
                  ? `Converting with ${lastAction.engine}…`
                  : phase === "done" && lastAction
                    ? `${lastAction.outName} (${lastAction.outSize}) — ${lastAction.time}`
                    : `${selectedItem.name} (${selectedItem.mimeLabel}, ${selectedItem.sizeLabel})`}
              </span>
              {phase === "done" ? (
                <button
                  type="button"
                  data-dolphin-action="true"
                  onClick={resetDemo}
                  className="ml-2 shrink-0 font-mono text-[10.5px] font-medium text-[#3daee9] hover:underline"
                >
                  Reset
                </button>
              ) : (
                <span className="ml-2 hidden shrink-0 font-mono text-[10px] text-[#7c8491] sm:inline">
                  3 items
                </span>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
