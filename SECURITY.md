# Security Policy

## Supported Versions

Only the latest minor release series receives security fixes:

| Version | Supported |
| ------- | --------- |
| 0.6.x   | :white_check_mark: |
| < 0.6.0 | :x: |

## Reporting a Vulnerability

If you discover a security vulnerability in Konvert (for example, command/argument injection, path traversal, unsafe temporary file handling, privilege escalation, or denial-of-service in built-in parsers), **please do not open a public GitHub issue**.

Instead, report it privately using one of the following channels:

1. **GitHub Private Vulnerability Reporting (Preferred):** [Report a vulnerability](https://github.com/enesehs/konvert/security/advisories/new)
2. **Direct Contact:** Reach out via [enesehs.dev](https://enesehs.dev) with `[SECURITY]` in the subject line.

Please include:
- A clear description of the vulnerability and potential impact
- Steps to reproduce or a minimal proof-of-concept file/command
- Your Konvert version (`konvert --version`), OS/distro, and output of `konvert --doctor` (if relevant)

### What to Expect

- **Acknowledgement:** Within 72 hours of your report.
- **Triage & Fix:** Confirmed vulnerabilities are prioritized for a patch release.
- **Coordinated Disclosure:** We will coordinate public disclosure and credit you in the security advisory and release notes unless you prefer to remain anonymous.

## Security Model & Scope

Konvert is designed as a **100% offline, zero-telemetry** local file converter:

- **No Shell Execution:** All external tools (`ffmpeg`, `magick`, `gs`, `cjxl`, `qpdf`, `soffice`, etc.) are invoked via direct POSIX `exec` argument arrays — never through `sh -c`.
- **Atomic File Safety:** Output files are written to temporary `.part` paths before atomic commits, and `--delete-original` moves originals to the desktop Trash rather than permanently unlinking them.
- **Parser DoS Guards:** Built-in UDF (UYAP) and DOCX XML extractors enforce a strict 50 MB decompression limit to defend against zip-bomb inputs.
- **Network Isolation:** Konvert makes zero network requests during conversions. Network access occurs only when the user explicitly runs `konvert --check-update`.

### Out of Scope

- Vulnerabilities inside upstream external delegate binaries (`ffmpeg`, `ImageMagick`, `Ghostscript`, `LibreOffice`, etc.) that are not caused by how Konvert invokes them. Please report those directly to their respective upstream maintainers and keep your system packages and `/etc/ImageMagick-7/policy.xml` up to date.
