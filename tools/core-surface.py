#!/usr/bin/env python3
"""What core makes public, and whether the binary uses it: tools/core-surface.py
Every `pub` item, method and field of crates/core is listed with the number of places
crates/terminal names it. One that is named nowhere there is printed as UNUSED and makes the
exit status 1, unless it is in INTERFACE below: public only because a public signature has it."""
import pathlib, re, sys

root = pathlib.Path(__file__).resolve().parent.parent
core = root / "crates/core/src"
binary = [p for d in ("src", "tests") for p in (root / "crates/terminal" / d).rglob("*.rs")]
text = "\n".join(p.read_text() for p in binary)

# Named by no code of the binary, and public for the reason given.
INTERFACE = {
    "view::Connector": "the parameter of View::new; the windows pass the Daemon that implements it",
    "view::ConnKind": "the argument of Connector::connect",
    "scene::Pass": "what Frame::passes gives; the renderers read its fields",
    "lang::Words": "what lang::words gives; the menu bar reads its fields",
    "bindings::Binding": "what bindings::ACTIONS holds; the menu bar reads its action",
    "panes::Restore": "what start::Start::Restore holds; the windows pass it on",
    "prompt::Theme": "what prompt::theme gives and prompt::render takes",
    "view::FarAsk": "what view::Connector::asker takes",
    "view::FarCame": "what view::Connector::asker gives",
}

ITEM = re.compile(r"^\s*pub (?:const |unsafe |async )*(fn|struct|enum|const|static|type|trait|mod) ([A-Za-z_][A-Za-z0-9_]*)")
FIELD = re.compile(r"^\s*pub ([a-z_][a-z0-9_]*):")
USE = re.compile(r"^\s*pub use [^;]*?([A-Za-z_][A-Za-z0-9_]*(?:, [A-Za-z_][A-Za-z0-9_]*)*)\}?;")

unused = 0
rows = []
for p in sorted(core.rglob("*.rs")):
    rel = p.relative_to(core)
    module = rel.parts[0] if len(rel.parts) > 1 else rel.stem
    for n, line in enumerate(p.read_text().split("\n"), 1):
        names = []
        if m := ITEM.match(line):
            names = [(m.group(1), m.group(2))]
        elif m := FIELD.match(line):
            names = [("field", m.group(1))]
        elif m := USE.match(line):
            names = [("use", name) for name in m.group(1).split(", ")]
        for kind, name in names:
            if p.name == "lib.rs":
                uses = len(re.findall(r"\bsubline_terminal_core::(?:\{[^}]*\b)?" + name + r"\b", text)) or len(re.findall(r"\b" + name + r"::", text))
            else:
                uses = len(re.findall(r"\b" + re.escape(name) + r"\b", text))
            why = INTERFACE.get(f"{module}::{name}")
            mark = "" if uses else ("interface: " + why if why else "UNUSED")
            unused += mark == "UNUSED"
            rows.append((str(rel), n, kind, name, uses, mark))

for rel, n, kind, name, uses, mark in rows:
    print(f"{rel}:{n}\t{kind}\t{name}\t{uses}\t{mark}")
print(f"{len(rows)} public names in core, {unused} unused by crates/terminal", file=sys.stderr)
sys.exit(1 if unused else 0)
