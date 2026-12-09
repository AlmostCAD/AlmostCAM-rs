#!/usr/bin/env python3
"""What the classic page says for each licence state, for the page's test.

    python3 -I tools/golden/page_licence.py <classic program folder> crates/page/tests/data/licence_words.json

The licence states are made up (no real licensee, seat or key). The classic page's own code
for the header badge, the license card and the GENERATE button is run on each by
`classic_licence_harness.js` (needs `node`). The test is `crates/page/tests/licence.rs`.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))

OFF = {
    "status": "unrestricted", "enforced": False, "licensee": "", "tier": "", "seats": 0, "expires": "",
    "days_left": None, "machine_match": None, "grace_days_left": None,
    "reason": "licensing is off in this build - every feature and every cut program is available",
    "path": "", "machine": "",
    "card_title": "LICENSE \u2014 OFF IN THIS BUILD",
    "help": "Licensing is switched off in this build, so every feature and every cut program is available.",
    "help_short": "licensing is off in this build",
    "turn_on": "this build carries no license check - nothing is read and nothing is sent",
}


def on(status, **kw):
    d = {
        "status": status, "enforced": True, "licensee": "", "tier": "", "seats": 0, "expires": "",
        "days_left": None, "machine_match": None, "grace_days_left": None, "reason": "",
        "path": "", "machine": "PC-TEST", "help": "", "help_short": "", "card_title": "", "turn_on": "",
    }
    d.update(kw)
    return d


CASES = [
    None,
    OFF,
    on("licensed", licensee="Test Shop", tier="pro", seats=2, expires="2031-01-01", days_left=400, machine_match=True, path="C:/x/license.json"),
    on("licensed", tier="basic", expires="", machine_match=True),
    on("grace", reason="the seat moved", grace_days_left=9, help_short="re-issue it", licensee="Test Shop", tier="pro", seats=1, machine_match=False),
    on("expired", reason="ended long ago", licensee="Test Shop", tier="pro", expires="2020-02-02", days_left=-3000),
    on("invalid", reason="not signed by the vendor", help="Place a new file.", card_title="LICENSE \u2014 TEST CARD"),
    on("unlicensed", reason="", help_short=""),
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(CASES, fh)
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_licence_harness.js"), os.path.join(src, "ui", "index.html"), cp],
            check=True, capture_output=True, text=True,
        ).stdout
    doc = []
    for c, g in zip(CASES, json.loads(raw)):
        # the classic's PRIVACY sentence about the other program's subscription check names a
        # company and a product: only whether it is there is kept
        g["subscription_sentence"] = bool(g.pop("privacy"))
        doc.append({"license": c, "classic": g})
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
