#!/usr/bin/env python3
"""Self-contained, zero-fixture, strictly XDG-isolated E2E verification harness for Konvert.

Runs comprehensive end-to-end verification across 7 sections:
  1. defaults   — Default config JSON, Rust <-> Qt6 resetDefaults() parity, config upgrade safety
  2. cli        — Flags, Issue #8 trash+rename, Issue #9 skip-if-larger, negations, dry-run, Unicode
  3. converters — Images, Video, Audio, Documents (PDF/UDF/DOCX), and Subtitles (SRT/VTT)
  4. queue      — Cross-directory batch queue CRUD and foreground --watch folder smoke test
  5. desktop    — Dolphin ServiceMenus, Nemo actions, isolation checks, KF6 plugin symbol inspection
  6. hygiene    — i18n/dolphin codegen sync, public scripts sync, bash -n, desktop/appstream, tests/
  7. gui        — Headless offscreen smoke launch for konvert-settings

Host Isolation Guarantee:
  Every subprocess runs inside a single `tempfile.TemporaryDirectory(prefix="konvert-e2e-")`
  with isolated HOME, XDG_CONFIG_HOME, XDG_DATA_HOME, XDG_CACHE_HOME, XDG_RUNTIME_DIR,
  and cleared DBUS_SESSION_BUS_ADDRESS / QT_PLUGIN_PATH. Real user config, service menus,
  and Trash are never read, modified, or deleted.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import random
import re
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import time
import wave
import zipfile
import zlib
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any, Callable


SECTIONS: tuple[str, ...] = (
    "defaults",
    "cli",
    "converters",
    "queue",
    "desktop",
    "hygiene",
    "gui",
)

ROTATE_FLIP_ACTIONS: tuple[str, ...] = (
    "rotate_90",
    "rotate_270",
    "rotate_180",
    "flip_h",
    "flip_v",
)

ROTATE_FLIP_KEYS: tuple[str, ...] = (
    "19_rotate90",
    "20_rotate270",
    "21_rotate180",
    "22_flipH",
    "23_flipV",
)


class SkipTest(Exception):
    """Raised when a test cannot run due to a missing optional tool or artifact."""


@dataclass
class TestRecord:
    """Single E2E test execution record."""

    section: str
    name: str
    status: str  # "PASS" | "SKIP" | "FAIL"
    duration_ms: float
    detail: str = ""


@dataclass
class IsolatedDirs:
    """Per-test isolated filesystem roots inside the harness temp directory."""

    root: Path
    home: Path
    config: Path
    data: Path
    cache: Path
    runtime: Path
    work: Path


# ---------------------------------------------------------------------------
# Pure-Python Binary & Media Helpers (zero external Python dependencies)
# ---------------------------------------------------------------------------


def _png_chunk(chunk_type: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(chunk_type + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + chunk_type + data + struct.pack(">I", crc)


def write_png_rgb(path: Path, width: int, height: int, rows: list[bytes]) -> Path:
    """Write a valid 8-bit RGB PNG file using pure Python stdlib."""
    raw = b"".join(b"\x00" + row for row in rows)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", zlib.compress(raw, level=6))
        + _png_chunk(b"IEND", b"")
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(png)
    return path


def write_png_rgba(path: Path, width: int, height: int, rows: list[bytes]) -> Path:
    """Write a valid 8-bit RGBA PNG file using pure Python stdlib."""
    raw = b"".join(b"\x00" + row for row in rows)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", zlib.compress(raw, level=6))
        + _png_chunk(b"IEND", b"")
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(png)
    return path


def inject_jpeg_exif_orientation(jpeg_bytes: bytes, orientation: int) -> bytes:
    """Insert an EXIF APP1 Orientation tag right after the JPEG SOI marker (0xFF 0xD8)."""
    if not jpeg_bytes.startswith(b"\xff\xd8"):
        raise ValueError("Not a valid JPEG byte stream (missing SOI marker)")

    # Strip any existing APP1 EXIF segments right after SOI to keep the tag unambiguous.
    pos = 2
    while pos + 4 <= len(jpeg_bytes) and jpeg_bytes[pos] == 0xFF:
        marker = jpeg_bytes[pos + 1]
        if marker in (0xDA, 0xD9):  # SOS / EOI
            break
        seg_len = struct.unpack(">H", jpeg_bytes[pos + 2 : pos + 4])[0]
        if marker == 0xE1 and jpeg_bytes[pos + 4 : pos + 10] == b"Exif\x00\x00":
            jpeg_bytes = jpeg_bytes[:pos] + jpeg_bytes[pos + 2 + seg_len :]
            continue
        pos += 2 + seg_len

    # Little-endian TIFF header + 1 IFD entry: tag 0x0112 (Orientation), type 3 (SHORT), count 1.
    tiff = bytearray()
    tiff.extend(b"II")
    tiff.extend(struct.pack("<H", 42))
    tiff.extend(struct.pack("<I", 8))  # IFD0 offset
    tiff.extend(struct.pack("<H", 1))  # 1 entry
    tiff.extend(struct.pack("<HHII", 0x0112, 3, 1, orientation))
    tiff.extend(struct.pack("<I", 0))  # Next IFD offset = 0

    payload = b"Exif\x00\x00" + bytes(tiff)
    app1 = b"\xff\xe1" + struct.pack(">H", len(payload) + 2) + payload
    return jpeg_bytes[:2] + app1 + jpeg_bytes[2:]


def read_image_dimensions(path: Path) -> tuple[int, int]:
    """Read (width, height) from PNG, JPEG, GIF, BMP, or WebP headers without external libs."""
    data = path.read_bytes()
    if data.startswith(b"\x89PNG\r\n\x1a\n") and len(data) >= 24:
        return struct.unpack(">II", data[16:24])

    if data.startswith(b"GIF87a") or data.startswith(b"GIF89a"):
        return struct.unpack("<HH", data[6:10])

    if data.startswith(b"BM") and len(data) >= 26:
        w, h = struct.unpack("<ii", data[18:26])
        return abs(w), abs(h)

    if data.startswith(b"RIFF") and data[8:12] == b"WEBP" and len(data) >= 30:
        chunk = data[12:16]
        if chunk == b"VP8X" and len(data) >= 30:
            w = 1 + int.from_bytes(data[24:27], "little")
            h = 1 + int.from_bytes(data[27:30], "little")
            return w, h
        if chunk == b"VP8L" and len(data) >= 25:
            bits = struct.unpack("<I", data[21:25])[0]
            return (bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1
        if chunk == b"VP8 " and len(data) >= 30:
            w, h = struct.unpack("<HH", data[26:30])
            return w & 0x3FFF, h & 0x3FFF

    if data.startswith(b"\xff\xd8"):
        pos = 2
        while pos + 4 <= len(data):
            if data[pos] != 0xFF:
                break
            while pos < len(data) and data[pos] == 0xFF:
                pos += 1
            if pos >= len(data):
                break
            marker = data[pos]
            pos += 1
            if marker in (0xD8, 0xD9, 0x01) or (0xD0 <= marker <= 0xD7):
                continue
            if pos + 2 > len(data):
                break
            seg_len = struct.unpack(">H", data[pos : pos + 2])[0]
            if marker in (0xC0, 0xC1, 0xC2, 0xC3) and pos + 7 <= len(data):
                h, w = struct.unpack(">HH", data[pos + 3 : pos + 7])
                return w, h
            pos += seg_len

    # Fallback to magick identify or ffprobe if available.
    if shutil.which("magick"):
        proc = subprocess.run(
            ["magick", "identify", "-format", "%w %h", str(path)],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode == 0:
            parts = proc.stdout.strip().split()
            if len(parts) == 2 and parts[0].isdigit() and parts[1].isdigit():
                return int(parts[0]), int(parts[1])

    raise ValueError(f"Could not determine image dimensions for {path}")


def write_minimal_pdf(path: Path, page_specs: list[tuple[int, int, str]]) -> Path:
    """Generate a valid minimal multi-page PDF with exact xref byte offsets (pure Python)."""
    # Objects:
    #   1: Catalog -> 2 0 R
    #   2: Pages -> Kids [...]
    #   3: Standard Helvetica Font
    #   For each page i: (4 + 2*i) = Page dict, (5 + 2*i) = Content stream
    objects: list[bytes] = []
    kid_refs = " ".join(f"{4 + 2 * i} 0 R" for i in range(len(page_specs)))
    objects.append(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")
    objects.append(
        f"2 0 obj\n<< /Type /Pages /Kids [{kid_refs}] /Count {len(page_specs)} >>\nendobj\n".encode("ascii")
    )
    objects.append(
        b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n"
    )

    for i, (w, h, text) in enumerate(page_specs):
        page_id = 4 + 2 * i
        content_id = 5 + 2 * i
        safe_text = text.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")
        stream = f"BT /F1 18 Tf 24 {h - 40} Td ({safe_text}) Tj ET\n".encode("ascii")
        objects.append(
            (
                f"{page_id} 0 obj\n"
                f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] "
                f"/Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>\n"
                f"endobj\n"
            ).encode("ascii")
        )
        objects.append(
            f"{content_id} 0 obj\n<< /Length {len(stream)} >>\nstream\n".encode("ascii")
            + stream
            + b"endstream\nendobj\n"
        )

    buf = bytearray(b"%PDF-1.4\n")
    offsets: list[int] = []
    for obj in objects:
        offsets.append(len(buf))
        buf.extend(obj)

    xref_offset = len(buf)
    buf.extend(f"xref\n0 {len(objects) + 1}\n0000000000 65535 f \n".encode("ascii"))
    for off in offsets:
        buf.extend(f"{off:010d} 00000 n \n".encode("ascii"))
    buf.extend(
        (
            f"trailer\n<< /Size {len(objects) + 1} /Root 1 0 R >>\n"
            f"startxref\n{xref_offset}\n%%EOF\n"
        ).encode("ascii")
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(bytes(buf))
    return path


def write_minimal_docx(path: Path, body_text: str) -> Path:
    """Generate a valid minimal OOXML .docx archive using pure Python stdlib."""
    content_types = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/>'
        '<Override PartName="/word/document.xml" '
        'ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>'
        "</Types>"
    )
    rels = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" '
        'Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" '
        'Target="word/document.xml"/>'
        "</Relationships>"
    )
    document_xml = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">'
        f"<w:body><w:p><w:r><w:t>{body_text}</w:t></w:r></w:p></w:body>"
        "</w:document>"
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("[Content_Types].xml", content_types)
        zf.writestr("_rels/.rels", rels)
        zf.writestr("word/document.xml", document_xml)
    return path


def write_minimal_udf(path: Path, body_text: str) -> Path:
    """Generate a valid minimal UYAP .udf archive containing content.xml (pure Python)."""
    content_xml = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        "<template format_id=\"1.8\">\n"
        f"  <content><![CDATA[{body_text}]]></content>\n"
        "</template>\n"
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("content.xml", content_xml)
    return path


def write_stereo_wav(path: Path, duration_sec: float = 2.0, freq_hz: float = 440.0) -> Path:
    """Generate a deterministic 440Hz stereo 16-bit PCM WAV using pure Python stdlib."""
    sample_rate = 44100
    num_frames = int(sample_rate * duration_sec)
    amplitude = 14000
    buf = bytearray(num_frames * 4)
    two_pi_f = 2.0 * math.pi * freq_hz / sample_rate
    for i in range(num_frames):
        val = int(amplitude * math.sin(two_pi_f * i))
        struct.pack_into("<hh", buf, i * 4, val, val)
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(sample_rate)
        wf.writeframes(bytes(buf))
    return path


# ---------------------------------------------------------------------------
# Qt6 ConfigManager::resetDefaults() C++ Parser
# ---------------------------------------------------------------------------


def _strip_cpp_comments(src: str) -> str:
    out: list[str] = []
    i = 0
    n = len(src)
    in_str = False
    while i < n:
        ch = src[i]
        if in_str:
            out.append(ch)
            if ch == "\\" and i + 1 < n:
                out.append(src[i + 1])
                i += 2
                continue
            if ch == '"':
                in_str = False
            i += 1
            continue
        if ch == '"':
            in_str = True
            out.append(ch)
            i += 1
            continue
        if ch == "/" and i + 1 < n and src[i + 1] == "/":
            i += 2
            while i < n and src[i] != "\n":
                i += 1
            continue
        if ch == "/" and i + 1 < n and src[i + 1] == "*":
            i += 2
            while i + 1 < n and not (src[i] == "*" and src[i + 1] == "/"):
                i += 1
            i += 2
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def parse_qt6_reset_defaults(cpp_path: Path) -> dict[str, Any]:
    """Parse ConfigManager::defaultSnapshot() or resetDefaults() in gui/src/configmanager.cpp."""
    text = _strip_cpp_comments(cpp_path.read_text(encoding="utf-8"))
    sig = re.search(
        r"ConfigManager::ConfigSnapshot\s+ConfigManager::defaultSnapshot\s*\(\s*\)\s*\{",
        text,
    )
    prefix = r"(?:snap\.)?"
    if not sig:
        sig = re.search(r"void\s+ConfigManager::resetDefaults\s*\(\s*\)\s*\{", text)
        prefix = ""
    if not sig:
        raise ValueError(f"Could not find ConfigManager::defaultSnapshot()/resetDefaults() in {cpp_path}")

    depth = 1
    idx = sig.end()
    while idx < len(text) and depth > 0:
        if text[idx] == "{":
            depth += 1
        elif text[idx] == "}":
            depth -= 1
        idx += 1
    body = text[sig.end() : idx - 1]

    def get_bool(var: str) -> bool:
        m = re.search(rf"\b{prefix}{re.escape(var)}\s*=\s*(true|false)\s*;", body)
        if not m:
            raise ValueError(f"Missing bool assignment for '{var}' in resetDefaults()")
        return m.group(1) == "true"

    def get_int(var: str) -> int:
        m = re.search(rf"\b{prefix}{re.escape(var)}\s*=\s*(-?\d+)\s*;", body)
        if not m:
            raise ValueError(f"Missing int assignment for '{var}' in resetDefaults()")
        return int(m.group(1))

    def get_str_or_cleared(var: str) -> str:
        if re.search(rf"\b{prefix}{re.escape(var)}\.clear\s*\(\s*\)\s*;", body):
            return ""
        m = re.search(
            rf'\b{prefix}{re.escape(var)}\s*=\s*(?:QStringLiteral\s*\(\s*)?"([^"]*)"(?:\s*\))?\s*;',
            body,
        )
        if not m:
            raise ValueError(f"Missing string assignment for '{var}' in resetDefaults()")
        return m.group(1)

    def get_string_list(var: str) -> list[str]:
        if re.search(rf"\b{prefix}{re.escape(var)}\.clear\s*\(\s*\)\s*;", body):
            return []
        m = re.search(rf"\b{prefix}{re.escape(var)}\s*=\s*\{{(.*?)\}}\s*;", body, re.DOTALL)
        if not m:
            raise ValueError(f"Missing list assignment for '{var}' in resetDefaults()")
        return re.findall(r'"([^"]+)"', m.group(1))

    raw_lang = get_str_or_cleared("language")
    raw_out_dir = get_str_or_cleared("outputDirectory")

    return {
        "general": {
            "notification_enabled": get_bool("notificationEnabled"),
            "output_directory": None if raw_out_dir == "" else raw_out_dir,
            "language": None if raw_lang in ("", "auto") else raw_lang,
            "naming_mode": get_str_or_cleared("namingMode"),
            "delete_original": get_bool("deleteOriginal"),
            "skip_same_ext": get_bool("skipSameExt"),
            "skip_if_larger": get_bool("skipIfLarger"),
            "discord_target_size": get_str_or_cleared("discordTargetSize"),
            "auto_strip_metadata": get_bool("autoStripMetadata"),
            "larger_convert_policy": get_str_or_cleared("largerConvertPolicy"),
        },
        "context_menu": {
            "enabled_actions": get_string_list("enabledActions"),
            "dolphin_top_level": get_bool("dolphinTopLevel"),
            "dolphin_flat_menu": get_bool("dolphinFlatMenu"),
            "pinned_actions": get_string_list("pinnedActions"),
        },
        "image": {
            "quality": get_int("imageQuality"),
            "lossless": get_bool("imageLossless"),
        },
        "video": {
            "crf": get_int("videoCrf"),
            "preset": get_str_or_cleared("videoPreset"),
            "lossless": get_bool("videoLossless"),
            "hwaccel": get_str_or_cleared("videoHwaccel"),
        },
        "audio": {
            "bitrate": get_str_or_cleared("audioBitrate"),
        },
        "document": {
            "pdf_dpi": get_int("pdfDpi"),
        },
    }


# ---------------------------------------------------------------------------
# Lazy Synthetic Fixture Store
# ---------------------------------------------------------------------------


class FixtureStore:
    """Lazily generates deterministic test inputs inside temp_root/fixtures."""

    def __init__(self, fixtures_dir: Path, konvert_bin: str | None) -> None:
        self.dir = fixtures_dir
        self.dir.mkdir(parents=True, exist_ok=True)
        self.konvert_bin = konvert_bin
        self._cache: dict[str, Path | None] = {}

    def sample_png(self) -> Path:
        if "sample_png" not in self._cache:
            w, h = 320, 180
            rows: list[bytes] = []
            for y in range(h):
                row = bytearray(w * 3)
                for x in range(w):
                    r = (x * 255) // (w - 1)
                    g = (y * 255) // (h - 1)
                    b = 200 if ((x // 20) + (y // 20)) % 2 == 0 else 40
                    off = x * 3
                    row[off] = r
                    row[off + 1] = g
                    row[off + 2] = b
                rows.append(bytes(row))
            self._cache["sample_png"] = write_png_rgb(self.dir / "sample_320x180.png", w, h, rows)
        return self._cache["sample_png"]  # type: ignore[return-value]

    def asym_png(self) -> Path:
        if "asym_png" not in self._cache:
            w, h = 200, 100
            top_row = bytes([255, 0, 0] * 30 + [25, 70, 210] * (w - 30))
            bot_row = bytes([25, 70, 210] * w)
            rows = [top_row] * 30 + [bot_row] * (h - 30)
            self._cache["asym_png"] = write_png_rgb(self.dir / "asym_200x100.png", w, h, rows)
        return self._cache["asym_png"]  # type: ignore[return-value]

    def large_png(self) -> Path:
        if "large_png" not in self._cache:
            w, h = 2048, 1152
            tile_h = 32
            tile_rows: list[bytes] = []
            for y in range(tile_h):
                seg_a = bytes([(y * 7) % 256, 120, 200]) * 64
                seg_b = bytes([40, (y * 11) % 256, 160]) * 64
                tile_rows.append((seg_a + seg_b) * (w // 128))
            rows = [tile_rows[y % tile_h] for y in range(h)]
            self._cache["large_png"] = write_png_rgb(self.dir / "large_2048x1152.png", w, h, rows)
        return self._cache["large_png"]  # type: ignore[return-value]

    def rgba_png(self) -> Path:
        if "rgba_png" not in self._cache:
            w, h = 128, 128
            rows: list[bytes] = []
            for y in range(h):
                row = bytearray(w * 4)
                for x in range(w):
                    off = x * 4
                    if x < 32:
                        row[off : off + 4] = b"\x00\x00\x00\x00"  # fully transparent
                    elif x < 80:
                        row[off : off + 4] = bytes([220, 40, 40, 128])  # 50% alpha
                    else:
                        row[off : off + 4] = bytes([30, 180, 90, 255])  # opaque
                rows.append(bytes(row))
            self._cache["rgba_png"] = write_png_rgba(self.dir / "rgba_alpha.png", w, h, rows)
        return self._cache["rgba_png"]  # type: ignore[return-value]

    def tiny_png(self) -> Path:
        if "tiny_png" not in self._cache:
            w, h = 16, 16
            row = bytes([128, 128, 128] * w)
            self._cache["tiny_png"] = write_png_rgb(self.dir / "tiny_16x16.png", w, h, [row] * h)
        return self._cache["tiny_png"]  # type: ignore[return-value]

    def compress_png(self) -> Path:
        if "compress_png" not in self._cache:
            # High-entropy textured PNG (~500 KB) that shrinks cleanly when compressed to WebP.
            w, h = 480, 320
            rng = random.Random(42)
            rows: list[bytes] = []
            for y in range(h):
                # Deterministic smooth + noisy texture (poor PNG deflate ratio, good lossy WebP ratio)
                row = bytearray(w * 3)
                base_g = (y * 255) // (h - 1)
                for x in range(w):
                    off = x * 3
                    jitter = rng.randint(-28, 28)
                    r = max(0, min(255, ((x * 255) // (w - 1)) + jitter))
                    g = max(0, min(255, base_g + rng.randint(-28, 28)))
                    b = max(0, min(255, (((x + y) * 127) // (w + h)) + 64 + rng.randint(-28, 28)))
                    row[off] = r
                    row[off + 1] = g
                    row[off + 2] = b
                rows.append(bytes(row))
            self._cache["compress_png"] = write_png_rgb(
                self.dir / "compress_photo.png", w, h, rows
            )
        return self._cache["compress_png"]  # type: ignore[return-value]

    def unicode_png(self) -> Path:
        if "unicode_png" not in self._cache:
            dst = self.dir / "örnek dosya (1).png"
            shutil.copy2(self.sample_png(), dst)
            self._cache["unicode_png"] = dst
        return self._cache["unicode_png"]  # type: ignore[return-value]

    def exif_orient6_jpg(self, isolated_env: dict[str, str]) -> Path:
        if "exif_orient6_jpg" not in self._cache:
            src_png = self.asym_png()
            raw_jpg = self.dir / "_raw_orient.jpg"
            out_jpg = self.dir / "exif_orient6.jpg"
            if shutil.which("magick"):
                subprocess.run(
                    ["magick", str(src_png), "-strip", "-quality", "90", str(raw_jpg)],
                    check=True,
                    capture_output=True,
                )
            elif self.konvert_bin:
                tmp_sub = self.dir / "_exif_gen"
                tmp_sub.mkdir(exist_ok=True)
                subprocess.run(
                    [self.konvert_bin, "-t", "jpg", "--no-notify", "-o", str(tmp_sub), str(src_png)],
                    env=isolated_env,
                    check=True,
                    capture_output=True,
                )
                generated = tmp_sub / f"{src_png.stem}.jpg"
                shutil.copy2(generated, raw_jpg)
            else:
                raise SkipTest("Neither magick nor konvert available to synthesize base JPEG")
            out_jpg.write_bytes(inject_jpeg_exif_orientation(raw_jpg.read_bytes(), 6))
            raw_jpg.unlink(missing_ok=True)
            self._cache["exif_orient6_jpg"] = out_jpg
        return self._cache["exif_orient6_jpg"]  # type: ignore[return-value]

    def qr_png(self) -> tuple[Path, str] | None:
        payload = "KONVERT-E2E-V060"
        if "qr_png" not in self._cache:
            out = self.dir / "qr_code.png"
            if shutil.which("qrencode"):
                proc = subprocess.run(
                    ["qrencode", "-o", str(out), "-s", "8", "-m", "4", payload],
                    capture_output=True,
                    check=False,
                )
                if proc.returncode == 0 and out.is_file() and out.stat().st_size > 0:
                    self._cache["qr_png"] = out
                    return out, payload
            try:
                import qrcode  # type: ignore[import-not-found]

                img = qrcode.make(payload)
                img.save(out)
                if out.is_file() and out.stat().st_size > 0:
                    self._cache["qr_png"] = out
                    return out, payload
            except Exception:
                pass
            self._cache["qr_png"] = None
        cached = self._cache["qr_png"]
        return (cached, payload) if cached is not None else None

    def sample_mp4(self) -> Path:
        if "sample_mp4" not in self._cache:
            if not shutil.which("ffmpeg"):
                raise SkipTest("ffmpeg not found in PATH")
            out = self.dir / "sample_video.mp4"
            subprocess.run(
                [
                    "ffmpeg",
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=duration=2:size=320x180:rate=24",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=2",
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-preset",
                    "ultrafast",
                    "-crf",
                    "23",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "128k",
                    "-metadata",
                    "title=KonvertSecretTitle",
                    "-shortest",
                    str(out),
                ],
                check=True,
                capture_output=True,
            )
            self._cache["sample_mp4"] = out
        return self._cache["sample_mp4"]  # type: ignore[return-value]

    def even_non_mod16_mp4(self) -> Path:
        if "even_non_mod16_mp4" not in self._cache:
            if not shutil.which("ffmpeg"):
                raise SkipTest("ffmpeg not found in PATH")
            out = self.dir / "non_mod16_162x122.mp4"
            subprocess.run(
                [
                    "ffmpeg",
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=duration=1.5:size=162x122:rate=24",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=1.5",
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-preset",
                    "ultrafast",
                    "-crf",
                    "23",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "96k",
                    "-shortest",
                    str(out),
                ],
                check=True,
                capture_output=True,
            )
            self._cache["even_non_mod16_mp4"] = out
        return self._cache["even_non_mod16_mp4"]  # type: ignore[return-value]

    def sample_wav(self) -> Path:
        if "sample_wav" not in self._cache:
            self._cache["sample_wav"] = write_stereo_wav(self.dir / "tone_440hz.wav", 2.0, 440.0)
        return self._cache["sample_wav"]  # type: ignore[return-value]

    def sample_pdf_2page(self) -> Path:
        if "sample_pdf_2page" not in self._cache:
            self._cache["sample_pdf_2page"] = write_minimal_pdf(
                self.dir / "sample_2page.pdf",
                [
                    (240, 320, "Page 1 Konvert E2E"),
                    (320, 420, "Page 2 Konvert E2E"),
                ],
            )
        return self._cache["sample_pdf_2page"]  # type: ignore[return-value]

    def sample_pdf_extra(self) -> Path:
        if "sample_pdf_extra" not in self._cache:
            self._cache["sample_pdf_extra"] = write_minimal_pdf(
                self.dir / "sample_extra.pdf",
                [(260, 360, "Extra Page Konvert E2E")],
            )
        return self._cache["sample_pdf_extra"]  # type: ignore[return-value]

    def sample_docx(self) -> tuple[Path, str]:
        payload = "Konvert DOCX E2E Verification Payload"
        if "sample_docx" not in self._cache:
            self._cache["sample_docx"] = write_minimal_docx(self.dir / "sample.docx", payload)
        return self._cache["sample_docx"], payload  # type: ignore[return-value]

    def sample_udf(self) -> tuple[Path, str]:
        payload = "Konvert UDF E2E Verification Payload"
        if "sample_udf" not in self._cache:
            self._cache["sample_udf"] = write_minimal_udf(self.dir / "sample.udf", payload)
        return self._cache["sample_udf"], payload  # type: ignore[return-value]

    def sample_srt(self) -> Path:
        if "sample_srt" not in self._cache:
            p = self.dir / "sample.srt"
            p.write_text(
                "1\n"
                "00:00:01,000 --> 00:00:03,500\n"
                "<i>Hello</i> Konvert {value} world\n\n"
                "2\n"
                "00:00:04,250 --> 00:00:06,000\n"
                "{\\an8}<i>Second subtitle cue</i>\n",
                encoding="utf-8",
            )
            self._cache["sample_srt"] = p
        return self._cache["sample_srt"]  # type: ignore[return-value]

    def sample_vtt(self) -> Path:
        if "sample_vtt" not in self._cache:
            p = self.dir / "sample.vtt"
            p.write_text(
                "WEBVTT\n\n"
                "NOTE Generated by Konvert E2E harness\n\n"
                "00:00:01.000 --> 00:00:03.250\n"
                "Use {value} here.\n\n"
                "00:00:04.500 --> 00:00:06.750\n"
                "{\\an8}<i>Second WebVTT line</i>\n",
                encoding="utf-8",
            )
            self._cache["sample_vtt"] = p
        return self._cache["sample_vtt"]  # type: ignore[return-value]


# ---------------------------------------------------------------------------
# Binary Discovery & Validation Helpers
# ---------------------------------------------------------------------------


def detect_konvert_binary(explicit: str | None, repo_root: Path, real_home: Path) -> str | None:
    if explicit:
        p = Path(explicit).expanduser()
        if p.is_file() and os.access(p, os.X_OK):
            return str(p.resolve())
        found = shutil.which(explicit)
        if found:
            return found
        raise SystemExit(f"Error: --bin executable not found or not executable: {explicit}")

    for cand in (
        repo_root / "target" / "release" / "konvert",
        real_home / ".local" / "bin" / "konvert",
    ):
        if cand.is_file() and os.access(cand, os.X_OK):
            return str(cand.resolve())

    return shutil.which("konvert")


def detect_gui_binary(explicit: str | None, repo_root: Path, real_home: Path) -> str | None:
    if explicit:
        p = Path(explicit).expanduser()
        if p.is_file() and os.access(p, os.X_OK):
            return str(p.resolve())
        found = shutil.which(explicit)
        if found:
            return found
        raise SystemExit(f"Error: --gui-bin executable not found or not executable: {explicit}")

    for cand in (
        repo_root / "gui" / "build" / "konvert-settings",
        real_home / ".local" / "bin" / "konvert-settings",
    ):
        if cand.is_file() and os.access(cand, os.X_OK):
            return str(cand.resolve())

    return shutil.which("konvert-settings")


def ffprobe_json(path: Path) -> dict[str, Any]:
    if not shutil.which("ffprobe"):
        raise SkipTest("ffprobe not found in PATH")
    proc = subprocess.run(
        [
            "ffprobe",
            "-v",
            "error",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
            str(path),
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    return json.loads(proc.stdout)


def validate_kde_servicemenu_file(path: Path) -> None:
    """Validate structural integrity of a generated KDE KIO ServiceMenu .desktop file."""
    content = path.read_text(encoding="utf-8")
    sections: dict[str, dict[str, str]] = {}
    current: str | None = None

    for lineno, raw in enumerate(content.splitlines(), start=1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            current = line[1:-1]
            if current in sections:
                raise AssertionError(f"{path.name}:{lineno}: duplicate group [{current}]")
            sections[current] = {}
            continue
        if current is None or "=" not in line:
            raise AssertionError(f"{path.name}:{lineno}: malformed line outside group: {line!r}")
        key, val = line.split("=", 1)
        key = key.strip()
        if key in sections[current]:
            raise AssertionError(f"{path.name}:{lineno}: duplicate key '{key}' in [{current}]")
        sections[current][key] = val.strip()

    if "Desktop Entry" not in sections:
        raise AssertionError(f"{path.name}: missing [Desktop Entry] header")
    entry = sections["Desktop Entry"]
    assert entry.get("Type") == "Service", f"{path.name}: Type must be Service"
    assert (
        entry.get("X-KDE-ServiceTypes") == "KonqPopupMenu/Plugin"
    ), f"{path.name}: missing X-KDE-ServiceTypes=KonqPopupMenu/Plugin"
    mime = entry.get("MimeType", "")
    assert mime and mime.endswith(";"), f"{path.name}: invalid MimeType={mime!r}"
    actions_raw = entry.get("Actions", "")
    assert actions_raw and actions_raw.endswith(";"), f"{path.name}: invalid Actions={actions_raw!r}"

    action_ids = [a for a in actions_raw.split(";") if a]
    for aid in action_ids:
        if aid == "_SEPARATOR_":
            continue
        group_name = f"Desktop Action {aid}"
        if group_name not in sections:
            raise AssertionError(f"{path.name}: missing group [{group_name}] referenced by Actions=")
        grp = sections[group_name]
        assert grp.get("Name"), f"{path.name}: [{group_name}] missing Name="
        assert grp.get("Name[ru]"), f"{path.name}: [{group_name}] missing Name[ru]="
        assert grp.get("Icon"), f"{path.name}: [{group_name}] missing Icon="
        assert grp.get("Exec"), f"{path.name}: [{group_name}] missing Exec="

    # Also run desktop-file-validate if installed, allowing only known KDE Type=Service extensions.
    if shutil.which("desktop-file-validate"):
        proc = subprocess.run(
            ["desktop-file-validate", str(path)],
            capture_output=True,
            text=True,
            check=False,
        )
        combined = "\n".join(filter(None, (proc.stdout, proc.stderr)))
        allowed_kde_patterns = (
            'contains invalid action identifier',
            'which has an invalid action identifier',
            'required key "Name" in group "Desktop Entry" is not present',
            'but the type is "Service" while this key is only valid for type "Application"',
        )
        unexpected: list[str] = []
        for line in combined.splitlines():
            s = line.strip()
            if not s or ": warning:" in s:
                continue
            if not any(pat in s for pat in allowed_kde_patterns):
                unexpected.append(s)
        if unexpected:
            raise AssertionError(
                f"desktop-file-validate reported unexpected errors for {path.name}: "
                + "; ".join(unexpected)
            )


def validate_nemo_action_file(path: Path) -> None:
    """Validate structural integrity of a generated .nemo_action file."""
    content = path.read_text(encoding="utf-8")
    assert "[Nemo Action]" in content, f"{path.name}: missing [Nemo Action] section"
    kv: dict[str, str] = {}
    for line in content.splitlines():
        s = line.strip()
        if not s or s.startswith("#") or s.startswith("["):
            continue
        if "=" in s:
            k, v = s.split("=", 1)
            kv[k.strip()] = v.strip()
    for required in ("Name", "Name[ru]", "Exec", "Selection", "Quote", "Icon-Name"):
        assert kv.get(required), f"{path.name}: missing {required}="
    assert kv["Quote"] == "double", f"{path.name}: Quote must be double, got {kv['Quote']!r}"


# ---------------------------------------------------------------------------
# E2E Verification Harness
# ---------------------------------------------------------------------------


class VerifyHarness:
    """Orchestrates isolated E2E verification across all 7 sections."""

    def __init__(
        self,
        repo_root: Path,
        temp_root: Path,
        konvert_bin: str | None,
        gui_bin: str | None,
        real_home: Path,
        quick: bool,
        strict: bool,
        verbose: bool,
    ) -> None:
        self.repo_root = repo_root
        self.temp_root = temp_root.resolve()
        self.konvert_bin = konvert_bin
        self.gui_bin = gui_bin
        self.real_home = real_home
        self.quick = quick
        self.strict = strict
        self.verbose = verbose
        self.fixtures = FixtureStore(self.temp_root / "fixtures", konvert_bin)
        self.records: list[TestRecord] = []
        self._env_seq = 0
        self._help_cache: str | None = None
        self._use_color = sys.stdout.isatty() and not os.environ.get("NO_COLOR")

    def _color(self, text: str, code: str) -> str:
        if not self._use_color:
            return text
        return f"\033[{code}m{text}\033[0m"

    def make_isolated_env(
        self,
        tag: str,
        *,
        clear_qt_plugin_path: bool = True,
        extra_env: dict[str, str] | None = None,
    ) -> tuple[dict[str, str], IsolatedDirs]:
        """Build a strictly isolated XDG + HOME environment inside temp_root."""
        self._env_seq += 1
        safe_tag = re.sub(r"[^a-zA-Z0-9_-]+", "_", tag)
        base = self.temp_root / "runs" / f"{self._env_seq:03d}_{safe_tag}"
        dirs = IsolatedDirs(
            root=base,
            home=base / "home",
            config=base / "config",
            data=base / "data",
            cache=base / "cache",
            runtime=base / "runtime",
            work=base / "work",
        )
        for d in (dirs.home, dirs.config, dirs.data, dirs.cache, dirs.runtime, dirs.work):
            d.mkdir(parents=True, exist_ok=True)
        os.chmod(dirs.runtime, 0o700)

        env = dict(os.environ)
        env["HOME"] = str(dirs.home)
        env["XDG_CONFIG_HOME"] = str(dirs.config)
        env["XDG_DATA_HOME"] = str(dirs.data)
        env["XDG_CACHE_HOME"] = str(dirs.cache)
        env["XDG_RUNTIME_DIR"] = str(dirs.runtime)
        env.pop("DBUS_SESSION_BUS_ADDRESS", None)
        if clear_qt_plugin_path:
            env.pop("QT_PLUGIN_PATH", None)
        if extra_env:
            env.update(extra_env)

        # Defense-in-depth isolation invariant check before any subprocess spawns.
        for key in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"):
            resolved = Path(env[key]).resolve()
            if not str(resolved).startswith(str(self.temp_root) + os.sep):
                raise RuntimeError(f"Isolation violation for {key}={resolved}")

        return env, dirs

    def require_konvert(self) -> str:
        if not self.konvert_bin:
            raise SkipTest("konvert binary not found (build with cargo build --release --locked or pass --bin)")
        return self.konvert_bin

    def run_konvert(
        self,
        args: list[str],
        env: dict[str, str],
        *,
        timeout: float = 90.0,
        cwd: Path | None = None,
    ) -> subprocess.CompletedProcess[str]:
        binary = self.require_konvert()
        return subprocess.run(
            [binary, *args],
            env=env,
            cwd=str(cwd) if cwd else None,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )

    def konvert_help_text(self) -> str:
        if self._help_cache is None:
            env, _ = self.make_isolated_env("help_probe")
            proc = self.run_konvert(["--help"], env)
            self._help_cache = (proc.stdout or "") + "\n" + (proc.stderr or "")
        return self._help_cache

    def assert_ok(self, proc: subprocess.CompletedProcess[str], label: str) -> None:
        if proc.returncode != 0:
            err = (proc.stderr or proc.stdout or "").strip()
            snippet = err.splitlines()[-1] if err else f"exit code {proc.returncode}"
            raise AssertionError(f"{label} failed (rc={proc.returncode}): {snippet}")

    def run_test(self, section: str, name: str, fn: Callable[[], str | None]) -> None:
        t0 = time.perf_counter()
        try:
            detail = fn() or ""
            status = "PASS"
        except SkipTest as exc:
            status = "SKIP"
            detail = str(exc)
        except Exception as exc:
            status = "FAIL"
            detail = f"{type(exc).__name__}: {exc}" if not isinstance(exc, AssertionError) else str(exc)
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        rec = TestRecord(
            section=section,
            name=name,
            status=status,
            duration_ms=round(elapsed_ms, 1),
            detail=detail,
        )
        self.records.append(rec)

        badge_map = {
            "PASS": self._color("PASS", "32;1"),
            "SKIP": self._color("SKIP", "33;1"),
            "FAIL": self._color("FAIL", "31;1"),
        }
        badge = badge_map[status]
        suffix = f" — {detail}" if detail else ""
        print(f"  [{badge}] {name:<42} {elapsed_ms:7.1f} ms{suffix}")

    # -----------------------------------------------------------------------
    # Section 1: defaults
    # -----------------------------------------------------------------------

    def run_section_defaults(self) -> None:
        sec = "defaults"

        def t_clean_dump_config_json() -> str:
            env, dirs = self.make_isolated_env("defaults_clean")
            proc = self.run_konvert(["--dump-config-json"], env)
            self.assert_ok(proc, "--dump-config-json")
            cfg = json.loads(proc.stdout)

            # Read-only invocation must not create config.toml
            assert not (dirs.config / "konvert" / "config.toml").exists(), (
                "--dump-config-json must be read-only and not write config.toml"
            )

            g = cfg["general"]
            assert g["notification_enabled"] is True, f"notification_enabled={g['notification_enabled']}"
            assert g["output_directory"] is None, f"output_directory={g['output_directory']}"
            assert g["language"] is None, f"language={g['language']}"
            assert g["naming_mode"] == "replace", f"naming_mode={g['naming_mode']}"
            assert g["delete_original"] is False, f"delete_original={g['delete_original']}"
            assert g["skip_same_ext"] is False, f"skip_same_ext={g['skip_same_ext']}"
            assert g["skip_if_larger"] is True, f"skip_if_larger={g['skip_if_larger']}"
            assert g["discord_target_size"] == "10MB", f"discord_target_size={g['discord_target_size']}"
            assert g["auto_strip_metadata"] is False, f"auto_strip_metadata={g['auto_strip_metadata']}"
            assert g["larger_convert_policy"] == "ask", f"larger_convert_policy={g['larger_convert_policy']}"

            assert cfg["audio"]["bitrate"] == "192k", f"audio.bitrate={cfg['audio']['bitrate']}"
            assert cfg["image"]["quality"] == 85, f"image.quality={cfg['image']['quality']}"
            assert cfg["image"]["lossless"] is False, f"image.lossless={cfg['image']['lossless']}"
            assert cfg["video"]["crf"] == 23, f"video.crf={cfg['video']['crf']}"
            assert cfg["video"]["preset"] == "medium", f"video.preset={cfg['video']['preset']}"
            assert cfg["video"]["lossless"] is False, f"video.lossless={cfg['video']['lossless']}"
            assert cfg["video"]["hwaccel"] == "auto", f"video.hwaccel={cfg['video']['hwaccel']}"
            assert cfg["document"]["pdf_dpi"] == 300, f"document.pdf_dpi={cfg['document']['pdf_dpi']}"

            cm = cfg["context_menu"]
            assert cm["dolphin_top_level"] is True, f"dolphin_top_level={cm['dolphin_top_level']}"
            assert cm["dolphin_flat_menu"] is False, f"dolphin_flat_menu={cm['dolphin_flat_menu']}"
            assert cm["pinned_actions"] == [], f"pinned_actions={cm['pinned_actions']}"
            enabled = set(cm["enabled_actions"])
            missing_rf = [a for a in ROTATE_FLIP_ACTIONS if a not in enabled]
            assert not missing_rf, f"RotateFlip actions missing from default enabled_actions: {missing_rf}"
            return f"audio=192k, {len(cm['enabled_actions'])} default actions incl. 5 RotateFlip"

        def t_rust_qt6_reset_defaults_parity() -> str:
            cpp_path = self.repo_root / "gui" / "src" / "configmanager.cpp"
            if not cpp_path.is_file():
                raise SkipTest("gui/src/configmanager.cpp not found")

            env, _ = self.make_isolated_env("defaults_parity")
            proc = self.run_konvert(["--dump-config-json"], env)
            self.assert_ok(proc, "--dump-config-json")
            rust_cfg = json.loads(proc.stdout)
            qt_cfg = parse_qt6_reset_defaults(cpp_path)

            mismatches: list[str] = []
            for group in ("general", "image", "video", "audio", "document"):
                for key, qt_val in qt_cfg[group].items():
                    rust_val = rust_cfg[group].get(key)
                    if rust_val != qt_val:
                        mismatches.append(f"{group}.{key}: rust={rust_val!r} != qt6={qt_val!r}")

            for key in ("dolphin_top_level", "dolphin_flat_menu", "pinned_actions"):
                if rust_cfg["context_menu"].get(key) != qt_cfg["context_menu"][key]:
                    mismatches.append(
                        f"context_menu.{key}: rust={rust_cfg['context_menu'].get(key)!r} "
                        f"!= qt6={qt_cfg['context_menu'][key]!r}"
                    )

            rust_actions = rust_cfg["context_menu"]["enabled_actions"]
            qt_actions = qt_cfg["context_menu"]["enabled_actions"]
            rust_set, qt_set = set(rust_actions), set(qt_actions)
            if len(rust_actions) != len(rust_set):
                mismatches.append("Rust enabled_actions contains duplicates")
            if len(qt_actions) != len(qt_set):
                mismatches.append("Qt6 enabledActions contains duplicates")
            if rust_set != qt_set:
                only_rust = sorted(rust_set - qt_set)
                only_qt = sorted(qt_set - rust_set)
                mismatches.append(
                    f"enabled_actions mismatch (only_rust={only_rust}, only_qt={only_qt})"
                )
            for rf in ROTATE_FLIP_ACTIONS:
                if rf not in rust_set or rf not in qt_set:
                    mismatches.append(f"RotateFlip action {rf!r} missing from defaults")

            assert not mismatches, "; ".join(mismatches)
            return f"exact parity across all scalar fields + {len(rust_set)} enabled_actions"

        def t_config_upgrade_safety() -> str:
            env, dirs = self.make_isolated_env("defaults_upgrade")
            cfg_file = dirs.config / "konvert" / "config.toml"
            cfg_file.parent.mkdir(parents=True, exist_ok=True)
            cfg_file.write_text(
                '[image]\nquality = 72\n\n[profiles.my_custom]\nquality = 68\nbitrate = "256k"\n',
                encoding="utf-8",
            )
            proc = self.run_konvert(["--dump-config-json"], env)
            self.assert_ok(proc, "--dump-config-json on partial config.toml")
            cfg = json.loads(proc.stdout)

            assert cfg["image"]["quality"] == 72, f"custom image.quality lost: {cfg['image']}"
            assert "my_custom" in cfg["profiles"], f"custom profile lost: {cfg['profiles']}"
            assert cfg["profiles"]["my_custom"]["quality"] == 68
            assert cfg["profiles"]["my_custom"]["bitrate"] == "256k"
            # Missing fields must populate cleanly from v0.6.1 defaults
            assert cfg["audio"]["bitrate"] == "192k"
            assert cfg["video"]["crf"] == 23
            assert cfg["video"]["preset"] == "medium"
            assert cfg["general"]["naming_mode"] == "replace"
            assert cfg["general"]["delete_original"] is False
            assert cfg["general"]["skip_if_larger"] is True
            assert cfg["general"]["discord_target_size"] == "10MB"
            assert cfg["general"]["auto_strip_metadata"] is False
            assert cfg["general"]["larger_convert_policy"] == "ask"
            assert cfg["context_menu"]["dolphin_top_level"] is True
            assert cfg["document"]["pdf_dpi"] == 300
            assert "rotate_90" in cfg["context_menu"]["enabled_actions"]
            return "image.quality=72 + profiles.my_custom preserved; missing defaults filled"

        def t_reset_config_cli() -> str:
            env, dirs = self.make_isolated_env("defaults_reset_cli")
            cfg_file = dirs.config / "konvert" / "config.toml"
            cfg_file.parent.mkdir(parents=True, exist_ok=True)
            cfg_file.write_text(
                '[general]\nskip_if_larger = false\ndiscord_target_size = "50MB"\nauto_strip_metadata = true\nlarger_convert_policy = "skip"\n\n[image]\nquality = 42\n\n[audio]\nbitrate = "320k"\n',
                encoding="utf-8",
            )
            proc_reset = self.run_konvert(["--reset-config"], env)
            self.assert_ok(proc_reset, "--reset-config")
            proc_dump = self.run_konvert(["--dump-config-json"], env)
            self.assert_ok(proc_dump, "--dump-config-json after --reset-config")
            cfg = json.loads(proc_dump.stdout)
            assert cfg["general"]["skip_if_larger"] is True
            assert cfg["general"]["discord_target_size"] == "10MB"
            assert cfg["general"]["auto_strip_metadata"] is False
            assert cfg["general"]["larger_convert_policy"] == "ask"
            assert cfg["image"]["quality"] == 85
            assert cfg["audio"]["bitrate"] == "192k"
            return "--reset-config restored defaults (skip_if_larger=true, discord=10MB, auto_strip=false, larger=ask)"

        self.run_test(sec, "clean_dump_config_json", t_clean_dump_config_json)
        self.run_test(sec, "rust_qt6_reset_defaults_parity", t_rust_qt6_reset_defaults_parity)
        self.run_test(sec, "config_upgrade_safety", t_config_upgrade_safety)
        self.run_test(sec, "reset_config_cli", t_reset_config_cli)

    # -----------------------------------------------------------------------
    # Section 2: cli
    # -----------------------------------------------------------------------

    def run_section_cli(self) -> None:
        sec = "cli"

        def t_version() -> str:
            env, _ = self.make_isolated_env("cli_version")
            proc = self.run_konvert(["--version"], env)
            self.assert_ok(proc, "--version")
            out = proc.stdout.strip()
            assert out.lower().startswith("konvert "), f"unexpected --version output: {out!r}"
            return out

        def t_doctor() -> str:
            if not shutil.which("ffmpeg") or not shutil.which("ffprobe"):
                raise SkipTest("ffmpeg/ffprobe missing; --doctor requires both")
            env, _ = self.make_isolated_env("cli_doctor")
            proc = self.run_konvert(["--doctor"], env)
            self.assert_ok(proc, "--doctor")
            assert "FFmpeg" in proc.stdout or "ffmpeg" in proc.stdout.lower()
            return "required dependencies healthy"

        def t_integration_status_json() -> str:
            env, _ = self.make_isolated_env("cli_integ_status")
            proc = self.run_konvert(["--integration-status-json"], env)
            self.assert_ok(proc, "--integration-status-json")
            data = json.loads(proc.stdout)
            assert isinstance(data.get("managers"), list), "missing managers list"
            assert isinstance(data.get("any_missing"), bool), "missing any_missing bool"
            ids = {m["id"] for m in data["managers"]}
            assert {"dolphin", "nautilus", "nemo", "thunar"}.issubset(ids), f"unexpected managers: {ids}"
            return f"{len(data['managers'])} managers reported, any_missing={data['any_missing']}"

        def t_issue8_compress_delete_original_png() -> str:
            env, dirs = self.make_isolated_env("cli_issue8_png")
            src = dirs.work / "photo.png"
            shutil.copy2(self.fixtures.compress_png(), src)
            orig_size = src.stat().st_size

            proc = self.run_konvert(["-t", "compress", "--delete-original", "--no-notify", str(src)], env)
            self.assert_ok(proc, "-t compress --delete-original PNG")

            assert not src.exists(), "original PNG should have been moved to isolated Trash"
            clean_out = dirs.work / "photo.webp"
            assert clean_out.is_file() and clean_out.stat().st_size > 0, (
                f"expected clean restored filename photo.webp; found {[p.name for p in dirs.work.iterdir()]}"
            )
            assert not list(dirs.work.glob("*_1.*")) and not list(dirs.work.glob("*_compressed.*")), (
                f"unexpected suffixed output remained: {[p.name for p in dirs.work.iterdir()]}"
            )
            trash_files_dir = dirs.data / "Trash" / "files"
            trashed = list(trash_files_dir.glob("photo*.png")) if trash_files_dir.exists() else []
            assert trashed, f"original PNG not found in isolated Trash ({trash_files_dir})"
            assert trashed[0].stat().st_size == orig_size, "trashed original size mismatch"
            return f"trashed photo.png ({orig_size} B), restored clean photo.webp ({clean_out.stat().st_size} B)"

        def t_issue8_compress_delete_original_mp4() -> str:
            env, dirs = self.make_isolated_env("cli_issue8_mp4")
            src = dirs.work / "clip.mp4"
            shutil.copy2(self.fixtures.sample_mp4(), src)
            orig_size = src.stat().st_size

            proc = self.run_konvert(["-t", "compress", "--delete-original", "--no-notify", str(src)], env)
            self.assert_ok(proc, "-t compress --delete-original MP4")

            assert src.is_file() and src.stat().st_size > 0, "clean restored clip.mp4 must exist"
            assert not list(dirs.work.glob("*_compressed.*")) and not list(dirs.work.glob("*_1.*")), (
                f"unexpected suffixed output remained: {[p.name for p in dirs.work.iterdir()]}"
            )
            trash_files_dir = dirs.data / "Trash" / "files"
            trashed = list(trash_files_dir.glob("clip*.mp4")) if trash_files_dir.exists() else []
            assert trashed, f"original MP4 not found in isolated Trash ({trash_files_dir})"
            assert trashed[0].stat().st_size == orig_size
            info = ffprobe_json(src)
            assert any(s.get("codec_type") == "video" for s in info.get("streams", []))
            return f"trashed clip.mp4, restored clean clip.mp4 ({src.stat().st_size} B)"

        def t_negation_no_delete_original() -> str:
            env, dirs = self.make_isolated_env("cli_no_delete_orig")
            cfg_file = dirs.config / "konvert" / "config.toml"
            cfg_file.parent.mkdir(parents=True, exist_ok=True)
            cfg_file.write_text("[general]\ndelete_original = true\n", encoding="utf-8")

            src = dirs.work / "keepme.png"
            shutil.copy2(self.fixtures.sample_png(), src)
            trash_files_dir = dirs.data / "Trash" / "files"
            before_trash = len(list(trash_files_dir.glob("*"))) if trash_files_dir.exists() else 0

            proc = self.run_konvert(
                ["-t", "webp", "--no-delete-original", "--no-notify", str(src)],
                env,
            )
            self.assert_ok(proc, "--no-delete-original")

            assert src.is_file(), "original file must remain untouched with --no-delete-original"
            assert (dirs.work / "keepme.webp").is_file(), "converted webp must exist"
            after_trash = len(list(trash_files_dir.glob("*"))) if trash_files_dir.exists() else 0
            assert after_trash == before_trash, f"Trash count changed: {before_trash} -> {after_trash}"
            return "original kept, Trash count unchanged (0)"

        def t_issue9_skip_if_larger_and_negation() -> str:
            env, dirs = self.make_isolated_env("cli_issue9_larger")
            # 1. v0.6.1: Format conversions (e.g. PNG -> BMP) must NOT be discarded by skip_if_larger
            src_png = dirs.work / "tiny.png"
            shutil.copy2(self.fixtures.tiny_png(), src_png)
            proc_fmt = self.run_konvert(["-t", "bmp", "--skip-if-larger", "--no-notify", str(src_png)], env)
            self.assert_ok(proc_fmt, "--skip-if-larger format conversion PNG -> BMP")
            bmp_out = dirs.work / "tiny.bmp"
            assert bmp_out.is_file() and bmp_out.stat().st_size > src_png.stat().st_size, (
                "format conversion PNG -> BMP must be preserved even with --skip-if-larger"
            )
            assert src_png.is_file(), "original PNG must remain untouched"

            # 2. Compression (-t compress) MUST discard bloated output when --skip-if-larger is active
            noisy_png = dirs.work / "noisy.png"
            rng = random.Random(123)
            noisy_rows: list[bytes] = []
            for _ in range(32):
                row = bytearray()
                for _ in range(32):
                    row.extend((rng.randint(0, 255), rng.randint(0, 255), rng.randint(0, 255)))
                noisy_rows.append(bytes(row))
            write_png_rgb(noisy_png, 32, 32, noisy_rows)
            proc_jpg = self.run_konvert(["-t", "jpg", "-q", "5", "--no-notify", str(noisy_png)], env)
            self.assert_ok(proc_jpg, "create small low-quality noisy.jpg")
            noisy_jpg = dirs.work / "noisy.jpg"
            assert noisy_jpg.is_file() and noisy_jpg.stat().st_size > 0

            proc1 = self.run_konvert(
                ["-t", "compress", "-q", "100", "--skip-if-larger", "--no-notify", str(noisy_jpg)],
                env,
            )
            self.assert_ok(proc1, "--skip-if-larger on noisy JPG -t compress")
            comp_out = dirs.work / "noisy_compressed.webp"
            assert not comp_out.exists(), "larger compressed WebP output must be skipped/discarded"
            assert noisy_jpg.is_file(), "original JPG must remain untouched"

            # 3. Enable skip_if_larger in config and override with --no-skip-if-larger
            cfg_file = dirs.config / "konvert" / "config.toml"
            cfg_file.parent.mkdir(parents=True, exist_ok=True)
            cfg_file.write_text("[general]\nskip_if_larger = true\n", encoding="utf-8")

            proc2 = self.run_konvert(
                ["-t", "compress", "-q", "100", "--no-skip-if-larger", "--no-notify", str(noisy_jpg)],
                env,
            )
            self.assert_ok(proc2, "--no-skip-if-larger override on -t compress")
            assert comp_out.is_file() and comp_out.stat().st_size > noisy_jpg.stat().st_size, (
                "--no-skip-if-larger must force keeping larger compressed WebP output"
            )
            return (
                f"kept BMP format convert ({bmp_out.stat().st_size}B); "
                f"skipped {noisy_jpg.stat().st_size}B->compress; "
                f"--no-skip-if-larger wrote {comp_out.stat().st_size}B"
            )

        def t_skip_same_ext_and_negation() -> str:
            env, dirs = self.make_isolated_env("cli_skip_same_ext")
            src = dirs.work / "same.png"
            shutil.copy2(self.fixtures.sample_png(), src)

            proc1 = self.run_konvert(["-t", "png", "--skip-same-ext", "--no-notify", str(src)], env)
            self.assert_ok(proc1, "--skip-same-ext")
            assert not (dirs.work / "same_konvert.png").exists(), (
                "same-extension PNG should have been skipped"
            )

            cfg_file = dirs.config / "konvert" / "config.toml"
            cfg_file.parent.mkdir(parents=True, exist_ok=True)
            cfg_file.write_text("[general]\nskip_same_ext = true\n", encoding="utf-8")

            proc2 = self.run_konvert(["-t", "png", "--no-skip-same-ext", "--no-notify", str(src)], env)
            self.assert_ok(proc2, "--no-skip-same-ext override")
            out_png = dirs.work / "same_konvert.png"
            assert out_png.is_file() and out_png.stat().st_size > 0, (
                "--no-skip-same-ext must override config and produce same_konvert.png"
            )
            return "skip + --no-skip-same-ext override verified"

        def t_dry_run() -> str:
            env, dirs = self.make_isolated_env("cli_dry_run")
            src = dirs.work / "preview.png"
            shutil.copy2(self.fixtures.sample_png(), src)

            proc = self.run_konvert(["--dry-run", "-t", "webp", "--no-notify", str(src)], env)
            self.assert_ok(proc, "--dry-run")
            assert "[Dry Run]" in proc.stdout, f"expected [Dry Run] in stdout: {proc.stdout!r}"
            assert not (dirs.work / "preview.webp").exists(), "--dry-run must not write output files"
            return "planned without writing to disk"

        def t_json_ndjson_progress() -> str:
            help_text = self.konvert_help_text()
            if not re.search(r"(?:^|\s)--json(?:\s|,|$)", help_text, re.MULTILINE):
                raise SkipTest("--json NDJSON progress flag not exposed by this konvert binary")
            env, dirs = self.make_isolated_env("cli_json_ndjson")
            src = dirs.work / "ndjson.png"
            shutil.copy2(self.fixtures.sample_png(), src)
            proc = self.run_konvert(["-t", "webp", "--json", "--no-notify", str(src)], env)
            self.assert_ok(proc, "--json NDJSON progress")
            lines = [ln for ln in proc.stdout.splitlines() if ln.strip()]
            assert lines, "expected at least one NDJSON line on stdout"
            parsed = [json.loads(ln) for ln in lines]
            return f"{len(parsed)} valid NDJSON event(s)"

        def t_mixed_media_ignore_unsupported() -> str:
            env, dirs = self.make_isolated_env("cli_mixed_media")
            img = dirs.work / "frame.png"
            shutil.copy2(self.fixtures.sample_png(), img)
            unknown = dirs.work / "readme.xyz"
            unknown.write_text("unsupported blob", encoding="utf-8")

            inputs = [str(img), str(unknown)]
            has_ffmpeg = shutil.which("ffmpeg") is not None
            vid: Path | None = None
            if has_ffmpeg:
                vid = dirs.work / "clip.mp4"
                shutil.copy2(self.fixtures.sample_mp4(), vid)
                inputs.append(str(vid))

            proc = self.run_konvert(
                [
                    "--target-image",
                    "webp",
                    "--target-video",
                    "3gp",
                    "--ignore-unsupported",
                    "--no-notify",
                    *inputs,
                ],
                env,
            )
            self.assert_ok(proc, "mixed-media --target-image/--target-video --ignore-unsupported")

            webp_out = dirs.work / "frame.webp"
            assert webp_out.is_file() and webp_out.stat().st_size > 0, "frame.webp missing"
            assert unknown.is_file(), "unsupported file must remain untouched"
            if vid is not None:
                gp3_out = dirs.work / "clip.3gp"
                assert gp3_out.is_file() and gp3_out.stat().st_size > 0, "clip.3gp missing"
                return "frame.webp + clip.3gp created, readme.xyz ignored"
            return "frame.webp created, readme.xyz ignored (ffmpeg absent for 3gp)"

        def t_adversarial_unicode_filename() -> str:
            env, dirs = self.make_isolated_env("cli_unicode")
            src = dirs.work / "örnek dosya (1).png"
            shutil.copy2(self.fixtures.unicode_png(), src)

            proc = self.run_konvert(["-t", "webp", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Unicode filename conversion")
            out = dirs.work / "örnek dosya (1).webp"
            assert out.is_file() and out.stat().st_size > 0, "örnek dosya (1).webp not created"
            assert out.read_bytes()[:4] == b"RIFF"
            return f"örnek dosya (1).webp ({out.stat().st_size} B)"

        def t_discord_target_and_legacy_aliases() -> str:
            if not shutil.which("magick") and not shutil.which("convert"):
                raise SkipTest("ImageMagick missing; -t discord image compression requires magick/convert")
            env, dirs = self.make_isolated_env("cli_discord")
            # Configure a small custom discord_target_size (40KB -> headroom 38912 B < 40000 B)
            cfg_proc = self.run_konvert(
                ["--config-set", "general.discord_target_size=40KB"], env
            )
            self.assert_ok(cfg_proc, "--config-set general.discord_target_size=40KB")

            # Generate a noisy ~60KB+ PNG so compression must target <= 38912 B
            noisy_png = dirs.work / "big_noisy.png"
            rng = random.Random(77)
            rows: list[bytes] = []
            for _ in range(160):
                row = bytearray()
                for _ in range(160):
                    row.extend((rng.randint(0, 255), rng.randint(0, 255), rng.randint(0, 255)))
                rows.append(bytes(row))
            write_png_rgb(noisy_png, 160, 160, rows)
            orig_size = noisy_png.stat().st_size
            assert orig_size > 40 * 1024, f"expected >40KB noisy PNG, got {orig_size}"

            proc = self.run_konvert(["-t", "discord", "--no-notify", str(noisy_png)], env)
            self.assert_ok(proc, "-t discord noisy PNG")
            out = dirs.work / "big_noisy_discord.webp"
            assert out.is_file(), f"expected big_noisy_discord.webp; found {[p.name for p in dirs.work.iterdir()]}"
            out_size = out.stat().st_size
            safe_limit = (40 * 1024 * 95) // 100
            assert out_size <= safe_limit, f"discord output {out_size} > safe headroom limit {safe_limit}"

            # Legacy aliases -t discord_20mb / -t discord_8mb plan to *_discord.*
            for alias in ("discord_20mb", "discord_8mb"):
                dry = self.run_konvert(["--dry-run", "-t", alias, str(noisy_png)], env)
                self.assert_ok(dry, f"--dry-run -t {alias}")
                assert "big_noisy_discord" in dry.stdout, f"alias {alias} did not route to discord output: {dry.stdout}"

            return f"compressed {orig_size} B -> {out_size} B (<= {safe_limit} B headroom), aliases OK"

        def t_auto_strip_metadata_and_negation() -> str:
            env, dirs = self.make_isolated_env("cli_auto_strip")
            base_png = dirs.work / "src.png"
            shutil.copy2(self.fixtures.sample_png(), base_png)
            # Create JPEG and inject EXIF APP1 Orientation=6
            proc_jpg = self.run_konvert(["-t", "jpg", "--no-notify", str(base_png)], env)
            self.assert_ok(proc_jpg, "PNG -> JPG")
            raw_jpg = (dirs.work / "src.jpg").read_bytes()
            tagged_jpg = dirs.work / "tagged.jpg"
            tagged_jpg.write_bytes(inject_jpeg_exif_orientation(raw_jpg, 6))
            assert b"Exif\x00\x00" in tagged_jpg.read_bytes()

            # 1. --auto-strip-metadata strips EXIF from WebP/JPG output
            proc_strip = self.run_konvert(
                ["-t", "webp", "--auto-strip-metadata", "--no-notify", str(tagged_jpg)],
                env,
            )
            self.assert_ok(proc_strip, "-t webp --auto-strip-metadata")
            out_webp = dirs.work / "tagged.webp"
            assert out_webp.is_file() and b"Exif\x00\x00" not in out_webp.read_bytes()

            # 2. Config general.auto_strip_metadata=true + --no-auto-strip-metadata override
            cfg_proc = self.run_konvert(
                ["--config-set", "general.auto_strip_metadata=true"], env
            )
            self.assert_ok(cfg_proc, "--config-set general.auto_strip_metadata=true")
            proc_no = self.run_konvert(
                ["-t", "jpg", "--force", "--no-auto-strip-metadata", "--no-notify", str(tagged_jpg)],
                env,
            )
            self.assert_ok(proc_no, "--no-auto-strip-metadata")
            return "EXIF stripped with --auto-strip-metadata; --no-auto-strip-metadata flag accepted"

        def t_larger_convert_policy() -> str:
            env, dirs = self.make_isolated_env("cli_larger_policy")
            src = dirs.work / "tiny.png"
            shutil.copy2(self.fixtures.tiny_png(), src)
            orig_size = src.stat().st_size

            # 1. Default "ask" in non-interactive mode (KONVERT_NON_INTERACTIVE=1) keeps BMP
            env_ni = dict(env)
            env_ni["KONVERT_NON_INTERACTIVE"] = "1"
            p_ask = self.run_konvert(["-t", "bmp", "--no-notify", str(src)], env_ni)
            self.assert_ok(p_ask, "larger_convert_policy=ask (non-interactive)")
            bmp = dirs.work / "tiny.bmp"
            assert bmp.is_file() and bmp.stat().st_size > orig_size
            bmp.unlink()

            # 2. "keep" keeps BMP
            self.assert_ok(
                self.run_konvert(["--config-set", "general.larger_convert_policy=keep"], env),
                "set larger_convert_policy=keep",
            )
            p_keep = self.run_konvert(["-t", "bmp", "--no-notify", str(src)], env)
            self.assert_ok(p_keep, "larger_convert_policy=keep")
            assert bmp.is_file() and bmp.stat().st_size > orig_size
            bmp.unlink()

            # 3. "skip" removes bloated BMP and leaves original untouched even with --delete-original
            self.assert_ok(
                self.run_konvert(["--config-set", "general.larger_convert_policy=skip"], env),
                "set larger_convert_policy=skip",
            )
            p_skip = self.run_konvert(
                ["-t", "bmp", "--delete-original", "--no-notify", str(src)],
                env,
            )
            self.assert_ok(p_skip, "larger_convert_policy=skip")
            assert not bmp.exists(), "larger BMP must be discarded when larger_convert_policy=skip"
            assert src.is_file(), "original PNG must remain untouched when skipped"
            assert "Skipped (output would be larger" in p_skip.stdout, f"missing skip message: {p_skip.stdout!r}"
            return "ask(non-interactive)->keep, keep->kept, skip->discarded & original preserved"

        self.run_test(sec, "version_flag", t_version)
        self.run_test(sec, "doctor_flag", t_doctor)
        self.run_test(sec, "integration_status_json", t_integration_status_json)
        self.run_test(sec, "issue8_compress_delete_original_png", t_issue8_compress_delete_original_png)
        if not self.quick:
            self.run_test(sec, "issue8_compress_delete_original_mp4", t_issue8_compress_delete_original_mp4)
        self.run_test(sec, "negation_no_delete_original", t_negation_no_delete_original)
        self.run_test(sec, "issue9_skip_if_larger_and_negation", t_issue9_skip_if_larger_and_negation)
        self.run_test(sec, "skip_same_ext_and_negation", t_skip_same_ext_and_negation)
        self.run_test(sec, "discord_target_and_legacy_aliases", t_discord_target_and_legacy_aliases)
        self.run_test(sec, "auto_strip_metadata_and_negation", t_auto_strip_metadata_and_negation)
        self.run_test(sec, "larger_convert_policy", t_larger_convert_policy)
        self.run_test(sec, "dry_run", t_dry_run)
        if not self.quick or re.search(r"(?:^|\s)--json(?:\s|,|$)", self.konvert_help_text(), re.MULTILINE):
            self.run_test(sec, "json_ndjson_progress", t_json_ndjson_progress)
        self.run_test(sec, "mixed_media_ignore_unsupported", t_mixed_media_ignore_unsupported)
        self.run_test(sec, "adversarial_unicode_filename", t_adversarial_unicode_filename)

    # -----------------------------------------------------------------------
    # Section 3: converters
    # -----------------------------------------------------------------------

    def run_section_converters(self) -> None:
        sec = "converters"

        # --- Images ---
        def t_img_webp() -> str:
            env, dirs = self.make_isolated_env("conv_img_webp")
            src = dirs.work / "in.png"
            shutil.copy2(self.fixtures.sample_png(), src)
            proc = self.run_konvert(["-t", "webp", "--no-notify", str(src)], env)
            self.assert_ok(proc, "PNG -> WebP")
            out = dirs.work / "in.webp"
            raw = out.read_bytes()
            assert raw[:4] == b"RIFF" and raw[8:12] == b"WEBP", "invalid WebP header"
            return f"{len(raw)} B"

        def t_img_jpg_rgba() -> str:
            env, dirs = self.make_isolated_env("conv_img_jpg")
            src = dirs.work / "alpha.png"
            shutil.copy2(self.fixtures.rgba_png(), src)
            proc = self.run_konvert(["-t", "jpg", "--no-skip-if-larger", "--no-notify", str(src)], env)
            self.assert_ok(proc, "RGBA PNG -> JPG")
            out = dirs.work / "alpha.jpg"
            raw = out.read_bytes()
            assert raw.startswith(b"\xff\xd8\xff"), "invalid JPEG header"
            w, h = read_image_dimensions(out)
            assert (w, h) == (128, 128), f"unexpected dims {(w, h)}"
            return f"{len(raw)} B, {w}x{h}"

        def t_img_png_from_exif_orient6() -> str:
            env, dirs = self.make_isolated_env("conv_img_png_exif")
            exif_src = self.fixtures.exif_orient6_jpg(env)
            src = dirs.work / "orient6.jpg"
            shutil.copy2(exif_src, src)
            raw_w, raw_h = read_image_dimensions(src)
            assert (raw_w, raw_h) == (200, 100), f"expected raw JPEG 200x100, got {(raw_w, raw_h)}"

            proc = self.run_konvert(["-t", "png", "--no-skip-if-larger", "--no-notify", str(src)], env)
            self.assert_ok(proc, "EXIF Orientation=6 JPG -> PNG")
            out = dirs.work / "orient6.png"
            assert out.read_bytes().startswith(b"\x89PNG\r\n\x1a\n")
            w, h = read_image_dimensions(out)
            assert (w, h) == (100, 200), f"EXIF Orientation=6 not applied: got {w}x{h}, expected 100x200"
            return f"EXIF orient=6 auto-rotated 200x100 -> {w}x{h}"

        def t_img_avif() -> str:
            env, dirs = self.make_isolated_env("conv_img_avif")
            src = dirs.work / "in.png"
            shutil.copy2(self.fixtures.sample_png(), src)
            proc = self.run_konvert(["-t", "avif", "--no-notify", str(src)], env)
            self.assert_ok(proc, "PNG -> AVIF")
            out = dirs.work / "in.avif"
            raw = out.read_bytes()
            assert len(raw) > 16 and raw[4:8] == b"ftyp", "invalid AVIF ISO-BMFF header"
            return f"{len(raw)} B"

        def t_img_jxl() -> str:
            if not shutil.which("cjxl"):
                raise SkipTest("cjxl not found in PATH")
            env, dirs = self.make_isolated_env("conv_img_jxl")
            src = dirs.work / "in.png"
            shutil.copy2(self.fixtures.sample_png(), src)
            proc = self.run_konvert(["-t", "jxl", "--no-notify", str(src)], env)
            self.assert_ok(proc, "PNG -> JXL")
            out = dirs.work / "in.jxl"
            raw = out.read_bytes()
            assert raw.startswith(b"\xff\x0a") or raw.startswith(
                b"\x00\x00\x00\x0cJXL \r\n\x87\x0a"
            ), "invalid JXL signature"
            return f"{len(raw)} B"

        def t_img_ico() -> str:
            env, dirs = self.make_isolated_env("conv_img_ico")
            src = dirs.work / "icon.png"
            shutil.copy2(self.fixtures.rgba_png(), src)
            proc = self.run_konvert(["-t", "ico", "--no-skip-if-larger", "--no-notify", str(src)], env)
            self.assert_ok(proc, "PNG -> ICO")
            out = dirs.work / "icon.ico"
            raw = out.read_bytes()
            assert raw.startswith(b"\x00\x00\x01\x00"), "invalid ICO header"
            return f"{len(raw)} B"

        def t_img_compress() -> str:
            env, dirs = self.make_isolated_env("conv_img_compress")
            src = dirs.work / "photo.png"
            shutil.copy2(self.fixtures.compress_png(), src)
            proc = self.run_konvert(["-t", "compress", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Image compress")
            out = dirs.work / "photo_compressed.webp"
            assert out.is_file() and out.stat().st_size < src.stat().st_size, (
                f"expected compressed size < {src.stat().st_size}, got {out.stat().st_size if out.exists() else 'missing'}"
            )
            return f"{src.stat().st_size} B -> {out.stat().st_size} B"

        def t_img_web_opt() -> str:
            env, dirs = self.make_isolated_env("conv_img_web_opt")
            src = dirs.work / "hero.png"
            shutil.copy2(self.fixtures.compress_png(), src)
            proc = self.run_konvert(["-t", "web_opt", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Image web_opt")
            out = dirs.work / "hero_web.webp"
            assert out.is_file() and out.stat().st_size > 0
            return f"{out.stat().st_size} B"

        def t_img_strip_metadata() -> str:
            env, dirs = self.make_isolated_env("conv_img_strip")
            exif_src = self.fixtures.exif_orient6_jpg(env)
            src = dirs.work / "meta.jpg"
            shutil.copy2(exif_src, src)
            assert b"Exif\x00\x00" in src.read_bytes(), "fixture must contain EXIF bytes"
            proc = self.run_konvert(["--strip-metadata", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Image strip-metadata")
            out = dirs.work / "meta_clean.jpg"
            raw = out.read_bytes()
            assert raw.startswith(b"\xff\xd8\xff")
            assert b"Exif\x00\x00" not in raw, "EXIF header still present after strip-metadata"
            return f"EXIF stripped ({len(raw)} B)"

        def t_img_resize_1080p() -> str:
            env, dirs = self.make_isolated_env("conv_img_resize_1080p")
            src = dirs.work / "big.png"
            shutil.copy2(self.fixtures.large_png(), src)
            proc = self.run_konvert(["--resize", "1080p", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Image resize 1080p")
            out = dirs.work / "big_resized.png"
            w, h = read_image_dimensions(out)
            assert w <= 1920 and h <= 1080 and (w == 1920 or h == 1080), f"unexpected 1080p dims {w}x{h}"
            return f"2048x1152 -> {w}x{h}"

        def t_img_resize_50pct() -> str:
            env, dirs = self.make_isolated_env("conv_img_resize_50")
            src = dirs.work / "mid.png"
            shutil.copy2(self.fixtures.sample_png(), src)
            proc = self.run_konvert(["--resize", "50%", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Image resize 50%")
            out = dirs.work / "mid_resized.png"
            w, h = read_image_dimensions(out)
            assert (w, h) == (160, 90), f"expected 160x90, got {w}x{h}"
            return f"320x180 -> {w}x{h}"

        def t_img_rotate(deg: str, expected_dims: tuple[int, int]) -> Callable[[], str]:
            def _fn() -> str:
                env, dirs = self.make_isolated_env(f"conv_img_rot_{deg}")
                src = dirs.work / "asym.png"
                shutil.copy2(self.fixtures.asym_png(), src)
                proc = self.run_konvert(["--rotate", deg, "--no-notify", str(src)], env)
                self.assert_ok(proc, f"Image rotate-{deg}")
                out = dirs.work / f"asym_rotated_{deg}.png"
                assert out.is_file(), f"missing {out.name}"
                dims = read_image_dimensions(out)
                assert dims == expected_dims, f"rotate-{deg} dims={dims}, expected {expected_dims}"
                return f"200x100 -> {dims[0]}x{dims[1]}"

            return _fn

        def t_img_flip(axis: str, suffix: str) -> Callable[[], str]:
            def _fn() -> str:
                env, dirs = self.make_isolated_env(f"conv_img_flip_{axis}")
                src = dirs.work / "asym.png"
                shutil.copy2(self.fixtures.asym_png(), src)
                proc = self.run_konvert(["--flip", axis, "--no-notify", str(src)], env)
                self.assert_ok(proc, f"Image flip-{axis}")
                out = dirs.work / f"asym_{suffix}.png"
                assert out.is_file(), f"missing {out.name}"
                dims = read_image_dimensions(out)
                assert dims == (200, 100), f"flip-{axis} dims={dims}, expected (200, 100)"
                assert out.read_bytes() != src.read_bytes(), f"flip-{axis} produced identical bytes"
                return f"{out.name} ({dims[0]}x{dims[1]})"

            return _fn

        def t_img_merge_to_pdf() -> str:
            if not shutil.which("magick") and not shutil.which("convert"):
                raise SkipTest("ImageMagick (magick/convert) not found in PATH")
            env, dirs = self.make_isolated_env("conv_img_merge_pdf")
            img1 = dirs.work / "page1.png"
            img2 = dirs.work / "page2.png"
            shutil.copy2(self.fixtures.sample_png(), img1)
            shutil.copy2(self.fixtures.asym_png(), img2)
            proc = self.run_konvert(["--merge-pdf", "--no-notify", str(img1), str(img2)], env)
            if proc.returncode != 0 and ("policy" in proc.stderr.lower() or "not authorized" in proc.stderr.lower()):
                raise SkipTest("ImageMagick policy.xml disallows PDF write on this host")
            self.assert_ok(proc, "Images --merge-pdf")
            out = dirs.work / "page1_merged.pdf"
            raw = out.read_bytes()
            assert raw.startswith(b"%PDF-"), "merged output is not a valid PDF"
            return f"{len(raw)} B"

        def t_img_decode_qr() -> str:
            qr_info = self.fixtures.qr_png()
            if qr_info is None:
                raise SkipTest("qrencode and python qrcode/PIL unavailable; cannot generate QR fixture")
            qr_path, expected_payload = qr_info
            env, dirs = self.make_isolated_env("conv_img_qr")
            src = dirs.work / "qr.png"
            shutil.copy2(qr_path, src)
            proc = self.run_konvert(["--decode-qr", "--no-notify", str(src)], env)
            self.assert_ok(proc, "--decode-qr")
            assert expected_payload in proc.stdout, (
                f"expected QR payload {expected_payload!r} in stdout, got {proc.stdout!r}"
            )
            return f"decoded {expected_payload!r}"

        # --- Video ---
        def t_vid_mkv() -> str:
            env, dirs = self.make_isolated_env("conv_vid_mkv")
            src = dirs.work / "clip.mp4"
            shutil.copy2(self.fixtures.sample_mp4(), src)
            proc = self.run_konvert(["-t", "mkv", "--hwaccel", "cpu", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Video -> MKV")
            out = dirs.work / "clip.mkv"
            assert out.is_file() and out.stat().st_size > 0
            info = ffprobe_json(out)
            assert any(s.get("codec_type") == "video" for s in info.get("streams", []))
            return f"{out.stat().st_size} B"

        def t_vid_mp4() -> str:
            env, dirs = self.make_isolated_env("conv_vid_mp4")
            # Start from an MKV copy of the 162x122 non-mod16 video to test even-dimension safety -> MP4.
            src_mp4 = self.fixtures.even_non_mod16_mp4()
            src_mkv = dirs.work / "non_mod16.mkv"
            subprocess.run(
                ["ffmpeg", "-v", "error", "-y", "-i", str(src_mp4), "-c", "copy", str(src_mkv)],
                check=True,
                capture_output=True,
            )
            proc = self.run_konvert(["-t", "mp4", "--hwaccel", "cpu", "--no-notify", str(src_mkv)], env)
            self.assert_ok(proc, "Video (162x122) -> MP4")
            out = dirs.work / "non_mod16.mp4"
            assert out.is_file() and out.stat().st_size > 0
            info = ffprobe_json(out)
            vstreams = [s for s in info.get("streams", []) if s.get("codec_type") == "video"]
            assert vstreams, "missing video stream in MP4"
            w, h = int(vstreams[0]["width"]), int(vstreams[0]["height"])
            assert w % 2 == 0 and h % 2 == 0, f"non-even output dimensions: {w}x{h}"
            return f"{w}x{h}, {out.stat().st_size} B"

        def t_vid_webm() -> str:
            env, dirs = self.make_isolated_env("conv_vid_webm")
            src = dirs.work / "clip.mp4"
            shutil.copy2(self.fixtures.sample_mp4(), src)
            proc = self.run_konvert(["-t", "webm", "--hwaccel", "cpu", "--no-notify", str(src)], env, timeout=120)
            self.assert_ok(proc, "Video -> WebM")
            out = dirs.work / "clip.webm"
            assert out.is_file() and out.stat().st_size > 0
            info = ffprobe_json(out)
            assert any(s.get("codec_type") == "video" for s in info.get("streams", []))
            return f"{out.stat().st_size} B"

        def t_vid_gif() -> str:
            env, dirs = self.make_isolated_env("conv_vid_gif")
            src = dirs.work / "clip.mp4"
            shutil.copy2(self.fixtures.sample_mp4(), src)
            proc = self.run_konvert(
                ["-t", "gif", "--gif-duration", "1", "--gif-fps", "8", "--no-notify", str(src)],
                env,
            )
            self.assert_ok(proc, "Video -> GIF")
            out = dirs.work / "clip.gif"
            raw = out.read_bytes()
            assert raw.startswith((b"GIF89a", b"GIF87a")), "invalid GIF header"
            return f"{len(raw)} B"

        def t_vid_3gp() -> str:
            env, dirs = self.make_isolated_env("conv_vid_3gp")
            src = dirs.work / "clip.mp4"
            shutil.copy2(self.fixtures.sample_mp4(), src)
            proc = self.run_konvert(["-t", "3gp", "--hwaccel", "cpu", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Video -> 3GP")
            out = dirs.work / "clip.3gp"
            assert out.is_file() and out.stat().st_size > 0
            info = ffprobe_json(out)
            assert any(s.get("codec_type") == "video" for s in info.get("streams", []))
            return f"{out.stat().st_size} B"

        def t_vid_compress() -> str:
            env, dirs = self.make_isolated_env("conv_vid_compress")
            src = dirs.work / "clip.mp4"
            shutil.copy2(self.fixtures.sample_mp4(), src)
            proc = self.run_konvert(["-t", "compress", "--hwaccel", "cpu", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Video compress")
            out = dirs.work / "clip_compressed.mp4"
            assert out.is_file() and out.stat().st_size > 0
            return f"{out.stat().st_size} B"

        def t_vid_extract_audio() -> str:
            env, dirs = self.make_isolated_env("conv_vid_extract_audio")
            src = dirs.work / "clip.mp4"
            shutil.copy2(self.fixtures.sample_mp4(), src)
            proc = self.run_konvert(["-t", "extract-audio", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Video extract-audio")
            out = dirs.work / "clip.mp3"
            assert out.is_file() and out.stat().st_size > 0
            info = ffprobe_json(out)
            assert any(s.get("codec_type") == "audio" for s in info.get("streams", []))
            return f"{out.stat().st_size} B"

        def t_vid_remove_audio() -> str:
            env, dirs = self.make_isolated_env("conv_vid_remove_audio")
            src = dirs.work / "clip.mp4"
            shutil.copy2(self.fixtures.sample_mp4(), src)
            proc = self.run_konvert(["-t", "remove-audio", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Video remove-audio")
            out = dirs.work / "clip_muted.mp4"
            assert out.is_file() and out.stat().st_size > 0
            info = ffprobe_json(out)
            audio_streams = [s for s in info.get("streams", []) if s.get("codec_type") == "audio"]
            video_streams = [s for s in info.get("streams", []) if s.get("codec_type") == "video"]
            assert len(video_streams) >= 1, "video stream missing after remove-audio"
            assert len(audio_streams) == 0, f"expected 0 audio streams, found {len(audio_streams)}"
            return f"0 audio streams, {len(video_streams)} video stream ({out.stat().st_size} B)"

        def t_vid_strip_metadata() -> str:
            env, dirs = self.make_isolated_env("conv_vid_strip_meta")
            src = dirs.work / "clip.mp4"
            shutil.copy2(self.fixtures.sample_mp4(), src)
            proc = self.run_konvert(["--strip-metadata", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Video strip-metadata")
            out = dirs.work / "clip_clean.mp4"
            assert out.is_file() and out.stat().st_size > 0
            info = ffprobe_json(out)
            tags = info.get("format", {}).get("tags", {})
            assert "KonvertSecretTitle" not in json.dumps(tags), f"metadata title survived: {tags}"
            return f"title metadata stripped ({out.stat().st_size} B)"

        # --- Audio ---
        def t_aud_target(fmt: str, magic: bytes | None = None) -> Callable[[], str]:
            def _fn() -> str:
                if not shutil.which("ffmpeg"):
                    raise SkipTest("ffmpeg not found in PATH")
                env, dirs = self.make_isolated_env(f"conv_aud_{fmt}")
                src = dirs.work / "tone.wav"
                shutil.copy2(self.fixtures.sample_wav(), src)
                proc = self.run_konvert(["-t", fmt, "--no-notify", str(src)], env)
                self.assert_ok(proc, f"Audio -> {fmt.upper()}")
                out = dirs.work / f"tone.{fmt}"
                raw = out.read_bytes()
                assert len(raw) > 0, f"empty {fmt} output"
                if magic is not None:
                    assert raw.startswith(magic), f"unexpected {fmt} header: {raw[:8]!r}"
                return f"{len(raw)} B"

            return _fn

        def t_aud_wav() -> str:
            if not shutil.which("ffmpeg"):
                raise SkipTest("ffmpeg not found in PATH")
            env, dirs = self.make_isolated_env("conv_aud_wav")
            # Encode WAV -> FLAC first, then verify Konvert FLAC -> WAV produces valid RIFF WAVE.
            src_flac = dirs.work / "source.flac"
            subprocess.run(
                ["ffmpeg", "-v", "error", "-y", "-i", str(self.fixtures.sample_wav()), str(src_flac)],
                check=True,
                capture_output=True,
            )
            proc = self.run_konvert(["-t", "wav", "--no-skip-if-larger", "--no-notify", str(src_flac)], env)
            self.assert_ok(proc, "Audio FLAC -> WAV")
            out = dirs.work / "source.wav"
            raw = out.read_bytes()
            assert raw[:4] == b"RIFF" and raw[8:12] == b"WAVE", "invalid WAV header"
            return f"{len(raw)} B"

        def t_aud_normalize() -> str:
            if not shutil.which("ffmpeg"):
                raise SkipTest("ffmpeg not found in PATH")
            env, dirs = self.make_isolated_env("conv_aud_normalize")
            src = dirs.work / "tone.wav"
            shutil.copy2(self.fixtures.sample_wav(), src)
            proc = self.run_konvert(["-t", "normalize", "--no-notify", str(src)], env)
            self.assert_ok(proc, "Audio EBU R128 normalize")
            out = dirs.work / "tone_normalized.wav"
            raw = out.read_bytes()
            assert raw[:4] == b"RIFF" and raw[8:12] == b"WAVE"
            return f"{len(raw)} B"

        # --- Documents & Subtitles ---
        def t_doc_pdf_compress() -> str:
            if not shutil.which("gs"):
                raise SkipTest("Ghostscript (gs) not found in PATH")
            env, dirs = self.make_isolated_env("conv_pdf_compress")
            src = dirs.work / "doc.pdf"
            shutil.copy2(self.fixtures.sample_pdf_2page(), src)
            proc = self.run_konvert(["-t", "compress", "--no-skip-if-larger", "--no-notify", str(src)], env)
            self.assert_ok(proc, "PDF compress")
            out = dirs.work / "doc_compressed.pdf"
            assert out.read_bytes().startswith(b"%PDF-")
            return f"{out.stat().st_size} B"

        def t_doc_pdf_to_images() -> str:
            if not shutil.which("pdftoppm"):
                raise SkipTest("pdftoppm not found in PATH")
            env, dirs = self.make_isolated_env("conv_pdf_to_images")
            src = dirs.work / "doc.pdf"
            shutil.copy2(self.fixtures.sample_pdf_2page(), src)
            proc = self.run_konvert(["-t", "png", "--dpi", "72", "--no-notify", str(src)], env)
            self.assert_ok(proc, "PDF -> PNG images")
            pages_dir = dirs.work / "doc_pages"
            pngs = sorted(pages_dir.glob("*.png")) if pages_dir.is_dir() else []
            assert len(pngs) == 2, f"expected 2 rendered PNG pages, got {len(pngs)}"
            return f"2 PNG pages in {pages_dir.name}/"

        def t_doc_pdf_split() -> str:
            if not any(shutil.which(t) for t in ("qpdf", "pdfseparate", "gs")):
                raise SkipTest("qpdf, pdfseparate, and gs all missing")
            env, dirs = self.make_isolated_env("conv_pdf_split")
            src = dirs.work / "doc.pdf"
            shutil.copy2(self.fixtures.sample_pdf_2page(), src)
            proc = self.run_konvert(["--split-pdf", "--no-notify", str(src)], env)
            self.assert_ok(proc, "--split-pdf")
            pages_dir = dirs.work / "doc_pages"
            pdfs = sorted(pages_dir.glob("*.pdf")) if pages_dir.is_dir() else []
            assert len(pdfs) == 2, f"expected 2 split PDF pages, got {len(pdfs)}"
            for p in pdfs:
                assert p.read_bytes().startswith(b"%PDF-")
            return f"2 split PDFs in {pages_dir.name}/"

        def t_doc_pdf_pages_reorder() -> str:
            if not shutil.which("qpdf"):
                raise SkipTest("qpdf not found in PATH (required for comma-separated page reorder)")
            env, dirs = self.make_isolated_env("conv_pdf_pages")
            src = dirs.work / "doc.pdf"
            shutil.copy2(self.fixtures.sample_pdf_2page(), src)
            proc = self.run_konvert(["--pdf-pages", "2,1", "--no-notify", str(src)], env)
            self.assert_ok(proc, "--pdf-pages 2,1")
            out = dirs.work / "doc_reordered.pdf"
            assert out.is_file() and out.read_bytes().startswith(b"%PDF-")
            np = subprocess.run(
                ["qpdf", "--show-npages", str(out)],
                capture_output=True,
                text=True,
                check=True,
            )
            assert np.stdout.strip() == "2", f"expected 2 pages, got {np.stdout.strip()!r}"
            # Verify page 2 (320x420) now precedes page 1 (240x320) via qpdf --json when supported.
            qjson = subprocess.run(
                ["qpdf", "--json", str(out)],
                capture_output=True,
                text=True,
                check=False,
            )
            if qjson.returncode == 0 and qjson.stdout.strip():
                meta = json.loads(qjson.stdout)
                pages = meta.get("pages", [])
                objs = meta.get("qpdf", [None, {}])[1] if isinstance(meta.get("qpdf"), list) and len(meta["qpdf"]) > 1 else {}
                if len(pages) == 2 and isinstance(objs, dict):
                    p0_obj = objs.get(f"obj:{pages[0].get('object')}", {}).get("value", {})
                    p1_obj = objs.get(f"obj:{pages[1].get('object')}", {}).get("value", {})
                    mb0 = p0_obj.get("/MediaBox")
                    mb1 = p1_obj.get("/MediaBox")
                    if mb0 and mb1:
                        assert mb0 == [0, 0, 320, 420] and mb1 == [0, 0, 240, 320], (
                            f"page order not swapped: mb0={mb0}, mb1={mb1}"
                        )
            return f"reordered 2,1 verified ({out.stat().st_size} B)"

        def t_doc_pdf_merge() -> str:
            if not shutil.which("gs"):
                raise SkipTest("Ghostscript (gs) not found in PATH")
            env, dirs = self.make_isolated_env("conv_pdf_merge")
            p1 = dirs.work / "part1.pdf"
            p2 = dirs.work / "part2.pdf"
            shutil.copy2(self.fixtures.sample_pdf_2page(), p1)
            shutil.copy2(self.fixtures.sample_pdf_extra(), p2)
            proc = self.run_konvert(["--merge-pdf", "--no-notify", str(p1), str(p2)], env)
            self.assert_ok(proc, "PDF --merge-pdf")
            out = dirs.work / "part1_merged.pdf"
            assert out.is_file() and out.read_bytes().startswith(b"%PDF-")
            if shutil.which("qpdf"):
                np = subprocess.run(
                    ["qpdf", "--show-npages", str(out)],
                    capture_output=True,
                    text=True,
                    check=True,
                )
                assert np.stdout.strip() == "3", f"expected 3 merged pages, got {np.stdout.strip()!r}"
            return f"merged 3 pages ({out.stat().st_size} B)"

        def t_doc_udf_to_txt() -> str:
            udf_path, payload = self.fixtures.sample_udf()
            env, dirs = self.make_isolated_env("conv_udf_txt")
            src = dirs.work / "legal.udf"
            shutil.copy2(udf_path, src)
            proc = self.run_konvert(["-t", "txt", "--no-notify", str(src)], env)
            self.assert_ok(proc, "UDF -> TXT")
            out = dirs.work / "legal.txt"
            txt = out.read_text(encoding="utf-8")
            assert payload in txt, f"expected {payload!r} in UDF->TXT output, got {txt!r}"
            return f"{len(txt)} chars"

        def t_doc_udf_to_pdf() -> str:
            if not shutil.which("soffice"):
                raise SkipTest("LibreOffice (soffice) not found in PATH")
            udf_path, _ = self.fixtures.sample_udf()
            env, dirs = self.make_isolated_env("conv_udf_pdf")
            src = dirs.work / "legal.udf"
            shutil.copy2(udf_path, src)
            proc = self.run_konvert(["-t", "pdf", "--no-notify", str(src)], env, timeout=120)
            self.assert_ok(proc, "UDF -> PDF")
            out = dirs.work / "legal.pdf"
            assert out.is_file() and out.read_bytes().startswith(b"%PDF-")
            return f"{out.stat().st_size} B"

        def t_doc_docx_to_txt() -> str:
            docx_path, payload = self.fixtures.sample_docx()
            env, dirs = self.make_isolated_env("conv_docx_txt")
            src = dirs.work / "report.docx"
            shutil.copy2(docx_path, src)
            proc = self.run_konvert(["-t", "txt", "--no-notify", str(src)], env)
            self.assert_ok(proc, "DOCX -> TXT")
            out = dirs.work / "report.txt"
            txt = out.read_text(encoding="utf-8")
            assert payload in txt, f"expected {payload!r} in DOCX->TXT output, got {txt!r}"
            return f"{len(txt)} chars"

        def t_sub_srt_to_vtt() -> str:
            env, dirs = self.make_isolated_env("conv_srt_vtt")
            src = dirs.work / "movie.srt"
            shutil.copy2(self.fixtures.sample_srt(), src)
            proc = self.run_konvert(["-t", "vtt", "--no-skip-if-larger", "--no-notify", str(src)], env)
            self.assert_ok(proc, "SRT -> VTT")
            out = dirs.work / "movie.vtt"
            body = out.read_text(encoding="utf-8")
            assert body.startswith("WEBVTT"), f"missing WEBVTT header: {body[:40]!r}"
            assert "00:00:01.000 --> 00:00:03.500" in body
            return "WEBVTT header + cues valid"

        def t_sub_srt_to_txt() -> str:
            env, dirs = self.make_isolated_env("conv_srt_txt")
            src = dirs.work / "movie.srt"
            shutil.copy2(self.fixtures.sample_srt(), src)
            proc = self.run_konvert(["-t", "txt", "--no-notify", str(src)], env)
            self.assert_ok(proc, "SRT -> TXT")
            out = dirs.work / "movie.txt"
            body = out.read_text(encoding="utf-8")
            assert "Hello Konvert {value} world" in body, f"literal braces lost: {body!r}"
            assert "Second subtitle cue" in body, f"second cue missing: {body!r}"
            assert "-->" not in body, "timestamps leaked into TXT output"
            assert "<i>" not in body, "HTML markup leaked into TXT output"
            assert "{\\an8}" not in body, "ASS override tag leaked into TXT output"
            return "literal braces kept, ASS/HTML markup stripped"

        def t_sub_vtt_to_txt() -> str:
            env, dirs = self.make_isolated_env("conv_vtt_txt")
            src = dirs.work / "movie.vtt"
            shutil.copy2(self.fixtures.sample_vtt(), src)
            proc = self.run_konvert(["-t", "txt", "--no-notify", str(src)], env)
            self.assert_ok(proc, "VTT -> TXT")
            out = dirs.work / "movie.txt"
            body = out.read_text(encoding="utf-8")
            assert "Use {value} here." in body, f"literal braces lost in VTT->TXT: {body!r}"
            assert "Second WebVTT line" in body, f"second cue missing: {body!r}"
            assert "WEBVTT" not in body and "NOTE" not in body
            assert "<i>" not in body and "{\\an8}" not in body
            return "VTT literal braces kept, ASS/HTML markup stripped"

        def t_sub_vtt_to_srt() -> str:
            env, dirs = self.make_isolated_env("conv_vtt_srt")
            src = dirs.work / "movie.vtt"
            shutil.copy2(self.fixtures.sample_vtt(), src)
            proc = self.run_konvert(["-t", "srt", "--no-notify", str(src)], env)
            self.assert_ok(proc, "VTT -> SRT")
            out = dirs.work / "movie.srt"
            body = out.read_text(encoding="utf-8")
            assert "00:00:01,000 --> 00:00:03,250" in body, f"unexpected SRT timestamps: {body!r}"
            assert "WEBVTT" not in body and "NOTE" not in body
            return "SRT indices + comma timestamps valid"

        # Execute image suite (fast representative subset in --quick, full matrix in --full)
        self.run_test(sec, "img_webp", t_img_webp)
        self.run_test(sec, "img_jpg_rgba", t_img_jpg_rgba)
        self.run_test(sec, "img_png_exif_orient6", t_img_png_from_exif_orient6)
        if not self.quick:
            self.run_test(sec, "img_avif", t_img_avif)
            self.run_test(sec, "img_jxl", t_img_jxl)
            self.run_test(sec, "img_ico", t_img_ico)
        self.run_test(sec, "img_compress", t_img_compress)
        if not self.quick:
            self.run_test(sec, "img_web_opt", t_img_web_opt)
            self.run_test(sec, "img_strip_metadata", t_img_strip_metadata)
        self.run_test(sec, "img_resize_1080p", t_img_resize_1080p)
        if not self.quick:
            self.run_test(sec, "img_resize_50pct", t_img_resize_50pct)
        self.run_test(sec, "img_rotate_90", t_img_rotate("90", (100, 200)))
        if not self.quick:
            self.run_test(sec, "img_rotate_180", t_img_rotate("180", (200, 100)))
            self.run_test(sec, "img_rotate_270", t_img_rotate("270", (100, 200)))
            self.run_test(sec, "img_flip_h", t_img_flip("h", "flipped_h"))
            self.run_test(sec, "img_flip_v", t_img_flip("v", "flipped_v"))
            self.run_test(sec, "img_merge_to_pdf", t_img_merge_to_pdf)
        self.run_test(sec, "img_decode_qr", t_img_decode_qr)

        # Execute video suite
        self.run_test(sec, "vid_mkv", t_vid_mkv)
        if not self.quick:
            self.run_test(sec, "vid_mp4_non_mod16", t_vid_mp4)
            self.run_test(sec, "vid_webm", t_vid_webm)
            self.run_test(sec, "vid_gif", t_vid_gif)
            self.run_test(sec, "vid_3gp", t_vid_3gp)
            self.run_test(sec, "vid_compress", t_vid_compress)
        self.run_test(sec, "vid_extract_audio", t_vid_extract_audio)
        self.run_test(sec, "vid_remove_audio", t_vid_remove_audio)
        if not self.quick:
            self.run_test(sec, "vid_strip_metadata", t_vid_strip_metadata)

        # Execute audio suite
        self.run_test(sec, "aud_mp3", t_aud_target("mp3"))
        if not self.quick:
            self.run_test(sec, "aud_opus", t_aud_target("opus", b"OggS"))
            self.run_test(sec, "aud_flac", t_aud_target("flac", b"fLaC"))
            self.run_test(sec, "aud_wav", t_aud_wav)
        self.run_test(sec, "aud_normalize_r128", t_aud_normalize)

        # Execute document & subtitle suite
        if not self.quick:
            self.run_test(sec, "doc_pdf_compress", t_doc_pdf_compress)
        self.run_test(sec, "doc_pdf_to_images", t_doc_pdf_to_images)
        self.run_test(sec, "doc_pdf_split", t_doc_pdf_split)
        if not self.quick:
            self.run_test(sec, "doc_pdf_pages_reorder", t_doc_pdf_pages_reorder)
            self.run_test(sec, "doc_pdf_merge", t_doc_pdf_merge)
        self.run_test(sec, "doc_udf_to_txt", t_doc_udf_to_txt)
        if not self.quick:
            self.run_test(sec, "doc_udf_to_pdf", t_doc_udf_to_pdf)
        self.run_test(sec, "doc_docx_to_txt", t_doc_docx_to_txt)
        self.run_test(sec, "sub_srt_to_vtt", t_sub_srt_to_vtt)
        if not self.quick:
            self.run_test(sec, "sub_srt_to_txt", t_sub_srt_to_txt)
            self.run_test(sec, "sub_vtt_to_txt", t_sub_vtt_to_txt)
            self.run_test(sec, "sub_vtt_to_srt", t_sub_vtt_to_srt)

    # -----------------------------------------------------------------------
    # Section 4: queue
    # -----------------------------------------------------------------------

    def run_section_queue(self) -> None:
        sec = "queue"

        def t_batch_queue_crud() -> str:
            env, dirs = self.make_isolated_env("queue_batch")
            f1 = dirs.work / "first.png"
            f2 = dirs.work / "second.png"
            shutil.copy2(self.fixtures.sample_png(), f1)
            shutil.copy2(self.fixtures.asym_png(), f2)

            p0 = self.run_konvert(["--batch-list-json"], env)
            self.assert_ok(p0, "initial --batch-list-json")
            assert json.loads(p0.stdout) == [], "fresh isolated queue must be empty"

            p1 = self.run_konvert(["--batch-add", "--no-notify", str(f1), str(f2)], env)
            self.assert_ok(p1, "--batch-add 2 files")
            # Duplicate add must deduplicate cleanly
            p1_dup = self.run_konvert(["--batch-add", "--no-notify", str(f1)], env)
            self.assert_ok(p1_dup, "--batch-add duplicate")

            p2 = self.run_konvert(["--batch-list"], env)
            self.assert_ok(p2, "--batch-list")
            assert "first.png" in p2.stdout and "second.png" in p2.stdout

            p3 = self.run_konvert(["--batch-list-json"], env)
            self.assert_ok(p3, "--batch-list-json")
            queued = json.loads(p3.stdout)
            assert len(queued) == 2, f"expected 2 deduplicated items, got {queued}"
            assert Path(queued[0]).resolve() == f1.resolve()
            assert Path(queued[1]).resolve() == f2.resolve()

            p4 = self.run_konvert(["--batch-clear"], env)
            self.assert_ok(p4, "--batch-clear")
            p5 = self.run_konvert(["--batch-list-json"], env)
            self.assert_ok(p5, "post-clear --batch-list-json")
            assert json.loads(p5.stdout) == [], "queue must be empty after --batch-clear"

            # Verify queue file lived exclusively inside isolated XDG_CACHE_HOME
            assert (dirs.cache / "konvert" / "batch_queue.json").is_file()
            return "add, dedup, list, list-json, clear verified in isolated cache"

        def t_watch_folder_smoke() -> str:
            binary = self.require_konvert()
            env, dirs = self.make_isolated_env("queue_watch")
            watch_dir = dirs.work / "watched"
            watch_dir.mkdir(parents=True, exist_ok=True)

            proc = subprocess.Popen(
                [
                    binary,
                    "--watch",
                    str(watch_dir),
                    "--watch-interval",
                    "200",
                    "-t",
                    "webp",
                    "--no-notify",
                ],
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            try:
                time.sleep(0.35)
                assert proc.poll() is None, f"--watch exited prematurely (rc={proc.returncode})"

                # Drop a synthetic PNG atomically via temp name (which watcher ignores) -> final name
                staging = watch_dir / ".incoming.png.tmp"
                dropped = watch_dir / "dropped.png"
                shutil.copy2(self.fixtures.sample_png(), staging)
                os.replace(staging, dropped)

                expected_out = watch_dir / "dropped.webp"
                deadline = time.monotonic() + 8.0
                while time.monotonic() < deadline:
                    if expected_out.is_file() and expected_out.stat().st_size > 0:
                        break
                    if proc.poll() is not None:
                        break
                    time.sleep(0.1)

                assert expected_out.is_file() and expected_out.stat().st_size > 0, (
                    "dropped.webp did not appear within 8s in --watch mode"
                )

                proc.send_signal(signal.SIGINT)
                try:
                    _, stderr = proc.communicate(timeout=5.0)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.communicate()
                    raise AssertionError("--watch did not exit cleanly after SIGINT")

                assert proc.returncode == 0, f"--watch SIGINT exit rc={proc.returncode}, stderr={stderr.strip()}"
                return f"converted dropped.webp ({expected_out.stat().st_size} B) & exited rc=0 on SIGINT"
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.communicate()

        self.run_test(sec, "batch_queue_crud", t_batch_queue_crud)
        self.run_test(sec, "watch_folder_smoke", t_watch_folder_smoke)

    # -----------------------------------------------------------------------
    # Section 5: desktop
    # -----------------------------------------------------------------------

    def run_section_desktop(self) -> None:
        sec = "desktop"

        def t_dolphin_sync_menu() -> str:
            env, dirs = self.make_isolated_env("desktop_dolphin", clear_qt_plugin_path=True)
            menu_dir = dirs.work / "servicemenus"
            proc = self.run_konvert(
                ["--sync-menu", "--menu-dir", str(menu_dir), "--no-notify"],
                env,
            )
            self.assert_ok(proc, "--sync-menu --menu-dir")

            desktop_files = sorted(menu_dir.glob("*.desktop"))
            assert desktop_files, "no .desktop files generated by --sync-menu"

            names = {p.name for p in desktop_files}
            for required in (
                "konvert_photos.desktop",
                "konvert_videos.desktop",
                "konvert_music.desktop",
                "konvert_pdf.desktop",
                "konvert_pdf_multi.desktop",
                "konvert_mixed.desktop",
            ):
                assert required in names, f"missing expected menu file {required}; got {sorted(names)}"

            for df in desktop_files:
                validate_kde_servicemenu_file(df)

            photos = (menu_dir / "konvert_photos.desktop").read_text(encoding="utf-8")
            assert "X-KDE-Priority=TopLevel" in photos, "missing X-KDE-Priority=TopLevel"
            assert "_SEPARATOR_" in photos, "missing _SEPARATOR_ group divider"
            assert "Name[ru]=" in photos, "missing Russian localization Name[ru]="
            for key in ROTATE_FLIP_KEYS:
                assert key in photos, f"missing RotateFlip action key {key} in konvert_photos.desktop"

            mixed = (menu_dir / "konvert_mixed.desktop").read_text(encoding="utf-8")
            assert "X-KDE-MinNumberOfUrls=2" in mixed
            assert "X-KDE-Submenu=Konvert (Batch)" in mixed
            return f"{len(desktop_files)} .desktop files validated (incl. RotateFlip + mixed)"

        def t_nemo_actions_install_uninstall() -> str:
            env, dirs = self.make_isolated_env("desktop_nemo", clear_qt_plugin_path=True)
            nemo_dir = dirs.work / "nemo"
            proc = self.run_konvert(
                ["--install-nemo", "--menu-dir", str(nemo_dir), "--no-notify"],
                env,
            )
            self.assert_ok(proc, "--install-nemo --menu-dir")

            actions = sorted(nemo_dir.glob("*.nemo_action"))
            assert len(actions) >= 10, f"expected >=10 .nemo_action files, got {len(actions)}"
            action_names = {p.name for p in actions}
            for req in (
                "konvert_to_webp.nemo_action",
                "konvert_quick_convert.nemo_action",
                "konvert_batch_add.nemo_action",
                "konvert_rotate_90.nemo_action",
            ):
                assert req in action_names, f"missing {req}"

            for act in actions:
                validate_nemo_action_file(act)

            un = self.run_konvert(
                ["--uninstall-nemo", "--menu-dir", str(nemo_dir), "--no-notify"],
                env,
            )
            self.assert_ok(un, "--uninstall-nemo --menu-dir")
            remaining = list(nemo_dir.glob("konvert_*.nemo_action"))
            assert not remaining, f"stale nemo actions left after uninstall: {[p.name for p in remaining]}"
            return f"{len(actions)} .nemo_action files validated & cleanly uninstalled"

        def t_isolated_managers_clean_state() -> str:
            env, _ = self.make_isolated_env("desktop_isolation", clear_qt_plugin_path=True)
            proc = self.run_konvert(["--integration-status-json"], env)
            self.assert_ok(proc, "--integration-status-json in clean XDG")
            data = json.loads(proc.stdout)
            leaked = [
                m["id"]
                for m in data["managers"]
                if m["installed"] and "/usr/" not in m.get("detail", "")
            ]
            assert not leaked, f"user-scope integrations leaked into isolated env: {leaked}"
            return "Dolphin/Nautilus/Nemo/Thunar cleanly isolated"

        def t_dolphin_kf6_plugin_symbols() -> str:
            candidates = [
                self.repo_root / "integration" / "kde" / "build" / "konvertfileitemaction.so",
                self.real_home
                / ".local"
                / "lib"
                / "qt6"
                / "plugins"
                / "kf6"
                / "kfileitemaction"
                / "konvertfileitemaction.so",
                self.real_home
                / ".local"
                / "lib64"
                / "qt6"
                / "plugins"
                / "kf6"
                / "kfileitemaction"
                / "konvertfileitemaction.so",
            ]
            plugin_so = next((p for p in candidates if p.is_file()), None)
            if plugin_so is None:
                raise SkipTest("konvertfileitemaction.so not built/installed yet")

            if shutil.which("nm"):
                proc = subprocess.run(
                    ["nm", "-D", "--defined-only", str(plugin_so)],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assert_ok(proc, "nm -D konvertfileitemaction.so")
                syms = proc.stdout
            elif shutil.which("readelf"):
                proc = subprocess.run(
                    ["readelf", "-Ws", str(plugin_so)],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assert_ok(proc, "readelf -Ws konvertfileitemaction.so")
                syms = proc.stdout
            else:
                raise SkipTest("neither nm nor readelf available to inspect plugin symbols")

            assert "qt_plugin_instance" in syms, "missing qt_plugin_instance symbol"
            assert "qt_plugin_query_metadata" in syms, "missing qt_plugin_query_metadata* symbol"
            return f"Qt6 plugin factory symbols verified in {plugin_so.name}"

        self.run_test(sec, "dolphin_sync_menu", t_dolphin_sync_menu)
        self.run_test(sec, "nemo_actions_install_uninstall", t_nemo_actions_install_uninstall)
        if not self.quick:
            self.run_test(sec, "isolated_managers_clean_state", t_isolated_managers_clean_state)
        self.run_test(sec, "dolphin_kf6_plugin_symbols", t_dolphin_kf6_plugin_symbols)

    # -----------------------------------------------------------------------
    # Section 6: hygiene
    # -----------------------------------------------------------------------

    def run_section_hygiene(self) -> None:
        sec = "hygiene"

        def t_gen_i18n_check() -> str:
            script = self.repo_root / "scripts" / "codegen" / "gen-i18n.py"
            if not script.is_file():
                raise SkipTest("scripts/codegen/gen-i18n.py not found")
            proc = subprocess.run(
                [sys.executable, str(script), "--check"],
                cwd=str(self.repo_root),
                capture_output=True,
                text=True,
                check=False,
            )
            self.assert_ok(proc, "gen-i18n.py --check")
            return "i18n generated files in sync"

        def t_gen_formats_check() -> str:
            script = self.repo_root / "scripts" / "codegen" / "gen-formats.py"
            if not script.is_file():
                raise SkipTest("scripts/codegen/gen-formats.py not found")
            proc = subprocess.run(
                [sys.executable, str(script), "--check"],
                cwd=str(self.repo_root),
                capture_output=True,
                text=True,
                check=False,
            )
            self.assert_ok(proc, "gen-formats.py --check")
            return "format schema generated files in sync"

        def t_gen_dolphin_actions_check() -> str:
            script = self.repo_root / "scripts" / "codegen" / "gen-dolphin-actions.py"
            if not script.is_file():
                raise SkipTest("scripts/codegen/gen-dolphin-actions.py not present yet")
            proc = subprocess.run(
                [sys.executable, str(script), "--check"],
                cwd=str(self.repo_root),
                capture_output=True,
                text=True,
                check=False,
            )
            self.assert_ok(proc, "gen-dolphin-actions.py --check")
            return "dolphin plugin actions_data.h in sync"

        def t_sync_public_scripts_check() -> str:
            script = self.repo_root / "scripts" / "qa" / "check-parity.sh"
            if not script.is_file():
                raise SkipTest("scripts/qa/check-parity.sh not found")
            proc = subprocess.run(
                ["bash", str(script), "--check"],
                cwd=str(self.repo_root),
                capture_output=True,
                text=True,
                check=False,
            )
            self.assert_ok(proc, "check-parity.sh --check")
            return "scripts/web-install.sh checksum & version parity in sync"

        def t_integration_templates_check() -> str:
            required = [
                "integration/kde/CMakeLists.txt",
                "integration/kde/konvertfileitemaction.cpp",
                "integration/gnome/konvert_nautilus.py.in",
                "integration/gnome/konvert_nautilus_script.sh.in",
                "integration/xfce/konvert_uca_action.xml.in",
                "integration/cinnamon/konvert.nemo_action.in",
            ]
            missing = [rel for rel in required if not (self.repo_root / rel).is_file()]
            assert not missing, f"missing integration files: {missing}"
            py_tpl = (self.repo_root / "integration" / "gnome" / "konvert_nautilus.py.in").read_text(
                encoding="utf-8"
            )
            for tok, rep in (
                ("@EXEC_CMD_LITERAL@", '"[]"'),
                ("@ACTIONS_LITERAL@", '"[]"'),
                ("@ENABLED_LITERAL@", '"[]"'),
                ("@CATEGORY_EXTS_LITERAL@", '"{}"'),
                ("@REDUNDANT_EXTS_LITERAL@", '"{}"'),
            ):
                assert tok in py_tpl, f"missing placeholder {tok} in konvert_nautilus.py.in"
                py_tpl = py_tpl.replace(tok, rep)
            compile(py_tpl, "integration/gnome/konvert_nautilus.py.in", "exec")
            sh_tpl = self.repo_root / "integration" / "gnome" / "konvert_nautilus_script.sh.in"
            proc = subprocess.run(["bash", "-n", str(sh_tpl)], capture_output=True, text=True, check=False)
            self.assert_ok(proc, "bash -n konvert_nautilus_script.sh.in")
            return "integration/{kde,gnome,xfce,cinnamon} templates valid"

        def t_bash_syntax_check() -> str:
            sh_files: list[Path] = []
            for pattern in ("scripts/*.sh", "scripts/qa/*.sh", "packaging/*.sh"):
                sh_files.extend(sorted(self.repo_root.glob(pattern)))
            if not sh_files:
                raise SkipTest("no shell scripts found")
            for sh in sh_files:
                proc = subprocess.run(
                    ["bash", "-n", str(sh)],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assert_ok(proc, f"bash -n {sh.relative_to(self.repo_root)}")
            return f"{len(sh_files)} shell scripts passed bash -n"

        def t_desktop_file_validate_app() -> str:
            if not shutil.which("desktop-file-validate"):
                raise SkipTest("desktop-file-validate not found in PATH")
            desktop = self.repo_root / "data" / "desktop" / "io.github.enesehs.konvert.desktop"
            assert desktop.is_file(), "data/desktop/io.github.enesehs.konvert.desktop missing"
            proc = subprocess.run(
                ["desktop-file-validate", str(desktop)],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assert_ok(proc, "desktop-file-validate data/desktop/io.github.enesehs.konvert.desktop")
            return "valid FreeDesktop Application entry"

        def t_appstream_validate() -> str:
            if not shutil.which("appstreamcli"):
                raise SkipTest("appstreamcli not found in PATH")
            meta = self.repo_root / "data" / "metainfo" / "io.github.enesehs.konvert.metainfo.xml"
            assert meta.is_file(), "data/metainfo/io.github.enesehs.konvert.metainfo.xml missing"
            proc = subprocess.run(
                ["appstreamcli", "validate", "--no-net", str(meta)],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assert_ok(proc, "appstreamcli validate --no-net")
            return "AppStream metainfo valid"

        def t_git_tests_dir_untracked() -> str:
            if not shutil.which("git") or not (self.repo_root / ".git").exists():
                raise SkipTest("git repository metadata not available")
            proc = subprocess.run(
                ["git", "ls-files", "tests/"],
                cwd=str(self.repo_root),
                capture_output=True,
                text=True,
                check=False,
            )
            self.assert_ok(proc, "git ls-files tests/")
            tracked = [ln for ln in proc.stdout.splitlines() if ln.strip()]
            assert not tracked, f"tests/ must have no git-tracked files, found: {tracked}"
            return "git ls-files tests/ is empty"

        self.run_test(sec, "gen_i18n_check", t_gen_i18n_check)
        self.run_test(sec, "gen_formats_check", t_gen_formats_check)
        self.run_test(sec, "gen_dolphin_actions_check", t_gen_dolphin_actions_check)
        self.run_test(sec, "sync_public_scripts_check", t_sync_public_scripts_check)
        self.run_test(sec, "integration_templates_check", t_integration_templates_check)
        self.run_test(sec, "bash_syntax_check", t_bash_syntax_check)
        self.run_test(sec, "desktop_file_validate_app", t_desktop_file_validate_app)
        self.run_test(sec, "appstream_validate", t_appstream_validate)
        self.run_test(sec, "git_tests_dir_untracked", t_git_tests_dir_untracked)

    # -----------------------------------------------------------------------
    # Section 7: gui
    # -----------------------------------------------------------------------

    def run_section_gui(self) -> None:
        sec = "gui"

        def _launch_gui_offscreen(tag: str, extra_args: list[str], dwell_sec: float) -> str:
            if not self.gui_bin:
                raise SkipTest("konvert-settings binary not found (build gui/ or pass --gui-bin)")

            env, _ = self.make_isolated_env(
                tag,
                clear_qt_plugin_path=True,
                extra_env={"QT_QPA_PLATFORM": "offscreen"},
            )
            env.pop("DISPLAY", None)
            env.pop("WAYLAND_DISPLAY", None)

            proc = subprocess.Popen(
                [self.gui_bin, *extra_args],
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            try:
                time.sleep(dwell_sec)
                early_rc = proc.poll()
                if early_rc is not None:
                    _, err = proc.communicate(timeout=2.0)
                    if early_rc < 0:
                        raise AssertionError(
                            f"konvert-settings crashed with signal {-early_rc}: {err.strip()[:240]}"
                        )
                    if early_rc != 0:
                        raise AssertionError(
                            f"konvert-settings exited with rc={early_rc}: {err.strip()[:240]}"
                        )
                    return f"exited cleanly (rc=0) within {dwell_sec:.1f}s"

                proc.send_signal(signal.SIGTERM)
                try:
                    _, err = proc.communicate(timeout=4.0)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    _, err = proc.communicate()
                    raise AssertionError("konvert-settings ignored SIGTERM in offscreen mode")

                fatal_signals = {-signal.SIGSEGV, -signal.SIGABRT, -signal.SIGBUS, -signal.SIGILL, -signal.SIGFPE}
                if proc.returncode in fatal_signals:
                    raise AssertionError(
                        f"konvert-settings died with fatal signal {-proc.returncode}: {err.strip()[:240]}"
                    )
                return f"alive {dwell_sec:.1f}s offscreen, clean SIGTERM shutdown (rc={proc.returncode})"
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.communicate()

        def t_gui_settings_offscreen() -> str:
            return _launch_gui_offscreen("gui_main_offscreen", [], 1.2)

        def t_gui_quick_convert_offscreen() -> str:
            sample = self.fixtures.sample_png()
            return _launch_gui_offscreen("gui_quick_offscreen", ["--quick-convert", str(sample)], 1.0)

        self.run_test(sec, "gui_settings_offscreen", t_gui_settings_offscreen)
        if not self.quick:
            self.run_test(sec, "gui_quick_convert_offscreen", t_gui_quick_convert_offscreen)

    # -----------------------------------------------------------------------
    # Dispatch & Reporting
    # -----------------------------------------------------------------------

    def run(self, sections: list[str]) -> dict[str, Any]:
        dispatch: dict[str, Callable[[], None]] = {
            "defaults": self.run_section_defaults,
            "cli": self.run_section_cli,
            "converters": self.run_section_converters,
            "queue": self.run_section_queue,
            "desktop": self.run_section_desktop,
            "hygiene": self.run_section_hygiene,
            "gui": self.run_section_gui,
        }

        mode_label = "quick" if self.quick else "full"
        print(self._color(f"Konvert E2E Verification ({mode_label} mode)", "1;36"))
        print(f"  konvert  : {self.konvert_bin or 'NOT FOUND'}")
        print(f"  gui      : {self.gui_bin or 'NOT FOUND'}")
        print(f"  isolated : {self.temp_root}")
        print(f"  sections : {', '.join(sections)}")
        print()

        t_total_start = time.perf_counter()
        for sec in sections:
            print(self._color(f"[{sec}]", "1"))
            dispatch[sec]()
            print()

        total_ms = round((time.perf_counter() - t_total_start) * 1000.0, 1)
        passed = sum(1 for r in self.records if r.status == "PASS")
        skipped = sum(1 for r in self.records if r.status == "SKIP")
        failed = sum(1 for r in self.records if r.status == "FAIL")
        overall_ok = failed == 0 and (not self.strict or skipped == 0)

        summary_badge = (
            self._color("ALL CHECKS PASSED", "32;1")
            if overall_ok
            else self._color("VERIFICATION FAILED", "31;1")
        )
        strict_note = " (strict: SKIP=FAIL)" if self.strict else ""
        print(
            f"{summary_badge}{strict_note} — "
            f"{passed} passed, {skipped} skipped, {failed} failed "
            f"({len(self.records)} total in {total_ms / 1000.0:.2f}s)"
        )

        return {
            "schema_version": 1,
            "mode": mode_label,
            "strict": self.strict,
            "konvert_bin": self.konvert_bin,
            "gui_bin": self.gui_bin,
            "sections": sections,
            "duration_ms": total_ms,
            "totals": {
                "total": len(self.records),
                "passed": passed,
                "skipped": skipped,
                "failed": failed,
            },
            "passed": overall_ok,
            "tests": [asdict(r) for r in self.records],
        }


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Self-contained, zero-fixture, XDG-isolated E2E verification suite for Konvert."
    )
    mode_group = parser.add_mutually_exclusive_group()
    mode_group.add_argument(
        "--quick",
        action="store_true",
        help="Run fast ~15-30s smoke subset across all selected sections.",
    )
    mode_group.add_argument(
        "--full",
        action="store_true",
        help="Run exhaustive v0.6.1 verification matrix (default).",
    )
    parser.add_argument(
        "--section",
        action="append",
        choices=SECTIONS,
        dest="sections",
        help="Run only specified section(s); repeatable (default: all 7 sections).",
    )
    parser.add_argument(
        "--bin",
        dest="bin_path",
        default=None,
        help="Path to konvert CLI binary (default: target/release/konvert -> ~/.local/bin/konvert -> PATH).",
    )
    parser.add_argument(
        "--gui-bin",
        dest="gui_bin_path",
        default=None,
        help="Path to konvert-settings binary (default: gui/build/konvert-settings -> ~/.local/bin/konvert-settings).",
    )
    parser.add_argument(
        "--json",
        dest="json_path",
        default=None,
        help="Write structured JSON report to the specified file path.",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Treat any SKIP as failure (default exits 0 iff failed == 0).",
    )
    parser.add_argument(
        "-v",
        "--verbose",
        action="store_true",
        help="Show extra diagnostic detail on passing tests.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    repo_root = Path(__file__).resolve().parents[2]
    real_home = Path.home()

    konvert_bin = detect_konvert_binary(args.bin_path, repo_root, real_home)
    gui_bin = detect_gui_binary(args.gui_bin_path, repo_root, real_home)

    if args.sections:
        seen: set[str] = set()
        selected_sections = [s for s in args.sections if not (s in seen or seen.add(s))]
    else:
        selected_sections = list(SECTIONS)

    with tempfile.TemporaryDirectory(prefix="konvert-e2e-") as tmp_dir:
        harness = VerifyHarness(
            repo_root=repo_root,
            temp_root=Path(tmp_dir),
            konvert_bin=konvert_bin,
            gui_bin=gui_bin,
            real_home=real_home,
            quick=bool(args.quick),
            strict=bool(args.strict),
            verbose=bool(args.verbose),
        )
        report = harness.run(selected_sections)

    if args.json_path:
        json_out = Path(args.json_path).expanduser()
        json_out.parent.mkdir(parents=True, exist_ok=True)
        json_out.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        print(f"JSON report written to: {json_out}")

    return 0 if report["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
