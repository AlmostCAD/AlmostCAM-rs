#!/usr/bin/env python3
"""What the classic page's SPECIFICATIONS and CONNECTOR & SEAM LIBRARY cards do on made-up standards.

    python3 -I tools/golden/page_speclib.py <classic program folder> crates/page/tests/data/speclib_words.json

Every number in the cases is invented for the test (none is a shop's or a published one). The
classic `ui/speclib.js` is run by `classic_speclib_harness.js` (needs `node`); the test is
`crates/page/tests/speclib.rs`.
"""
import copy
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))


def data():
    rect = [
        {"max": 10, "gauge": "26", "unreinf": "", "joint": "slip", "joint_reinf": {"class": "", "angle": "", "rod_sep": 0},
         "inter": {"class": "", "angle": "", "rod_sep": 0, "spacing": 0}, "basis": "made up"},
        {"max": 20, "gauge": "24", "unreinf": "26", "joint": "flange", "joint_reinf": {"class": "G", "angle": "1x1", "rod_sep": 12},
         "inter": {"class": "H", "angle": "2x2", "rod_sep": 0, "spacing": 48}, "basis": "made up", "check": "look"},
    ]
    return {
        "ends": {
            "slip": {"label": "Slip", "allow": 0.5, "verify": True, "accessories": [{"name": "Clip", "per": "count", "qty": 2, "unit": "ea", "cost": 0.25}]},
            "flange": {"label": "Flange", "allow": 1.25, "measured": True},
            "hidden_one": {"label": "Hidden", "allow": 1, "hidden": True},
            "mine": {"label": "Mine", "allow": 0.75, "user": True, "verify": True},
        },
        "seams": {
            "lock": {"label": "Lock", "allow_a": 0.875, "allow_b": 0.3125, "verify": True},
            "face_seam": {"label": "Face", "allow_a": 1, "allow_b": 0.5, "joins": "face"},
        },
        "materials": {"galvanized": {"label": "Galv"}, "stainless": {"label": "Stain"}},
        "specs": {
            "_default": "spec_a",
            "spec_a": {"label": "Spec A", "pressure": 1, "material": "galvanized", "seam": "lock", "joint_spacing": 60, "allow_rods": True,
                       "rod_spacing": 48, "source": "made up", "note": "a note", "verify": True, "rect": rect,
                       "round": [{"max": 12, "gauge": "26", "basis": "x"}], "oval": [{"max": 18, "gauge": "24"}],
                       "styles": [{"max_perimeter": 60, "unlined": "one_piece", "lined": "two_L"}]},
            "spec_b": {"label": "Spec B", "pressure": -0.5, "material": "stainless", "seam": "lock", "joint_spacing": 48, "allow_rods": False,
                       "rect": [], "round": [], "oval": [], "styles": []},
            "spec_c": {"label": "Spec C", "pressure": 2, "rect": [], "round": [], "oval": [], "styles": []},
        },
        "fitting_standards": {"straight_rect": {"gauge": "24"}, "tdc_thing": {"seam": "lock"}},
    }


SUPPORTED = ["straight_rect", "radius_elbow", "square_to_round"]


def u(*ops):
    return [{"op": "unlock"}, *ops]


CASES = [
    {"name": "locked refusals", "ops": [{"op": "specAdd"}, {"op": "rowAdd"}, {"op": "libAdd"}, {"op": "libHide"}, {"op": "libDelete"}, {"op": "specDefault"}, {"op": "specRename"}]},
    {"name": "typing numbers", "ops": u(
        {"op": "type", "id": "jd-sl-specs-spec_a-pressure", "raw": "-1/2"},
        {"op": "type", "id": "jd-sl-specs-spec_a-joint_spacing", "raw": "abc"},
        {"op": "type", "id": "jd-sl-specs-spec_a-rod_spacing", "raw": ""},
        {"op": "type", "id": "jd-sl-specs-spec_a-rect-0-max", "raw": "-3"},
        {"op": "type", "id": "jd-sl-specs-spec_a-rect-0-max", "raw": "1 1/4"},
        {"op": "blur", "id": "jd-sl-specs-spec_a-rect-0-max"},
        {"op": "type", "id": "jd-sl-specs-spec_a-rect-1-gauge", "raw": "22"},
        {"op": "type", "id": "jd-sl-specs-spec_a-rect-1-joint", "raw": ""},
        {"op": "type", "id": "jd-sl-specs-spec_a-allow_rods", "raw": "no"},
        {"op": "type", "id": "jd-sl-specs-spec_a-material", "raw": "stainless"},
        {"op": "tbl", "name": "ROUND"},
        {"op": "type", "id": "jd-sl-specs-spec_a-round-0-max", "raw": "7.5 in"},
    )},
    {"name": "add clone rename delete a spec", "ops": u(
        {"op": "specAdd"}, {"op": "answer", "id": "ok", "text": "Fresh Spec!"},
        {"op": "specAdd"}, {"op": "answer", "id": "ok", "text": ""},
        {"op": "specClone"}, {"op": "answer", "id": "ok", "text": "Fresh Spec!"},
        {"op": "specRename"}, {"op": "answer", "id": "ok", "text": "  Renamed  "},
        {"op": "specRename"}, {"op": "answer", "id": "ok", "text": "   "},
        {"op": "specDelete"}, {"op": "answer", "id": "no", "text": ""},
        {"op": "specDelete"}, {"op": "answer", "id": "yes", "text": ""},
        {"op": "specPick", "key": "spec_a"}, {"op": "specDelete"},
        {"op": "specPick", "key": "spec_b"}, {"op": "specDefault"}, {"op": "specPick", "key": "spec_a"},
        {"op": "specDelete"}, {"op": "answer", "id": "yes", "text": ""},
    )},
    {"name": "the spec tables", "ops": u(
        {"op": "rowAdd"}, {"op": "tbl", "name": "ROUND"}, {"op": "rowAdd"}, {"op": "tbl", "name": "FLAT OVAL"}, {"op": "rowAdd"},
        {"op": "tbl", "name": "DUCT STYLES"}, {"op": "rowAdd"}, {"op": "rowAdd"}, {"op": "rowDel", "tbl": "styles", "i": 0},
        {"op": "tbl", "name": "RECTANGULAR"}, {"op": "rowDel", "tbl": "rect", "i": 0}, {"op": "specPick", "key": "spec_b"}, {"op": "rowAdd"},
        {"op": "tbl", "name": "ROUND"}, {"op": "rowAdd"}, {"op": "rowAdd"},
    )},
    {"name": "fitting standards", "ops": u(
        {"op": "tbl", "name": "FITTING STANDARDS"}, {"op": "rowAdd"}, {"op": "rowAdd"}, {"op": "rowAdd"}, {"op": "rowAdd"}, {"op": "rowAdd"}, {"op": "rowAdd"},
        {"op": "fstdType", "i": 0, "to": "radius_elbow"}, {"op": "fstdField", "i": 0, "to": "material"},
        {"op": "type", "id": "jd-sl-fitting_standards-straight_rect-end_a", "raw": "slip"},
        {"op": "fstdDel", "i": 0}, {"op": "fstdDel", "i": 0},
    )},
    {"name": "the library", "ops": u(
        {"op": "libHide"}, {"op": "libDelete"}, {"op": "libPick", "key": "mine"}, {"op": "libDelete"}, {"op": "answer", "id": "yes", "text": ""},
        {"op": "libAdd"}, {"op": "answer", "id": "ok", "text": "Plain 2"}, {"op": "libClone"}, {"op": "answer", "id": "ok", "text": "Plain 2"},
        {"op": "libRename"}, {"op": "answer", "id": "ok", "text": "Other"},
        {"op": "libPick", "key": "hidden_one"}, {"op": "libHide"},
        {"op": "accAdd"}, {"op": "accAdd"}, {"op": "accDel", "i": 0},
        {"op": "type", "id": "jd-sl-ends-hidden_one-accessories-0-qty", "raw": "3/4"},
        {"op": "group", "name": "SEAMS"}, {"op": "libAdd"}, {"op": "answer", "id": "ok", "text": ""},
        {"op": "libPick", "key": "lock"}, {"op": "libDelete"}, {"op": "libHide"}, {"op": "group", "name": "CONNECTORS"},
    )},
    {"name": "cancel and put back", "ops": u(
        {"op": "type", "id": "jd-sl-specs-spec_a-pressure", "raw": "3"}, {"op": "specAdd"}, {"op": "answer", "id": "ok", "text": "Kept"},
        {"op": "reset"}, {"op": "undoReset"}, {"op": "reset"},
    )},
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    cases = [{"name": c["name"], "data": data(), "supported": SUPPORTED, "ops": c["ops"]} for c in CASES]
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(cases, fh)
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_speclib_harness.js"), os.path.join(src, "ui", "speclib.js"), cp, os.path.join(src, "ui", "index.html")],
            check=True, capture_output=True, text=True,
        ).stdout
    got = json.loads(raw)
    doc = [{"case": c, "classic": g} for c, g in zip(copy.deepcopy(cases), got)]
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, sort_keys=False, ensure_ascii=True, separators=(",", ":"))
        fh.write("\n")


if __name__ == "__main__":
    main()
