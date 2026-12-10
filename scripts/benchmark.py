#!/usr/bin/env python3
"""Reproducible single-file, Rayon batch, and lossless-verification benchmark for Konvert."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import statistics
import subprocess
import tempfile
import time
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any


@dataclass
class BenchmarkRow:
    """Structured result for a single benchmark operation."""

    category: str
    operation: str
    mode: str
    input_bytes: int
    output_bytes: int | None
    delta_pct: str
    bare_tool: str | None = None
    bare_seconds: float | None = None
    konvert_single_seconds: float | None = None
    konvert_batch_seconds: float | None = None
    batch_count: int = 0
    files_per_sec: float | None = None
    mb_per_sec: float | None = None
    speedup: float | None = None
    speedup_basis: str | None = None
    verification: str | None = None
    verified: bool | None = None
    note: str | None = None


def find_konvert_binary(explicit: str | None) -> str:
    """Locate the konvert executable from an explicit path, local build, or PATH."""
    if explicit:
        path = Path(explicit)
        if path.is_file() and os.access(path, os.X_OK):
            return str(path)
        which_explicit = shutil.which(explicit)
        if which_explicit:
            return which_explicit
        raise SystemExit(f"Error: konvert binary not executable or not found: {explicit}")

    repo_root = Path(__file__).resolve().parent.parent
    for candidate in (
        repo_root / "target" / "release" / "konvert",
        repo_root / "target" / "debug" / "konvert",
    ):
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)

    which_bin = shutil.which("konvert")
    if which_bin:
        return which_bin
    raise SystemExit("Error: konvert binary not found. Run `cargo build --release` first.")


def fmt_bytes(num_bytes: int) -> str:
    """Format a byte count into human-readable B, KB, or MB units."""
    if num_bytes >= 1024 * 1024:
        return f"{num_bytes / (1024 * 1024):.1f} MB"
    if num_bytes >= 1024:
        return f"{num_bytes / 1024:.1f} KB"
    return f"{num_bytes} B"


def fmt_ms(seconds: float) -> str:
    """Format a duration in seconds, always including millisecond precision."""
    ms = seconds * 1000.0
    if seconds < 1.0:
        return f"{ms:.1f} ms"
    return f"{seconds:.2f} s ({ms:.0f} ms)"


def fmt_delta_pct(orig_bytes: int, out_bytes: int) -> str:
    """Format relative size change from orig_bytes to out_bytes (e.g. -93.5%, +5.2%, 0.0%)."""
    if orig_bytes <= 0:
        return "0.0%"
    pct = ((out_bytes - orig_bytes) / orig_bytes) * 100.0
    if abs(pct) < 0.05:
        return "0.0%"
    sign = "+" if pct > 0 else "-"
    return f"{sign}{abs(pct):.1f}%"


def time_cmd(
    cmd: list[str],
    stdin_bytes: bytes | None = None,
    runs: int = 3,
) -> tuple[float, bytes]:
    """Run a command `runs` times and return `(median_seconds, last_stdout)`."""
    samples: list[float] = []
    last_stdout = b""
    for _ in range(max(1, runs)):
        t0 = time.perf_counter()
        proc = subprocess.run(
            cmd,
            input=stdin_bytes,
            stdout=subprocess.PIPE if stdin_bytes is not None else subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=True,
        )
        samples.append(time.perf_counter() - t0)
        if proc.stdout is not None:
            last_stdout = proc.stdout
    return statistics.median(samples), last_stdout


def parse_metric_number(raw: str) -> float | None:
    """Extract the leading numeric metric value from ImageMagick `compare` stderr."""
    match = re.search(r"([+-]?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|inf)", raw.strip(), re.IGNORECASE)
    if not match:
        return None
    token = match.group(1).lower()
    if token == "inf":
        return float("inf")
    return float(token)


def _run_magick_compare(metric: str, ref_img: Path, out_img: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["magick", "compare", "-metric", metric, str(ref_img), str(out_img), "null:"],
        capture_output=True,
        text=True,
        check=False,
    )


def verify_image_lossless(ref_png: Path, out_img: Path, work_dir: Path) -> tuple[bool, str, dict[str, Any]]:
    """Verify pixel-exactness between `ref_png` and `out_img` via `magick compare -metric AE`."""
    compare_target = out_img
    ae_proc = _run_magick_compare("AE", ref_png, compare_target)
    if ae_proc.returncode not in (0, 1) and out_img.suffix.lower() == ".jxl" and shutil.which("djxl"):
        decoded_png = work_dir / f"{out_img.stem}_decoded_verify.png"
        subprocess.run(
            ["djxl", str(out_img), str(decoded_png)],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        compare_target = decoded_png
        ae_proc = _run_magick_compare("AE", ref_png, compare_target)

    if ae_proc.returncode not in (0, 1):
        detail = (ae_proc.stderr or ae_proc.stdout).strip() or f"exit {ae_proc.returncode}"
        return False, f"compare failed ({detail})", {"error": detail}

    ae_val = parse_metric_number(ae_proc.stderr)
    psnr_proc = _run_magick_compare("PSNR", ref_png, compare_target)
    psnr_raw = psnr_proc.stderr.strip() if psnr_proc.returncode in (0, 1) else ""
    psnr_val = parse_metric_number(psnr_raw) if psnr_raw else None

    meta: dict[str, Any] = {
        "ae_pixels": ae_val,
        "psnr_raw": psnr_raw or None,
        "psnr_db": psnr_val,
    }
    if ae_val is not None and ae_val == 0.0:
        return True, "0 px diff (bit-exact)", meta

    diff_str = f"{int(ae_val)}" if ae_val is not None and ae_val.is_integer() else f"{ae_val}"
    psnr_note = f", PSNR {psnr_raw}" if psnr_raw else ""
    return False, f"{diff_str} px diff{psnr_note}", meta


def pcm_sha256(audio_path: Path) -> str:
    """Decode `audio_path` to raw signed 16-bit little-endian PCM via ffmpeg and hash it."""
    proc = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", str(audio_path), "-f", "s16le", "-acodec", "pcm_s16le", "-"],
        capture_output=True,
        check=True,
    )
    return hashlib.sha256(proc.stdout).hexdigest()


def verify_audio_lossless(ref_wav: Path, out_audio: Path) -> tuple[bool, str, dict[str, Any]]:
    """Verify bit-exact PCM equivalence between `ref_wav` and `out_audio`."""
    ref_hash = pcm_sha256(ref_wav)
    out_hash = pcm_sha256(out_audio)
    exact = ref_hash == out_hash
    meta = {"ref_pcm_sha256": ref_hash, "out_pcm_sha256": out_hash}
    if exact:
        return True, "0% loss (bit-exact PCM)", meta
    return False, "PCM hash mismatch", meta


def make_batch_copies(src_file: Path, batch_dir: Path, count: int, prefix: str) -> list[str]:
    """Create `count` identical copies of `src_file` in `batch_dir` for Rayon batch testing."""
    batch_dir.mkdir(parents=True, exist_ok=True)
    files: list[str] = []
    ext = src_file.suffix
    for idx in range(count):
        dst = batch_dir / f"{prefix}_{idx:03d}{ext}"
        shutil.copyfile(src_file, dst)
        files.append(str(dst))
    return files


def run_benchmark_case(
    *,
    category: str,
    operation: str,
    mode: str,
    konvert: str,
    ref_file: Path,
    ref_bytes: int,
    out_filename: str,
    konvert_args: list[str],
    batch_files: list[str],
    jobs: int,
    work_dir: Path,
    case_slug: str,
    bare_tool: str | None = None,
    bare_cmd: list[str] | None = None,
    single_runs: int = 3,
    bare_runs: int = 3,
    batch_max_single_sec: float | None = None,
    verifier: str | None = None,
) -> tuple[BenchmarkRow, dict[str, Any] | None]:
    """Execute bare-tool baseline, Konvert single, Konvert Rayon batch, and optional verification."""
    bare_t: float | None = None
    if bare_cmd is not None:
        bare_t, _ = time_cmd(bare_cmd, runs=bare_runs)

    kv_single_dir = work_dir / f"single_{case_slug}"
    kv_single_dir.mkdir(parents=True, exist_ok=True)
    kv_single_t, _ = time_cmd(
        [konvert, "--no-notify", "-f", *konvert_args, "-o", str(kv_single_dir), str(ref_file)],
        runs=single_runs,
    )
    out_path = kv_single_dir / out_filename
    if not out_path.is_file():
        raise FileNotFoundError(f"Expected Konvert output not found: {out_path}")
    out_bytes = out_path.stat().st_size

    verified: bool | None = None
    verification_str: str | None = None
    verification_meta: dict[str, Any] | None = None
    if verifier == "image_lossless":
        verified, verification_str, verification_meta = verify_image_lossless(ref_file, out_path, work_dir)
    elif verifier == "audio_lossless":
        verified, verification_str, verification_meta = verify_audio_lossless(ref_file, out_path)

    batch_count = len(batch_files)
    batch_t: float | None = None
    files_per_sec: float | None = None
    mb_per_sec: float | None = None
    speedup: float | None = None
    speedup_basis: str | None = None
    note: str | None = None

    if batch_max_single_sec is not None and kv_single_t > batch_max_single_sec:
        note = f"batch skipped (single {fmt_ms(kv_single_t)} > {batch_max_single_sec:.1f} s)"
    elif batch_count > 0:
        kv_batch_dir = work_dir / f"batch_{case_slug}"
        kv_batch_dir.mkdir(parents=True, exist_ok=True)
        batch_t, _ = time_cmd(
            [
                konvert,
                "--no-notify",
                "-f",
                *konvert_args,
                "-j",
                str(jobs),
                "-o",
                str(kv_batch_dir),
                *batch_files,
            ],
            runs=1,
        )
        files_per_sec = batch_count / batch_t
        mb_per_sec = ((ref_bytes * batch_count) / (1024.0 * 1024.0)) / batch_t
        if bare_t is not None:
            speedup = (bare_t * batch_count) / batch_t
            speedup_basis = bare_tool or "bare"
        else:
            speedup = (kv_single_t * batch_count) / batch_t
            speedup_basis = "konvert"

    row = BenchmarkRow(
        category=category,
        operation=operation,
        mode=mode,
        input_bytes=ref_bytes,
        output_bytes=out_bytes,
        delta_pct=fmt_delta_pct(ref_bytes, out_bytes),
        bare_tool=bare_tool,
        bare_seconds=bare_t,
        konvert_single_seconds=kv_single_t,
        konvert_batch_seconds=batch_t,
        batch_count=batch_count if batch_t is not None else 0,
        files_per_sec=files_per_sec,
        mb_per_sec=mb_per_sec,
        speedup=speedup,
        speedup_basis=speedup_basis,
        verification=verification_str,
        verified=verified,
        note=note,
    )
    return row, verification_meta


def format_row_markdown(row: BenchmarkRow) -> str:
    """Format a `BenchmarkRow` as a GitHub-flavored Markdown table row."""
    out_size_col = fmt_bytes(row.output_bytes) if row.output_bytes is not None else "Stream"
    bare_col = (
        f"{fmt_ms(row.bare_seconds)} ({row.bare_tool})"
        if row.bare_seconds is not None and row.bare_tool
        else "-"
    )
    single_col = fmt_ms(row.konvert_single_seconds) if row.konvert_single_seconds is not None else "-"
    if row.konvert_batch_seconds is not None and row.files_per_sec is not None and row.mb_per_sec is not None:
        speedup_part = (
            f", ~{row.speedup:.1f}x vs serial {row.speedup_basis}"
            if row.speedup is not None and row.speedup_basis
            else ""
        )
        batch_col = (
            f"x{row.batch_count}: {fmt_ms(row.konvert_batch_seconds)} "
            f"({row.files_per_sec:.1f} files/s, {row.mb_per_sec:.1f} MB/s{speedup_part})"
        )
    elif row.note:
        batch_col = row.note
    else:
        batch_col = "-"

    notes_parts = [p for p in (row.verification, row.note if row.konvert_batch_seconds is not None else None) if p]
    notes_col = "; ".join(notes_parts) if notes_parts else "-"
    return (
        f"| {row.operation} | {row.mode} | {out_size_col} | {row.delta_pct} | "
        f"{bare_col} | {single_col} | {batch_col} | {notes_col} |"
    )


def parse_args() -> argparse.Namespace:
    """Parse CLI arguments for the Konvert benchmark suite."""
    parser = argparse.ArgumentParser(description="Benchmark Konvert vs bare CLI tools.")
    parser.add_argument("--bin", help="Path to konvert binary")
    parser.add_argument("--count", type=int, default=None, help="Batch file count (default: 50, or 8 with --quick)")
    parser.add_argument(
        "--jobs",
        type=int,
        default=min(os.cpu_count() or 4, 8),
        help="Parallel Rayon jobs (default: min(cores, 8))",
    )
    parser.add_argument("--size", default=None, help="Test PNG resolution (default: 3840x2160, or 1280x720 with --quick)")
    parser.add_argument(
        "--quick",
        action="store_true",
        help="Fast verification preset (defaults to 1280x720 PNG and --count 8)",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Print machine-readable JSON summary to stdout instead of Markdown tables",
    )
    args = parser.parse_args()
    if args.count is None:
        args.count = 8 if args.quick else 50
    if args.size is None:
        args.size = "1280x720" if args.quick else "3840x2160"
    if args.count < 1:
        raise SystemExit("Error: --count must be >= 1")
    if args.jobs < 1:
        raise SystemExit("Error: --jobs must be >= 1")
    return args


def main() -> None:
    """Synthesize test media, run benchmarks across image/audio/video, and report results."""
    args = parse_args()
    konvert = find_konvert_binary(args.bin)
    if not shutil.which("magick"):
        raise SystemExit("Error: ImageMagick (`magick`) is required to synthesize and verify reference images.")

    has_cjxl = shutil.which("cjxl") is not None
    has_cwebp = shutil.which("cwebp") is not None
    has_avifenc = shutil.which("avifenc") is not None
    has_ffmpeg = shutil.which("ffmpeg") is not None

    rows: list[BenchmarkRow] = []
    skipped: list[dict[str, str]] = []
    verification_details: dict[str, Any] = {}

    with tempfile.TemporaryDirectory(prefix="konvert_bench_") as tmp:
        work = Path(tmp)

        # --- Image reference & batch setup ---
        ref_png = work / "ref_4k.png"
        subprocess.run(
            ["magick", "-size", args.size, "plasma:fractal", "-depth", "8", str(ref_png)],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        ref_png_bytes = ref_png.stat().st_size
        img_batch_files = make_batch_copies(ref_png, work / "batch_img", args.count, "frame")

        # 1. JPEG XL (--lossless)
        if has_cjxl:
            bare_jxl = work / "bare.jxl"
            row, vmeta = run_benchmark_case(
                category="image",
                operation="JPEG XL (.jxl)",
                mode="--lossless",
                konvert=konvert,
                ref_file=ref_png,
                ref_bytes=ref_png_bytes,
                out_filename=f"{ref_png.stem}.jxl",
                konvert_args=["-l", "-t", "jxl"],
                batch_files=img_batch_files,
                jobs=args.jobs,
                work_dir=work,
                case_slug="jxl_lossless",
                bare_tool="cjxl",
                bare_cmd=["cjxl", str(ref_png), str(bare_jxl), "-d", "0"],
                verifier="image_lossless",
            )
            rows.append(row)
            if vmeta is not None:
                verification_details["jxl_lossless"] = vmeta
        else:
            skipped.append({"operation": "JPEG XL (.jxl)", "reason": "cjxl not found in PATH"})

        # 2. WebP (-q 85)
        bare_webp_lossy = work / "bare_q85.webp"
        webp_lossy_tool = "cwebp" if has_cwebp else "magick"
        webp_lossy_cmd = (
            ["cwebp", "-quiet", "-q", "85", str(ref_png), "-o", str(bare_webp_lossy)]
            if has_cwebp
            else ["magick", str(ref_png), "-auto-orient", "-quality", "85", str(bare_webp_lossy)]
        )
        row, _ = run_benchmark_case(
            category="image",
            operation="WebP (.webp)",
            mode="-q 85",
            konvert=konvert,
            ref_file=ref_png,
            ref_bytes=ref_png_bytes,
            out_filename=f"{ref_png.stem}.webp",
            konvert_args=["-q", "85", "-t", "webp"],
            batch_files=img_batch_files,
            jobs=args.jobs,
            work_dir=work,
            case_slug="webp_q85",
            bare_tool=webp_lossy_tool,
            bare_cmd=webp_lossy_cmd,
        )
        rows.append(row)

        # 3. WebP (--lossless)
        bare_webp_lossless = work / "bare_lossless.webp"
        webp_ll_tool = "cwebp" if has_cwebp else "magick"
        webp_ll_cmd = (
            ["cwebp", "-quiet", "-lossless", str(ref_png), "-o", str(bare_webp_lossless)]
            if has_cwebp
            else ["magick", str(ref_png), "-define", "webp:lossless=true", str(bare_webp_lossless)]
        )
        row, vmeta = run_benchmark_case(
            category="image",
            operation="WebP (.webp)",
            mode="--lossless",
            konvert=konvert,
            ref_file=ref_png,
            ref_bytes=ref_png_bytes,
            out_filename=f"{ref_png.stem}.webp",
            konvert_args=["-l", "-t", "webp"],
            batch_files=img_batch_files,
            jobs=args.jobs,
            work_dir=work,
            case_slug="webp_lossless",
            bare_tool=webp_ll_tool,
            bare_cmd=webp_ll_cmd,
            verifier="image_lossless",
        )
        rows.append(row)
        if vmeta is not None:
            verification_details["webp_lossless"] = vmeta

        # 4. AVIF (-q 80)
        bare_avif = work / "bare.avif"
        avif_tool = "avifenc" if has_avifenc else "magick"
        avif_cmd = (
            ["avifenc", "-q", "80", "-s", "6", str(ref_png), str(bare_avif)]
            if has_avifenc
            else ["magick", str(ref_png), "-quality", "80", str(bare_avif)]
        )
        row, _ = run_benchmark_case(
            category="image",
            operation="AVIF (.avif)",
            mode="-q 80",
            konvert=konvert,
            ref_file=ref_png,
            ref_bytes=ref_png_bytes,
            out_filename=f"{ref_png.stem}.avif",
            konvert_args=["-q", "80", "-t", "avif"],
            batch_files=img_batch_files,
            jobs=args.jobs,
            work_dir=work,
            case_slug="avif_q80",
            bare_tool=avif_tool,
            bare_cmd=avif_cmd,
            single_runs=1,
            bare_runs=1,
            batch_max_single_sec=3.5,
        )
        rows.append(row)

        # 5. JPEG (-q 90, image-rs)
        bare_jpg = work / "bare.jpg"
        row, _ = run_benchmark_case(
            category="image",
            operation="JPEG (.jpg)",
            mode="-q 90 (image-rs)",
            konvert=konvert,
            ref_file=ref_png,
            ref_bytes=ref_png_bytes,
            out_filename=f"{ref_png.stem}.jpg",
            konvert_args=["-q", "90", "-t", "jpg"],
            batch_files=img_batch_files,
            jobs=args.jobs,
            work_dir=work,
            case_slug="jpg_q90",
            bare_tool="magick",
            bare_cmd=["magick", str(ref_png), "-quality", "90", str(bare_jpg)],
        )
        rows.append(row)

        # 6. Unix Pipe (-) on 1080p PNG
        ref_1080 = work / "ref_1080.png"
        subprocess.run(
            ["magick", str(ref_png), "-resize", "1920x1080!", str(ref_1080)],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        pipe_in = ref_1080.read_bytes()
        pipe_t, pipe_out = time_cmd([konvert, "--no-notify", "-t", "webp", "-"], stdin_bytes=pipe_in, runs=3)
        pipe_out_bytes = len(pipe_out)
        rows.append(
            BenchmarkRow(
                category="image",
                operation="Unix Pipe (-)",
                mode="Stdin -> Stdout (1080p)",
                input_bytes=len(pipe_in),
                output_bytes=pipe_out_bytes,
                delta_pct=fmt_delta_pct(len(pipe_in), pipe_out_bytes),
                konvert_single_seconds=pipe_t,
                note="stream latency",
            )
        )

        # --- Audio & Video benchmarks (require ffmpeg) ---
        audio_bytes = 0
        video_bytes = 0
        video_batch_count = min(args.count, 8)
        if has_ffmpeg:
            # Synthesize 3s 48kHz stereo WAV
            ref_wav = work / "ref_48k.wav"
            subprocess.run(
                [
                    "ffmpeg",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=3",
                    "-ar",
                    "48000",
                    "-ac",
                    "2",
                    "-c:a",
                    "pcm_s16le",
                    str(ref_wav),
                ],
                check=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            audio_bytes = ref_wav.stat().st_size
            audio_batch_files = make_batch_copies(ref_wav, work / "batch_audio", args.count, "clip")

            # 7. FLAC (lossless)
            bare_flac = work / "bare.flac"
            row, vmeta = run_benchmark_case(
                category="audio",
                operation="FLAC (.flac)",
                mode="lossless",
                konvert=konvert,
                ref_file=ref_wav,
                ref_bytes=audio_bytes,
                out_filename=f"{ref_wav.stem}.flac",
                konvert_args=["-t", "flac"],
                batch_files=audio_batch_files,
                jobs=args.jobs,
                work_dir=work,
                case_slug="audio_flac",
                bare_tool="ffmpeg",
                bare_cmd=["ffmpeg", "-y", "-i", str(ref_wav), "-c:a", "flac", "-compression_level", "8", str(bare_flac)],
                verifier="audio_lossless",
            )
            rows.append(row)
            if vmeta is not None:
                verification_details["audio_flac"] = vmeta

            # 8. MP3 (-b 320k)
            bare_mp3 = work / "bare.mp3"
            row, _ = run_benchmark_case(
                category="audio",
                operation="MP3 (.mp3)",
                mode="-b 320k",
                konvert=konvert,
                ref_file=ref_wav,
                ref_bytes=audio_bytes,
                out_filename=f"{ref_wav.stem}.mp3",
                konvert_args=["-b", "320k", "-t", "mp3"],
                batch_files=audio_batch_files,
                jobs=args.jobs,
                work_dir=work,
                case_slug="audio_mp3",
                bare_tool="ffmpeg",
                bare_cmd=["ffmpeg", "-y", "-i", str(ref_wav), "-c:a", "libmp3lame", "-b:a", "320k", str(bare_mp3)],
            )
            rows.append(row)

            # 9. Opus (-b 160k)
            bare_opus = work / "bare.opus"
            row, _ = run_benchmark_case(
                category="audio",
                operation="Opus (.opus)",
                mode="-b 160k",
                konvert=konvert,
                ref_file=ref_wav,
                ref_bytes=audio_bytes,
                out_filename=f"{ref_wav.stem}.opus",
                konvert_args=["-b", "160k", "-t", "opus"],
                batch_files=audio_batch_files,
                jobs=args.jobs,
                work_dir=work,
                case_slug="audio_opus",
                bare_tool="ffmpeg",
                bare_cmd=["ffmpeg", "-y", "-i", str(ref_wav), "-c:a", "libopus", "-b:a", "160k", str(bare_opus)],
            )
            rows.append(row)

            # Synthesize 3s 1280x720 testsrc MP4 (+ audio)
            ref_mp4 = work / "ref_720p.mp4"
            subprocess.run(
                [
                    "ffmpeg",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=size=1280x720:rate=30:duration=3",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=3",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "veryfast",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "aac",
                    "-shortest",
                    str(ref_mp4),
                ],
                check=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            video_bytes = ref_mp4.stat().st_size
            video_batch_files = make_batch_copies(ref_mp4, work / "batch_video", video_batch_count, "clip")

            # 10. Video compress (-t compress)
            bare_compressed = work / "bare_compressed.mp4"
            row, _ = run_benchmark_case(
                category="video",
                operation="Video Compress (.mp4)",
                mode="-t compress",
                konvert=konvert,
                ref_file=ref_mp4,
                ref_bytes=video_bytes,
                out_filename=f"{ref_mp4.stem}_compressed.mp4",
                konvert_args=["-t", "compress"],
                batch_files=video_batch_files,
                jobs=args.jobs,
                work_dir=work,
                case_slug="video_compress",
                bare_tool="ffmpeg",
                bare_cmd=[
                    "ffmpeg",
                    "-y",
                    "-i",
                    str(ref_mp4),
                    "-c:v",
                    "libx264",
                    "-crf",
                    "28",
                    "-preset",
                    "slow",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "128k",
                    str(bare_compressed),
                ],
                single_runs=1,
                bare_runs=1,
            )
            rows.append(row)

            # 11. Video WebM (-t webm)
            bare_webm = work / "bare.webm"
            row, _ = run_benchmark_case(
                category="video",
                operation="WebM (.webm)",
                mode="-t webm",
                konvert=konvert,
                ref_file=ref_mp4,
                ref_bytes=video_bytes,
                out_filename=f"{ref_mp4.stem}.webm",
                konvert_args=["-t", "webm"],
                batch_files=video_batch_files,
                jobs=args.jobs,
                work_dir=work,
                case_slug="video_webm",
                bare_tool="ffmpeg",
                bare_cmd=[
                    "ffmpeg",
                    "-y",
                    "-i",
                    str(ref_mp4),
                    "-c:v",
                    "libvpx-vp9",
                    "-b:v",
                    "0",
                    "-crf",
                    "28",
                    "-row-mt",
                    "1",
                    "-cpu-used",
                    "2",
                    "-deadline",
                    "good",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "libopus",
                    "-b:a",
                    "128k",
                    str(bare_webm),
                ],
                single_runs=1,
                bare_runs=1,
            )
            rows.append(row)
        else:
            skipped.append({"operation": "Audio (FLAC, MP3, Opus)", "reason": "ffmpeg not found in PATH"})
            skipped.append({"operation": "Video (compress, webm)", "reason": "ffmpeg not found in PATH"})

    failed_verifications = [r for r in rows if r.verified is False]

    if args.json:
        payload = {
            "binary": konvert,
            "config": {
                "quick": args.quick,
                "image_size": args.size,
                "image_bytes": ref_png_bytes,
                "audio_bytes": audio_bytes or None,
                "video_bytes": video_bytes or None,
                "count": args.count,
                "video_count": video_batch_count if has_ffmpeg else 0,
                "jobs": args.jobs,
            },
            "results": [asdict(r) for r in rows],
            "skipped": skipped,
            "verification_details": verification_details,
            "all_lossless_verified": len(failed_verifications) == 0,
        }
        print(json.dumps(payload, indent=2))
    else:
        print(f"Binary : {konvert}")
        print(
            f"Image  : {args.size} PNG ({fmt_bytes(ref_png_bytes)}), "
            f"Batch x{args.count}, -j {args.jobs}"
            + (" [quick]" if args.quick else "")
        )
        if has_ffmpeg:
            print(
                f"Audio  : 3s 48kHz stereo WAV ({fmt_bytes(audio_bytes)}), Batch x{args.count} | "
                f"Video: 3s 1280x720 MP4 ({fmt_bytes(video_bytes)}), Batch x{video_batch_count}"
            )
        print()
        print(
            f"| Operation | Mode | Output Size | Size Delta | Bare Tool (Single) | "
            f"Konvert (Single) | Konvert (Rayon -j {args.jobs}) | Loss / Notes |"
        )
        print("|---|---|---|---|---|---|---|---|")
        for row in rows:
            print(format_row_markdown(row))

        if skipped:
            print()
            print("Skipped:")
            for item in skipped:
                print(f"- {item['operation']}: {item['reason']}")

    if failed_verifications:
        names = ", ".join(f"{r.operation} ({r.mode}): {r.verification}" for r in failed_verifications)
        raise SystemExit(f"Error: lossless verification failed for: {names}")


if __name__ == "__main__":
    main()
