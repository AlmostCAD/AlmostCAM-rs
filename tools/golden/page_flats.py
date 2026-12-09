#!/usr/bin/env python3
"""What the classic page draws of an engine blank, for the page's flat-piece test.

    python3 -I tools/golden/page_flats.py <classic program folder> crates/page/tests/data/flat_words.json

The classic page turns each piece of `/api/blank` (`fetchBlank`'s `T`: length along the page, girth
down it), draws the item row's thumbnail (`pathFrom`, `bendPath` at the scale that fits 58 by 32 in a
62 by 36 box) and the BLANK OUTLINES strip (300 by 120, with its size words, `frac`). The blanks here
are made up (no shop's piece); the classic's own functions are run on them under `node`.
"""
import json
import os
import re
import subprocess
import sys

BLANKS = [
    # a plain rectangle, a notched wrap, a piece with a hole and a bend, a tall thin one, a tiny one
    {"name": "A", "W": 40.0, "H": 61.0, "pts": [[0, 0], [40, 0], [40, 61], [0, 61]], "bends": [[10, 0, 10, 61], [30, 0, 30, 61]], "holes": [], "fits": True, "area": 2440.0},
    {"name": "wrap_1", "W": 25.5, "H": 48.25, "pts": [[0, 0], [25.5, 0], [25.5, 20.3], [22.1, 24.1], [25.5, 28], [25.5, 48.25], [0, 48.25]], "bends": [[12.7, 0, 12.7, 48.25]], "holes": [], "fits": True, "area": 1100.0},
    {"name": "PLATE", "W": 14.0, "H": 14.0, "pts": [[0, 0], [14, 0], [14, 14], [0, 14]], "bends": [], "holes": [[[4.1, 4.1], [9.9, 4.1], [9.9, 9.9], [4.1, 9.9]]], "fits": True, "area": 160.0},
    {"name": "thin", "W": 3.3, "H": 119.7, "pts": [[0, 0], [3.3, 0], [3.3, 119.7], [0, 119.7]], "bends": [], "holes": [], "fits": False, "area": 395.0},
    {"name": "tiny", "W": 1.3, "H": 1.7, "pts": [[0, 0], [1.3, 0], [1.3, 1.7], [0, 1.7]], "bends": [[0.6, 0, 0.6, 1.7]], "holes": [], "fits": True, "area": 2.2},
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with open(os.path.join(src, "ui", "index.html"), encoding="utf-8") as fh:
        text = fh.read()
    lines = text.split("\n")

    def member(name):
        i = next(k for k, l in enumerate(lines) if re.match(r"^  %s\(.*\) \{" % name, l) and k > 2000)
        j = i
        while lines[j] != "  }":
            j += 1
        return "\n".join(lines[i : j + 1])

    a = text.index("const T = (bl) => ({")
    b = text.index("});", a) + 3
    t_src = text[a:b]
    rows = text.index("        thumbD: this.pathFrom(")
    thumb_expr = text[rows : text.index("\n", rows)].strip().rstrip(",")
    bend_expr = text[text.index("        bendD: this.bendPath(") : ].split("\n", 1)[0].strip().rstrip(",")
    js = (
        "class C {%s %s %s}\nconst c=new C();\nconst blanks=%s;\n%s\n"
        "const out=blanks.map(b=>{const fl=T(b);const k=Math.min(58 / fl.X, 32 / fl.H);const o={%s,%s};"
        "const kp=Math.min(300 / fl.X, 120 / fl.H);"
        "return {X:fl.X,H:fl.H,pts:fl.pts,bends:fl.bends,holes:fl.holes,fits:fl.fits,thumb:o.thumbD,thumbBend:o.bendD,"
        "vb:'0 0 ' + (fl.X * kp + 12).toFixed(0) + ' ' + (fl.H * kp + 12).toFixed(0),"
        "outD:c.pathFrom(fl.pts, kp, 6, 6),bendD:c.bendPath(fl.bends || [], kp, 6, 6),"
        "size:c.frac(fl.H) + ' \\u00d7 ' + c.frac(fl.X) + ' blank'};});"
        "console.log(JSON.stringify(out));"
    ) % (member("pathFrom"), member("bendPath"), member("frac"), json.dumps(BLANKS), t_src.replace("const T =", "const T =", 1),
         thumb_expr.replace("this.", "c."), bend_expr.replace("this.", "c."))
    raw = subprocess.run(["node", "-e", js], check=True, capture_output=True, text=True).stdout
    got = json.loads(raw)
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump({"blanks": BLANKS, "classic": got}, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
