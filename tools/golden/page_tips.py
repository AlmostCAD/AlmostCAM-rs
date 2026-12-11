#!/usr/bin/env python3
"""The hover words (`title`) of the classic's item editor rows, read from its `index.html` for the rows
the page carries (`crates/page/src/tips.rs`).

    python3 -I tools/golden/page_tips.py <classic program folder> crates/page/tests/data/prop_tips.json
"""
import html
import json
import os
import re
import sys

# the row's label -> the id of its control in the classic's markup
ROWS = {
    "ROUND POSITION": ">ROUND POSITION<",
    "Seam on": 'for="jd-f-seam-on"',
    "Units": 'for="jd-f-dxf-units"',
    "Mirror": 'for="jd-f-dxf-mirror"',
    "Name": 'for="jd-f-dxf-name"',
    "Shoe style": 'for="jd-f-shoe-style"',
    "Side A flange depth": 'for="jd-f-side-a-flange-depth"',
    "Drive on": 'for="jd-f-drive-on"',
    "Cut on": 'for="jd-f-cut-on"',
    "Construction": 'for="jd-f-construction"',
    "Seam at": 'for="{{ sr.aid }}"',
    "Seam stands": 'for="jd-f-split-stands"',
    "Wrap construction": 'for="jd-f-wrap-construction"',
    "Lip, start (depth)": 'for="jd-f-lip-start-depth"',
    "Lip, end (depth)": 'for="jd-f-lip-end-depth"',
    "Spec": 'for="jd-f-spec"',
    "Job spec": 'for="jd-f-job-spec"',
}
# the round position's second row of each pair carries the tip on the line after its label
ROWS2 = {
    "Along width - inches past the side": 'for="jd-f-along-width"',
    "Along depth - inches past the side": 'for="jd-f-along-depth"',
}


def main():
    src, out = sys.argv[1], sys.argv[2]
    with open(os.path.join(src, "ui", "index.html"), encoding="utf-8") as fh:
        lines = fh.read().split("\n")
    tips = {}
    for label, marker in ROWS.items():
        line = next(l for l in lines[800:1000] if marker in l)
        t = [x for x in re.findall(r'title="([^"]*)"', line) if "{{" not in x]
        tips[label] = html.unescape(t[0])
    for label, marker in ROWS2.items():
        i = next(k for k, l in enumerate(lines) if k > 800 and marker in l)
        t = [x for x in re.findall(r'title="([^"]*)"', "".join(lines[i : i + 3])) if "{{" not in x]
        tips[label] = html.unescape(t[0])
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(tips, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


main()
