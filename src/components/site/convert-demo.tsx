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
type Phase = "idle" | "converting" | "done";

interface DolphinItem {
  id: ItemId;
  name: string;
  displayLabel: string;
  mimeLabel: string;
  sizeLabel: string;
  openWith: string;
}

interface ActionSpec {
  id: string;
  label: string;
  time: string;
  outName: string;
  outSize: string;
  deltaPct: number;
  engine: string;
}

const ITEMS: DolphinItem[] = [
  {
    id: "folder",
    name: "Batch Konvert",
    displayLabel: "Batch Konvert",
    mimeLabel: "Folder (8 PNG images)",
    sizeLabel: "19.2 MiB",
    openWith: "Open in New Tab",
  },
  {
    id: "image",
    name: "image_compressed.webp",
    displayLabel: "image_compressed.webp",
    mimeLabel: "WebP image, 1920×1080",
    sizeLabel: "2.4 MiB",
    openWith: "Open with Gwenview",
  },
  {
    id: "video",
    name: "beach_sunset.mp4",
    displayLabel: "beach_sunset.mp4",
    mimeLabel: "MPEG-4 video, 1080p",
    sizeLabel: "42.8 MiB",
    openWith: "Open with Haruna",
  },
];

const CONVERT_ACTIONS: Record<ItemId, ActionSpec[]> = {
  image: [
    {
      id: "img-avif",
      label: "AVIF",
      time: "77ms",
      outName: "image_compressed.avif",
      outSize: "1.6 MiB",
      deltaPct: -33,
      engine: "avifenc",
    },
    {
      id: "img-jxl",
      label: "JXL",
      time: "64ms",
      outName: "image_compressed.jxl",
      outSize: "1.8 MiB",
      deltaPct: -25,
      engine: "cjxl",
    },
    {
      id: "img-jpg",
      label: "JPG",
      time: "43ms",
      outName: "image_compressed.jpg",
      outSize: "2.1 MiB",
      deltaPct: -12,
      engine: "image-rs",
    },
    {
      id: "img-png",
      label: "PNG",
      time: "12ms",
      outName: "image_compressed.png",
      outSize: "3.8 MiB",
      deltaPct: 58,
      engine: "image-rs",
    },
    {
      id: "img-ico",
      label: "ICO",
      time: "22ms",
      outName: "image_compressed.ico",
      outSize: "1.1 MiB",
      deltaPct: -54,
      engine: "image-rs",
    },
  ],
  video: [
    {
      id: "vid-webm",
      label: "WebM (VP9)",
      time: "1.8s",
      outName: "beach_sunset.webm",
      outSize: "31.4 MiB",
      deltaPct: -27,
      engine: "ffmpeg",
    },
    {
      id: "vid-gif",
      label: "GIF",
      time: "620ms",
      outName: "beach_sunset.gif",
      outSize: "18.6 MiB",
      deltaPct: -57,
      engine: "ffmpeg",
    },
    {
      id: "vid-mp3",
      label: "MP3 (Audio)",
      time: "79ms",
      outName: "beach_sunset.mp3",
      outSize: "3.4 MiB",
      deltaPct: -92,
      engine: "ffmpeg",
    },
  ],
  folder: [
    {
      id: "batch-avif",
      label: "Batch → AVIF (8×)",
      time: "257ms",
      outName: "8 files → .avif",
      outSize: "11.8 MiB total",
      deltaPct: -39,
      engine: "rayon · avifenc",
    },
    {
      id: "batch-webp",
      label: "Batch → WebP (8×)",
      time: "189ms",
      outName: "8 files → .webp",
      outSize: "13.2 MiB total",
      deltaPct: -31,
      engine: "rayon · libwebp",
    },
    {
      id: "batch-bmp",
      label: "Batch → BMP (8×)",
      time: "41ms",
      outName: "8 files → .bmp",
      outSize: "47.4 MiB total",
      deltaPct: 147,
      engine: "rayon · image-rs",
    },
  ],
};

function FolderThumbnail() {
  return (
    <div className="relative mx-auto h-[58px] w-[66px]">
      <svg viewBox="0 0 66 58" className="h-full w-full drop-shadow-[0_3px_5px_rgba(0,0,0,0.45)]" aria-hidden="true">
        <path
          d="M4 10 C4 7.5 6 6 8.5 6 L24 6 L29 11 L57.5 11 C60 11 62 13 62 15.5 L62 50 C62 52.5 60 54 57.5 54 L8.5 54 C6 54 4 52.5 4 50 Z"
          fill="#2d8ad6"
        />
        <rect x="6" y="15" width="54" height="37" rx="3" fill="#3daee9" />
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
        "relative mx-auto h-[62px] w-[52px] overflow-hidden rounded-[2px] border shadow-[0_3px_8px_rgba(0,0,0,0.5)]",
        converted ? "border-emerald-400/70" : "border-white/15"
      )}
    >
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
    <div className="relative mx-auto flex h-[62px] w-[44px] items-stretch overflow-hidden rounded-[2px] bg-[#121417] border border-white/10 shadow-[0_3px_8px_rgba(0,0,0,0.5)]">
      <div className="flex w-[6px] flex-col justify-between py-1 px-[1.5px] bg-[#111316]">
        {Array.from({ length: 7 }).map((_, i) => (
          <span key={i} className="block h-[4px] w-[3px] rounded-[0.5px] bg-[#d4d8df]/80" />
        ))}
      </div>
      <div className="relative flex-1 bg-gradient-to-b from-[#6a7c8d] via-[#d7c0a3] to-[#595048]">
        <div className="absolute inset-x-0 top-[44%] h-[16%] bg-[#b89774]/70" />
        <div className="absolute inset-x-0 bottom-0 h-[36%] bg-gradient-to-b from-[#7a6b59] to-[#2e2924]" />
        <div className="absolute bottom-[11px] left-[5px] h-[7px] w-[8px] rounded-[1px] bg-[#a06d38]/80" />
        <div className="absolute bottom-[10px] right-[5px] h-[7px] w-[8px] rounded-[1px] bg-[#8d5c2c]/80" />
      </div>
      <div className="flex w-[6px] flex-col justify-between py-1 px-[1.5px] bg-[#111316]">
        {Array.from({ length: 7 }).map((_, i) => (
          <span key={i} className="block h-[4px] w-[3px] rounded-[0.5px] bg-[#d4d8df]/80" />
        ))}
      </div>
    </div>
  );
}

export function ConvertDemo() {
  const [selectedId, setSelectedId] = React.useState<ItemId>("image");
  const [menuOpen, setMenuOpen] = React.useState<boolean>(true);
  const [konvertOpen, setKonvertOpen] = React.useState<boolean>(true);
  const [convertFlyoutOpen, setConvertFlyoutOpen] = React.useState<boolean>(false);
  const [phase, setPhase] = React.useState<Phase>("idle");
  const [lastAction, setLastAction] = React.useState<ActionSpec | null>(null);
  const timerRef = React.useRef<ReturnType<typeof setTimeout> | null>(null);

  React.useEffect(() => {
    return () => {
      if (timerRef.current) clearTimeout(timerRef.current);
    };
  }, []);

  const selectedItem = ITEMS.find((item) => item.id === selectedId) ?? ITEMS[1];
  const convertFormats = CONVERT_ACTIONS[selectedId];

  const selectFile = (id: ItemId, openMenu = true) => {
    if (timerRef.current) clearTimeout(timerRef.current);
    setSelectedId(id);
    setPhase("idle");
    setLastAction(null);
    setMenuOpen(openMenu);
    setKonvertOpen(openMenu);
    setConvertFlyoutOpen(false);
  };

  const runConvert = (spec: ActionSpec) => {
    if (phase === "converting") return;
    setLastAction(spec);
    setPhase("converting");
    setMenuOpen(false);
    setKonvertOpen(false);
    setConvertFlyoutOpen(false);

    const reduce =
      typeof window !== "undefined" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    if (timerRef.current) clearTimeout(timerRef.current);
    timerRef.current = setTimeout(() => {
      setPhase("done");
    }, reduce ? 120 : 600);
  };

  const resetView = () => {
    if (timerRef.current) clearTimeout(timerRef.current);
    setPhase("idle");
    setLastAction(null);
    setMenuOpen(true);
    setKonvertOpen(true);
    setConvertFlyoutOpen(false);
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

  return (
    <div
      onContextMenu={(e) => {
        e.preventDefault();
        setMenuOpen(true);
        setKonvertOpen(true);
      }}
      data-busy={phase === "converting" ? "true" : "false"}
      className="dolphin-canvas relative w-full select-none"
    >
      {/* Authentic KDE Plasma 6 Breeze Dark Dolphin Window — flat, crisp, zero glow */}
      <div className="overflow-hidden rounded-[8px] border border-[#343a44] bg-[#1b1e23] text-[#eff0f1] shadow-[0_20px_50px_-16px_rgba(0,0,0,0.65)]">
        {/* Titlebar */}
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
            <X className="h-3 w-3" aria-hidden="true" />
          </div>
        </div>

        {/* Toolbar */}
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

        {/* Main Body */}
        <div className="relative flex min-h-[388px] sm:min-h-[410px]">
          {phase === "converting" && (
            <div
              className="bar-fill absolute inset-x-0 top-0 z-40 h-[2.5px] bg-[#3daee9]"
              aria-hidden="true"
            />
          )}

          {/* Left Places Sidebar */}
          <aside className="hidden w-[112px] shrink-0 border-r border-[#2b2f37] bg-[#1c1f24] px-1.5 py-2 text-[11px] sm:block">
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

          {/* Thin Breeze Scrollbar */}
          <div className="hidden w-[6px] shrink-0 border-r border-[#262a31] bg-[#181b20] py-2 sm:flex justify-center">
            <span className="h-36 w-[3px] rounded-full bg-[#383e48]" />
          </div>

          {/* File Grid Area */}
          <div
            className="relative flex flex-1 flex-col justify-between bg-[#171a1f]"
            onClick={(e) => {
              if (e.target === e.currentTarget) {
                setMenuOpen(false);
                setKonvertOpen(false);
                setConvertFlyoutOpen(false);
              }
            }}
          >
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
                      "relative flex w-full sm:w-[96px] flex-col items-center rounded-[5px] border px-1.5 py-2 text-center transition-colors",
                      isSelected
                        ? "border-[#565f6e] bg-[#2c313a]"
                        : "border-transparent hover:border-white/10 hover:bg-white/[0.04]"
                    )}
                  >
                    {isBusy && (
                      <div className="absolute inset-0 z-10 flex items-center justify-center rounded-[5px] bg-[#171a1f]/75">
                        <Loader2 className="h-5 w-5 animate-spin text-[#3daee9]" />
                      </div>
                    )}
                    {item.id === "folder" && <FolderThumbnail />}
                    {item.id === "image" && <PhotoThumbnail />}
                    {item.id === "video" && <VideoThumbnail />}
                    <span className="mt-1.5 block w-full truncate font-sans text-[11px] leading-[1.25] text-[#e3e6eb]">
                      {item.displayLabel}
                    </span>
                  </button>
                );
              })}

              {phase === "done" && lastAction && (
                <div className="toast-in flex w-full sm:w-[98px] flex-col items-center rounded-[5px] border border-emerald-500/50 bg-emerald-500/10 px-1.5 py-2 text-center">
                  {selectedId === "video" ? (
                    <VideoThumbnail />
                  ) : (
                    <PhotoThumbnail converted />
                  )}
                  <span className="mt-1.5 block w-full truncate font-sans text-[11px] font-medium leading-[1.25] text-emerald-300">
                    {lastAction.outName}
                  </span>
                  <span className="mt-0.5 font-mono text-[9.5px] text-emerald-400">
                    {lastAction.outSize}
                  </span>
                </div>
              )}
            </div>

            {/* KDE Plasma Notification Toast */}
            {phase === "done" && lastAction && (
              <div
                role="status"
                aria-live="polite"
                className="toast-in absolute bottom-9 right-3 z-30 w-[275px] max-w-[calc(100%-24px)] rounded-[6px] border border-[#3a404b] bg-[#1e2127] p-3 text-[#eff0f1] shadow-[0_12px_28px_rgba(0,0,0,0.65)]"
              >
                <div className="flex items-start gap-2.5">
                  <BadgeCheck className="mt-0.5 h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center justify-between font-mono text-[10px] text-[#9aa4b2]">
                      <span>KONVERT · {lastAction.engine.toUpperCase()}</span>
                      <span className="font-semibold text-emerald-400">{lastAction.time}</span>
                    </div>
                    <p className="mt-0.5 font-sans text-[12px] font-semibold text-white">
                      {lastAction.outName}
                    </p>
                    <p className="mt-0.5 font-mono text-[10.5px] text-[#b8c1ce]">
                      {selectedItem.sizeLabel} → {lastAction.outSize} (
                      <span
                        className={
                          lastAction.deltaPct <= 0
                            ? "text-emerald-400 font-semibold"
                            : "text-amber-300 font-semibold"
                        }
                      >
                        {lastAction.deltaPct > 0
                          ? `+${lastAction.deltaPct}%`
                          : `${lastAction.deltaPct}%`}
                      </span>
                      )
                    </p>
                    <button
                      type="button"
                      data-dolphin-action="true"
                      onClick={resetView}
                      className="mt-2 inline-flex items-center gap-1.5 rounded-[4px] border border-white/15 bg-white/8 px-2.5 py-1 font-mono text-[10.5px] font-medium text-white transition-colors hover:bg-[#2f3642]"
                    >
                      <RotateCcw className="h-3 w-3" aria-hidden="true" />
                      <span>Reset</span>
                    </button>
                  </div>
                </div>
              </div>
            )}

            {/* Bottom Status Bar */}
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
                  onClick={resetView}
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

      {/* Unclipped Floating Context Menu Layer (like real OS compositor menus) */}
      {menuOpen && phase === "idle" && (
        <div
          onMouseLeave={() => setConvertFlyoutOpen(false)}
          className="relative z-40 mt-2 flex flex-col gap-1.5 sm:absolute sm:left-[152px] sm:top-[132px] sm:mt-0 sm:flex-row sm:items-end sm:gap-0"
        >
          {/* Level 1: Dolphin Context Menu */}
          <div
            role="menu"
            aria-label="Dolphin context menu"
            className="w-full sm:w-[168px] shrink-0 rounded-[6px] border border-[#3a404b] bg-[#1e2127] py-1 text-[11px] text-[#dde1e7] shadow-[0_12px_30px_rgba(0,0,0,0.65)]"
          >
            <div className="hidden sm:block">
              <div className="flex items-center gap-2 px-2.5 py-[3.5px] text-[#cfd4dc]">
                <span className="h-2.5 w-2.5 shrink-0 rounded-full bg-pink-400/85 ring-2 ring-pink-300/25" />
                <span className="truncate">{selectedItem.openWith}</span>
              </div>
              <div className="flex items-center justify-between px-2.5 py-[3px] text-[#9ea6b2]">
                <span className="flex items-center gap-2">
                  <LayoutGrid className="h-3 w-3 text-[#7e8795]" />
                  <span>Open With</span>
                </span>
                <ChevronRight className="h-3 w-3 text-[#6f7886]" />
              </div>
              <div className="my-1 border-t border-[#2f343e]" />
              <div className="flex items-center justify-between px-2.5 py-[2.5px] text-[#9ea6b2]">
                <span className="flex items-center gap-2">
                  <Scissors className="h-3 w-3 text-[#7e8795]" />
                  <span>Cut</span>
                </span>
                <span className="font-mono text-[9.5px] text-[#6d7582]">Ctrl+X</span>
              </div>
              <div className="flex items-center justify-between px-2.5 py-[2.5px] text-[#9ea6b2]">
                <span className="flex items-center gap-2">
                  <Copy className="h-3 w-3 text-[#7e8795]" />
                  <span>Copy</span>
                </span>
                <span className="font-mono text-[9.5px] text-[#6d7582]">Ctrl+C</span>
              </div>
              <div className="flex items-center justify-between px-2.5 py-[2.5px] text-[#9ea6b2]">
                <span className="flex items-center gap-2">
                  <Pencil className="h-3 w-3 text-[#7e8795]" />
                  <span>Rename…</span>
                </span>
                <span className="font-mono text-[9.5px] text-[#6d7582]">F2</span>
              </div>
              <div className="my-1 border-t border-[#2f343e]" />
              <div className="flex items-center justify-between px-2.5 py-[2.5px] text-[#9ea6b2]">
                <span className="flex items-center gap-2">
                  <Trash2 className="h-3 w-3 text-[#7e8795]" />
                  <span>Move to Trash</span>
                </span>
                <span className="font-mono text-[9.5px] text-[#6d7582]">Del</span>
              </div>
              <div className="my-1 border-t border-[#2f343e]" />
              <div className="flex items-center gap-2 px-2.5 py-[2.5px] text-[#9ea6b2]">
                <FolderPlus className="h-3 w-3 text-[#7e8795]" />
                <span>Move to New Folder…</span>
              </div>
              <div className="flex items-center justify-between px-2.5 py-[2.5px] text-[#9ea6b2]">
                <span className="flex items-center gap-2">
                  <Share2 className="h-3 w-3 text-[#7e8795]" />
                  <span>Share</span>
                </span>
                <ChevronRight className="h-3 w-3 text-[#6f7886]" />
              </div>
            </div>

            {/* Active Konvert trigger row */}
            <button
              type="button"
              role="menuitem"
              data-dolphin-action="true"
              onMouseEnter={() => setKonvertOpen(true)}
              onClick={() => setKonvertOpen(true)}
              className={cn(
                "mx-1 flex w-[calc(100%-8px)] items-center justify-between rounded-[4px] border px-2 py-[4px] font-sans text-[11.5px] font-medium transition-colors",
                konvertOpen
                  ? "border-[#4b5563] bg-[#2a313c] text-white"
                  : "border-transparent text-[#e3e6eb] hover:bg-[#2a313c]"
              )}
            >
              <span className="flex items-center gap-2">
                <LogoMark className="h-3.5 w-3.5 shrink-0" />
                <span>Konvert</span>
              </span>
              <ChevronRight className="h-3 w-3 text-[#a7b0bd]" />
            </button>

            <div className="hidden sm:block">
              <div className="my-1 border-t border-[#2f343e]" />
              <div className="flex items-center justify-between px-2.5 py-[2.5px] text-[#8f98a6]">
                <span className="flex items-center gap-2">
                  <SlidersHorizontal className="h-3 w-3 text-[#7e8795]" />
                  <span>Properties</span>
                </span>
                <span className="font-mono text-[9.5px] text-[#6d7582]">Alt+Return</span>
              </div>
            </div>
          </div>

          {/* Level 2: Konvert Submenu (only "Convert >" is interactive; rest are decorative) */}
          {konvertOpen && (
            <div
              role="menu"
              aria-label="Konvert menu"
              className="relative sm:-ml-[3px] sm:mb-[2px] w-full sm:w-[178px] shrink-0 rounded-[6px] border border-[#3a404b] bg-[#1e2127] py-1 text-[11px] text-[#e3e6eb] shadow-[0_14px_34px_rgba(0,0,0,0.68)]"
            >
              {/* Decorative: Convert with Options... */}
              <div
                onMouseEnter={() => setConvertFlyoutOpen(false)}
                className="flex items-center gap-2 px-2.5 py-[4px] text-[#9ea6b2]"
              >
                <LogoMark className="h-3.5 w-3.5 shrink-0 opacity-75" />
                <span className="truncate">Convert with Options…</span>
              </div>

              {/* Decorative: Add to Batch Queue */}
              <div
                onMouseEnter={() => setConvertFlyoutOpen(false)}
                className="flex items-center gap-2 px-2.5 py-[4px] text-[#9ea6b2]"
              >
                <Layers className="h-3.5 w-3.5 shrink-0 text-[#7e8795]" />
                <span className="truncate">Add to Batch Queue</span>
              </div>

              <div className="my-1 border-t border-[#2f343e]" />

              {/* ONLY INTERACTIVE ITEM: Convert > with cascading right flyout */}
              <div
                className="relative"
                onMouseEnter={() => setConvertFlyoutOpen(true)}
              >
                <button
                  type="button"
                  role="menuitem"
                  data-dolphin-action="true"
                  aria-expanded={convertFlyoutOpen}
                  onClick={() => setConvertFlyoutOpen((prev) => !prev)}
                  className={cn(
                    "mx-1 flex w-[calc(100%-8px)] items-center justify-between rounded-[4px] px-2 py-[4.5px] text-left font-medium transition-colors",
                    convertFlyoutOpen
                      ? "bg-[#2b5278] text-white"
                      : "text-[#f1f5f9] hover:bg-[#2b5278] hover:text-white"
                  )}
                >
                  <span className="flex items-center gap-2">
                    <Zap className="h-3.5 w-3.5 text-[#3daee9]" />
                    <span>Convert</span>
                  </span>
                  <ChevronRight className="h-3 w-3 text-[#d8dde6]" />
                </button>

                {/* Level 3: Cascading Flyout Menu to the RIGHT on hover */}
                {convertFlyoutOpen && (
                  <div
                    role="menu"
                    aria-label="Convert formats"
                    className="relative mt-1 w-full rounded-[6px] border border-[#3a404b] bg-[#1e2127] py-1 text-[11px] text-[#e3e6eb] shadow-[0_14px_34px_rgba(0,0,0,0.72)] sm:absolute sm:left-[calc(100%-2px)] sm:-top-1 sm:mt-0 sm:w-[156px]"
                  >
                    {convertFormats.map((spec) => (
                      <button
                        key={spec.id}
                        type="button"
                        role="menuitem"
                        data-dolphin-action="true"
                        onClick={() => runConvert(spec)}
                        className="mx-1 flex w-[calc(100%-8px)] items-center justify-between rounded-[4px] px-2 py-[4.5px] text-left transition-colors hover:bg-[#2b5278] hover:text-white"
                      >
                        <span className="truncate font-medium">{spec.label}</span>
                        <span className="ml-2 shrink-0 font-mono text-[9.5px] text-[#9ecbf0]">
                          {spec.time}
                        </span>
                      </button>
                    ))}
                  </div>
                )}
              </div>

              {/* Decorative: Compress > */}
              <div
                onMouseEnter={() => setConvertFlyoutOpen(false)}
                className="flex items-center justify-between px-2.5 py-[4px] text-[#9ea6b2]"
              >
                <span className="flex items-center gap-2">
                  <Minimize2 className="h-3.5 w-3.5 text-[#7e8795]" />
                  <span>Compress</span>
                </span>
                <ChevronRight className="h-3 w-3 text-[#6f7886]" />
              </div>

              {/* Decorative: Rotate & Flip > */}
              {selectedId === "image" && (
                <div
                  onMouseEnter={() => setConvertFlyoutOpen(false)}
                  className="flex items-center justify-between px-2.5 py-[4px] text-[#9ea6b2]"
                >
                  <span className="flex items-center gap-2">
                    <RotateCw className="h-3.5 w-3.5 text-[#7e8795]" />
                    <span>Rotate &amp; Flip</span>
                  </span>
                  <ChevronRight className="h-3 w-3 text-[#6f7886]" />
                </div>
              )}

              {/* Decorative: Resize to 1080p / Remove Audio */}
              <div
                onMouseEnter={() => setConvertFlyoutOpen(false)}
                className="flex items-center gap-2 px-2.5 py-[4px] text-[#9ea6b2]"
              >
                {selectedId === "video" ? (
                  <VolumeX className="h-3.5 w-3.5 text-[#7e8795]" />
                ) : (
                  <Monitor className="h-3.5 w-3.5 text-[#7e8795]" />
                )}
                <span className="truncate">
                  {selectedId === "video" ? "Remove Audio" : "Resize to 1080p"}
                </span>
              </div>

              {/* Decorative: Tools > */}
              <div
                onMouseEnter={() => setConvertFlyoutOpen(false)}
                className="flex items-center justify-between px-2.5 py-[4px] text-[#9ea6b2]"
              >
                <span className="flex items-center gap-2">
                  <Shield className="h-3.5 w-3.5 text-[#7e8795]" />
                  <span>Tools</span>
                </span>
                <ChevronRight className="h-3 w-3 text-[#6f7886]" />
              </div>

              <div className="my-1 border-t border-[#2f343e]" />

              {/* Decorative: Konvert Settings */}
              <div
                onMouseEnter={() => setConvertFlyoutOpen(false)}
                className="flex items-center gap-2 px-2.5 py-[4px] text-[#8f98a6]"
              >
                <LogoMark className="h-3.5 w-3.5 shrink-0 opacity-65" />
                <span>Konvert Settings</span>
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
