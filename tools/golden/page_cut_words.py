"""The classic page's Cut Programs words (index.html renderVals: progStock, progSum, the list meta),
applied to the Python engine's own job geometry. Prints JSON {job: [[name, meta, stock, sum], ...]}."""
import json, math, sys, copy
root = sys.argv[1]
std0 = json.load(open(root + "/crates/engine/data/standards.json"))
def merge(a, b):
    for k, v in b.items():
        if isinstance(v, dict) and isinstance(a.get(k), dict): merge(a[k], v)
        else: a[k] = v
def rnd(x): return math.floor(x + 0.5)
def frac(v):
    n = rnd(v * 16); w = n // 16; r = n % 16
    if not r: return "%d\"" % w
    d = 16
    while r % 2 == 0: r //= 2; d //= 2
    return (("%d-" % w) if w else "") + "%d/%d\"" % (r, d)
out = {}
for name in sys.argv[2:]:
    raw = json.load(open("%s/tools/golden/jobs/%s.json" % (root, name)))
    std = copy.deepcopy(std0)
    if raw.get("standards"): merge(std, raw["standards"])
    cam = std["cam"]
    g = json.load(open("%s/crates/engine/tests/golden/%s.json" % (root, name)))["geometry"]
    side = cam.get("sheet_margin", 0); edge = cam.get("coil_edge_margin", side); sepgap = cam.get("separation_gap", side)
    W = g["coil_width"]; lo, hi = edge, W - edge
    M = g.get("machine") or {}
    mn = M.get("stock_nums") or {}
    if (mn.get("width") or 0) > 0:
        mside = mn.get("margin", side); medge = mn.get("edge_margin", mside)
        W = mn["width"]; lo, hi = medge, W - medge
    rows = []
    for i, p in enumerate(g["programs"]):
        sh = g["sheets"][i]
        pl = sh["placements"]
        maxX = max([q["bbox"][2] for q in pl]) if pl else side
        last = None
        for q in pl:
            if last is None or q["bbox"][2] > last["bbox"][2]: last = q
        lead = 0 if last and (last["bbox"][3] - last["bbox"][1]) >= W - 0.3 else sepgap
        sepX = max(sh["separation_x"], maxX + lead)
        gg = str(sh["gauge"]); matKey = sh["material"]; mat = matKey.replace("_", " ").upper()
        feed = sh["feed"] if (sh.get("feed") or 0) > 0 else 0
        eng = feed > 0
        area = 0; total = 0
        for q in pl:
            pts = q["pts"]; a2 = 0
            for k in range(len(pts)):
                u = pts[k]; v = pts[(k + 1) % len(pts)]
                a2 += u[0] * v[1] - v[0] * u[1]
                total += math.hypot(v[0] - u[0], v[1] - u[1])
            area += abs(a2) / 2
        pierces = len(pl) + 1; total += hi - lo
        t = total / feed + pierces * 1.5 / 60 if feed > 0 else None
        stockL = sh.get("stock_length") or 0
        remL = (sh.get("remnant") or {}).get("len", 0)
        usedL = remL or stockL or sepX
        shW = sh.get("coil_height") or sh.get("stock_width") or W
        util = rnd(100 * area / (shW * usedL)) if usedL > 0.5 else 0
        meta = "%d parts · %s · %d%% util" % (len(pl), frac(sepX), util)
        mp = (" " + mat) if mat else ""
        stock = "%s ga%s" % (gg, mp) + ((" · F%d" % rnd(feed)) if feed > 0 else "") + " · %d pierce%s" % (pierces, "" if pierces == 1 else "s") + ((" · ~%.1f min" % t) if t is not None else "")
        fs = ("feed %d in/min" % rnd(feed)) if feed > 0 else "no feed set for this gauge"
        parts = ["%s ga%s" % (gg, mp), fs, "%d pierce%s" % (pierces, "" if pierces == 1 else "s"), ("~%.1f min of torch time" % t) if t is not None else "", M.get("label", "")]
        rows.append([p["name"], meta, stock, " · ".join(x for x in parts if x)])
    out[name] = rows
json.dump(out, sys.stdout, indent=1, ensure_ascii=True)
