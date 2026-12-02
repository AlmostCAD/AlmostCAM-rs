#!/usr/bin/env python3
"""Writes tools/golden/server/requests.json: the made-up requests of the server golden
(tools/golden/dump_server.py runs them on the Python server, crates/server/tests/server.rs
on the port's).

    python3 tools/golden/server/make_requests.py tools/golden/server/requests.json
"""
import json, sys
S = {"type": "straight_rect", "name": "S-1", "width": 20, "depth": 12, "length": 48, "qty": 2}
S2 = {"type": "straight_rect", "name": "S-1b", "width": "20", "depth": 12, "length": "48", "qty": 1}
# a transition (a seamed radius elbow carries a note naming a standards body, which the
# port words its own way - and a PDF wraps a line by its words)
E = {"type": "transition_rect", "name": "T-1", "width": 20, "depth": 12, "width2": 16, "depth2": 10, "length": 24}
BAD = {"type": "straight_rect", "name": "BAD-1", "width": "abc", "depth": 12, "length": 48}
JOB_A = {"job": "1001", "proj": "Made-up Clinic", "items": [S, E]}
JOB_FAIL = {"job": "1002", "proj": "Made-up Clinic", "items": [S, BAD]}
JOB_ALLBAD = {"job": "1003", "items": [BAD]}
DXF = "  0\nSECTION\n  2\nHEADER\n  9\n$INSUNITS\n 70\n1\n  0\nENDSEC\n  0\nSECTION\n  2\nENTITIES\n  0\nLINE\n  8\nCUT\n 10\n12\n 20\n9\n 30\n0.0\n 11\n2\n 21\n9\n 31\n0.0\n  0\nLINE\n  8\nCUT\n 10\n12\n 20\n3\n 30\n0.0\n 11\n2\n 21\n3\n 31\n0.0\n  0\nLINE\n  8\nCUT\n 10\n2\n 20\n3\n 30\n0.0\n 11\n2\n 21\n9\n 31\n0.0\n  0\nLINE\n  8\nCUT\n 10\n12\n 20\n3\n 30\n0.0\n 11\n12\n 21\n9\n 31\n0.0\n  0\nCIRCLE\n  8\nCUT\n 10\n5\n 20\n6\n 30\n0.0\n 40\n1\n  0\nENDSEC\n  0\nEOF\n"
TPL = {"name": "Made-up shop 4 x 2", "series": {"width": 4, "height": 2, "rows": 5, "columns": 2, "left": 0.15625, "top": 0.5}, "fields": [{"kind": "field", "key": "num", "x": 0.1, "y": 0.1, "w": 1, "h": 0.4, "size": 24, "bold": True}, {"kind": "field", "key": "proj", "x": 1.2, "y": 0.1, "w": 2.6, "h": 0.2, "size": 10, "show_label": True}, {"kind": "code39", "x": 0.1, "y": 1.0, "w": 2.2, "h": 0.5, "human": True}, {"kind": "box", "x": 0.05, "y": 0.05, "w": 3.9, "h": 1.9}]}
TAKEOFF = {"job": {"name": "Made-up Clinic / Level 2", "source_files": ["m-201.pdf"], "created": "2026-11-01"},
           "duct_runs": [{"id": "SA-1", "size": "20x12", "polyline_ft": [[0, 0], [30, 0], [30, 12.5]], "service": "SA", "source_sheet": "M-201", "confidence": "confirmed", "floor": "2"},
                         {"id": "RA-2", "size": "12Ø", "length_ft": 7.25, "confidence": "review", "lane": "B"},
                         {"id": "X-3", "size": "big", "confidence": "confirmed"},
                         {"id": "Y-4", "size": "10x8", "confidence": "rejected", "source_sheet": "M-202"},
                         {"id": "Z-5", "size": "10x8", "length_in": 0},
                         5],
           "rooms": [{}, {}], "equipment": []}
UI = {"index.html": "<!doctype html>\n<title>made-up page</title>\n<script src=\"app.js\"></script>\n",
      "classic.html": "<!doctype html>\n<title>made-up classic page</title>\n",
      "app.js": "console.log('made-up');\n", "style.css": "body { color: #222; }\n",
      "vendor/lib.js": "var lib = 1;\n", "img/icon.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n",
      "data/list.json": "{\"a\": [1, 2]}\n", "notes.txt": "not served\n"}
UI_B64 = {"img/logo.png": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYGD4DwABBAEAwS2OUAAAAABJRU5ErkJggg==",
          "fonts/a.woff2": "d09GMgABAAAAAA=="}
TAXONOMY = {"version": 1, "families": [{"name": "Straight duct", "aliases": ["straight", "duct run"]}, {"name": "Radius elbow", "aliases": ["elbow"]}]}

def g(path, **k): return dict(method="GET", path=path, **k)
def p(path, body=None, **k):
    d = dict(method="POST", path=path, **k)
    if body is not None or "raw" not in k:
        d["body"] = body
    return d

OPT_IGNORE = ["license", "posts"]
classic = [
    g("/"), g("/index.html"), g("/classic"), g("/app.js?v=2"), g("/style.css"), g("/vendor/lib.js"),
    g("/img/logo.png"), g("/img/icon.svg"), g("/data/list.json"), g("/fonts/a.woff2"),
    g("/notes.txt"), g("/missing.js"), g("/../ductlib/shop_standards.json"), g("/favicon.ico"),
    dict(method="PUT", path="/api/options"), dict(method="DELETE", path="/x"),
    g("/api/nothing"), p("/api/nothing", {}), p("/api/blank", raw="{bad json"),
    g("/api/options", ignore=OPT_IGNORE), g("/api/standards"), g("/api/fittings"), g("/api/taxonomy"),
    g("/api/first_cut_checklist"),
    p("/api/first_run", {"done": True, "company": "Made-up Sheet Metal"}),
    g("/api/options", ignore=OPT_IGNORE),
    p("/api/first_run", {"done": False}),
    p("/api/blank", S), p("/api/blank", BAD), p("/api/blank", [1, 2]), p("/api/blank", raw=""),
    p("/api/mesh", S),
    p("/api/split", {"type": "straight_rect", "name": "BIG", "width": 130, "depth": 20, "length": 59, "construction": "two_L"}),
    p("/api/spec_resolve", {"item": {"type": "straight_rect", "name": "A", "width": 20, "depth": 12, "length": 48, "gauge": "auto"}}),
    p("/api/notch_preview", {"key": "s_and_drive"}), p("/api/notch_preview", {"key": "nope"}),
    p("/api/dxf/parse", {"text": DXF}), p("/api/dxf/parse", {}),
    p("/api/jobs/import_table", {"text": "Fitting\tSize\tQty\tGauge\nRect straight\t20x12x48\t2\t24ga\n90 elbow\t16x10\t1\t\nwidget\t20x12\t1\t\n"}),
    p("/api/preview", JOB_A), p("/api/preview", JOB_FAIL), p("/api/preview", JOB_ALLBAD), p("/api/preview", [1]),
    p("/api/preview", {"job": "x" * 70, "items": []}), p("/api/preview", {"job": "1009"}),
    p("/api/generate", JOB_FAIL), p("/api/generate", JOB_ALLBAD), p("/api/generate", {"job": "a/b", "items": [S]}),
    p("/api/generate", JOB_A), p("/api/generate", dict(JOB_FAIL, skip_failed=True)),
    p("/api/generate", dict(JOB_A, only=[{"item": "T-1", "piece": None}])),
    g("/api/job_files?job=1001", sort=True), g("/api/job_files?job=9999"), g("/api/job_files?job=a%2Fb"),
    g("/api/download?f=1001/1001-001.cnc"), g("/api/download?f=1001/1001-job.json"),
    g("/api/download?f=1001/1001-labels.pdf"), g("/api/download?f=1001/1001-labels.zpl"),
    g("/api/download?f=1001/1001-report.txt"), g("/api/download?f=1001/1001-001.dxf"),
    g("/api/download?f=1002/1002-SKIPPED.txt"), g("/api/download?f=1001/1001-RC1-001.cnc"),
    g("/api/download?f=../x"), g("/api/download?f=1001/none.cnc"), g("/api/download"),
    p("/api/report", {"job": JOB_A}), p("/api/report", {"job": JOB_A, "kind": "cut_list", "format": "csv"}),
    p("/api/report", {"job": JOB_A, "kind": "fitting_count", "format": "csv"}),
    p("/api/report", {"job": JOB_A, "kind": "metal_by_gauge", "format": "pdf"}),
    p("/api/report", {"job": JOB_A, "kind": "nope"}), p("/api/report", {"job": {"job": "1001"}}),
    g("/api/download?f=1001/1001-shop-ticket.pdf"), g("/api/download?f=1001/1001-cut-list.csv"),
    g("/api/download?f=1001/1001-fitting-count.csv"), g("/api/download?f=1001/1001-metal-by-gauge.pdf"),
    p("/api/labels", {"job": JOB_A, "only": [{"item": "T-1", "piece": None, "copies": 2}]}),
    p("/api/labels", {"job": JOB_A, "only": [{"item": "NOPE"}]}), p("/api/labels", {"job": JOB_A}),
    g("/api/label_templates"), g("/api/label_templates/get?id=builtin-shop-barcode"), g("/api/label_templates/get?id=nope"),
    p("/api/label_templates/save", {"template": TPL}), p("/api/label_templates/save", {"template": TPL, "overwrite": False}),
    g("/api/label_templates"), g("/api/label_templates/get?id={{SAVED_TPL}}"),
    p("/api/label_preview", {"template": "builtin-shop-barcode"}),
    p("/api/label_preview", {"template": "{{SAVED_TPL}}", "job": JOB_A, "max": 2}),
    p("/api/label_templates/delete", {"id": "{{SAVED_TPL}}"}), p("/api/label_templates/delete", {"id": "{{SAVED_TPL}}"}),
    p("/api/label_templates", {}),
    g("/api/jobs"),
    p("/api/jobs/save", {"name": "Made-up A", "doc": {"job": "1001", "items": [S]}}),
    p("/api/jobs/save", {"name": "Made-up A", "doc": {"job": "1001", "items": [S]}}),
    p("/api/jobs/save", {"name": "Made-up A", "doc": {"job": "1001", "items": [S, E]}, "overwrite": True}),
    p("/api/jobs/save", {"name": "../x", "doc": {}}), p("/api/jobs/save", {"name": "B", "doc": [1]}),
    g("/api/jobs"), g("/api/jobs/open?name=Made-up+A"), g("/api/jobs/open?name=Made-up%20A&backup=1"), g("/api/jobs/open?name=Nope"),
    p("/api/jobs/autosave", {"doc": {"job": "1001", "items": [E], "name": "auto"}}), g("/api/jobs/autosave"),
    p("/api/jobs/autosave", {"doc": None}), g("/api/jobs/autosave"),
    p("/api/jobs/delete", {"name": "Made-up A"}), p("/api/jobs/delete", {"name": "Made-up A"}),
    p("/api/jobs/import", {"job": "1001", "items": [S, BAD]}), p("/api/jobs/import", TAKEOFF),
    p("/api/jobs/import", {"text": json.dumps({"job": "1005", "items": [E]})}),
    p("/api/jobs/import", {"text": "{nope"}), p("/api/jobs/import", [1]),
    p("/api/jobs/compare", {"pairs": [{"name": "same", "a": S, "b": S2}, {"name": "refused", "a": S, "b": BAD}, {"name": "differ", "a": S, "b": dict(S, width=22)}]}),
    p("/api/jobs/compare", {"pairs": "x"}),
    g("/api/remnants"),
    p("/api/remnants/save", {"w": 30, "len": 48, "gauge": "24", "note": "made-up"}),
    p("/api/remnants/save", {"w": 0}),
    p("/api/remnants/import", {"remnants": [{"w": 20, "len": 30, "gauge": "22", "date": "01/02/2026"}, {"w": "x"}]}),
    g("/api/remnants"),
    p("/api/remnants/delete", {"id": "{{REMNANT_A}}"}), p("/api/remnants/delete", {"id": "nope"}),
    p("/api/generate", {"job": "1004", "items": [S], "start_remnant": {"id": "{{REMNANT_B}}", "w": 20, "len": 30, "gauge": "22", "material": "galvanized"}}),
    g("/api/remnants"),
    g("/api/ui_prefs"), p("/api/ui_prefs/set", {"key": "favs", "value": ["Straight duct", "Radius elbow"]}),
    p("/api/ui_prefs/set", {"key": "nope", "value": 1}),
    p("/api/ui_prefs/import", {"prefs": {"favs": ["Transition"], "fit_density": "L"}}), g("/api/ui_prefs"),
    p("/api/fillers/shop_list", {"parts": [{"name": "Plate", "max": "3.7", "item": {"type": "blank", "width": 6, "length": 6}}], "on": True}),
    p("/api/fillers/shop_list", {"parts": [{"name": "x"}]}), p("/api/fillers/shop_list", {"parts": "x"}),
    g("/api/standards"),
    p("/api/standards", body_from={"answer": "STANDARDS", "set": [[["cam", "part_gap"], 0.5]]}),
    p("/api/standards", body_from={"answer": "STANDARDS", "set": [[["cam", "part_gap"], -1]]}),
    p("/api/standards", [1]),
    g("/api/standards"),
    g("/api/diagnostics"), g("/api/download?f={{DIAG}}"),
    p("/api/open_folder", {"where": "jobs"}), p("/api/open_folder", {"rel": "../.."}),
    p("/api/open_folder", {"rel": "nothing"}), p("/api/open_folder", {"rel": "1001"}),
]
# what later requests refer to: an earlier answer's value, by the request's index
refs = {}
def idx(pred):
    return next(i for i, r in enumerate(classic) if pred(r))
refs["SAVED_TPL"] = [idx(lambda r: r["path"] == "/api/label_templates/save"), "id"]
rs = idx(lambda r: r["path"] == "/api/remnants/save")
refs["REMNANT_A"] = [rs, "remnant.id"]
refs["REMNANT_B"] = [idx(lambda r: r["path"] == "/api/remnants/import"), "remnants.0.id"]
refs["STANDARDS"] = [next(i for i, r in enumerate(classic) if i > rs and r["path"] == "/api/standards" and r["method"] == "GET"), ""]
refs["DIAG"] = [idx(lambda r: r["path"] == "/api/diagnostics"), "rel"]

hosted = [
    g("/api/options", ignore=OPT_IGNORE), g("/api/standards"),
    p("/api/generate", {"job": "2001", "proj": "Made-up Annex", "items": [S]}),
    g("/api/job_files?job=2001", sort=True), g("/api/download?f=2001/2001-labels.pdf"),
    p("/api/jobs/save", {"name": "Hosted", "doc": {"job": "2001", "items": [S]}}), g("/api/jobs"),
    p("/api/first_run", {"done": True}), g("/api/label_templates"),
    p("/api/remnants/save", {"w": 30, "len": 48, "gauge": "24"}),
    p("/api/open_folder", {"rel": "../.."}),
]
spec = {
    "about": "Made-up requests the classic page's server answers; tools/golden/dump_server.py runs them against the Python engine's server, crates/server/tests/server.rs against the port's.",
    "ui": UI, "ui_b64": UI_B64, "taxonomy": TAXONOMY,
    "profile_overlay": {"company": {"name": "Made-up Sheet Metal"}},
    "sessions": [
        {"name": "classic", "hosted": False, "profile": False, "requests": classic, "refs": refs},
        {"name": "hosted", "hosted": True, "profile": True, "requests": hosted, "refs": {}},
    ],
}
json.dump(spec, open(sys.argv[1], "w"), indent=1)
print(len(classic), len(hosted))
