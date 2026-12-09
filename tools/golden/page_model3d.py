#!/usr/bin/env python3
"""What the classic page's own 3D models draw, for the page's model tests.

    python3 -I tools/golden/page_model3d.py <classic program folder> <group> crates/page/tests/data/model3d_<group>.json

The classic `build3D` (with the builder it picks) is run under `node` by `classic_model3d_harness.js` on
made-up items (a fitting's fresh pick with some rows typed), from several views, with and without DIMS, and
with made-up answers of the engine (the seam words of each side, the joints, the face split, the boot's mesh).
Groups: frame, polyelbow, elbow, s2r, ogee, boot, box.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
PICKS = os.path.join(HERE, "..", "..", "crates", "page", "tests", "data", "tile_picks.json")

VIEWS = [
    {"turn": 35, "tilt": 22, "zoom": 1},
    {"turn": 0, "tilt": 4, "zoom": 1},
    {"turn": 180, "tilt": 4, "zoom": 1},
    {"turn": -90, "tilt": 4, "zoom": 1},
    {"turn": 90, "tilt": 4, "zoom": 1},
    {"turn": 35, "tilt": 78, "zoom": 1},
    {"turn": 35, "tilt": -78, "zoom": 1},
    {"turn": 50, "tilt": 30, "zoom": 1.4},
]

# what the engine answers for a pocket / tab seam: the words on each side of the corner
SEAMS_FACES = [
    {"edge": "left", "allow": 1.25, "kind": "pocket", "text": "PITTS F", "face": "width", "piece": "L1"},
    {"edge": "right", "allow": 0.75, "kind": "tab", "text": "PITTS M", "face": "depth", "piece": "L2"},
]
SEAMS_PIECES = [
    {"edge": "left", "allow": 1.25, "kind": "tab", "text": "BIG PITTS M", "face": "", "piece": "CHK1"},
    {"edge": "left", "allow": 1.25, "kind": "tab", "text": "BIG PITTS M", "face": "", "piece": "CHK2"},
    {"edge": "right", "allow": 0.75, "kind": "pocket", "text": "BIG PITTS F", "face": "", "piece": "HEEL"},
    {"edge": "right", "allow": 0.75, "kind": "pocket", "text": "BIG PITTS F", "face": "", "piece": "THRT"},
]
SEAMS_BOOT = [
    {"edge": "left", "allow": 1.25, "kind": "pocket", "text": "BIG PITTS F", "face": "", "piece": "PLATE"},
    {"edge": "right", "allow": 0.75, "kind": "tab", "text": "BIG PITTS M", "face": "", "piece": "U-PIECE"},
]


def run(src, cases):
    with open(PICKS, encoding="utf-8") as fh:
        picks = json.load(fh)
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False, encoding="utf-8") as tf:
        json.dump(cases, tf)
        path = tf.name
    try:
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_model3d_harness.js"), os.path.join(src, "ui", "index.html"), PICKS, path],
            check=True, capture_output=True, text=True,
        ).stdout
    finally:
        os.unlink(path)
    out = []
    for c, r in zip(cases, json.loads(raw)):
        item = dict(picks[c["fit"]]["item"])
        item.update(c.get("set", {}))
        out.append({**c, "item": item, "builder": r["builder"], "classic": r["scene"]})
    return out


def cases_for(group):
    def mk(fit, sets, engs=(None,), views=VIEWS, dims=(True, False)):
        out = []
        for st in sets:
            for eng in engs:
                for vi, v in enumerate(views):
                    for dm in dims:
                        # the dimension-less run only from the first two views: it draws the same faces
                        if not dm and vi > 1:
                            continue
                        out.append({"fit": fit, "set": st, "view": v, "dims": dm, **({"eng": eng} if eng else {})})
        return out

    if group == "frame":
        return mk("Screen frame", [{}, {"w": "20", "d": "12"}, {"w": "12", "d": "30", "band": "3"}, {"w": "", "d": "", "band": ""}, {"w": "48", "d": "6", "band": "1-1/2"}])
    flangey = {"connIn": "Flange out", "flangeA": "1-1/2", "connOut": "TDC"}
    pocketey = {"connIn": "Pocket Lock", "connOut": "2\" Pocket", "driveOn": "Width sides"}
    auto = {"connIn": "Auto (spec)", "connOut": "Auto (spec)"}
    eng_pieces = {"seamEdges": SEAMS_PIECES, "joints": [{"kinds": ["pocket", "tab"]}] * 4, "auto": {"A": "Pocket Lock", "B": "Bar Slip"}}
    if group == "polyelbow":
        out = []
        for fit, sets in [
            ("Square throat elbow", [{}, {"heelR": "10", "armA": "14"}, {"w": "14", "d": "10", "heelR": "12", "armA": "20"}]),
            ("Sq throat & heel elbow", [{}, {"bc": "8", "cd": "5", "w2": "14", "ang": "45"}, {"ang": "60", "w2": "20"}, {"bc": "", "cd": "", "ang": ""}]),
        ]:
            out += mk(fit, sets + [dict(sets[0], **flangey), dict(sets[0], **pocketey), dict(sets[0], **auto)], engs=(None, eng_pieces))
        return out
    if group == "elbow":
        out = []
        for fit, sets in [
            ("Radius elbow", [{}, {"w": "20", "d": "12", "throat": "6"}, {"throat": "0"}, {"angle": "45", "throat": ""}, {"angle": "180", "w": "10"}, {"angle": "0.2"}]),
            ("Drop cheek elbow", [{}, {"w": "10", "w2": "14", "angle": "60"}]),
            ("Hard 90\u00b0 vaned", [{}]),
        ]:
            out += mk(fit, sets + [dict(sets[0], **flangey), dict(sets[0], **pocketey), dict(sets[0], **auto)], engs=(None, eng_pieces))
        return out
    if group == "s2r":
        out = []
        for fit, sets in [
            ("Sq-to-round", [{}, {"w": "20", "d": "12", "dia": "8", "len": "6"}, {"dia": "", "len": ""}]),
            ("Ecc sq-to-round", [{}, {"offx": "3", "offy": "-2"}, {"w": "24", "dia": "10", "offx": "4"}]),
            ("Flat-back sq-to-round", [{}]),
        ]:
            out += mk(fit, sets + [dict(sets[0], seamOn="width"), dict(sets[0], seamOn="shortest"), dict(sets[0], seamOn="longest")], views=VIEWS[:8])
        return out
    if group == "ogee":
        return mk("Ogee offset", [{}, {"w": "20", "d": "12", "len": "36", "offy": "10"}, {"offy": "-8"}, {"offy": ""}, {"len": "6", "offy": "30"}])
    if group == "boot":
        def parse(v, d):
            try:
                return float(v)
            except (TypeError, ValueError):
                return d

        def mesh_of(it, normals):
            # a made-up engine mesh of the boot: the base rectangle at z = 0, the collar at z = L
            w, d, ln = parse(it.get("w"), 8.0), parse(it.get("d"), 8.0), parse(it.get("len"), 6.0)
            w2, d2 = parse(it.get("w2"), w), parse(it.get("d2"), d)
            oy = (d2 - d) / 2
            va = [[-w / 2, -d / 2, 0], [w / 2, -d / 2, 0], [w / 2, d / 2, 0], [-w / 2, d / 2, 0]]
            vb = [[-w2 / 2, oy - d2 / 2, ln], [w2 / 2, oy - d2 / 2, ln], [w2 / 2, oy + d2 / 2, ln], [-w2 / 2, oy + d2 / 2, ln]]
            faces = []
            for i in range(4):
                j = (i + 1) % 4
                faces += [[i, j, 4 + j], [i, 4 + j, 4 + i]]
            out = {"vertices": va + vb, "faces": faces, "kind": "true", "warnings": ["first article"]}
            if normals:
                out["normals"] = [[0, -1, 0], [0, -1, 0], [1, 0, 0], [1, 0, 0], [0, 1, 0], [0, 1, 0], [-1, 0, 0], [-1, 0, 0]]
            return out

        out = []
        sets = [{}, {"w": "12", "d": "8", "len": "10", "w2": "8", "d2": "6"}, {"str": "0"}, {"str": "3"}, {"w2": "", "d2": ""}, {"len": "4", "str": "9"},
                {"connIn": "Flange out", "flangeA": "1"}, {"connIn": "TDC", "connOut": "2\" Pocket"}, {"connIn": "Auto (spec)", "driveOn": "Width sides"}]
        eng_boot = {"seamEdges": SEAMS_BOOT, "joints": [], "auto": {"A": "Bar Slip"}}
        eng_u = {"seamEdges": [], "joints": [], "auto": {}}
        out += mk("Boot / U-body", sets, engs=(None, eng_boot, eng_u))
        # with the engine's mesh: without its normals, then with them
        from_picks = json.load(open(PICKS, encoding="utf-8"))["Boot / U-body"]["item"]
        for st in (sets[0], sets[1], sets[3]):
            it = dict(from_picks, **st)
            for nm in (False, True):
                out += mk("Boot / U-body", [st], engs=(dict(eng_boot, mesh=mesh_of(it, nm)),), views=VIEWS[:3] + VIEWS[5:])
        return out
    if group == "box":
        vs = [VIEWS[0], VIEWS[1], VIEWS[5], VIEWS[6], VIEWS[7]]
        eng_faces = {"seamEdges": SEAMS_FACES, "joints": [{"kinds": ["pocket", "tab"]}] * 2, "auto": {"A": "Pocket Lock", "B": "Bar Slip"}}
        eng_split = {"seamEdges": SEAMS_FACES + [{"edge": "left", "allow": 1, "kind": "standing", "text": "STANDING", "face": "width", "piece": "P1"}],
                     "joints": [{"kinds": ["pocket", "tab"]}] * 4, "faceSplit": {"width": {"at": [20.0, 5.5]}, "depth": {"at": [8.0]}}, "auto": {}}
        eng_empty = {"seamEdges": [], "joints": [], "auto": {}}
        out = []
        conns = [{}, {"connIn": "2\" Pocket", "connOut": "Hammer Lock"}, {"connIn": "Flange out", "connOut": "Flange in", "flangeA": "1-1/2", "flangeB": "3/4"},
                 {"connIn": "TDC", "connOut": "Ductmate"}, {"connIn": "Auto (spec)", "connOut": "Bar Slip", "driveOn": "Depth sides"}]
        straight = [{}, {"construction": "One-piece wrap"}, {"construction": "4 panels (tab + pocket)", "w": "30", "d": "14", "len": "60"},
                    {"construction": "Pinwheel (4 broke panels)"}, {"connIn": "TDF", "connOut": "TDC"}, {"w": "", "d": "", "len": ""},
                    {"w": "12", "d": "20", "connIn": "Slip & Drive", "driveOn": "Width sides"}, {"connIn": "Clinch Lock", "connOut": "3/4\" Edge"}]
        out += mk("Straight duct", straight + [dict(c) for c in conns[1:]], engs=(None, eng_faces, eng_split), views=vs)
        out += mk("Straight duct", [{"construction": "4 panels (tab + pocket)"}], engs=(eng_empty,), views=vs)
        trans = [{}, {"w2": "12", "d2": "8", "len": "30"}, {"offx": "4", "offy": "2"}, {"w2": "30", "d2": "20", "offx": "-3"}, {"w2": "", "d2": "", "len": ""}]
        out += mk("Transition", trans + [dict(trans[1], **conns[1]), dict(trans[1], **conns[2])], engs=(None, eng_faces, eng_split, eng_empty), views=vs)
        for fit, sets in [
            ("Round duct", [{}, {"dia": "20", "len": "30"}]),
            ("Round end cap", [{}, {"dia": "9"}]),
            ("Bellmouth", [{}, {"dia": "6", "dia2": "14", "len": "4"}, {"dia": "10", "dia2": "10"}]),
            ("Rain cap", [{}]),
            ("Flat panel", [{}, {"w": "30", "len": "20", "breaks": "10, 20"}, {"breaks": "0, 12, 99"}]),
            ("End cap", [{}]), ("Access panel", [{}]), ("Blank-off plate", [{}]), ("Access door", [{}]),
            ("Saddle tap", [{}, {"dia": "6", "dia2": "20", "len": "8"}]),
            ("Gored elbow 90\u00b0", [{}]),
            ("Pants / breeches", [{}, {"w2": "8", "len": "24"}]),
            ("Tap", [{}, {"w": "14", "d": "8", "len": "3"}]),
            ("Round damper", [{}]),
            ("Sleeve / joint", [{}]),
            ("Plenum section", [{"w": "48", "d": "36", "len": "60"}]),
            ("Transition + offset", [{}, {"offy": "6"}]),
            ("Box on round", [{}]),
        ]:
            out += mk(fit, sets, views=vs, dims=(True,) if len(sets) > 1 else (True, False))
        # a box-drawn tile the engine models truly is drawn from the engine's mesh, a proxy is not
        out += mk("Gored elbow 90\u00b0", [{}], engs=({"meshKind": "true"}, {"meshKind": "proxy"}), views=vs[:1])
        return out
    raise SystemExit("unknown group " + group)


def main():
    src, group, out = sys.argv[1], sys.argv[2], sys.argv[3]
    cases = run(src, cases_for(group))
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump({"group": group, "cases": cases}, fh, indent=None, separators=(",", ":"), ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
