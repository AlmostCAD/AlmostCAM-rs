#!/usr/bin/env python3
"""What the classic page's CUT BY HAND does with cut lines, for the page's tests.

    python3 -I tools/golden/page_seg.py <classic program folder> crates/page/tests/data/seg_words.json

Each case is a window on one made-up oversize piece and a run of steps (a cut added, dropped or
typed, then SAVE CUTS or CLEAR CUTS). The classic page's own members are run on it by
`classic_seg_harness.js` (needs `node`). The test is `crates/page/tests/segcut.rs`.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
BASE = [{"role": "Body", "W": 100.0, "H": 40.0, "pts": [], "holes": []}]
CASES = [
    {"base": BASE, "cuts": {}, "items": [{"id": "A-01"}],
     "steps": [{"op": "add", "role": "Body", "axis": "x"}, {"op": "add", "role": "Body", "axis": "x"},
               {"op": "add", "role": "Body", "axis": "y"}, {"op": "add", "role": "Nope", "axis": "x"}]},
    {"base": BASE, "cuts": {"Body": [{"axis": "x", "at": 50}, {"axis": "y", "at": 20}]}, "items": [{"id": "A-01"}],
     "steps": [{"op": "move", "role": "Body", "i": 0, "v": "31 1/2"}, {"op": "move", "role": "Body", "i": 0, "v": "0"},
               {"op": "move", "role": "Body", "i": 1, "v": "abc"}, {"op": "move", "role": "Body", "i": 1, "v": "20.03"},
               {"op": "drop", "role": "Body", "i": 0}, {"op": "drop", "role": "Body", "i": 0}]},
    {"base": BASE, "cuts": {}, "items": [{"id": "A-01"}],
     "steps": [{"op": "add", "role": "Body", "axis": "x"}, {"op": "save"}]},
    {"base": BASE, "cuts": {"Body": [{"axis": "x", "at": 50}]}, "items": [{"id": "A-01", "segCuts": {"Body": [{"axis": "x", "at": 50}]}}],
     "steps": [{"op": "clear"}]},
    {"base": BASE, "cuts": {}, "items": [{"id": "A-01"}], "steps": [{"op": "save"}]},
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(CASES, fh)
        raw = subprocess.run(["node", os.path.join(HERE, "classic_seg_harness.js"), os.path.join(src, "ui", "index.html"), cp],
                             check=True, capture_output=True, text=True).stdout
    doc = [{"case": c, "classic": g} for c, g in zip(CASES, json.loads(raw))]
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1, sort_keys=True, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
