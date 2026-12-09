#!/usr/bin/env python3
"""What the classic page's LABEL DESIGNER does to a template, for the page's tests.

    python3 -I tools/golden/page_design.py <classic program folder> crates/page/tests/data/design_words.json

Each case is a made-up template and a run of steps (a field added or removed, a drag, an arrow
key, a stock number). The classic page's own members (`ui/paper.js`) are run on it by
`classic_design_harness.js` (needs `node`). The test is `crates/page/tests/design.rs`.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
TPLS = {
    "series_default": {"width": 4.0, "height": 10.0 / 3.0, "rows": 3, "columns": 2, "left": 0.25, "top": 0.5, "col_gap": 0.0,
                       "row_gap": 0.0, "page_width": 8.5, "page_height": 11.0, "roll": False, "border": True,
                       "landscape": False, "job_color": "band", "band_height": 0.18, "dpi": 203},
    "presets": {
        "sheet5163": {"name": "5163 sheet", "width": 4.0, "height": 2.0, "rows": 5, "columns": 2, "left": 0.15625, "top": 0.5, "col_gap": 0.1875, "row_gap": 0.0},
        "roll4x6": {"name": "Roll 4 x 6 (thermal)", "width": 4.0, "height": 6.0, "rows": 1, "columns": 1, "roll": True},
    },
}
TPL = {"id": "t1", "name": "T", "series": {"width": 4.0, "height": 2.0}, "fields": [
    {"kind": "field", "key": "num", "x": 0.5, "y": 0.5, "w": 1.0, "h": 0.4, "size": 12, "align": "l"},
    {"kind": "line", "x": 0.1, "y": 1.0, "w": 2.0, "h": 0.0},
    {"kind": "box", "x": 3.0, "y": 1.5, "w": 0.9, "h": 0.4}]}
CASES = [
    {"tpl": None, "tpls": TPLS, "steps": [{"op": "preset", "preset": "sheet5163"}, {"op": "preset", "preset": "roll4x6"}]},
    {"tpl": TPL, "tpls": TPLS, "sel": -1, "steps": [
        {"op": "add", "kind": "field", "key": "fitting"}, {"op": "add", "kind": "text"}, {"op": "add", "kind": "qr"},
        {"op": "add", "kind": "code39"}, {"op": "add", "kind": "box"}, {"op": "add", "kind": "field"},
        {"op": "del"}, {"op": "del"}]},
    {"tpl": TPL, "tpls": TPLS, "sel": 0, "steps": [
        {"op": "key", "i": 0, "key": "ArrowRight"}, {"op": "key", "i": 0, "key": "ArrowDown", "shift": True},
        {"op": "key", "i": 0, "key": "ArrowLeft", "alt": True}, {"op": "key", "i": 0, "key": "ArrowUp"},
        {"op": "key", "i": 0, "key": "ArrowLeft", "shift": True}, {"op": "key", "i": 0, "key": "ArrowLeft", "shift": True},
        {"op": "key", "i": 0, "key": "ArrowUp", "shift": True}, {"op": "key", "i": 0, "key": "Delete"}]},
    {"tpl": TPL, "tpls": TPLS, "sel": 0, "steps": [
        {"op": "drag", "i": 0, "mode": "move", "dx": 1.03, "dy": 0.51}, {"op": "drag", "i": 0, "mode": "move", "dx": 9.0, "dy": 9.0},
        {"op": "drag", "i": 0, "mode": "size", "dx": 0.3, "dy": 0.2}, {"op": "drag", "i": 0, "mode": "size", "dx": -9.0, "dy": -9.0},
        {"op": "drag", "i": 1, "mode": "size", "dx": 0.0, "dy": -0.51}, {"op": "drag", "i": 0, "mode": "move", "dx": -9.0, "dy": -9.0}]},
    {"tpl": TPL, "tpls": TPLS, "sel": 0, "steps": [
        {"op": "series", "k": "width", "v": 3.5}, {"op": "series", "k": "roll", "v": True}, {"op": "field", "i": 0, "k": "bold", "v": True},
        {"op": "field", "i": 9, "k": "bold", "v": True}]},
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(CASES, fh)
        raw = subprocess.run(["node", os.path.join(HERE, "classic_design_harness.js"), os.path.join(src, "ui", "paper.js"), cp],
                             check=True, capture_output=True, text=True).stdout
    doc = [{"case": c, "classic": g} for c, g in zip(CASES, json.loads(raw))]
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1, sort_keys=True, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
