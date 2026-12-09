#!/usr/bin/env python3
"""What the classic page posts and says for tiles with typed values, for the page's tile test.

    python3 -I tools/golden/page_tile_fits.py <classic program folder> crates/page/tests/data/tile_fits.json

Each case is a tile picked fresh, then some of its rows typed (an empty value clears the
row). The classic page's own `apiItem` (the engine item it posts) and `dimsFor` (the size
words of the job row) are run on it by `classic_page_harness.js` (needs `node`). The test is
`crates/page/tests/tiles.rs` `typed_tiles_post_and_say_what_the_classic_page_does`.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
PICKS = os.path.join(HERE, "..", "..", "crates", "page", "tests", "data", "tile_picks.json")

# (tile, {row: typed text})
CASES = [
    # the square elbow family
    ("Square throat elbow", {"heelR": "10", "armA": "14"}),
    ("Square throat elbow", {"heelR": "8", "armB": "8"}),
    ("Square throat elbow", {"heelR": "12", "armA": "10"}),
    ("Square throat elbow", {"heelR": "12", "armA": "", "armB": "30"}),
    ("Square throat elbow", {"heelR": "", "armA": "26"}),
    ("Sq throat & heel elbow", {"bc": "8", "cd": "5", "w2": "14", "ang": "45"}),
    ("Sq throat & heel elbow", {"bc": "", "cd": "", "ang": ""}),
    ("Sq throat & heel elbow", {"ang": "10", "w2": ""}),
    ("Sq throat & heel elbow", {"ang": "60", "w2": "20"}),
    ("Hard 90° vaned", {"vaneCount": "5"}),
    ("Hard 90° vaned", {"vaneCount": ""}),
    ("Hard 90° vaned", {"vaneCount": "0"}),
    ("Drop cheek elbow", {"w2": "", "throat": "6", "angle": "45"}),
    ("Drop cheek elbow", {"throat": ""}),
    # taps and collars
    ("Rect tap collar", {"w": "14", "d": "8", "len": "3"}),
    ("Rect tap collar", {"len": ""}),
    ("Box on round", {"dia": "10", "w": "24"}),
    ("Box on round", {"dia": ""}),
    ("Shoe tap 45\u00b0", {"dia2": "0"}),
    ("Shoe tap 45\u00b0", {"shoeStyle": "tilted"}),
    ("Shoe tap 45\u00b0", {"angle": "", "len": ""}),
    ("Shoe tap 45\u00b0", {"dia": "", "dia2": "18", "angle": "30"}),
    ("Saddle tap", {"dia": "6", "dia2": "20", "len": "8"}),
    ("Saddle tap", {"len": ""}),
    ("Dovetail tap", {"w": "12", "len": "5"}),
    ("Bellmouth", {"dia": "6", "dia2": "14", "len": "4"}),
    ("Branch plate tap", {"dia": "10"}),
    ("Shoe saddle", {"len": ""}),
    # branches
    ("Square tee", {"w2": "14", "bd": "8", "len": "30"}),
    ("Square tee", {"bd": "", "bl": ""}),
    ("Square tee", {"w2": "", "bl": "20"}),
    ("Rect cross", {"w2": "", "bd": "12"}),
    ("Rect cross", {"bd": "6", "bl": "0"}),
    ("Pants / breeches", {"w2": "8", "len": "24"}),
    ("Y-branch 45\u00b0", {"w2": "9"}),
    ("Side takeoff", {"w2": "6", "d": "10"}),
    # round tees, crosses and laterals, the eccentric reducer
    ("Round tee", {"dia": "6", "dia2": "20", "len": "", "bl": ""}),
    ("Round tee", {"len": "30", "bl": "10"}),
    ("Round cross", {"dia": "", "dia2": "", "len": "24"}),
    ("Round lateral 45\u00b0", {"angle": "", "bl": ""}),
    ("Round lateral 45\u00b0", {"angle": "30", "len": "36", "bl": "14"}),
    ("Ecc round reducer", {"dia": "16", "dia2": "", "len": ""}),
    ("Round offset", {"gores": "", "angle": "20"}),
    ("Rain cap", {"len": "", "dia2": "24"}),
    # the boot, the offsets with their own builds, panels and frames
    ("Boot / U-body", {"str": "0"}),
    ("Boot / U-body", {"str": ""}),
    ("Boot / U-body", {"d": "16", "d2": "10", "w": "8", "w2": "", "len": "18", "str": "4"}),
    ("Offset \u00b7 pinwheel TDC", {"offx": "6", "offy": "0"}),
    ("Offset \u00b7 pinwheel TDC", {"offx": "4", "offy": "5"}),
    ("Offset \u00b7 pinwheel TDC", {"offx": "", "offy": ""}),
    ("Ogee offset", {"offy": "12"}),
    ("Ogee offset", {"offy": "", "w2": "", "d2": ""}),
    ("Flat panel", {"breaks": "12, 24;36"}),
    ("Flat panel", {"breaks": "abc"}),
    ("Flat panel", {"breaks": "12", "len": "48"}),
    ("Screen frame", {"band": ""}),
    ("Screen frame", {"band": "3", "w": "30"}),
    ("Access panel", {"w": "18", "d": "14"}),
    ("Access door", {"w": "16", "d": "20"}),
    ("Exhaust hood", {"w2": "", "d2": "30"}),
    # curbs and the curb adapter
    ("Curb", {"w": "30", "d": "24", "ret": ""}),
    ("Curb", {"ret": "0", "base": "", "top": "", "wall": ""}),
    ("Curb \u2014 no return", {"wall": "14", "base": "4"}),
    ("Curb \u2014 end flange corner", {"hem": "", "endFl": "", "top": ""}),
    ("Curb \u2014 end flange corner", {"wall": "10", "hem": "1"}),
    ("Curb adapter", {"w2": "", "d2": "", "rise": "2", "legOut": ""}),
    ("Curb adapter", {"w2": "30", "d2": "20", "legIn": "3"}),
    # flat oval
    ("Flat oval duct", {"w": "30", "d": "10", "len": "36"}),
    ("Flat oval elbow", {"gores": "", "throat": "", "angle": ""}),
    ("Flat oval elbow", {"w": "10", "d": "24", "angle": "45", "gores": "3", "throat": "12"}),
    ("Flat oval cap", {"len": ""}),
    ("Flat oval cap", {"len": "3"}),
    ("Flat oval tee", {"dia": "", "len": "", "bl": ""}),
    ("Flat oval tee", {"len": "40", "bl": "9", "dia": "8"}),
    ("Tap on flat oval", {"dia": "6", "bl": ""}),
    ("Oval to round", {"dia": "", "len": "16"}),
    ("Oval reducer", {"w2": "", "d2": ""}),
    ("Oval reducer", {"w2": "20", "d2": "8", "len": "14"}),
    ("Rect to oval", {"w2": "", "d2": ""}),
    ("Rect to oval", {"w2": "30", "d2": "9", "len": "18"}),
]


def main():
    src, out = sys.argv[1], sys.argv[2]
    cases = [{"fit": f, "set": s} for f, s in CASES]
    with tempfile.TemporaryDirectory() as tmp:
        cp = os.path.join(tmp, "cases.json")
        with open(cp, "w", encoding="utf-8") as fh:
            json.dump(cases, fh)
        raw = subprocess.run(
            ["node", os.path.join(HERE, "classic_page_harness.js"), os.path.join(src, "ui", "index.html"), PICKS, cp],
            check=True, capture_output=True, text=True,
        ).stdout
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(json.loads(raw), fh, indent=1, sort_keys=True, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
