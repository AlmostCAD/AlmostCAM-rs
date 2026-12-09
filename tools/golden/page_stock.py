#!/usr/bin/env python3
"""What the classic page's FACE LARGER THAN STOCK window draws and writes, on made-up engine questions.

    python3 -I tools/golden/page_stock.py <classic program folder> crates/page/tests/data/stock_split.json

The classic page's own `splitDraw` and `chooseSplit` are run on each question by
`classic_split_harness.js` (needs `node`). The test is `crates/page/tests/stock.rs`.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def ask(faces, equal, mx, height=1.0):
    return {
        "field": "face_split", "value": {f["face"]: {"mode": "equal"} for f in faces},
        "reason": "the W face is 110 x 20 - table 60 x 120", "faces": faces,
        "modes": ["equal", "max", "at"], "preview": {"equal": equal, "max": mx}, "standing": 1.0,
        "height": height, "limit": {"along": 120.0, "across": 60.0},
    }


W = {"face": "width", "letter": "W", "net": 110.0, "cut": [112.0, 22.0], "corner": 1.0}
D = {"face": "depth", "letter": "D", "net": 96.5, "cut": [98.0, 22.0], "corner": 1.0}
CASES = [
    {"ask": ask([W], {"width": [55.0]}, {"width": [58.5]}), "fsplit": None},
    {"ask": ask([W, D], {"width": [55.0], "depth": [48.25]}, {"width": [58.5], "depth": [58.5]}, 1.5),
     "fsplit": {"depth": {"mode": "max"}, "stands": "up"}},
    {"ask": ask([W], {"width": []}, {"width": [40.0, 80.0]}, 0.75), "fsplit": {"width": {"mode": "at", "at": [30.0]}}},
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(CASES, fh)
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_split_harness.js"), os.path.join(src, "ui", "index.html"), cp],
            check=True, capture_output=True, text=True,
        ).stdout
    got = json.loads(raw)
    doc = [{"case": c, "classic": g} for c, g in zip(CASES, got)]
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1, sort_keys=True, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
