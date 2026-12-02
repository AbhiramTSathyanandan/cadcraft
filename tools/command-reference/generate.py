#!/usr/bin/env python3
"""Generate the CADCraft command reference the Craneye drawing assistant reads.

Every `CommandSpec::new("id", "Label", …)` under crates/engine/src/cmd is listed with its
aliases, menu path and parameter doc, exactly as the engine declares them — the same text
`engine.commands` / the MCP `list_commands` tool returns, but flattened into one document so
an LLM can have all of it in context (prompt-cached) instead of spending tool calls looking
commands up one filter at a time.

Two sources:
- `generate.py [catalogue.json]` reads the `result` of a live `engine.commands` call (a JSON list).
  That is the complete catalogue: it includes the commands the engine builds with macros (the
  constraint commands) and the app's UI commands, which a source scan cannot see. UI commands
  (`ui.*`) are left out: the assistant draws, it does not rearrange the app.
- `generate.py` alone scans the source for `CommandSpec::new(...)`. Cheaper, but it misses those.

Get the live catalogue with `SMOKE_DUMP_COMMANDS=commands.json node tools/web-smoke/smoke.mjs <packaged-dir>`.
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CMD_DIR = ROOT / "crates" / "engine" / "src" / "cmd"

SPEC_RE = re.compile(r'CommandSpec::new\(\s*"(?P<id>[^"]+)"\s*,\s*"(?P<label>[^"]*)"', re.S)
STR_RE = re.compile(r'"((?:[^"\\]|\\.)*)"')


ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0", '"': '"', "'": "'", "\\": "\\"}


def unescape(s: str) -> str:
    """A Rust string literal's text. (`unicode_escape` would turn UTF-8 characters into mojibake.)"""
    if "\\" not in s:
        return s
    return re.sub(r"\\u\{([0-9a-fA-F]+)\}|\\(.)", lambda m: chr(int(m.group(1), 16)) if m.group(1) else ESCAPES.get(m.group(2), m.group(2)), s)


def parse_file(path: Path):
    text = path.read_text(encoding="utf-8")
    out = []
    for m in SPEC_RE.finditer(text):
        start = m.end()
        # The builder chain ends at the next CommandSpec::new, the end of the vec, or a bare
        # `;` at statement level.
        nxt = SPEC_RE.search(text, start)
        end = nxt.start() if nxt else len(text)
        chain = text[start:end]
        params = alias = menu = None
        pm = re.search(r'\.params\(\s*("(?:[^"\\]|\\.)*")', chain, re.S)
        if pm:
            params = unescape(pm.group(1)[1:-1])
        am = re.search(r"\.alias\(&\[(.*?)\]\)", chain, re.S)
        if am:
            alias = [unescape(s) for s in STR_RE.findall(am.group(1))]
        mm = re.search(r"\.menu\(&\[(.*?)\]\)", chain, re.S)
        if mm:
            menu = [unescape(s) for s in STR_RE.findall(mm.group(1))]
        out.append({"id": m.group("id"), "label": m.group("label"), "params": params, "alias": alias, "menu": menu})
    return out


def sections_from_live(path: str):
    """Group a live `engine.commands` list by the top of its menu path (no menu: "Other")."""
    with open(path, encoding="utf-8") as f:
        data = json.load(f)
    items = data.get("commands", data) if isinstance(data, dict) else data
    groups = {}
    for c in items:
        if c["id"].startswith("ui."):
            continue
        menu = c.get("menu") or []
        spec = {"id": c["id"], "label": c.get("label", ""), "params": c.get("params") or None, "alias": c.get("aliases") or None, "menu": menu or None}
        groups.setdefault(menu[0] if menu else "Other", []).append(spec)
    order = sorted(groups, key=lambda k: (k == "Other", k))
    return [(k, groups[k]) for k in order]


def sections_from_source():
    sections = []
    for path in sorted(CMD_DIR.rglob("*.rs")):
        specs = parse_file(path)
        if specs:
            sections.append((path.relative_to(CMD_DIR).as_posix().removesuffix(".rs"), specs))
    return sections


def main() -> None:
    live = sys.argv[1] if len(sys.argv) > 1 else None
    sections = sections_from_live(live) if live else sections_from_source()
    total = sum(len(s) for _, s in sections)
    where = "a live `engine.commands` call, without the `ui.*` commands" if live else "crates/engine/src/cmd"
    w = sys.stdout.write
    w(f"## Command catalogue ({total} commands, generated from {where})\n\n")
    w("Format: `id` — Label · aliases · menu path\n  params: `{…}` (the JSON object `execute {command: id, params}` takes; `?` = optional; `a | b` = one of)\n\n")
    for module, specs in sections:
        w(f"### {module}\n\n")
        for s in specs:
            bits = [f"`{s['id']}` — {s['label']}"]
            if s["alias"]:
                bits.append("aliases " + ", ".join(f"`{a}`" for a in s["alias"]))
            if s["menu"]:
                bits.append("menu " + " › ".join(s["menu"]))
            w("- " + " · ".join(bits) + "\n")
            if s["params"]:
                w(f"  params: `{s['params']}`\n")
        w("\n")


if __name__ == "__main__":
    main()
