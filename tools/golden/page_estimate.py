#!/usr/bin/env python3
"""What the classic page's Estimate tab says on made-up jobs, for the page's estimate test.

    python3 -I tools/golden/page_estimate.py <classic program folder> crates/page/tests/data/estimate_words.json

Each case is a job (items with the engine's pieces, a gauge, a material and a quantity), the shop
rates and weights, and the connector library's totals. The classic page's own `itemEstimate`,
`estimateJob` and `fmtUsd` are run on it by `classic_estimate_harness.js` (needs `node`), which
also writes out the strings the page's `vals` builds for the tab. The test is
`crates/page/tests/estimate.rs`.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))

SHIPPED = {
    "verify": True,
    "material_per_lb": {"galvanized": 1.4, "stainless": 3.5, "black_iron": 1.2, "aluminum": 2.5, "_verify": True},
    "labor_rate_per_hour": 78.0,
    "labor_min_per_piece": 2.0,
    "labor_min_per_sf": 0.05,
    "accessory_per_conn_end": 0.0,
}
OWN = {
    "material_per_lb": {"galvanized": 0.62, "stainless": 2.9, "black_iron": 0.55, "aluminum": 1.7},
    "labor_rate_per_hour": 64.5,
    "labor_min_per_piece": 3.5,
    "labor_min_per_sf": 0.4,
    "accessory_per_conn_end": 0.75,
}
WEIGHTS = {
    "galvanized": {"26": 0.906, "24": 1.156, "22": 1.406, "20": 1.656, "18": 2.156},
    "stainless": {"24": 1.18, "22": 1.45, "20": 1.7},
    "aluminum": {"22": 0.5, "20": 0.64},
    "black_iron": {"20": 1.7},
}


def item(i, fit, qty, mat, gauge, pieces, auto=None):
    return {"id": "A-%02d" % i, "fit": fit, "qty": qty, "mat": mat, "gauge": gauge, "auto": auto, "dims": "", "pieces": pieces}


def p(x, h, area=None):
    d = {"X": x, "H": h}
    if area is not None:
        d["area"] = area
    return d


CASES = [
    {   # the shipped placeholder rates: the banner, and every figure still shows
        "rates": {k: v for k, v in SHIPPED.items() if k != "verify"}, "estimatingBlock": SHIPPED, "weights": WEIGHTS, "lib": None,
        "items": [
            item(1, "Straight duct", "2", "Galvanized", "24", [p(96, 54)]),
            item(2, "Elbow", "1", "Stainless", "22", [p(40, 33, 1100.5), p(20, 12)]),
            item(3, "Transition", "4", "Aluminum", "Auto", [p(30, 30)], "22"),
        ],
    },
    {   # a shop's own rates, accessories per connector end, the library's totals on top
        "rates": OWN, "estimatingBlock": OWN, "weights": WEIGHTS,
        "lib": {"cost": 12.5, "labor_min": 30, "lines": [
            {"name": "Bolt", "unit": "ea", "qty": 8, "cost": 4},
            {"name": "Gasket", "unit": "ft", "qty": 25.46, "cost": 1.2},
            {"name": "Angle 1-1/2 x 1-1/2 (class H)", "unit": "ft", "qty": 24.0, "cost": 0},
        ]},
        "items": [
            item(1, "Straight duct", "5", "Galvanized", "26", [p(60, 48), p(60, 48)]),
            item(2, "Tap", "1", "Black Iron", "20", [p(12, 12)]),
            item(3, "Straight duct", "12", "Galvanized", "24", [p(48, 40)]),
        ],
    },
    {   # a weight the standards do not carry (stainless 12), an item the engine did not cut,
        # and quantities the page reads with parseInt
        "rates": OWN, "estimatingBlock": OWN, "weights": WEIGHTS, "lib": {"cost": 0, "labor_min": 0, "lines": [{"name": "Rod", "unit": "ea", "qty": 3, "cost": 0}]},
        "items": [
            item(1, "Straight duct", "3.7", "Stainless", "12", [p(48, 48)]),
            item(2, "Not cut", "1", "Galvanized", "24", []),
            item(3, "Straight duct", "0", "Galvanized", "24", [p(24, 24)]),
            item(4, "Straight duct", "abc", "Galvanized", "24", [p(24, 24)]),
            item(5, "Straight duct", "", "Galvanized", "Auto", [p(24, 24)]),
        ],
    },
    {   # nothing cut, nothing weighed
        "rates": OWN, "estimatingBlock": OWN, "weights": WEIGHTS, "lib": None,
        "items": [item(1, "Not cut", "2", "Galvanized", "24", [])],
    },
    {   # no rates in the standards: the tiles stay blank, the table has weights but no dollars
        "rates": {}, "estimatingBlock": {}, "weights": WEIGHTS, "lib": None,
        "items": [item(1, "Straight duct", "2", "Galvanized", "24", [p(96, 54)])],
    },
    {   # an empty job
        "rates": OWN, "estimatingBlock": OWN, "weights": WEIGHTS, "lib": None, "items": [],
    },
    {   # figures under and over $100, a tile that is whole dollars
        "rates": {"material_per_lb": {"galvanized": 0.0125}, "labor_rate_per_hour": 60, "labor_min_per_piece": 1, "labor_min_per_sf": 0, "accessory_per_conn_end": 0},
        "estimatingBlock": {"material_per_lb": {"galvanized": 0.0125}, "labor_rate_per_hour": 60, "labor_min_per_piece": 1, "labor_min_per_sf": 0, "accessory_per_conn_end": 0}, "weights": WEIGHTS, "lib": None,
        "items": [item(1, "Straight duct", "1", "Galvanized", "24", [p(12, 12)]), item(2, "Straight duct", "40", "Galvanized", "24", [p(100, 60)])],
    },
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(CASES, fh)
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_estimate_harness.js"), os.path.join(src, "ui", "index.html"), cp],
            check=True, capture_output=True, text=True,
        ).stdout
    got = json.loads(raw)
    doc = [{"case": c, "classic": g} for c, g in zip(CASES, got)]
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1, sort_keys=True, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
