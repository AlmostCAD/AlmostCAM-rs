#!/usr/bin/env python3
"""What the classic page's Shop Standards tab says on made-up standards, for the page's test.

    python3 -I tools/golden/page_standards.py <classic program folder> crates/page/tests/data/standards_words.json

Each case is a made-up standards file (every number invented for the test: none is a shop's or
a published one), some typed values and the steps a person takes. The classic page's own
`loadStandards`, `stdRowError`, `saveStandards`, `cancelStandards` and `undoStandardsSave` are
run on it by `classic_standards_harness.js` (needs `node`). The test is
`crates/page/tests/standards.rs`.
"""
import copy
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def full():
    return {
        "company": {"name": "Test Shop", "machine": "", "address": "", "city_state_zip": "", "phone": "", "email": "", "website": ""},
        "seams": {
            "pittsburgh": {"label": "Pitt", "allow_a": 0.875, "allow_b": 0.3125, "verify": True},
            "button_punch": {"label": "Snap", "allow_a": 0.9375, "allow_b": 0.75, "measured": True},
            "lg_pittsburgh": {"label": "LG", "allow_a": 1.125, "allow_b": 0.4375, "verify": True},
        },
        "ends": {
            "s_and_drive": {"label": "S&D", "allow": 0.625, "notch_splay_deg": 12, "verify": True},
            "tdc": {"label": "TDC", "allow": 1.5, "seam_setback": 0.25, "notch_chamfer_45": 0.125, "verify": True},
            "tdf": {"label": "TDF", "allow": 1.1, "seam_setback": 0.25, "notch_chamfer_45": 0.125, "verify": True},
            "pocket_2": {"label": "P2", "allow": 2.0, "measured": True},
            "edge_3_4": {"label": "E34", "allow": 0.75, "verify": True},
            "pocket_lock": {"label": "PL", "allow": 1.0, "verify": True},
            "bar_slip": {"label": "BS", "allow": 0.5, "verify": True},
            "hammer_lock": {"label": "HL", "allow": 0.875, "verify": True},
            "clinch_lock": {"label": "CL", "allow": 0.4375, "verify": True},
            "hem_half": {"label": "HH", "allow": 0.5, "verify": False},
        },
        "cam": {
            "coil_width": 48, "max_nest_x": 120, "sheet_margin": 0.1875, "coil_edge_margin": 0, "part_gap": 0.25,
            "allow_rotation": 1, "nest_true_shape": 0, "nest_angle_step_deg": 0, "kerf": 0.0625, "taper_deg": 9,
            "witness_nick_depth": 0.05, "feeds_by_gauge": {"26": 280, "24": 240, "20": 160, "_verify": True},
        },
        "segmenting": {"seams": {"seg_a": {"label": "SEG A", "male": 0.5, "female": 0.5625, "notch": 0.4}}, "max_cuts": 6},
        "accessories": {"kinds": {"angle": {"label": "Angle", "stock_lengths": [120, 240], "kerf": 0.1, "add": 2}}},
        "estimating": {
            "material_per_lb": {"galvanized": 0.8, "stainless": 2.2, "black_iron": 0.7, "aluminum": 1.9},
            "labor_rate_per_hour": 55, "labor_min_per_piece": 1.5, "labor_min_per_sf": 0.2, "accessory_per_conn_end": 0.5,
            "verify": True,
        },
        "materials": {
            "stainless": {"label": "Stainless", "gauges": {"24": {"feed": 120}, "22": {"feed": 100, "lb_sqft": 1.0}, "20": {"lb_sqft": 2.0}}},
            "aluminum": {"label": "Aluminum", "gauges": {"22": {"feed": 300}}},
        },
        "ui": {"presets": []},
    }


def bare():
    return {"cam": {"coil_width": 48, "feeds_by_gauge": {"24": 240}}, "seams": {}, "ends": {}}


CASES = [
    {"name": "untouched", "data": full(), "typed": [], "steps": []},
    {
        "name": "typed in the ways a shop writes",
        "data": full(),
        "typed": [
            ["Pittsburgh pocket", "5/16"], ["Pittsburgh tab", "1 1/4"], ["Snaplock female", "1-1/4"], ["Snaplock male", ".5"],
            ["Slip & Drive edge", "0.3125 in"], ["Galvanized", "$1.25"], ["Coil width", "60\""], ["Company name", " Acme Duct "],
            ["Flange seam setback — TDC & TDF (Pittsburgh)", "3/16"],
            ["26 ga", "300 ipm"], ["Seam relief taper", "12 deg"],
        ],
        "steps": ["save", "undo"],
    },
    {
        "name": "every kind of refusal",
        "data": full(),
        "typed": [
            ["Pittsburgh pocket", ""], ["Pittsburgh tab", "abc"], ["Snaplock female", "-1"], ["Snaplock male", "13"],
            ["Coil width", "0"], ["24 ga", "2001"], ["Seam relief taper", "91"], ["Allow rotation (1=on 0=off)", "2"],
            ["TDC flange (1-7/8)", "1/0"], ["Table length (longest part)", "601"], ["Angle — stick length", "500"],
            ["Galvanized", "1.2.3"],
        ],
        "steps": ["save"],
    },
    {
        "name": "one refusal",
        "data": full(),
        "typed": [["Edge margin", "x"]],
        "steps": ["save"],
    },
    {
        "name": "changes beyond the five listed",
        "data": full(),
        "typed": [["Pittsburgh pocket", "0.9"], ["Pittsburgh tab", "0.4"], ["Snaplock female", "1"], ["Snaplock male", "0.8"],
                  ["LG Pittsburgh pocket", "1.2"], ["LG Pittsburgh tab", "0.5"], ["Phone", "555-0100"]],
        "steps": ["save"],
    },
    {
        "name": "cancel and put the typing back",
        "data": full(),
        "typed": [["Part gap", "0.3"], ["Company name", "Other"]],
        "steps": ["cancel", "undo-discard"],
    },
    {"name": "cancel with nothing typed", "data": full(), "typed": [], "steps": ["cancel"]},
    {"name": "save with nothing changed", "data": full(), "typed": [], "steps": ["save"]},
    {
        "name": "the engine refuses the file",
        "data": full(),
        "typed": [["Part gap", "0.3"]],
        "saveAnswer": {"error": "the standards were not saved - a value is out of range", "kind": "standards"},
        "steps": ["save"],
    },
    {"name": "a file with only a few blocks", "data": bare(), "typed": [], "steps": []},
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(CASES, fh)
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_standards_harness.js"), os.path.join(src, "ui", "index.html"), cp],
            check=True, capture_output=True, text=True,
        ).stdout
    got = json.loads(raw)
    doc = [{"case": c, "classic": g} for c, g in zip(copy.deepcopy(CASES), got)]
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1, sort_keys=True, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
