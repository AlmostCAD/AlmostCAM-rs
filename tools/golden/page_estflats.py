#!/usr/bin/env python3
"""What the classic page draws for a tile it does not cut (the display-only tiles): its own client-side
flat estimators (`flatTap`, `flatEndCap`, `flatPanel`, `flatRoundWrap`, `flatCone`, `flatGore`, `flatFish`,
`flatPants`, `flatRTee`, `flatPlateTap`), run under `node` on made-up items.

    python3 -I tools/golden/page_estflats.py <classic program folder> crates/page/tests/data/est_flats.json
"""
import json
import os
import re
import subprocess
import sys

SEAMS = {"pittsburgh": {"allow_a": 1.25, "allow_b": 0.5}, "grooved": {"allow_a": 0.75, "allow_b": 0.75}}
CASES = [
    {"gen": "tap", "it": {"fit": "Dovetail tap", "w": "10", "d": "6", "len": "5", "lock": "Pittsburgh", "connOut": "Slip & Drive"}},
    {"gen": "tap", "it": {"fit": "Dovetail tap", "w": "", "d": "", "len": "", "lock": "Grooved", "connOut": "Flange out", "flangeB": "1 1/2"}},
    {"gen": "endcap", "it": {"fit": "Access panel", "w": "12", "d": "8"}},
    {"gen": "endcap", "it": {"fit": "Access panel", "w": "", "d": ""}},
    {"gen": "panel", "it": {"fit": "Access door", "w": "14 1/2", "d": "9"}},
    {"gen": "cone", "it": {"fit": "Bellmouth", "dia": "14", "dia2": "8", "len": "10"}},
    {"gen": "cone", "it": {"fit": "Rain cap", "dia": "10", "dia2": "10", "len": "6"}},
    {"gen": "cone", "it": {"fit": "Bellmouth", "dia": "", "dia2": "", "len": ""}},
    {"gen": "gore", "it": {"fit": "Round offset", "dia": "10", "angle": "90", "gores": "5"}},
    {"gen": "gore", "it": {"fit": "Round offset", "dia": "8", "angle": "45", "gores": "3"}},
    {"gen": "fish", "it": {"fit": "Shoe saddle", "dia": "8", "dia2": "14", "len": "6"}},
    {"gen": "pants", "it": {"fit": "Pants / breeches", "w": "20", "d": "12", "w2": "10", "len": "18"}},
    {"gen": "pants", "it": {"fit": "Side takeoff", "w": "", "d": "", "w2": "", "len": ""}},
    {"gen": "plate", "it": {"fit": "Branch plate tap", "w": "12", "d": "10", "dia": "6"}},
    {"gen": "rtee", "it": {"fit": "Round tee", "dia": "8", "dia2": "14", "len": "12"}},
    {"gen": "hood", "it": {"fit": "Exhaust hood", "w": "30", "d": "20", "len": "18", "w2": "36", "d2": "24", "connIn": "Slip & Drive", "connOut": "Slip & Drive"}},
    {"gen": "hood", "it": {"fit": "Exhaust hood", "w": "24", "d": "24", "len": "12", "w2": "", "d2": "", "offx": "3", "offy": "-2", "connIn": "TDC", "connOut": "Flange out", "flangeB": "1 1/2"}},
    {"gen": "hood", "it": {"fit": "Exhaust hood", "w": "", "d": "", "len": "", "w2": "", "d2": ""}},
    {"gen": "rtee", "it": {"fit": "Round cross", "dia": "6", "dia2": "12", "len": "10"}},
    {"gen": "straight", "it": {"fit": "Straight duct", "w": "20", "d": "12", "len": "59", "lock": "Pittsburgh", "connIn": "Slip & Drive", "connOut": "Slip & Drive", "construction": "Two L pieces"}},
    {"gen": "straight", "it": {"fit": "Straight duct", "w": "20", "d": "12", "len": "48", "lock": "Pittsburgh", "connIn": "TDC", "connOut": "TDF", "construction": "One-piece wrap"}},
    {"gen": "straight", "it": {"fit": "Straight duct", "w": "30", "d": "18", "len": "24", "lock": "Grooved", "connIn": "Flange out", "connOut": "Raw", "flangeA": "1 1/2", "construction": "Two L pieces"}},
    {"gen": "straight", "it": {"fit": "Sleeve / joint", "w": "12", "d": "8", "len": "4", "lock": "Pittsburgh", "connIn": "Raw", "connOut": "Raw", "construction": "One-piece wrap"}},
    {"gen": "straight", "it": {"fit": "Straight duct", "w": "", "d": "", "len": "", "lock": "Pittsburgh", "connIn": "TDC", "connOut": "TDC"}},
]
NAMES = ["parseIn", "numOr", "isRawFlange", "endAllow", "seamAllow", "mapLock", "flatTap", "flatEndCap", "flatPanel",
         "flatRoundWrap", "flatCone", "flatGore", "flatFish", "flatPants", "flatRTee", "flatPlateTap", "isFlange"]


def main():
    src, out = sys.argv[1], sys.argv[2]
    with open(os.path.join(src, "ui", "index.html"), encoding="utf-8") as fh:
        lines = fh.read().split("\n")

    def member(name):
        i = next(k for k, l in enumerate(lines) if re.match(r"^  %s\(.*\) \{" % name, l) and k > 2000)
        j = i
        if lines[i].rstrip().endswith("}") and lines[i].count("{") == lines[i].count("}"):
            return lines[i]
        while lines[j] != "  }":
            j += 1
        return "\n".join(lines[i : j + 1])

    methods = "\n".join(member(n) for n in NAMES)
    # the transition trapezoid `flat` draws for an item no engine piece answers: the block under `if (isT)`
    a = next(k for k, l in enumerate(lines) if l.startswith("    const w = this.parseIn(it.w), d = this.parseIn(it.d), L = this.parseIn(it.len);") and k > 6000)
    b = next(k for k in range(a, a + 40) if lines[k].startswith("    const sa = this.seamAllow(it.lock)"))
    methods += "\n  flatHood(it) {\n    const fit = 'Transition', isT = true, transWrapBreaks = false;\n" + "\n".join(lines[a:b]) + "\n  }"
    # the straight duct's estimate `flat` draws before the engine answers: the block after the transition
    c1 = next(k for k in range(b, b + 60) if lines[k].startswith("    return { X, H, pts, bends, twoL };"))
    methods += "\n  flatStraight(it) {\n    const w = this.parseIn(it.w), d = this.parseIn(it.d), L = this.parseIn(it.len);\n" + "\n".join(lines[b : c1 + 1]) + "\n  }"
    # the page's own lock table, not the spec library
    lock_keys = next(l for l in lines if l.startswith("  LOCK_KEYS = "))
    js = (
        "const SPEC_AUTO='Auto (spec)';\nclass C {\n%s\n%s\n_stdData=%s;\n}\nconst c=new C();\nc.mapLock=function(v){if(v===SPEC_AUTO)return 'auto';return this.LOCK_KEYS[v]||'pittsburgh';};\n"
        "const cases=%s;\nconst fn={tap:'flatTap',endcap:'flatEndCap',panel:'flatPanel',cone:'flatCone',gore:'flatGore',fish:'flatFish',pants:'flatPants',rtee:'flatRTee',hood:'flatHood',straight:'flatStraight',plate:'flatPlateTap'};\n"
        "console.log(JSON.stringify(cases.map(k=>{const r=c[fn[k.gen]](k.it);const ps=r.pieces||[r];"
        "return ps.map(p=>({name:p.name||'',X:p.X,H:p.H,pts:p.pts,bends:p.bends||[]}));})));"
    ) % (lock_keys, methods, json.dumps({"seams": SEAMS}), json.dumps(CASES))
    r = subprocess.run(["node", "-e", js], capture_output=True, text=True)
    if r.returncode:
        sys.stderr.write(r.stderr[:1500])
        sys.exit(1)
    raw = r.stdout
    got = json.loads(raw)
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump({"seams": SEAMS, "cases": CASES, "classic": got}, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


main()
