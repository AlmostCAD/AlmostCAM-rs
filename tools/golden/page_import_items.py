#!/usr/bin/env python3
"""What the classic page's `fromApiItem` makes of engine items, for the page's import test.

    python3 -I tools/golden/page_import_items.py <classic program folder> crates/page/tests/data/import_items.json

Runs the classic page's own `JF.fromApiItem` and `JF.mapEngineJob` (its `ui/jobfiles.js`, on the
component class read from `ui/index.html`) in node (`classic_import_harness.js`) on made-up
engine items: the item every tile posts when picked fresh, the same tiles with rows typed
(`page_tile_fits.py`'s cases) and some items written by hand (unknown types, keys no tile has,
shop-added connectors, a split face, a custom part), then two made-up jobs. The test is
`crates/page/tests/import.rs`.
"""
import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
PICKS = os.path.join(HERE, "..", "..", "crates", "page", "tests", "data", "tile_picks.json")
PIPELINE = os.path.join(HERE, "..", "..", "crates", "engine", "src", "pipeline.rs")

spec = importlib.util.spec_from_file_location("tile_fits", os.path.join(HERE, "page_tile_fits.py"))
fits = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fits)

# the shop's own words, as the standards file lists them (the page keeps them in `_stdData`)
STD = {
    "ends": {"my_end": {"label": "Shop slip"}, "gone_end": {"label": "Hidden one", "hidden": True}, "bare_end": {}},
    "seams": {"my_seam": {"label": "Shop lock"}},
}


def supported():
    text = open(PIPELINE, encoding="utf-8").read()
    body = re.search(r"SUPPORTED_TYPES: &\[&str\] = &\[(.*?)\];", text, re.S).group(1)
    return re.findall(r'"([^"]+)"', body)


def base(**kw):
    e = {"type": "straight_rect", "name": "X-1", "width": 30, "depth": 14, "length": 48, "qty": 2, "gauge": "24",
         "seam": "pittsburgh", "end_a": "tdc", "end_b": "tdc", "construction": "two_L", "drive_on": "auto",
         "material": "galvanized", "pressure": "2\" wg", "piece": "104", "location": "L2 / SA-1", "liner": "No Liner",
         "special": ""}
    e.update(kw)
    return e


HAND = [
    ("plain", base()),
    ("no type", {"name": "x", "width": 12}),
    ("not an item list", [1, 2]),
    ("not an item string", "abc"),
    ("not an item null", None),
    ("unknown type", base(type="warp_core")),
    ("est only type", base(type="hood_est")),
    ("zero size", base(width=0)),
    ("auto fields", base(gauge="auto", construction="auto", spec="auto", seam="auto", end_a="auto", end_b="auto")),
    ("spec", base(spec="Shop spec", pressure="4\" wg")),
    ("shop connectors", base(end_a="my_end", end_b="gone_end", seam="my_seam")),
    ("unknown connectors", base(end_a="bare_end", end_b="nope", seam="nope")),
    ("scope tags", base(system="SA", phase="2", tag="AHU-1", drawing="M-2", floor="3", change_order="CO-4", user1="u", user2="v")),
    ("flanges", base(end_a="flange_out", end_b="flange_in", end_a_flange=1.5, end_b_flange=2)),
    ("flange single", base(end_a="flange_out", end_flange=1.25)),
    ("extra params", base(type="radius_elbow", fit_params={"dia": 12, "dia2": 8, "throat": 6, "angle": 45, "gores": 5, "custom_key": 3, "nest": {"a": 1, "b": [1, 2]}})),
    ("pinned diameter alias", base(type="round_cap", diameter=14)),
    ("wrap lips", base(type="transition_rect", width2=20, depth2=10, piece_construction="wrap_breaks",
                       wrap_lip_lead={"depth": 1.5, "direction": "down"}, wrap_lip_trail={"depth": 0.75, "direction": "up"})),
    ("split face", base(face_split={"width": {"mode": "at", "at": [10, 20]}, "depth": {"mode": "centered"}, "stands": True}, construction="four_panel")),
    ("split face in params", base(fit_params={"face_split": {"width": {"mode": "full"}}}, construction="four_panel")),
    ("oval elbow radius", base(type="oval_elbow", width=24, depth=10, fit_params={"radius": 20, "angle": 90, "gores": 3})),
    ("custom part", base(type="dxf_part", width=0, depth=0, length=0, outline=[["L", 0, 0, 10, 0], ["L", 10, 0, 10, 4], ["L", 10, 4, 0, 4], ["L", 0, 4, 0, 0]],
                         holes=[[["C", 5, 2, 0.5]]], mirror=True, part_name="Plate A")),
    ("custom part arc", base(type="dxf_part", width=0, depth=0, length=0, outline=[["L", 0, 0, 8, 0], ["A", 8, 4, 4, -90, 90], ["L", 8, 8, 0, 8], ["L", 0, 8, 0, 0]], holes=[])),
    ("custom part empty", base(type="dxf_part", outline=[])),
    ("eccentric round", base(type="ecc_square_to_round", width=24, depth=18, length=14, diameter=12,
                             fit_params={"dia": 12, "offset_x": 3, "offset_y": -2})),
    ("boot", base(type="boot_rect", width=6, depth=13, width2=6, depth2=8, length=12, fit_params={"straight": 4})),
    ("square elbow arms", base(type="radius_elbow", fit_params={"throat": 0, "angle": 90, "throat_leg": 6, "heel_radius": 8, "dia": 12, "dia2": 8, "gores": 5})),
    ("panel breaks", base(type="panel", width=48, depth=0, length=60, fit_params={"breaks": [12, 24.5]})),
    ("nulls", base(qty=None, location=None, special=None, system=None)),
    ("numbers as text", base(width="30", depth="14", length="48", qty="3")),
    ("shoe tap style", base(type="shoe_tap", fit_params={"style": "tilted", "dia": 8, "dia2": 0, "angle": 45})),
    ("coil route", base(route="coil_line")),
]

JOBS = [
    ("two straights and a cap", {"job": "5001", "proj": "Made-up Depot", "job_defaults": {"spec": "Shop spec"}, "items": [
        base(name="S-1"), base(name="S-1", width=20), base(name="C-1", type="round_cap", width=0, depth=0, length=0, diameter=10),
        base(name="W-1", type="warp_core"), {"name": "A-7", "type": "straight_rect", "width": 12, "depth": 12, "length": 24},
        base(type="radius_elbow", name="", fit_params={"dia": 12, "dia2": 8, "throat": 6, "angle": 45, "gores": 5})]}),
    ("auto spec and no items", {"job": "5002", "job_defaults": {"spec": "auto"}, "items": []}),
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    picks = json.load(open(PICKS, encoding="utf-8"))
    items = [{"id": "fresh: " + n, "fit": n, "set": {}} for n in sorted(picks)]
    items += [{"id": "typed: %s %s" % (f, json.dumps(s, sort_keys=True)), "fit": f, "set": s} for f, s in fits.CASES]
    items += [{"id": "hand: " + n, "engine": e} for n, e in HAND]
    cases = {"supported": supported(), "std": STD, "items": items,
             "jobs": [{"id": n, "engine": e} for n, e in JOBS]}
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(cases, fh)
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_import_harness.js"), os.path.join(src, "ui", "index.html"),
             os.path.join(src, "ui", "jobfiles.js"), PICKS, cp],
            check=True, capture_output=True, text=True).stdout
    res = json.loads(raw)
    res["std"] = STD
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(res, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
