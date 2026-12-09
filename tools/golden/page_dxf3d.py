#!/usr/bin/env python3
"""What the classic page draws of a custom part (a loaded drawing) in its 3D preview.

    python3 -I tools/golden/page_dxf3d.py <classic program folder> crates/page/tests/data/dxf3d_words.json

The classic `buildDxf3D` (with `dxfShape`, `dxfPoly`, `perspProject`, `mix`) is run under `node` on made-up
drawings (a notched plate with a round hole, an arc plate turned over) from several views.
"""
import json
import os
import re
import subprocess
import sys

PLATE = {"fit": "Custom part (DXF)", "mirror": "", "dxf": {"outline": [["L", 0, 0, 24, 0], ["L", 24, 0, 24, 8], ["L", 24, 8, 16, 8], ["L", 16, 8, 16, 12], ["L", 16, 12, 0, 12], ["L", 0, 12, 0, 0]],
         "holes": [[["C", 6, 6, 2.5]]]}}
ARC = {"fit": "Custom part (DXF)", "mirror": "Turned over", "dxf": {"outline": [["L", 2, 1, 14, 1], ["A", 14, 7, 6, -90, 90], ["L", 14, 13, 2, 13], ["L", 2, 13, 2, 1]], "holes": []}}
VIEWS = [
    {"turn": 0, "tilt": 90, "zoom": 1},
    {"turn": 35, "tilt": 22, "zoom": 1},
    {"turn": 0, "tilt": 4, "zoom": 1},
    {"turn": 90, "tilt": 4, "zoom": 1},
    {"turn": 35, "tilt": -78, "zoom": 1},
    {"turn": 50, "tilt": 30, "zoom": 1.2},
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with open(os.path.join(src, "ui", "index.html"), encoding="utf-8") as fh:
        lines = fh.read().split("\n")

    def member(name):
        i = next(k for k, l in enumerate(lines) if re.match(r"^  %s\(.*\) \{" % name, l) and k > 2000)
        j = i
        while lines[j] != "  }":
            j += 1
        return "\n".join(lines[i : j + 1])

    names = ["buildDxf3D", "dxfShape", "dxfPoly", "perspProject", "mix"]
    js = (
        "class C {%s}\nconst c=new C();const items=%s;const views=%s;const out=[];\n"
        "for (const it of items) { for (const v of views) {\n"
        "  const t = c.buildDxf3D(it, v, true);\n"
        "  out.push({ faces: t.faces.map(f => ({ d: f.d, fill: f.fill, stroke: f.stroke, dd: f.dd })) }); } }\n"
        "console.log(JSON.stringify(out));"
    ) % ("\n".join(member(n) for n in names), json.dumps([PLATE, ARC]), json.dumps(VIEWS))
    raw = subprocess.run(["node", "-e", js], check=True, capture_output=True, text=True).stdout
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump({"items": [PLATE, ARC], "views": VIEWS, "classic": json.loads(raw)}, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
