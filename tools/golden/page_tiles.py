#!/usr/bin/env python3
"""The classic page's fresh tile picks, for the page's tile test.

    python3 -I tools/golden/page_tiles.py <classic program folder> crates/page/tests/data/tile_picks.json

The classic program keeps, in its tests' data folder, what its page holds and posts for
every fitting tile picked fresh on the seed item (`tile_payloads.json`, captured from the
page itself). This copies the "tiles" part only - each tile's item and the engine item
(`apiItem`) it posts - with the other catalog's ids in brackets left out of the names
(as the page in Rust names those tiles). The test is crates/page/src/catalog.rs
`every_built_tile_picks_and_posts_as_the_classic_page`.
"""
import json
import os
import re
import sys


def strip(name):
    return re.sub(r" \(CID \d+\)$", "", name)


def main():
    src, out = sys.argv[1], sys.argv[2]
    with open(os.path.join(src, "tests", "data", "tile_payloads.json"), encoding="utf-8") as fh:
        tiles = json.load(fh)["tiles"]
    picks = {}
    for name, t in tiles.items():
        item = dict(t["item"])
        item["fit"] = strip(item.get("fit", ""))
        picks[strip(name)] = {"item": item, "payload": t["payload"]}
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(picks, fh, indent=1, sort_keys=True, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
