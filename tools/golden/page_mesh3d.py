#!/usr/bin/env python3
"""What the classic page draws of an engine mesh, for the page's 3D preview test.

    python3 -I tools/golden/page_mesh3d.py <classic program folder> crates/page/tests/data/mesh3d_words.json

The classic `buildTrueMesh3D` (with `perspProject` and `mix`) is run under `node` on made-up meshes
(a box and a wedge, no shop's part) from each of the view buttons, turned and zoomed: the faces' paths,
fills and painting order, and where the size words go. The test is `crates/page/tests/preview.rs`.
"""
import json
import os
import re
import subprocess
import sys

BOX = {
    "kind": "true",
    "vertices": [[0, 0, 0], [20, 0, 0], [20, 12, 0], [0, 12, 0], [0, 0, 30], [20, 0, 30], [20, 12, 30], [0, 12, 30]],
    "faces": [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]],
    "normals": [[0, 0, -1], [0, 0, -1], [0, 0, 1], [0, 0, 1], [0, -1, 0], [0, -1, 0], [1, 0, 0], [1, 0, 0], [0, 1, 0], [0, 1, 0], [-1, 0, 0], [-1, 0, 0]],
}
WEDGE = {
    "kind": "proxy",
    "vertices": [[-4.5, 0.25, 1.5], [14.75, 0.5, 2.0], [6.1, 9.3, 3.7], [5.0, 4.0, 17.25]],
    "faces": [[0, 1, 2], [0, 1, 3], [1, 2, 3], [2, 0, 3]],
    "normals": [[0, 0, -1], [0, -0.8, 0.6], [0.7, 0.5, 0.5], [-0.6, 0.6, 0.5]],
}
VIEWS = [
    {"turn": 35, "tilt": 22, "zoom": 1},
    {"turn": 0, "tilt": 4, "zoom": 1},
    {"turn": 180, "tilt": 4, "zoom": 1},
    {"turn": -90, "tilt": 4, "zoom": 1},
    {"turn": 90, "tilt": 4, "zoom": 1},
    {"turn": 35, "tilt": 78, "zoom": 1},
    {"turn": 35, "tilt": -78, "zoom": 1},
    {"turn": 50, "tilt": 22, "zoom": 1.2},
    {"turn": -10, "tilt": 22, "zoom": 0.4},
    {"turn": 35, "tilt": 22, "zoom": 2.2},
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

    js = (
        "class C {%s %s %s dimsFor() { return ''; } bkey() { return 'k'; }}\n"
        "const c=new C();const meshes=%s;const views=%s;const out=[];\n"
        "for (const m of meshes) { c._mk = { k: m }; for (const v of views) {\n"
        "  const t = c.buildTrueMesh3D({ id: 'A-01' }, v, true, {});\n"
        "  out.push({ view: v, faces: t.faces.map(f => ({ d: f.d, fill: f.fill, dd: f.dd })), labelY: t.labels.length ? t.labels[0].y : null }); } }\n"
        "console.log(JSON.stringify(out));"
    ) % (member("buildTrueMesh3D"), member("perspProject"), member("mix"), json.dumps([BOX, WEDGE]), json.dumps(VIEWS))
    raw = subprocess.run(["node", "-e", js], check=True, capture_output=True, text=True).stdout
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump({"meshes": [BOX, WEDGE], "views": VIEWS, "classic": json.loads(raw)}, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
