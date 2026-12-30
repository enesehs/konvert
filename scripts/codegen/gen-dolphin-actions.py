#!/usr/bin/env python3
"""
Generate `integration/kde/actions_data.h` from the single source of truth
`ALL_ACTIONS` in `src/desktop/dolphin/actions.rs`.

Usage:
  python3 scripts/codegen/gen-dolphin-actions.py          # write generated header
  python3 scripts/codegen/gen-dolphin-actions.py --check  # exit non-zero if out of sync
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
from dataclasses import dataclass

ROOT = pathlib.Path(__file__).resolve().parents[2]
SRC_RS = ROOT / "src" / "desktop" / "dolphin" / "actions.rs"
OUT_HEADER = ROOT / "integration" / "kde" / "actions_data.h"

CATEGORY_ENUM = {
    "photos": "Category::Photos",
    "videos": "Category::Videos",
    "music": "Category::Music",
    "pdf": "Category::Pdf",
    "udf": "Category::Udf",
    "word": "Category::Word",
    "subtitles": "Category::Subtitles",
}

GROUP_ENUM = {
    "MenuGroup::Convert": "MenuGroup::Convert",
    "MenuGroup::Compress": "MenuGroup::Compress",
    "MenuGroup::RotateFlip": "MenuGroup::RotateFlip",
    "MenuGroup::Transform": "MenuGroup::Transform",
    "MenuGroup::Extract": "MenuGroup::Extract",
    "MenuGroup::Tools": "MenuGroup::Tools",
}

PLACEHOLDER_TOKENS = {"%F", "%f", "%U", "%u"}


@dataclass(frozen=True)
class ActionEntry:
    id: str
    category: str
    group: str
    name_en: str
    name_tr: str
    name_de: str
    name_fr: str
    name_es: str
    name_it: str
    name_ru: str
    name_zh: str
    name_ja: str
    icon: str
    cmd_args: str
    default_enabled: bool
    min_urls: int


def strip_rust_comments(src: str) -> str:
    """Remove // and /* */ comments while preserving Rust string literals."""
    out: list[str] = []
    i = 0
    n = len(src)
    while i < n:
        ch = src[i]
        if ch == '"':
            out.append(ch)
            i += 1
            while i < n:
                c = src[i]
                out.append(c)
                if c == "\\" and i + 1 < n:
                    out.append(src[i + 1])
                    i += 2
                    continue
                i += 1
                if c == '"':
                    break
            continue
        if ch == "/" and i + 1 < n and src[i + 1] == "/":
            i += 2
            while i < n and src[i] != "\n":
                i += 1
            continue
        if ch == "/" and i + 1 < n and src[i + 1] == "*":
            depth = 1
            i += 2
            while i < n and depth > 0:
                if src[i] == "/" and i + 1 < n and src[i + 1] == "*":
                    depth += 1
                    i += 2
                elif src[i] == "*" and i + 1 < n and src[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    i += 1
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def extract_all_actions_slice(src: str) -> str:
    clean = strip_rust_comments(src)
    marker = re.search(r"pub\s+const\s+ALL_ACTIONS\s*:\s*&\[ActionDef\]\s*=\s*&\[", clean)
    if not marker:
        raise ValueError("Could not locate `pub const ALL_ACTIONS: &[ActionDef] = &[` in src/desktop/dolphin/actions.rs")

    start = marker.end()
    depth = 1
    i = start
    n = len(clean)
    while i < n and depth > 0:
        ch = clean[i]
        if ch == '"':
            i += 1
            while i < n:
                if clean[i] == "\\" and i + 1 < n:
                    i += 2
                    continue
                if clean[i] == '"':
                    i += 1
                    break
                i += 1
            continue
        if ch == "[":
            depth += 1
        elif ch == "]":
            depth -= 1
            if depth == 0:
                return clean[start:i]
        i += 1
    raise ValueError("Unterminated `ALL_ACTIONS` array in src/desktop/dolphin/actions.rs")


def unescape_rust_string(raw: str) -> str:
    """Decode a double-quoted Rust string literal body."""
    out: list[str] = []
    i = 0
    n = len(raw)
    while i < n:
        if raw[i] == "\\" and i + 1 < n:
            nxt = raw[i + 1]
            if nxt == '"':
                out.append('"')
            elif nxt == "\\":
                out.append("\\")
            elif nxt == "n":
                out.append("\n")
            elif nxt == "r":
                out.append("\r")
            elif nxt == "t":
                out.append("\t")
            else:
                out.append(nxt)
            i += 2
        else:
            out.append(raw[i])
            i += 1
    return "".join(out)


def extract_action_blocks(slice_body: str) -> list[str]:
    blocks: list[str] = []
    i = 0
    n = len(slice_body)
    pattern = re.compile(r"\bActionDef\s*\{")
    while True:
        m = pattern.search(slice_body, i)
        if not m:
            break
        start = m.end()
        depth = 1
        pos = start
        while pos < n and depth > 0:
            ch = slice_body[pos]
            if ch == '"':
                pos += 1
                while pos < n:
                    if slice_body[pos] == "\\" and pos + 1 < n:
                        pos += 2
                        continue
                    if slice_body[pos] == '"':
                        pos += 1
                        break
                    pos += 1
                continue
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
                if depth == 0:
                    blocks.append(slice_body[start:pos])
                    i = pos + 1
                    break
            pos += 1
        else:
            raise ValueError("Unterminated `ActionDef { ... }` block in ALL_ACTIONS")
    return blocks


def parse_block_fields(block: str) -> dict[str, str]:
    fields: dict[str, str] = {}
    i = 0
    n = len(block)
    while i < n:
        while i < n and block[i] in " \t\r\n,":
            i += 1
        if i >= n:
            break
        key_match = re.match(r"[A-Za-z_][A-Za-z0-9_]*", block[i:])
        if not key_match:
            raise ValueError(f"Expected field name near: {block[i:i+40]!r}")
        key = key_match.group(0)
        i += len(key)
        while i < n and block[i] in " \t\r\n":
            i += 1
        if i >= n or block[i] != ":":
            raise ValueError(f"Expected ':' after field {key!r}")
        i += 1
        while i < n and block[i] in " \t\r\n":
            i += 1
        if i >= n:
            raise ValueError(f"Missing value for field {key!r}")

        if block[i] == '"':
            i += 1
            val_start = i
            while i < n:
                if block[i] == "\\" and i + 1 < n:
                    i += 2
                    continue
                if block[i] == '"':
                    break
                i += 1
            if i >= n or block[i] != '"':
                raise ValueError(f"Unterminated string literal for field {key!r}")
            fields[key] = '"' + block[val_start:i] + '"'
            i += 1
        else:
            val_start = i
            paren_depth = 0
            while i < n:
                ch = block[i]
                if ch == "(":
                    paren_depth += 1
                elif ch == ")":
                    paren_depth -= 1
                elif ch == "," and paren_depth == 0:
                    break
                i += 1
            fields[key] = block[val_start:i].strip()
    return fields


def parse_str_field(fields: dict[str, str], name: str, context_id: str) -> str:
    raw = fields.get(name)
    if raw is None or len(raw) < 2 or not (raw.startswith('"') and raw.endswith('"')):
        raise ValueError(f"Action {context_id!r}: missing or non-string field {name!r}")
    return unescape_rust_string(raw[1:-1])


def clean_cmd_args(raw_args: str, action_id: str) -> str:
    tokens = [tok for tok in raw_args.split() if tok not in PLACEHOLDER_TOKENS]
    if not tokens:
        raise ValueError(f"Action {action_id!r}: empty cmd_args after removing %F placeholder")
    return " ".join(tokens)


def parse_actions(src: str) -> list[ActionEntry]:
    slice_body = extract_all_actions_slice(src)
    blocks = extract_action_blocks(slice_body)
    if not blocks:
        raise ValueError("No ActionDef entries found in ALL_ACTIONS")

    actions: list[ActionEntry] = []
    seen_ids: set[str] = set()

    for idx, block in enumerate(blocks):
        fields = parse_block_fields(block)
        action_id = parse_str_field(fields, "id", f"#{idx}")
        if action_id in seen_ids:
            raise ValueError(f"Duplicate action id {action_id!r} in ALL_ACTIONS")
        seen_ids.add(action_id)

        category = parse_str_field(fields, "category", action_id)
        if category not in CATEGORY_ENUM:
            raise ValueError(f"Action {action_id!r}: unknown category {category!r}")

        group_raw = fields.get("group", "")
        if group_raw not in GROUP_ENUM:
            raise ValueError(f"Action {action_id!r}: unknown group {group_raw!r}")

        default_raw = fields.get("default_enabled", "")
        if default_raw == "true":
            default_enabled = True
        elif default_raw == "false":
            default_enabled = False
        else:
            raise ValueError(f"Action {action_id!r}: invalid default_enabled {default_raw!r}")

        min_raw = fields.get("min_urls", "")
        if min_raw == "None":
            min_urls = 1
        else:
            m_min = re.fullmatch(r"Some\(\s*(\d+)\s*\)", min_raw)
            if not m_min:
                raise ValueError(f"Action {action_id!r}: invalid min_urls {min_raw!r}")
            min_urls = max(1, int(m_min.group(1)))

        cmd_args = clean_cmd_args(parse_str_field(fields, "cmd_args", action_id), action_id)

        actions.append(
            ActionEntry(
                id=action_id,
                category=category,
                group=group_raw,
                name_en=parse_str_field(fields, "name_en", action_id),
                name_tr=parse_str_field(fields, "name_tr", action_id),
                name_de=parse_str_field(fields, "name_de", action_id),
                name_fr=parse_str_field(fields, "name_fr", action_id),
                name_es=parse_str_field(fields, "name_es", action_id),
                name_it=parse_str_field(fields, "name_it", action_id),
                name_ru=parse_str_field(fields, "name_ru", action_id),
                name_zh=parse_str_field(fields, "name_zh", action_id),
                name_ja=parse_str_field(fields, "name_ja", action_id),
                icon=parse_str_field(fields, "icon", action_id),
                cmd_args=cmd_args,
                default_enabled=default_enabled,
                min_urls=min_urls,
            )
        )

    return actions


def cpp_escape(s: str) -> str:
    return (
        s.replace("\\", "\\\\")
        .replace('"', '\\"')
        .replace("\n", "\\n")
        .replace("\r", "\\r")
        .replace("\t", "\\t")
    )


def render_header(actions: list[ActionEntry]) -> str:
    lines: list[str] = [
        "// @generated by scripts/codegen/gen-dolphin-actions.py from src/desktop/dolphin/actions.rs.",
        "// Do not edit manually; update src/desktop/dolphin/actions.rs and re-run scripts/codegen/gen-dolphin-actions.py.",
        "#pragma once",
        "",
        "#include <array>",
        "#include <cstddef>",
        "#include <cstdint>",
        "",
        "namespace konvert::dolphin {",
        "",
        "enum class Category : std::uint8_t {",
        "    Photos = 0,",
        "    Videos,",
        "    Music,",
        "    Pdf,",
        "    Udf,",
        "    Word,",
        "    Subtitles,",
        "};",
        "",
        "enum class MenuGroup : std::uint8_t {",
        "    Convert = 0,",
        "    Compress,",
        "    RotateFlip,",
        "    Transform,",
        "    Extract,",
        "    Tools,",
        "};",
        "",
        "inline constexpr std::size_t kMenuGroupCount = 6;",
        "",
        "inline constexpr std::array<MenuGroup, kMenuGroupCount> kGroupOrder = {{",
        "    MenuGroup::Convert,",
        "    MenuGroup::Compress,",
        "    MenuGroup::RotateFlip,",
        "    MenuGroup::Transform,",
        "    MenuGroup::Extract,",
        "    MenuGroup::Tools,",
        "}};",
        "",
        "struct ActionDef {",
        "    const char *id;",
        "    Category category;",
        "    MenuGroup group;",
        "    const char *name_en;",
        "    const char *name_tr;",
        "    const char *name_de;",
        "    const char *name_fr;",
        "    const char *name_es;",
        "    const char *name_it;",
        "    const char *name_ru;",
        "    const char *name_zh;",
        "    const char *name_ja;",
        "    const char *icon;",
        "    const char *cmd_args; // CLI flags preceding file paths (stripped of %F)",
        "    bool default_enabled;",
        "    std::uint32_t min_urls;",
        "};",
        "",
        f"inline constexpr std::array<ActionDef, {len(actions)}> kAllActions = {{{{",
    ]

    for act in actions:
        default_lit = "true" if act.default_enabled else "false"
        lines.extend(
            [
                "    {",
                f'        "{cpp_escape(act.id)}",',
                f"        {CATEGORY_ENUM[act.category]},",
                f"        {GROUP_ENUM[act.group]},",
                f'        "{cpp_escape(act.name_en)}",',
                f'        "{cpp_escape(act.name_tr)}",',
                f'        "{cpp_escape(act.name_de)}",',
                f'        "{cpp_escape(act.name_fr)}",',
                f'        "{cpp_escape(act.name_es)}",',
                f'        "{cpp_escape(act.name_it)}",',
                f'        "{cpp_escape(act.name_ru)}",',
                f'        "{cpp_escape(act.name_zh)}",',
                f'        "{cpp_escape(act.name_ja)}",',
                f'        "{cpp_escape(act.icon)}",',
                f'        "{cpp_escape(act.cmd_args)}",',
                f"        {default_lit},",
                f"        {act.min_urls}u,",
                "    },",
            ]
        )

    lines.extend(
        [
            "}};",
            "",
            "} // namespace konvert::dolphin",
            "",
        ]
    )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Generate integration/kde/actions_data.h from src/desktop/dolphin/actions.rs."
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Verify integration/kde/actions_data.h is up to date without writing.",
    )
    args = parser.parse_args()

    if not SRC_RS.is_file():
        print(f"error: source file not found: {SRC_RS}", file=sys.stderr)
        return 1

    actions = parse_actions(SRC_RS.read_text(encoding="utf-8"))
    rendered = render_header(actions)

    if args.check:
        if not OUT_HEADER.is_file():
            print(f"OUT OF SYNC (missing): {OUT_HEADER}", file=sys.stderr)
            print("Run `python3 scripts/codegen/gen-dolphin-actions.py` to regenerate.", file=sys.stderr)
            return 1
        current = OUT_HEADER.read_text(encoding="utf-8")
        if current != rendered:
            print(f"OUT OF SYNC: {OUT_HEADER}", file=sys.stderr)
            print("Run `python3 scripts/codegen/gen-dolphin-actions.py` to regenerate.", file=sys.stderr)
            return 1
        print(f"integration/kde/actions_data.h is up to date ({len(actions)} actions).")
        return 0

    OUT_HEADER.parent.mkdir(parents=True, exist_ok=True)
    OUT_HEADER.write_text(rendered, encoding="utf-8")
    print(f"Generated {OUT_HEADER.relative_to(ROOT)} ({len(actions)} actions).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
