#!/usr/bin/env python3
"""The classic page's fitting library rows, for the page's tile test.

    python3 -I tools/golden/page_tile_defs.py <classic program folder> crates/page/tests/data/tile_defs.json

Reads each fitting tile of the classic page's library (its group, family, engine type,
dimension rows with their own labels, what a pick sets, and the flags that change what a
tile shows or posts) and writes them as JSON, with the other catalog's ids in brackets
left out of the names. The gap2 tiles are left out (their choice rows and gated rows are
in `catalog_g2.rs`, checked by their own test). Needs `node` to read the registry's object
literals; the icons, tips and notes are dropped.
"""
import json
import os
import re
import subprocess
import sys


def strip(name):
    return re.sub(r" \(CID \d+\)$", "", name)


def main():
    src, out = sys.argv[1], sys.argv[2]
    with open(os.path.join(src, "ui", "index.html"), encoding="utf-8") as fh:
        lines = fh.read().split("\n")
    rows = []
    for line in lines:
        t = line.strip()
        if not t.startswith("{ name: '") or "cat: '" not in t or "g2: true" in t:
            continue
        t = re.sub(r"aka: \[[^\]]*\],", "", t)
        t = re.sub(r" icon: [^,]*,", "", t)
        t = re.sub(r" tip: '(?:[^'\\]|\\.)*',", "", t)
        t = re.sub(r" note: '(?:[^'\\]|\\.)*'", "", t)
        rows.append(t.rstrip(","))
    js = "const rows=[" + ",\n".join(rows) + "];console.log(JSON.stringify(rows));"
    raw = subprocess.run(["node", "-e", js], check=True, capture_output=True, text=True).stdout
    tiles = []
    for d in json.loads(raw):
        preset = {k: v for k, v in (d.get("preset") or {}).items() if isinstance(v, str)}
        tiles.append(
            {
                "name": strip(d["name"]),
                "cat": d["cat"],
                "gen": d["gen"],
                "api": d["api"],
                "fields": [[f, None] if isinstance(f, str) else f for f in d.get("fields", [])],
                "preset": preset,
                "chip": d.get("chip"),
                "est": bool(d.get("est")),
                "boot": bool(d.get("boot")),
                "same_size": bool(d.get("sameSize")),
                "corner": d.get("corner"),
                "shoe_style": bool(d.get("shoeStyle")),
                "conns": d.get("conns") is not False,
                "conn_b": d.get("connB") is not False,
                "dxf": bool(d.get("dxf")),
            }
        )
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(tiles, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
