#!/usr/bin/env python3
"""Find the first value where two traces of the round reducing bends part.

    python3 tools/golden/trace_diff.py <python trace.json> <rust trace.json> [--all]

The Python's trace is `dump_python.py <engine> <job> <out> --trace <file>` (on the PC,
`dump-windows.ps1 -Only <family> -Trace`); the port's is `cargo test -p almostcam-engine
--test trace -- --ignored` (`trace/rs/<family>.json`). Both hold, item by item, the
steps in the order the engine takes them - the bend's solve (`flush_nodes`), the chain,
every gore's cone, clipped rulings and flat strip (`gore_strip`) and every gore's sampled
chords (`_decimate`) - each value under the Python's own local name.

For every item the steps are walked in that order and each value in the order it is
computed; numbers must be the same double (a -0.0 is not a 0.0). The first that differs
is printed with both values and how many units in the last place apart they are, and
then (or for every step, with --all) how many values of each step differ. The exit code
is 1 when anything differs.
"""

import json
import math
import struct
import sys

ORDER = {
    "flush_nodes": ["u", "phis", "P0", "Pn", "Rm", "tu", "T", "rx", "ry", "den", "ell", "P"],
    "chain": ["P", "T", "N", "half", "dims"],
    "gore_strip": ["ra", "rb", "Lax", "k", "m", "R0", "R1", "fr", "us", "rul", "clipped",
                   "a2", "b2", "max_error"],
    "_decimate": ["fa", "fb"],
}


def ulps(a, b):
    def key(x):
        i = struct.unpack("<q", struct.pack("<d", x))[0]
        return i if i >= 0 else -(i & 0x7FFFFFFFFFFFFFFF)
    if math.isnan(a) or math.isnan(b):
        return None
    return abs(key(a) - key(b))


def diffs(a, b, path):
    """Every (path, a, b) where the two values part, in order."""
    if isinstance(a, bool) or isinstance(b, bool) or a is None or b is None or \
            isinstance(a, str) or isinstance(b, str):
        if a != b:
            yield path, a, b
        return
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        if repr(float(a)) != repr(float(b)):
            yield path, a, b
        return
    if isinstance(a, dict) and isinstance(b, dict):
        for k in ("o", "ex", "ey", "ez") if "o" in a else sorted(set(a) | set(b)):
            yield from diffs(a.get(k), b.get(k), f"{path}.{k}")
        return
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            yield path + " (length)", len(a), len(b)
        for i, (x, y) in enumerate(zip(a, b)):
            yield from diffs(x, y, f"{path}[{i}]")
        return
    yield path, a, b


def steps_by_key(item):
    seen = {}
    out = []
    for s in item.get("steps", []):
        k = (s["what"], s.get("g"))
        n = seen.get(k, 0)
        seen[k] = n + 1
        out.append(((s["what"], s.get("g"), n), s))
    return out


def main():
    args = [a for a in sys.argv[1:] if a != "--all"]
    every = "--all" in sys.argv[1:]
    py, rs = (json.load(open(p, encoding="utf-8")) for p in args[:2])
    print(f"python {py.get('python')} on {py.get('platform')}, sum: {py.get('sum')}")
    rs_items = {it["name"]: it for it in rs["items"]}
    parted = False
    for it in py["items"]:
        name = it["name"]
        other = rs_items.get(name)
        if other is None:
            print(f"{name}: not in the port's trace")
            parted = True
            continue
        if "error" in it or "error" in other:
            # the Python's job runner puts the item's name before its refusal
            said = it.get("error")
            if isinstance(said, str) and said.startswith(name + ": "):
                said = said[len(name) + 2:]
            if said != other.get("error"):
                print(f"{name}: refusal\n  python: {it.get('error')}\n  port:   {other.get('error')}")
                parted = True
            continue
        rsteps = dict(steps_by_key(other))
        first = None
        counts = []
        for key, s in steps_by_key(it):
            t = rsteps.get(key)
            label = f"{key[0]}" + (f" g{key[1]}" if key[1] is not None else "")
            if t is None:
                counts.append((label, "missing in the port's trace"))
                first = first or (label, "(step)", "present", "missing")
                continue
            n = 0
            for k in ORDER[key[0]]:
                if k not in s and k not in t:
                    continue
                for path, a, b in diffs(s.get(k), t.get(k), k):
                    n += 1
                    if first is None:
                        first = (label, path, a, b)
            counts.append((label, n))
        if first is None:
            print(f"{name}: the same, every value")
            continue
        parted = True
        label, path, a, b = first
        u = ulps(float(a), float(b)) if isinstance(a, (int, float)) and isinstance(b, (int, float)) else None
        print(f"{name}: first parts at {label} {path}")
        print(f"  python: {a!r}\n  port:   {b!r}" + (f"\n  {u} ulp apart" if u is not None else ""))
        for label, n in counts:
            if every or n:
                print(f"    {label}: {n} value(s) differ" if isinstance(n, int) else f"    {label}: {n}")
    sys.exit(1 if parted else 0)


if __name__ == "__main__":
    main()
