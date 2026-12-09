#!/usr/bin/env python3
"""The drawings beside the Shop Standards rows, as the classic page makes them, for the page's test.

    python3 -I tools/golden/page_thumbs.py <classic program folder> crates/page/tests/data/std_thumbs.json

The rows are the (group, label) pairs the classic's own `loadStandards` made from the made-up
standards of `tests/data/standards_words.json`, with a few more that reach each branch of the
classic's `stdThumb` (run under `node` by `classic_thumb_harness.js`). The test is
`crates/page/tests/thumbs.rs`.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))

EXTRA = [
    ["Pittsburgh pocket", "SEAMS"], ["2″ pocket", "ENDS"], ["Pocket lock", "ENDS"], ["Snaplock tab", "SEAMS"],
    ["Snaplock female", "SEAMS"], ["Slip & drive", "ENDS"], ["S&D edge", "ENDS"], ["Drive cleat", "ENDS"],
    ["TDC flange", "ENDS"], ["TDF flange", "ENDS"], ["Ductmate", "ENDS"], ["Seam setback", "ENDS"], ["Break notch splay", "SEAMS"],
    ["45 deg entry chamfer", "ENDS"], ["Relief taper", "SEAMS"], ["Witness nick depth", "NESTING"], ["Coil width", "NESTING"],
    ["Sheet margin", "NESTING"], ["Part gap", "NESTING"], ["Allow rotation", "NESTING"], ["Kerf", "NESTING"], ["Half hem", "ENDS"],
    ["Bar slip", "ENDS"], ["Hammer lock", "ENDS"], ["Clinch lock", "ENDS"], ["Edge 3/4", "ENDS"], ["20 ga", "FEEDS & SPEEDS"],
    ["Company name", "COMPANY / SHOP INFO"], ["Something else", "OTHER"], ["", ""],
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with open(os.path.join(ROOT, "crates/page/tests/data/standards_words.json"), encoding="utf-8") as fh:
        cases = json.load(fh)
    pairs, seen = [], set()
    for c in cases:
        for g in c["classic"]["loaded"]:
            for r in g["rows"]:
                k = (r["label"], g["title"])
                if k not in seen:
                    seen.add(k)
                    pairs.append(list(k))
    for p in EXTRA:
        if tuple(p) not in seen:
            seen.add(tuple(p))
            pairs.append(p)
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(pairs, fh)
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_thumb_harness.js"), os.path.join(src, "ui", "index.html"), cp],
            check=True, capture_output=True, text=True,
        ).stdout
    doc = [{"label": l, "group": g, "classic": t} for (l, g), t in zip(pairs, json.loads(raw))]
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
