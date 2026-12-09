#!/usr/bin/env python3
"""What the classic page's Nest does to a hand-made layout, on a made-up nest, for the page's tests.

    python3 -I tools/golden/page_hand.py <classic program folder> crates/page/tests/data/hand_words.json

Each case is a nest the engine would answer (two sheets of made-up parts on a 60" coil), the
shop numbers the page reads (`cam`), and one change: an arrow key, ROTATE, MIRROR, ALIGN, SEND
TO, a drag, a refused move, a step of the cut order, the torch ticking, or the machine selects.
The classic page's own members are run on it by `classic_hand_harness.js` (needs `node`). The
test is `crates/page/tests/hand.rs`.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def rect(x, y, w, h):
    return [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]


def ell(x, y, w, h, nw, nh):
    """An L: the box w x h with the top-right corner (nw x nh) cut away."""
    return [[x, y], [x + w - nw, y], [x + w - nw, y + nh], [x + w, y + nh], [x + w, y + h], [x, y + h]]


def place(pid, name, pts, bends=None, holes=None):
    xs = [q[0] for q in pts]
    ys = [q[1] for q in pts]
    return {"pid": pid, "name": name, "item": name.split(" ")[0], "rot": 0, "flip": 0, "pts": pts,
            "bbox": [min(xs), min(ys), max(xs), max(ys)], "bends": bends or [], "holes": holes or []}


SERVER = {
    "gauge": "24", "coil_width": 60.0,
    "sheets": [
        {"index": 0, "separation_x": 50.0, "utilisation": 41.0, "placements": [
            place("p1", "RD-1", rect(0.5, 0.75, 20, 10), [[10.5, 0.75, 10.5, 10.75]]),
            place("p2", "RD-2", rect(21.0, 0.75, 12, 30)),
            place("p3", "SQ-3 L-PIECE 1", ell(33.5, 0.75, 14, 20, 8, 8), [[40.5, 0.75, 40.5, 20.75]],
                  [rect(36.0, 12.0, 2, 2)]),
            place("p4", "RD-4", rect(0.5, 11.0, 8, 6)),
        ]},
        {"index": 1, "separation_x": 30.0, "utilisation": 22.0, "placements": [
            place("p5", "RD-5", rect(0.5, 0.75, 16, 24)),
            place("p6", "RD-6", rect(17.0, 0.75, 10, 10)),
        ]},
    ],
}
CAM = {"sheet_margin": 0.5, "coil_edge_margin": 0.75, "part_gap": 0.25, "separation_gap": 1.0, "max_nest_x": 96.0}


def lay(**moved):
    """Where the engine put every part, with some of them moved: pid=(x, y[, rot[, flip]])."""
    out = {"sep": {}}
    for sh in SERVER["sheets"]:
        for pl in sh["placements"]:
            out[pl["pid"]] = {"sheet": sh["index"], "x": pl["bbox"][0], "y": pl["bbox"][1], "rot": 0, "base": 0, "flip": 0, "fbase": 0}
    for pid, v in moved.items():
        e = out[pid]
        e["x"], e["y"] = v[0], v[1]
        if len(v) > 2:
            e["rot"] = v[2]
        if len(v) > 3:
            e["flip"] = v[3]
        if len(v) > 4:
            e["sheet"] = v[4]
    return out


def case(name, steps, **kw):
    c = {"name": name, "server": SERVER, "cam": CAM, "steps": steps}
    c.update(kw)
    return c


S = 1.0 / 16.0
MACHINES = [
    {"id": "m_plasma", "label": "Plasma table", "verify": False, "lead_in": "arc", "lead_out": "none", "order": "holes_first",
     "kerf": "left", "hole_speed_factor": 0.6, "output": "gcode", "default_stock": "s_coil",
     "stocks": [{"id": "s_coil", "label": "60 in coil"}, {"id": "s_sheet", "label": "48 x 96 sheet"}]},
    {"id": "m_laser", "label": "Fibre laser", "verify": True, "lead_in": "line", "lead_out": "line", "order": "as_nested",
     "kerf": "off", "hole_speed_factor": 1, "output": "dxf", "default_stock": None,
     "stocks": [{"id": "s_pl", "label": "60 x 120 plate"}]},
    {"id": "m_bare", "label": "Bare table", "stocks": []},
]

CASES = [
    # arrow keys
    case("nudge one sixteenth", [{"do": "nudge", "sel": ["p1"], "d": [S, 0]}]),
    case("nudge down an inch", [{"do": "nudge", "sel": ["p2"], "d": [0, 1]}]),
    case("nudge off the left edge", [{"do": "nudge", "sel": ["p4"], "d": [-5, 0]}]),
    case("nudge past the far edge of the coil", [{"do": "nudge", "sel": ["p2"], "d": [0, 100]}]),
    case("nudge up past the hold-off", [{"do": "nudge", "sel": ["p4"], "d": [0, -40]}]),
    case("nudge two together", [{"do": "nudge", "sel": ["p1", "p4"], "d": [1, 1]}]),
    case("nudge from a moved layout", [{"do": "nudge", "sel": ["p1"], "d": [S, S]}], layout=lay(p1=(3.3, 14.1))),
    # turn and mirror
    case("rotate a box", [{"do": "rotate", "sel": ["p1"]}]),
    case("rotate a tall box near the far edge", [{"do": "rotate", "sel": ["p2"]}], layout=lay(p2=(21.0, 28.0))),
    case("rotate an L", [{"do": "rotate", "sel": ["p3"]}]),
    case("rotate two", [{"do": "rotate", "sel": ["p1", "p3"]}]),
    case("mirror an L", [{"do": "mirror", "sel": ["p3"]}]),
    case("mirror two", [{"do": "mirror", "sel": ["p3", "p4"]}]),
    # align
    case("align left", [{"do": "align", "sel": ["p1", "p2", "p3"], "axis": "left"}]),
    case("align top", [{"do": "align", "sel": ["p4", "p2", "p3"], "axis": "top"}]),
    case("align one part does nothing", [{"do": "align", "sel": ["p1"], "axis": "left"}]),
    # send to a sheet
    case("send to the other sheet", [{"do": "send", "sel": ["p1"], "to": 1}]),
    case("send two to the other sheet", [{"do": "send", "sel": ["p1", "p4"], "to": 1}]),
    case("send to a new sheet", [{"do": "send", "sel": ["p5"], "to": 2}]),
    case("send to a sheet it is on", [{"do": "send", "sel": ["p2"], "to": 0}]),
    case("send an L to sheet 2", [{"do": "send", "sel": ["p3"], "to": 1}]),
    # drag
    case("drag one part", [{"do": "drag", "lead": "p4", "sel": ["p4"], "press": [5, 14], "moves": [[9.2, 14.1], [25.37, 20.0], [30.0, 40.5]], "snap": False}]),
    case("drag lining up with another part", [{"do": "drag", "lead": "p4", "sel": ["p4"], "press": [5, 14], "moves": [[17.53, 14.0], [17.6, 7.7], [40.2, 14.1]], "snap": False}]),
    case("drag on the one inch grid", [{"do": "drag", "lead": "p1", "sel": ["p1"], "press": [10, 5], "moves": [[14.4, 7.6], [30.5, 30.5]], "snap": True}]),
    case("drag two together", [{"do": "drag", "lead": "p1", "sel": ["p1", "p4"], "press": [10, 5], "moves": [[14.37, 9.9], [-20.0, 99.0]], "snap": False}]),
    # refused moves
    case("refused: laid over another part", [{"do": "refusal", "msg": "RD-1 overlaps RD-2 on sheet 1.", "before": lay(), "after": lay(p1=(22.0, 10.0))}]),
    case("refused: names the L as the sheet does", [{"do": "refusal", "msg": "RD-4 overlaps SQ-3 L-PIECE 1 on sheet 1.", "before": lay(), "after": lay(p4=(35.0, 5.0))}]),
    case("refused: turned", [{"do": "refusal", "msg": "RD-2 does not fit across the coil.", "before": lay(), "after": lay(p2=(21.0, 20.0, 90))}]),
    case("refused: turned and mirrored L", [{"do": "refusal", "msg": "SQ-3 L-PIECE 1 overlaps RD-2.", "before": lay(), "after": lay(p3=(25.0, 10.0, 180, 1))}]),
    case("refused: sent to a full sheet", [{"do": "refusal", "msg": "RD-2 does not fit on sheet 2.", "before": lay(), "after": lay(p2=(1.0, 1.0, 0, 0, 1))}]),
    case("refused: nothing moved", [{"do": "refusal", "msg": "The nest is refused.", "before": lay(), "after": lay()}]),
    # cut order
    case("cut one earlier", [{"do": "order", "sheet": 0, "idx": 2, "dir": -1}]),
    case("cut one later", [{"do": "order", "sheet": 0, "idx": 0, "dir": 1}]),
    case("cut the first earlier does nothing", [{"do": "order", "sheet": 0, "idx": 0, "dir": -1}]),
    case("cut the last later does nothing", [{"do": "order", "sheet": 1, "idx": 1, "dir": 1}]),
    case("cut one earlier in a kept order", [{"do": "order", "sheet": 0, "idx": 3, "dir": -1}], cutOrder={"0": ["p3", "p1", "p4", "p2", "gone"]}),
    # the torch
    case("torch at ten times", [{"do": "sim", "feed": 120, "speed": 10, "total": 7.5, "ticks": 10}]),
    case("torch at one time", [{"do": "sim", "feed": 60, "speed": 1, "total": 200.0, "ticks": 4}]),
    case("torch at fifty times from part way", [{"do": "sim", "feed": 90, "speed": 50, "total": 100.0, "dist": 60.0, "ticks": 5}]),
    # the selects
    case("machines", [{"do": "machines", "ids": ["", "m_plasma", "m_laser", "m_bare"]}], machines=MACHINES, machineDefault="m_plasma"),
    case("machines with no default", [{"do": "machines", "ids": ["", "m_laser"]}], machines=MACHINES, machineDefault=""),
    case("no machines", [{"do": "machines", "ids": [""]}], machines=[], machineDefault=""),
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(CASES, fh)
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_hand_harness.js"), os.path.join(src, "ui", "index.html"), cp],
            check=True, capture_output=True, text=True,
        ).stdout
    got = json.loads(raw)
    doc = [{"case": c, "classic": g} for c, g in zip(CASES, got)]
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1, sort_keys=True, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
