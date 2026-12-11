#!/usr/bin/env python3
"""What the classic page's COMPUTED card says for made-up items and made-up answers of the engine, for the
page's card tests.

    python3 -I tools/golden/page_computed.py <classic program folder> crates/page/tests/data/computed_rows.json

The rows are the classic's own (`tools/golden/classic_computed_harness.js` runs them under node).
"""
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PICKS = os.path.join(HERE, "..", "..", "crates", "page", "tests", "data", "tile_picks.json")
CAM = {"coil_width": 60, "sheet_margin": 0.5, "coil_edge_margin": 0.75, "part_gap": 0.25, "separation_gap": 0.5}


def blk(name, w, h, fits=True, seams=None, face="", fpc=0):
    d = {"name": "A-01 #1 A-01 " + name, "W": w, "H": h, "fits": fits, "seam_edges": seams or []}
    if face:
        d["face"] = face
    if fpc:
        d["face_pc"] = fpc
    return d


def e(edge, allow, kind="", text="", face="", piece=""):
    return {"edge": edge, "allow": allow, "kind": kind, "text": text, "face": face, "piece": piece}


def case(fit, set_=None, blanks=None, **kw):
    c = {"fit": fit, "set": set_ or {}, "eng": {"blanks": blanks, "faceSplit": kw.pop("split", None), "refused": kw.pop("refused", "")}, "cam": kw.pop("cam", CAM)}
    c.update(kw)
    c["seams"] = SEAMS
    c["supported"] = SUPPORTED
    return c


SEAMS = {"pittsburgh": {"allow_a": 1.25, "allow_b": 0.5}, "grooved": {"allow_a": 0.75, "allow_b": 0.75}}
SRC = open(os.path.join(HERE, "..", "..", "crates", "engine", "src", "pipeline.rs"), encoding="utf-8").read()
SUPPORTED = re.findall(r'"([a-z0-9_]+)"', re.search(r"SUPPORTED_TYPES: &\[&str\] = &\[(.*?)\];", SRC, re.S).group(1))
STR = [e("left", 1.25, "pocket", "PITTS F"), e("right", 0.75, "tab", "PITTS M")]
CASES = [
    # straight duct: two L, one piece, pinwheel, four panels (with and without a split face)
    case("Straight duct", {"connIn": "Slip & Drive", "connOut": "Slip & Drive"}, [blk("L1", 32, 59, seams=STR), blk("L2", 32, 59, seams=STR)]),
    case("Straight duct", {"construction": "One-piece wrap", "connIn": "Slip & Drive", "connOut": "Slip & Drive"}, [blk("WRAP", 66.5, 59, seams=STR)]),
    case("Straight duct", {"connIn": "Slip & Drive", "connOut": "Slip & Drive", "w": "70", "d": "40"}, [blk("L1", 112, 59, False, seams=STR), blk("L2", 112, 59, False, seams=STR)]),
    case("Straight duct", {"connIn": "TDC", "connOut": "TDC"}, [blk("PANEL-W1", 21, 59), blk("PANEL-W2", 21, 59), blk("PANEL-D1", 13, 59), blk("PANEL-D2", 13, 59)]),
    case("Straight duct", {"construction": "4 panels (tab + pocket)", "connIn": "Slip & Drive", "connOut": "Slip & Drive"},
         [blk("W-PANEL 1", 22, 59, seams=[e("left", 1.25, "pocket", "PITTS F"), e("right", 0.75, "tab", "PITTS M")], face="width"),
          blk("W-PANEL 2", 22, 59, seams=[e("left", 1.25, "pocket", "PITTS F"), e("right", 0.75, "tab", "PITTS M")], face="width"),
          blk("D-PANEL 1", 14, 59, seams=[e("left", 1.25, "tab", "PITTS M"), e("right", 0.75, "pocket", "PITTS F")], face="depth"),
          blk("D-PANEL 2", 14, 59, seams=[e("left", 1.25, "tab", "PITTS M"), e("right", 0.75, "pocket", "PITTS F")], face="depth")]),
    case("Straight duct", {"construction": "4 panels (tab + pocket)", "w": "90", "d": "20", "connIn": "Slip & Drive", "connOut": "Slip & Drive",
                           "fsplit": {"width": {"mode": "equal"}}},
         [blk("W-PANEL 1", 46, 59, face="width", fpc=1), blk("W-PANEL 1 B", 46, 59, face="width", fpc=2), blk("W-PANEL 2", 46, 59, face="width"), blk("D-PANEL 1", 22, 59, face="depth"), blk("D-PANEL 2", 22, 59, face="depth")],
         split={"width": {"pieces": 2, "at": [45.0], "stands": "outside", "height": 1.5}}),
    case("Straight duct", {}, None, refused="a joint is too long for the coil"),
    # no engine answer yet: the classic's own estimate of the straight (its blank, its blanks, the faces against the coil)
    case("Straight duct", {"connIn": "Slip & Drive", "connOut": "Slip & Drive"}, None),
    case("Straight duct", {"construction": "One-piece wrap", "connIn": "TDC", "connOut": "TDC", "len": "48"}, None),
    case("Straight duct", {"construction": "Two L pieces", "w": "70", "d": "40", "qty": "3"}, None),
    case("Straight duct", {"construction": "4 panels (tab + pocket)", "connIn": "Slip & Drive", "connOut": "Slip & Drive"}, None),
    case("Sleeve / joint", {"w": "14", "d": "10"}, None),
    case("Straight duct", {"connIn": "Slip & Drive", "connOut": "Slip & Drive"}, [blk("L1", 32, 59, seams=STR), blk("L2", 32, 59, seams=STR)], cam={"sheet_margin": 0.5}),
    case("Straight duct", {"connIn": "Slip & Drive", "connOut": "Slip & Drive", "w": "26", "d": "26"}, [blk("L1", 59.5, 59, seams=STR), blk("L2", 59.5, 59, seams=STR)], folded=True),
    # transitions: four panels, wrap with breaks, panels and cheeks, the offset pinwheel
    case("Transition", {"w2": "12", "d2": "8"}, [blk("PANEL TOP", 20, 59), blk("PANEL BTM", 20, 59), blk("PANEL LFT", 14, 59), blk("PANEL RGT", 14, 59)]),
    case("Transition", {"w2": "12", "d2": "8", "transCon": "Wrap w/ breaks"}, [blk("WRAP-BTM-RGT", 40, 59), blk("WRAP-TOP-LFT", 41, 59)]),
    case("Transition", {"w2": "12", "d2": "8", "transCon": "Wrap w/ breaks"}, [blk("WRAP-BTM-RGT", 40, 59)]),
    case("Offset", {"offx": "6", "transCon": "Panels + cheeks"}, [blk("PANEL-TOP", 22, 62), blk("PANEL-BTM", 22, 62), blk("CHEEK-LFT", 14, 20), blk("CHEEK-RGT", 14, 20)]),
    case("Offset", {"offx": "6", "transCon": "Panels + cheeks"}, [blk("PANEL-TOP", 22, 62)]),
    case("Offset · pinwheel TDC", {"offx": "4"}, [blk("SKEW 1", 20, 59), blk("SKEW 2", 20, 59), blk("BEND 1", 12, 59), blk("BEND 2", 12, 59)]),
    case("Transition", {"w2": "12", "d2": "8"}, None),
    # ogee and boot
    case("Ogee offset", {}, [blk("CHK1", 24, 40), blk("CHK2", 24, 40), blk("WRAP-A", 36, 52), blk("WRAP-B", 36, 52)]),
    case("Ogee offset", {}, [blk("CHK1", 70, 40), blk("WRAP-A", 36, 52)]),
    case("Ogee offset", {}, None),
    case("Boot / U-body", {}, [blk("U-PIECE", 38, 14), blk("SCOOP", 22, 13)]),
    case("Boot / U-body", {"str": "3"}, [blk("STRIP", 38, 14), blk("PLATE", 22, 13)]),
    case("Boot / U-body", {}, None),
    case("Boot / U-body", {}, [blk("U-PIECE", 66, 14), blk("SCOOP", 22, 13)]),
    # tiles listed by the engine's own pieces
    case("Round reducer", {}, [blk("PC 1", 40, 12), blk("PC 2", 40, 12)]),
    case("Round reducer", {}, [blk("END GORE 1", 20, 9), blk("MID GORE 2", 24, 9), blk("MID GORE 3", 24, 9), blk("END GORE 4", 20, 9)]),
    case("Rect cross", {}, [blk("MAIN", 68, 59), blk("BRANCH 1", 30, 12), blk("BRANCH 2", 30, 12)]),
    case("Round reducer", {}, None),
    case("Round reducer", {}, None, refused="no such thing"),
    # elbows, taps and the like: the engine's pieces, the square elbows' own numbers
    case("Radius elbow", {}, [blk("CHK1", 24, 30), blk("CHK2", 24, 30), blk("HEEL", 34, 32), blk("THRT", 28, 30)]),
    case("Square throat elbow", {}, [blk("CHK1", 24, 30), blk("CHK2", 24, 30), blk("HEEL", 34, 32), blk("THRT", 28, 30)]),
    case("Square throat elbow", {"heelR": "20", "armA": "22"}, [blk("CHK1", 24, 30), blk("CHK2", 24, 30), blk("HEEL", 34, 32), blk("THRT", 28, 30)]),
    case("Square throat elbow", {"heelR": "24", "armA": "24"}, [blk("CHK1", 24, 30), blk("CHK2", 24, 30), blk("HEEL", 34, 32)]),
    case("Square throat elbow", {"heelR": "20", "armB": "22"}, None),
    case("Round reducer", {"len": "0"}, None, postable=False),
    case("Sq throat & heel elbow", {}, [blk("CHK1", 24, 30), blk("CHK2", 24, 30), blk("HEEL", 34, 32), blk("THRT", 28, 30)]),
    case("Sq throat & heel elbow", {"ang": "45", "bc": "5", "cd": "7"}, [blk("CHK1", 24, 30), blk("HEEL", 34, 32), blk("THRT", 28, 30)]),
    case("Gored elbow 90°", {}, [blk("END GORE 1", 40, 10), blk("MID GORE 2", 40, 10), blk("END GORE 3", 40, 10)]),
    case("Dovetail tap", {}, [blk("TAP", 30, 12)]),
    # the job's machine: a sheet of its own width and hold-offs, as the engine reports them
    case("Straight duct", {"connIn": "Slip & Drive", "connOut": "Slip & Drive"}, [blk("L1", 32, 59, seams=STR), blk("L2", 32, 59, seams=STR)],
         machines=[{"id": "m1", "label": "Laser", "default_stock": "s1", "stocks": [{"id": "s1", "mode": "sheet", "width": 48, "length": 96}]}], machine="m1",
         server={"coil_width": 48, "machine": {"stock_nums": {"mode": "sheet", "width": 48, "length": 96, "margin": 0.6, "edge_margin": 1.0, "part_gap": 0.3}}}),
    case("Straight duct", {"connIn": "Slip & Drive", "connOut": "Slip & Drive"}, [blk("L1", 46.5, 59, seams=STR), blk("L2", 46.5, 59, seams=STR)],
         machines=[{"id": "m1", "label": "Laser", "default_stock": "s1", "stocks": [{"id": "s1", "mode": "coil", "width": 48}]}], machine="m1",
         server={"coil_width": 48, "machine": {"stock_nums": {"mode": "coil", "width": 48, "margin": 0.6, "edge_margin": 0.5}}}),
    case("Straight duct", {"connIn": "Slip & Drive", "connOut": "Slip & Drive"}, [blk("L1", 32, 59, seams=STR), blk("L2", 32, 59, seams=STR)],
         machines=[{"id": "m1", "label": "Line", "default_stock": "s1", "stocks": [{"id": "s1", "mode": "coil_sheet", "width": 52}]}], machine="m1",
         server={"coil_width": 52, "machine": {"stock_nums": {"mode": "coil_sheet", "width": 52, "margin": 0.5}}}),
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False, encoding="utf-8") as fh:
        json.dump(CASES, fh)
        path = fh.name
    try:
        r = subprocess.run(["node", os.path.join(HERE, "classic_computed_harness.js"), os.path.join(src, "ui", "index.html"), PICKS, path], capture_output=True, text=True)
    finally:
        os.unlink(path)
    if r.returncode:
        sys.stderr.write(r.stderr[:2000])
        sys.exit(1)
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump({"cases": CASES, "classic": json.loads(r.stdout)}, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


import tempfile  # noqa: E402

main()
