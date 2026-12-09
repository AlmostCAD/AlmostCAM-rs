#!/usr/bin/env python3
"""What the classic page's first-cut checklist window draws, for the page's test.

    python3 -I tools/golden/page_firstrun.py <classic program folder> crates/page/tests/data/doclines_words.json

The classic `docLines` is run (needs `node`) on made-up checklist texts by
`classic_docline_harness.js`; the test is `crates/page/tests/firstrun.rs`.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))

TEXTS = [
    "# A first-cut checklist\n\nSome words with **bold** and `code` in them.\n\n## SEAMS\n\n- [ ] **Pitt** (`seams.pitt`): `allow_a` = 0.875, `allow_b` = 0.3125\n- [x] **Done one** (`ends.x`): (no numeric value - confirm the construction)\n- [X] **Big X** (`ends.y`): `allow` = 2\n\nWhen every box is ticked.\n",
    "plain line\r\n\r\n   - an indented dash\r\n* a star\r\n### Third level\r\n#NoSpace\r\n## \r\n- [] not a box\r\n- [ ]no space\r\n",
    "",
    "**unclosed bold and `unclosed code\n**** `` \n# \n#  Spaced heading  \n",
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with tempfile.TemporaryDirectory() as tmp:
        tp = os.path.join(tmp, "texts.json")
        with open(tp, "w", encoding="utf-8") as fh:
            json.dump(TEXTS, fh)
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_docline_harness.js"), os.path.join(src, "ui", "index.html"), tp],
            check=True, capture_output=True, text=True,
        ).stdout
    doc = [{"text": t, "classic": g} for t, g in zip(TEXTS, json.loads(raw))]
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
