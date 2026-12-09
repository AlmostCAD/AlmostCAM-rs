#!/usr/bin/env python3
"""What the classic page's spec rows say: the spec pick lists and the Auto lines, for the page's test.

    python3 -I tools/golden/page_specpick.py <classic program folder> crates/page/tests/data/specpick_words.json

The classic `ui/speclib.js` `specPick` and `autoLines` are run by `classic_specpick_harness.js`
(needs `node`) on made-up standards and made-up engine answers (none of the numbers is a shop's or a
published one). The test is `crates/page/tests/specrows.rs`.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))

DATA = {
    "ends": {"slip": {"label": "Slip", "allow": 0.5}, "flange": {"label": "Flange", "allow": 1.25}, "bare": {"allow": 1}},
    "seams": {"lock": {"label": "Lock", "allow_a": 0.875, "allow_b": 0.3125}, "snap": {"label": "Snap", "allow_a": 1, "allow_b": 0.5}},
    "specs": {
        "_default": "spec_a",
        "spec_a": {"label": "Spec A", "pressure": 1},
        "spec_b": {"label": "Spec B", "pressure": -0.5},
        "spec_c": {"pressure": 2},
        "spec_d": {"label": "Spec D", "pressure": -2},
        "spec_e": {"label": "Spec E", "pressure": 1},
        "spec_f": {"label": "Spec F", "pressure": -1},
    },
}

AUTO = {
    "spec": {"label": "Spec A", "why": "the set up for 1\" wg"},
    "fields": {
        "gauge": {"value": 24, "source": "spec", "why": "rect table, 30 over"},
        "seam": {"value": "lock", "source": "spec", "why": "the spec's seam"},
        "end_a": {"value": "slip", "source": "spec", "why": "joint"},
        "end_b": {"value": "bare", "source": "fitting", "why": "no label"},
        "construction": {"value": None, "source": "fitting", "why": "no rule"},
        "material": {"value": "galvanized", "source": "item", "why": "typed"},
        "odd_key": {"value": 2.5, "source": "x", "why": "y"},
        "end_b2": {"value": "", "source": "x", "why": "empty"},
    },
    "reinforcing_words": ["G angle at 48", "tie rod at 60"],
}


def item(**kw):
    base = {"gauge": "24", "lock": "Pittsburgh", "connIn": "Slip & Drive", "connOut": "Slip & Drive", "construction": "Two L pieces"}
    base.update(kw)
    return base


def main():
    src, out = sys.argv[1], sys.argv[2]
    lines = [
        {"item": item(), "auto": AUTO},
        {"item": item(gauge="Auto"), "auto": AUTO},
        {"item": item(gauge="Auto"), "auto": AUTO, "err": "ignored when there is an answer"},
        {"item": item(lock="Auto (spec)"), "auto": None},
        {"item": item(lock="Auto (spec)")},
        {"item": item(lock="Auto (spec)"), "err": "a joint too long for the coil"},
        {"item": item(connIn="Auto (spec)"), "pending": True},
        {"item": item(connOut="Auto (spec)"), "auto": {"fields": {}}},
        {"item": item(construction="Auto (spec)"), "auto": {"spec": {"label": "Z", "why": "w"}}},
        {"item": item(spec="spec_a"), "auto": AUTO},
        {"item": item(spec="spec_b"), "auto": None, "err": "x"},
    ]
    spec = {"data": DATA, "picks": ["Auto — by pressure class", "None — the shop’s default spec"], "lines": lines}
    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as fh:
        json.dump(spec, fh)
        path = fh.name
    try:
        raw = subprocess.run(["node", os.path.join(HERE, "classic_specpick_harness.js"), os.path.join(src, "ui", "speclib.js"), path],
                             check=True, capture_output=True, text=True).stdout
    finally:
        os.unlink(path)
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump({"spec": spec, "classic": json.loads(raw)}, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
