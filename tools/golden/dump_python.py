#!/usr/bin/env python3
"""Run the Python engine on a made-up job and dump what it cut, for the Rust golden tests.

    python3 tools/golden/dump_python.py <python engine folder> <job.json> <out.json>
        [--isolated <scratch folder>]

With --isolated the engine's folder is read for its code only (see `isolate`): its data
and out folders and every temporary file are in the scratch folder, and it runs on the
port's neutral standards. The Windows dumps (tools/golden/dump-windows.ps1) run so.

The job file is an engine job: {"job": "...", "items": [...], "standards": {...}}.
"standards" (optional) is deep-merged over the engine's neutral standards file, so a
test can switch on a construction the neutral file leaves off with made-up numbers.

For every item the dump holds either {"error": <kind of refusal>} or the blanks the engine cut
(full precision): name, outline entities (L = line a->b, A = arc centre/radius/start/end
degrees, signed sweep), bend lines and the meta keys the Rust port carries. With
"dxf": true on the job, each item also carries the R12 text the Python writer makes of
its blanks laid side by side.
"""

import copy
import json
import sys


def merge(base, over):
    for k, v in over.items():
        if isinstance(v, dict) and isinstance(base.get(k), dict):
            merge(base[k], v)
        else:
            base[k] = copy.deepcopy(v)


META_KEYS = ("girth", "height", "drive_on", "conn_side", "conn_role", "copy",
             "coil_edge", "face", "throat_r", "heel_r", "sweep_deg", "arc_len",
             "radius", "pocket", "depth_net", "girth_class", "girth_piece",
             "girth_pieces", "girth_net", "girth_total", "face_pc", "face_pcs",
             "face_net", "standing_left", "standing_right", "seam_gender", "rod_holes",
             "rod_holes_by_hand")
#: the meta["item"] keys the Rust port carries (the stock grouping reads gauge and
#: material, the labels the rest)
ITEM_KEYS = ("name", "gauge", "gauge_table", "material", "qty")
#: the label fields of meta["item"], written only when they carry a value (an empty
#: word and a missing one print the same label)
#: each builder's own fields of meta["item"] (the labels print them), written only when
#: the builder gives them
BUILDER_KEYS = ("width", "depth", "length", "diameter", "seam", "end_a", "end_b",
                "construction", "fitting")
LABEL_KEYS = ("piece", "pressure", "location", "liner", "special", "system", "phase",
              "tag", "drawing", "floor", "change_order", "user1", "user2", "spec")

#: the Python's words that name a standards body (an all-capitals word, matched here so
#: no name is written), as the Rust port words them
NEUTRAL_WORDS = ((r"\b[A-Z]{4,}\b S3\.13: ", ""),
                 (r"consult [A-Z]{4,}'s Round Industrial standard",
                  "consult the industrial round duct standard"),
                 (r"shop rule \+ [A-Z]{4,};", "shop rule + the duct construction standard;"),
                 (r"\([A-Z]{4,} Fig\. ", "(the duct construction standard's Fig. "),
                 (r"\b[A-Z]{4,}-TEXT-SOURCED", "TEXT-SOURCED from the duct construction standard"),
                 (r"\b[A-Z]{4,}'s own", "the duct construction standard's own"),
                 (r"exceeds [A-Z]{4,}'s ", "exceeds the duct construction standard's "),
                 (r"[a-z_]+\.py's [A-Z]{4,} sect\.", "the radius elbow's construction-standard sect."),
                 (r"(?<=is )[A-Z]{3}'s ", "the reference catalog's "),
                 (r"no [a-z_]+_standards\.json gauge-floor key", "no gauge-floor key in the standards"),
                 (r"see [a-z_]+_standards\.json bend\._note", "see the standards' bend._note"),
                 (r"\([A-Z]{3} 90 deg shoe tap, ", "(the 90 deg shoe tap, "),
                 (r"deg [A-Z]{4,} gives for ", "deg the duct construction standard gives for "),
                 (r"boot \([A-Z]{3} (?=\d)", "boot (the "),
                 (r"\(shop rule, [A-Z]{4,} (?=\d)", "(shop rule, the duct construction standard "),
                 (r"\([A-Z]{4,} (?=\d+ sec [\d.]+ / shop rule\))", "(the duct construction standard "),
                 (r"not yet a [a-z_]+_standards\.json key — [a-z_]+\.py's own measured",
                  "not yet a standards key - the round damper's own measured"),
                 (r"\(the [A-Z]{4,} 4/4/4 ", "(the duct construction standard's 4/4/4 "),
                 (r"\(shop rule; [A-Z]{4,} flat-pattern ",
                  "(shop rule; the duct construction standard's flat-pattern "),
                 (r"is a name [A-Z][a-z]+ keeps for devices", "is a name the PC keeps for devices"),
                 (r"old binary [A-Z][a-z]+ file \(\.xls\)", "old binary spreadsheet file (.xls)"),
                 (r"open it in [A-Z][a-z]+ and SAVE AS \.xlsx",
                  "open it in your spreadsheet program and save it as .xlsx"),
                 (r"zip is not an? [A-Z][a-z]+ workbook \(no ",
                  "zip is not a spreadsheet workbook (no "))


#: the Python's own name in its sentences (a capitalised word ending in three capitals,
#: matched here so no name is written), as the Rust port words it
PROGRAM_WORDS = ((r"\b[A-Z][A-Za-z]*[A-Z]{3} asks before it changes",
                  "the program asks before it changes"),)
#: a starter spec the Python's standards file ships (its key carries a standards body's
#: name, matched by shape): the port ships none, so a list of specs leaves them out
STARTER_SPEC = r"[a-z]{4,}_[np]\d+(?:_\d+)?"


def _port_ends():
    """The end keys of the port's own neutral standards file."""
    import os
    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, "..", "..", "crates", "engine", "data", "standards.json"),
              encoding="utf-8") as fh:
        return set(json.load(fh).get("ends") or {})


def _python_ends():
    """The end keys of the Python engine's own neutral standards file."""
    from ductlib.params import Standards
    return set(Standards.load().data.get("ends") or {})


def neutral_lists(v):
    """A sentence's lists of standards keys as the port lists them: the Python's starter
    specs left out of "the specs are", and an end the Python's neutral file carries but
    the port's does not (it names a product) left out of "use one of"."""
    import re

    def specs(m):
        keys = [k for k in m.group(1).split(", ") if not re.fullmatch(STARTER_SPEC, k)]
        return "(the specs are: " + (", ".join(keys) or "none - add one in Shop Standards") + ")"
    v = re.sub(r"\(the specs are: ([^)]*)\)", specs, v)
    if "(use one of: " in v:
        drop = _python_ends() - _port_ends()

        def ends(m):
            return "(use one of: " + ", ".join(k for k in m.group(1).split(", ")
                                               if k not in drop) + ")"
        v = re.sub(r"\(use one of: ([^)]*)\)", ends, v)
    return v


def neutral(v):
    """A dumped value with the Python's standards-body, product and program names
    reworded."""
    import re
    if isinstance(v, str):
        for a, b in NEUTRAL_WORDS + PROGRAM_WORDS:
            v = re.sub(a, b, v)
        return neutral_lists(v)
    if isinstance(v, list):
        return [neutral(x) for x in v]
    if isinstance(v, dict):
        return {k: neutral(x) for k, x in v.items()}
    return v


def neutral_footer(objs):
    """A report PDF's objects with the footer's first word (the program's name) written
    "version", as the Rust port writes it."""
    import re
    for o in objs:
        if "stream" in o:
            o["stream"] = re.sub(r"\(\S+ (\S+)  \|  ", r"(version \1  |  ", o["stream"])
    return objs


def use_standin_machines(td):
    """The machine files the Python engine reads: copies of the port's own neutral
    stand-ins (crates/engine/data/machines) in a scratch folder, never the files the
    Python engine ships."""
    import glob
    import os
    import shutil
    from ductlib.cam import machines
    here = os.path.dirname(os.path.abspath(__file__))
    src = os.path.join(here, "..", "..", "crates", "engine", "data", "machines")
    for f in sorted(glob.glob(os.path.join(src, "*.json"))):
        shutil.copy(f, td)
    machines.BUILTIN_DIR = td
    machines._BUILTIN_CACHE = None


def machines_dump(cases, std):
    """The machine files on their own: every machine resolved (the stand-ins and the
    standards' own), their summaries, and per case the standards a job runs with on its
    machine (the cam numbers laid over, the stock picked and its numbers) and each stock
    group's numbers - or the refusal word for word (they name only machine ids)."""
    import copy as _copy
    from ductlib import jobrun
    from ductlib.cam import machines
    from ductlib.params import Standards
    out = []
    for case in cases:
        data = _copy.deepcopy(std.data)
        if "machines" in case:
            data["machines"] = _copy.deepcopy(case["machines"])
        merge(data.setdefault("cam", {}), case.get("cam") or {})
        st = Standards(data)
        rec = {}
        try:
            rec["machines"] = [[k, v] for k, v in machines.all_machines(st).items()]
            rec["list"] = machines.machine_list(st)
            ms = machines.apply_machine(case.get("job") or {}, st)
            m = machines.machine_of(ms)
            if m is None:
                rec["applied"] = None
            else:
                rec["applied"] = {"cam": {k: ms.data["cam"].get(k) for k in CAM_KEYS},
                                  "stock": m.get("_stock"), "nums": m["_stock_nums"],
                                  "word": jobrun._stock_word(ms)}
                rec["groups"] = [machines.group_std(ms, g[0], g[1]).data["_machine"]["_stock_nums"]
                                 for g in case.get("groups") or []]
        except machines.MachineError as e:
            rec["error"] = str(e)
        out.append(rec)
    return out


#: the cam keys a machine lays over the standards
CAM_KEYS = ("coil_width", "sheet_margin", "coil_edge_margin", "part_gap", "max_nest_x",
            "park_x", "park_y")


def ent(e, Line, Arc):
    if isinstance(e, Line):
        return {"t": "L", "a": [e.a.x, e.a.y], "b": [e.b.x, e.b.y]}
    if isinstance(e, Arc):
        return {"t": "A", "c": [e.center.x, e.center.y], "r": e.radius,
                "s": e.start_deg, "e": e.end_deg}
    raise TypeError(type(e).__name__)


def pdf_objects(data):
    """A PDF's objects in order: each one's dictionary text, or its stream's text
    (inflated) - what is compared of a PDF (the compression is each writer's own). An
    image's stream also carries its dictionary, the length written as *."""
    import re
    import zlib
    out = []
    for m in re.finditer(rb"(\d+) 0 obj\n(.*?)\nendobj\n", data, re.S):
        body = m.group(2)
        if b"\nstream\n" in body:
            head, raw = body.split(b"\nstream\n", 1)
            raw = raw.rsplit(b"\nendstream", 1)[0]
            o = {"stream": zlib.decompress(raw).decode("latin-1")}
            if b"/Subtype /Image" in head:
                o["dict"] = re.sub(rb"/Length \d+", b"/Length *", head).decode("latin-1")
            out.append(o)
        else:
            out.append({"dict": body.decode("latin-1")})
    return out


#: the built-in templates' names as the Rust port words them (no stock maker named)
STOCK_NAMES = {"builtin-shop-barcode": "Shop label + Code 39 (5164 sheet)",
               "builtin-5163-compact": "5163 sheet 4 x 2 - compact"}


def designer_dump(templates, recs, td):
    """The label designer: the built-in templates and the job's own, each checked (or
    refused, word for word) and printed with the first label record and the sample
    record, as PDF and in the label printer's language. The template's file tag and
    the names of the built-in stock are written in the Rust port's words."""
    import os
    from ductlib import label_designer as ld
    out = []
    jc = next((r.get("job_color") for r in recs if r.get("job_color")), None)
    some = recs[:1] + [ld.sample_record()]
    for tpl in [dict(t) for t in ld.BUILTIN_TEMPLATES] + templates:
        d = {}
        try:
            v = ld.validate(tpl)
        except ld.LabelTemplateError as e:
            d["error"] = str(e)
            out.append(d)
            continue
        v["format"] = "label-template"
        v["name"] = STOCK_NAMES.get(v["id"], v["name"])
        d["template"] = v
        p = os.path.join(td, "t.pdf")
        ld.write_pdf(some, v, p, job_color=jc)
        with open(p, "rb") as fh:
            d["pdf"] = pdf_objects(fh.read())
        p = os.path.join(td, "t.zpl")
        ld.write_zpl(some, v, p)
        with open(p, encoding="utf-8", newline="") as fh:
            d["zpl"] = fh.read()
        out.append(d)
    return out


def run_dump(job, std):
    """The whole job run the way the program writes it: run_job (notes, item errors,
    sheets with their stock), each sheet's program and file name from its own stock's
    post, the cleanup notes the posts made, each sheet's DXF and the nest report."""
    from ductlib import jobrun
    from ductlib.cam.overkill import clean_sheet
    from ductlib.cam.post_dxf import sheet_dxf
    opts = job["run"] if isinstance(job["run"], dict) else {}
    eng = {k: v for k, v in job.items()
           if k not in ("standards", "standards_replace", "run", "dxf", "nest", "labels",
                        "spec_items")}
    try:
        run = jobrun.run_job(eng, std, skip_failed=bool(opts.get("skip_failed")))
    except Exception as e:  # noqa: BLE001 - a refused job is a golden too
        if opts.get("message"):
            # the run's own refusal word for word (a job with no names in it)
            return {"error": type(e).__name__, "message": str(e)}
        return {"error": type(e).__name__}
    blanks, nested, notes, gauge = run
    # the standards the run used: the job's machine laid over them (the posts read it)
    std = getattr(run, "std", None) or std
    # the notes word for word (an item's own warnings and refusals included), with the
    # Python's names of a standards body, a catalog, a product or itself reworded
    rec = {"notes": [neutral(n) for n in notes],
           "item_errors": [{k: e[k] for k in ("name", "index", "type", "kind")}
                           for e in run.item_errors],
           "gauge": None if gauge is None else str(gauge),
           "material": run.material, "coil_width": nested.coil_width,
           "pieces": [b.name for b in blanks],
           "report": nested.report(), "sheets": []}
    if getattr(run, "coil_line", None):
        # the pieces sheared to length on the coil line, each with the length cut
        from ductlib.coil_line import piece_length
        rec["coil_line"] = [[b.name, piece_length(b, std)] for b in run.coil_line]
    for sh in nested.sheets:
        rec["sheets"].append({
            "stock": sh.stock, "separation_x": sh.separation_x,
            "coil_edge_seps": list(sh.coil_edge_seps), "coil_height": sh.coil_height,
            "remnant": (sh.remnant or {}).get("id"),
            "placements": [[p.blank.name, p.x, p.y, p.blank.meta.get("rot_deg", 0),
                            p.blank.meta.get("flip", 0)] for p in sh.placements]})
        if sh.stock_mode is not None:
            # the machine stock the sheet is cut from
            rec["sheets"][-1].update(stock_mode=sh.stock_mode, stock_width=sh.stock_width,
                                     stock_length=sh.stock_length)
    if opts.get("programs") is False:
        return rec
    try:
        progs, posts = jobrun._job_programs(eng, std, nested, gauge,
                                            str(run.material or "galvanized"))
    except Exception as e:  # noqa: BLE001
        rec["programs_error"] = type(e).__name__
        return rec
    rec["programs"] = [list(p) for p in progs]
    rec["post_notes"] = jobrun._post_notes(posts)
    if isinstance(job.get("labels"), dict):
        # the piece labels of the run: each record (the date fixed), the label
        # printer's language
        import os
        import tempfile
        from ductlib import labels
        recs = labels.label_records(eng, nested, progs, std)
        for r in recs:
            r["date"] = job["labels"]["date"]
        rec["labels"] = recs
        with tempfile.TemporaryDirectory() as td:
            p = os.path.join(td, "x.zpl")
            labels.write_zpl(recs, p)
            # the text as written, its line ends read as "\n" (Windows writes text files
            # with CR LF; the port's printer text is the same text)
            with open(p, encoding="utf-8") as fh:
                rec["zpl"] = fh.read()
            p = os.path.join(td, "x.pdf")
            labels.write_pdf(recs, p)
            with open(p, "rb") as fh:
                rec["pdf"] = pdf_objects(fh.read())
            if job["labels"].get("templates") is not None:
                rec["designer"] = designer_dump(job["labels"]["templates"], recs, td)
    if job.get("coil_files"):
        # the coil line's own files: its rows, batches, CSV, job text, SHEET LENGTH
        # labels (records, printer text, PDF objects) and summary. With no shop name the
        # Python's label foot prints its program's name: written empty, as the Rust port
        # prints the shop's name or nothing
        import os
        import re
        import tempfile
        from ductlib import coil_line as _cl
        rows = _cl.coil_line_rows(eng, run.coil_line, nested, progs, std)
        rec["coil_rows"] = rows
        rec["coil_batches"] = [{k: v for k, v in b.items() if k != "key"}
                               for b in _cl.batches(rows)]
        rec["coil_csv"] = _cl.csv_text(rows)
        rec["coil_txt"] = _cl.job_text(eng, rows)
        recs = _cl.label_records(eng, rows, std)
        rec["coil_labels"] = recs
        rec["coil_summary"] = _cl.summary(rows)
        with tempfile.TemporaryDirectory() as td:
            p = os.path.join(td, "c.zpl")
            _cl.write_label_zpl(recs, p)
            with open(p, encoding="utf-8") as fh:
                rec["coil_zpl"] = fh.read()
            p = os.path.join(td, "c.pdf")
            _cl.write_label_pdf(recs, p)
            with open(p, "rb") as fh:
                objs = pdf_objects(fh.read())
        if not any(r.get("company") for r in recs):
            for o in objs:
                if "stream" in o:
                    o["stream"] = re.sub(r"(0\.45 g /F1 7\.0 Tf \S+ \S+ Td )\([^)]*\)",
                                         r"\1()", o["stream"])
        rec["coil_pdf"] = objs
    if job.get("accessories_dump"):
        # the accessory counts of the items the run cut (each settled by the spec
        # engine and cleaned, as the shop ticket reads them) and the stick cut lists
        from ductlib import accessories, specs
        resolved = []
        names = {str((b.meta.get("item") or {}).get("name", "")) for b in blanks}
        for idx, raw in enumerate(eng.get("items") or []):
            try:
                it = jobrun.validate_item(specs.resolve_item(raw, std, eng)[0], std)
            except Exception:  # noqa: BLE001
                continue
            if str(it.get("name") or jobrun.default_item_name(idx)) in names:
                resolved.append(it)
        rec["accessories"] = neutral(accessories.rollup(resolved, std))
        rec["accessory_cuts"] = neutral(accessories.cut_lists(eng, run, std))
    if isinstance(job.get("report"), dict):
        # the shop ticket's model (the day, time and program version fixed) and the two
        # CSVs; the ticket's first cell names the program, the Rust port writes
        # "Shop ticket" there
        from ductlib import reports
        m = reports.build_model(eng, std, run)
        m.update(date=job["report"]["date"], time=job["report"]["time"],
                 version=job["report"]["version"])
        # the model's words reworded before anything is written of it (a PDF wraps them)
        m = neutral(m)
        rec["report"] = m
        t = reports.shop_ticket_csv(m)
        rec["shop_ticket_csv"] = "Shop ticket," + t.split(",", 1)[1]
        rec["cut_list_csv"] = reports.cut_list_csv(m)
        # the two PDFs of the same model; the footer names the program, the Rust port
        # writes "version" there
        import os
        import tempfile
        reports.APP_VERSION = job["report"]["version"]
        nm = rec["report"]
        with tempfile.TemporaryDirectory() as td:
            p = os.path.join(td, "r.pdf")
            for key, fn in (("shop_ticket_pdf", reports.shop_ticket_pdf),
                            ("cut_list_pdf", reports.cut_list_pdf)):
                fn(nm, p)
                with open(p, "rb") as fh:
                    rec[key] = neutral_footer(neutral(pdf_objects(fh.read())))
    if job.get("pack"):
        # the report pack off the same run (the day, time and version fixed, the words
        # reworded before anything is written): every list's CSV, the pack's PDF and one
        # list's own PDF. The CSVs' first cell names the program: the Rust port writes
        # the list's title there
        import os
        import tempfile
        from ductlib import report_pack, reports
        reports.APP_VERSION = job["report"]["version"]
        pm = report_pack.build(eng, std, run)
        pm["base"].update(date=job["report"]["date"], time=job["report"]["time"],
                          version=job["report"]["version"])
        pm = neutral(pm)
        csvs = {}
        for k in report_pack.PACK_KINDS:
            t = report_pack.csv_text(pm, k)
            csvs[k] = neutral(report_pack.TITLES[k].lower().capitalize() + ","
                              + t.split(",", 1)[1])
        rec["pack_csv"] = csvs
        with tempfile.TemporaryDirectory() as td:
            p = os.path.join(td, "r.pdf")
            for key, kinds in (("pack_pdf", list(report_pack.PACK_KINDS)),
                               ("pack_vanes_pdf", ["vanes"])):
                report_pack.pdf(pm, kinds, p)
                with open(p, "rb") as fh:
                    rec[key] = neutral_footer(neutral(pdf_objects(fh.read())))
    rec["dxfs"] = [sheet_dxf(clean_sheet(sh, std)[0], std, float(nested.coil_width),
                             separation=False) for sh in nested.sheets]
    return rec


#: the old program name at the head of a text file the job writes (a capitalised word
#: ending in three capitals, matched so no name is written), as the Rust port words it
PROGRAM_HEAD = (r"\A[A-Z]{1,2}[a-z]+[A-Z]{3} job ", "AlmostCAM job ")


def write_job_dump(job, std, td_root):
    """The folder a job run writes (jobrun.write_job), file by file: its name and its
    bytes as the shop's PC holds them (a file written in text mode gets CR LF line
    ends), a PDF as its objects. The day printed and the snapshot's time are the job's
    own; files named in "existing" are in the folder before the run (a recut numbers
    itself past them) and are not dumped. With "reprint" the job's labels are reprinted
    (jobrun.write_labels) instead. A text file's first words name the program:
    the Rust port's name is written there."""
    import builtins
    import datetime as _dt
    import os
    import re
    import sys as _sys
    import types
    from ductlib import jobrun, labels, label_designer, coil_line
    wj = job["write_job"]
    eng = {k: v for k, v in job.items()
           if k not in ("standards", "standards_replace", "write_job", "port_standards")}
    mm, dd, yy = (int(x) for x in wj["date"].split("/"))
    gen = _dt.datetime.fromisoformat(wj["generated"])

    class FixedDT(_dt.datetime):
        @classmethod
        def now(cls, tz=None):
            return gen if tz is not None else _dt.datetime(yy, mm, dd, 9, 30)

    class FixedDate(_dt.date):
        @classmethod
        def today(cls):
            return _dt.date(yy, mm, dd)
    fake = types.ModuleType("datetime")
    fake.__dict__.update(_dt.__dict__)
    fake.date = FixedDate
    fake.datetime = FixedDT

    def win_open(file, mode="r", buffering=-1, encoding=None, errors=None, newline=None,
                 *a, **k):
        if "b" not in mode and ("w" in mode or "a" in mode) and newline is None:
            newline = "\r\n"
        return builtins.open(file, mode, buffering, encoding, errors, newline, *a, **k)
    mods = (jobrun, labels, label_designer, coil_line)
    out = os.path.join(td_root, "out")
    os.makedirs(out)
    for f in wj.get("existing") or ():
        with builtins.open(os.path.join(out, f), "w") as fh:
            fh.write("x")
    old_dt, real = jobrun.datetime, _sys.modules["datetime"]
    try:
        jobrun.datetime = FixedDT
        _sys.modules["datetime"] = fake
        for m in mods:
            m.open = win_open
        try:
            if wj.get("reprint"):
                # REPRINT ONE LABEL: the job's own labels of the pieces in "only"
                written = jobrun.write_labels(eng, std, out)
            else:
                written = jobrun.write_job(eng, std, out, skip_failed=bool(wj.get("skip_failed")))
        except Exception as e:  # noqa: BLE001 - a refused job is a golden too
            return {"error": type(e).__name__, "message": neutral(str(e))}
    finally:
        jobrun.datetime = old_dt
        _sys.modules["datetime"] = real
        for m in mods:
            del m.open
    rec = {"written": [os.path.basename(w) for w in written], "files": []}
    for w in written:
        with builtins.open(w, "rb") as fh:
            data = fh.read()
        name = os.path.basename(w)
        if name.endswith(".pdf"):
            objs = pdf_objects(data)
            # a label's foot names the program when the label has no shop name (a NOT CUT
            # label never has one): written empty, as the Rust port prints the shop's name
            # or nothing
            for o in objs:
                if "stream" in o:
                    o["stream"] = re.sub(r"(\(|   )[A-Z]{1,2}[a-z]+[A-Z]{3}\) Tj", r"\1) Tj",
                                         o["stream"])
            rec["files"].append({"name": name, "pdf": objs})
        else:
            text = data.decode("utf-8")
            text = re.sub(PROGRAM_HEAD[0], PROGRAM_HEAD[1], text)
            if name.endswith("-report.txt") or name.endswith("-SKIPPED.txt"):
                text = "\r\n".join(neutral(t) for t in text.split("\r\n"))
            rec["files"].append({"name": name, "text": text})
    return rec


def ui_server(engine):
    """The engine's UI server module (the one beside the engine package whose file name
    ends in "_ui.py"), imported by its file - so the dump names no program."""
    import glob
    import importlib.util
    import os
    path = sorted(glob.glob(os.path.join(engine, "*_ui.py")))[0]
    spec = importlib.util.spec_from_file_location("ui_server", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


#: what the page's options carry that is the running program's, not the standards':
#: the licence state, the standards file's place, the version, whether a folder can be
#: shown, the first-run state and the posts (the port's post ids are its own)
PAGE_ENV_KEYS = ("license", "profile", "version", "can_open_folder", "first_run", "posts")


def set_path(o, path, v):
    """o[path...] = v (a missing set of values on the way is made)."""
    for k in path[:-1]:
        o = o.setdefault(k, {}) if isinstance(o, dict) else o[k]
    o[path[-1]] = copy.deepcopy(v)


def drop_path(o, path):
    for k in path[:-1]:
        o = o[k]
    del o[path[-1]]


def standards_save_dump(cases, ui):
    """POST /api/standards, one case at a time: the standards file in use is the port's
    own neutral file with the case's "current_set" laid over, written to a scratch
    folder; the request is that file
    with the case's "set" and "drop" applied (or the case's "body" as it is). Each
    answer's status and body as json.dumps writes it; on a save, the file written and
    whether the old one was kept as <name>.bak (and is the old file)."""
    import os
    import tempfile
    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, "..", "..", "crates", "engine", "data", "standards.json"),
              encoding="utf-8") as fh:
        port = json.load(fh)
    ui._diag.log_warning = lambda *a, **k: None
    ui._diag.log_exception = lambda *a, **k: None
    out = []
    for case in cases:
        base = copy.deepcopy(port)
        cur = copy.deepcopy(base)
        for path, v in case.get("current_set") or []:
            set_path(cur, path, v)
        if "body" in case:
            body = copy.deepcopy(case["body"])
        else:
            body = copy.deepcopy(base)
            for path, v in case.get("set") or []:
                set_path(body, path, v)
            for path in case.get("drop") or []:
                drop_path(body, path)
        with tempfile.TemporaryDirectory() as td:
            sp = os.path.join(td, "standards.json")
            with open(sp, "w", encoding="utf-8") as fh:
                json.dump(cur, fh, indent=2)
            ui.standards_path = lambda: sp
            res = ui._dispatch("POST", "/api/standards", body)
            rec = {"name": case["name"], "status": res.status,
                   "answer": json.dumps(neutral(res.body))}
            if res.status == 200:
                with open(sp, encoding="utf-8", newline="") as fh:
                    rec["written"] = fh.read()
                bak = sp + ".bak"
                with open(bak, encoding="utf-8") as fh:
                    rec["bak_is_old"] = json.load(fh) == cur
        out.append(rec)
    return out


def descriptors_dump(case):
    """The fitting descriptors on their own: the ids, each expression evaluated (its value
    or the refusal word for word), made-up descriptors validated, the inputs read off made-
    up items, and per item the broken constraints, the warnings and the construction
    picked (its id, or the refusal)."""
    from ductlib import fittings
    out = {"available": fittings.available()}
    out["exprs"] = []
    for expr, values in case.get("exprs") or []:
        try:
            v = fittings.eval_expr(expr, values)
            out["exprs"].append({"value": v})
        except Exception as e:  # noqa: BLE001 - the refusal is the golden
            out["exprs"].append({"error": type(e).__name__, "message": str(e)})
    out["validate"] = []
    for d in case.get("validate") or []:
        try:
            fittings.validate(d, d.get("_as"))
            out["validate"].append({"ok": True})
        except Exception as e:  # noqa: BLE001
            out["validate"].append({"error": type(e).__name__, "message": str(e)})
    out["items"] = []
    for fid, item, requested in case.get("items") or []:
        rec = {}
        try:
            d = fittings.load(fid)
            vals = fittings.input_values(d, item)
            rec["values"] = vals
            rec["bad"] = fittings.check_constraints(d, vals)
            rec["warnings"] = fittings.warnings_for(d, vals)
            rec["pick"] = fittings.pick_construction(d, vals, requested)["id"]
        except Exception as e:  # noqa: BLE001
            rec["error"] = type(e).__name__
            rec["message"] = str(e)
        out["items"].append(rec)
    return out


#: the stores' words as the port writes them: the format words and the saved job's file
#: name end (both carry the program's older name, matched by shape) and the program's
#: name in a sentence
STORE_WORDS = ((r"\b[a-z]+cam-(job|remnants|ui-prefs)\b", r"almostcam-\1"),
               (r"\b[a-z]+cam-label-template\b", "label-template"),
               (r"\.[a-z]{2}job\.json", ".job.json"),
               (r"\ba [A-Z]{2}[a-z]+[A-Z]{3} job\b", "a job of this program"),
               (r"\ba newer [A-Z]{2}[a-z]+[A-Z]{3} \(", "a newer version of this program ("))


def store_neutral(v, root):
    import re
    if isinstance(v, str):
        v = v.replace(root, "<root>")
        for a, b in STORE_WORDS:
            v = re.sub(a, b, v)
        return neutral(v)
    if isinstance(v, list):
        return [store_neutral(x, root) for x in v]
    if isinstance(v, dict):
        return {store_neutral(k, root): store_neutral(x, root) for k, x in v.items()}
    return v


def stores_dump(ops):
    """The stores (saved jobs, remnants, the page's choices) run through a made-up
    sequence of calls in one scratch folder, the clock stopped at 2026-11-30 12:34:56
    UTC and new ids counted (000000000001 ...): each call's answer as json.dumps writes it
    (or its refusal: sentence, kind, status, backup) and every file of the folder after
    it, names and text, the folder written <root>."""
    import datetime as _dt
    import os
    import tempfile
    from ductlib import jobfile, remnants, ui_prefs
    fixed = _dt.datetime(2026, 11, 30, 12, 34, 56, tzinfo=_dt.timezone.utc)

    class _Clock(_dt.datetime):
        @classmethod
        def now(cls, tz=None):
            return fixed if tz is not None else fixed.replace(tzinfo=None)
    jobfile.datetime = _Clock
    remnants.datetime = _Clock
    jobfile.APP_VERSION = "9.9.9"
    count = [0]

    class _Id:
        def __init__(self):
            count[0] += 1
            self.hex = "%012x" % count[0] + "0" * 20
    remnants.uuid.uuid4 = _Id
    out = []
    with tempfile.TemporaryDirectory() as root:
        for op in ops:
            st, name = op["store"], op["op"]
            rec = {"store": st, "op": name}
            try:
                if st == "fs":
                    # a file put in the folder by hand (a damaged job), its name ending
                    # the Python engine's way
                    fn = op["name"].replace(".job.json", jobfile.EXT)
                    with open(os.path.join(root, fn), "w", encoding="utf-8") as fh:
                        fh.write(op["text"])
                    f = lambda: None  # noqa: E731
                elif st == "jobs":
                    f = {"save": lambda: jobfile.save_job(root, op.get("name"), op.get("doc"),
                                                          bool(op.get("overwrite"))),
                         "open": lambda: jobfile.open_job(root, op.get("name"),
                                                          bool(op.get("backup"))),
                         "list": lambda: jobfile.list_jobs(root),
                         "delete": lambda: jobfile.delete_job(root, op.get("name")),
                         "autosave": lambda: jobfile.autosave(root, op.get("doc")),
                         "read_autosave": lambda: jobfile.read_autosave(root)}[name]
                elif st == "remnants":
                    f = {"save": lambda: remnants.save(root, op.get("rec")),
                         "delete": lambda: remnants.delete(root, op.get("id")),
                         "list": lambda: remnants.listing(root),
                         "import": lambda: remnants.import_rows(root, op.get("rows")),
                         "mark_used": lambda: remnants.mark_used(root, op.get("id"), op.get("job")),
                         "find": lambda: remnants.find(root, op.get("id"))}[name]
                elif st == "labels":
                    from ductlib import label_designer as ld
                    lroot = os.path.join(root, "label_templates")
                    os.makedirs(lroot, exist_ok=True)
                    f = {"list": lambda: ld.list_templates(lroot),
                         "save": lambda: ld.save_template(op.get("tpl"), lroot,
                                                          op.get("overwrite", True)),
                         "delete": lambda: ld.delete_template(op.get("id"), lroot)}[name]
                else:
                    f = {"set": lambda: ui_prefs.save(root, op.get("key"), op.get("value")),
                         "import": lambda: ui_prefs.import_prefs(root, op.get("prefs")),
                         "list": lambda: ui_prefs.listing(root)}[name]
                ans = f()
                if st == "labels" and name == "list":
                    # the built-in stock is named the port's way (no stock maker named)
                    for row in ans:
                        if row.get("builtin") and row["id"] in STOCK_NAMES:
                            row["name"] = STOCK_NAMES[row["id"]]
                if st == "jobs" and name == "list":
                    # a file's size as the port writes it (its format word is the port's)
                    for row in ans["jobs"]:
                        with open(os.path.join(root, row["file"]), encoding="utf-8") as fh:
                            row["bytes"] = len(store_neutral(fh.read(), root).encode("utf-8"))
                rec["answer"] = json.dumps(store_neutral(ans, root))
            except (jobfile.JobFileError, remnants.RemnantError, ui_prefs.PrefsError,
                    ValueError) as e:
                rec["error"] = store_neutral(str(e), root)
                rec["kind"] = "labels" if st == "labels" else getattr(e, "kind", "job")
                rec["status"] = getattr(e, "status", 400)
                if getattr(e, "extra", None):
                    rec["backup"] = e.extra.get("backup")
            files = {}
            for d, _dirs, fs in os.walk(root):
                for fn in fs:
                    p = os.path.join(d, fn)
                    with open(p, encoding="utf-8", newline="") as fh:
                        files[os.path.relpath(p, root)] = fh.read()
            rec["files"] = store_neutral({k: files[k] for k in sorted(files)}, root)
            out.append(rec)
    return out


def page_dump(page, std, engine):
    """The page's own data, as the UI server answers it, on the job's standards: each
    endpoint asked for, its answer (minus what belongs to the running program)."""
    import re
    ui = ui_server(engine)
    ui.load_std = lambda: std
    out = {}
    if page.get("options"):
        o = ui._options_payload()
        o = {k: v for k, v in o.items() if k not in PAGE_ENV_KEYS}
        # the layer convention's name is the CAD program's old name: written "cad"
        o["dxf_layers"]["convention"] = re.sub(r"^[a-z]{2}cad$", "cad",
                                               o["dxf_layers"]["convention"])
        out["options"] = neutral(o)
    if page.get("license"):
        # the licence block the page starts from: its keys in order and every value but
        # the two help texts (they name the source file and the switch's old name)
        lic = ui._options_payload()["license"]
        out["license"] = {"keys": list(lic),
                          "values": {k: v for k, v in lic.items() if k not in ("help", "turn_on")}}
    if page.get("fittings"):
        # GET /api/fittings minus the program's version
        res = ui._dispatch("GET", "/api/fittings")
        body = {k: v for k, v in res.body.items() if k != "version"}
        out["fittings"] = {"status": res.status, "answer": json.dumps(neutral(body))}
    if page.get("standards_save"):
        out["standards_save"] = standards_save_dump(page["standards_save"], ui)
    if page.get("spec_resolve"):
        # POST /api/spec_resolve, one request at a time
        ui._diag.log_warning = lambda *a, **k: None
        out["spec_resolve"] = []
        for body in page["spec_resolve"]:
            res = ui._dispatch("POST", "/api/spec_resolve", copy.deepcopy(body))
            out["spec_resolve"].append({"name": (body.get("item") or {}).get("name", "")
                                        if isinstance(body, dict) and isinstance(body.get("item"), dict) else "",
                                        "status": res.status,
                                        "answer": json.dumps(neutral(res.body))})
    if page.get("notch_preview"):
        # POST /api/notch_preview, one connector at a time (named by its key and seam)
        out["notch_preview"] = []
        for body in page["notch_preview"]:
            res = ui._dispatch("POST", "/api/notch_preview", copy.deepcopy(body))
            name = (f"{body.get('key')}/{body.get('seam', '')}" if isinstance(body, dict)
                    else "")
            out["notch_preview"].append({"name": name, "status": res.status,
                                         "answer": json.dumps(neutral(res.body))})
    if page.get("split"):
        # POST /api/split, one item at a time (a plain error is the server's 500 answer;
        # its traceback is not written)
        import io
        ui._diag.log_warning = lambda *a, **k: None
        ui._diag.log_exception = lambda *a, **k: None
        out["split"] = []
        for it in page["split"]:
            err, sys.stderr = sys.stderr, io.StringIO()
            try:
                res = ui._dispatch("POST", "/api/split", copy.deepcopy(it))
            finally:
                sys.stderr = err
            out["split"].append({"name": str(it.get("name", "")) if isinstance(it, dict) else "",
                                 "status": res.status,
                                 "answer": json.dumps(neutral(res.body))})
    if page.get("import_table"):
        # POST /api/jobs/import_table, one table at a time (named by its "name")
        ui._diag.log_warning = lambda *a, **k: None
        out["import_table"] = []
        for body in page["import_table"]:
            body = copy.deepcopy(body)
            name = body.pop("name", "") if isinstance(body, dict) else ""
            res = ui._dispatch("POST", "/api/jobs/import_table", body)
            out["import_table"].append({"name": name, "status": res.status,
                                        "answer": json.dumps(neutral(res.body))})
    if page.get("dxf_parse"):
        # POST /api/dxf/parse, one made-up file at a time (named by its "name"); a plain
        # error is the server's 500 answer, its traceback not written
        import io
        ui._diag.log_warning = lambda *a, **k: None
        ui._diag.log_exception = lambda *a, **k: None
        out["dxf_parse"] = []
        for body in page["dxf_parse"]:
            body = copy.deepcopy(body)
            name = body.pop("name", "") if isinstance(body, dict) else ""
            err, sys.stderr = sys.stderr, io.StringIO()
            try:
                res = ui._dispatch("POST", "/api/dxf/parse", body)
            finally:
                sys.stderr = err
            out["dxf_parse"].append({"name": name, "status": res.status,
                                     "answer": json.dumps(neutral(res.body))})
    if page.get("mesh"):
        # POST /api/mesh, one made-up item at a time (named by its "name"): the answer
        # as one compact line, every float to 8 places (the meshes are large; the test
        # reads points to 1e-7); a plain error is the server's 500 answer
        import io
        ui._diag.log_warning = lambda *a, **k: None
        ui._diag.log_exception = lambda *a, **k: None

        def r9(v):
            if isinstance(v, float):
                return round(v, 8)
            if isinstance(v, list):
                return [r9(x) for x in v]
            if isinstance(v, dict):
                return {k: r9(x) for k, x in v.items()}
            return v
        out["mesh"] = []
        for it in page["mesh"]:
            it = copy.deepcopy(it)
            name = str(it.get("name", "")) if isinstance(it, dict) else ""
            err, sys.stderr = sys.stderr, io.StringIO()
            try:
                res = ui._dispatch("POST", "/api/mesh", it)
            finally:
                sys.stderr = err
            out["mesh"].append({"name": name, "status": res.status,
                                "answer": json.dumps(r9(json.loads(json.dumps(neutral(res.body)))),
                                                     separators=(",", ":"))})
    if page.get("first_run"):
        # the first run in a scratch program folder, the clock stopped at 2026-11-30
        # 12:34:56 UTC: each call's answer and the marker file after it; the program's
        # name in the printed checklist written "AlmostCAM"
        import os
        import re
        import tempfile
        import types
        import datetime as _dt
        fixed = _dt.datetime(2026, 11, 30, 12, 34, 56, tzinfo=_dt.timezone.utc)

        class _Clock(_dt.datetime):
            @classmethod
            def now(cls, tz=None):
                return fixed if tz is not None else fixed.replace(tzinfo=None)
        ui._calib._dt = types.SimpleNamespace(datetime=_Clock, timezone=_dt.timezone)
        out["first_run"] = []
        with tempfile.TemporaryDirectory() as td:
            ui.app_dir = lambda: td
            for op in page["first_run"]:
                flag = bool(op.get("neutral"))
                ui.active_profile_info = lambda: {"neutral": flag}
                rec = {"op": op["op"]}
                if op["op"] == "checklist":
                    res = ui._dispatch("GET", "/api/first_cut_checklist")
                    text = res.body.decode("utf-8")
                    text = re.sub(r"^# \S+ first-cut checklist", "# AlmostCAM first-cut checklist", text)
                    rec["text"] = re.sub(r"ships with \S+: ", "ships with AlmostCAM: ", text)
                elif op["op"] == "payload":
                    rec["answer"] = json.dumps(neutral(ui._first_run_payload()))
                elif op["op"] == "write":
                    with open(os.path.join(td, "first-run.json"), "w", encoding="utf-8") as fh:
                        fh.write(op["text"])
                else:
                    res = ui._dispatch("POST", "/api/first_run", copy.deepcopy(op.get("body")))
                    rec["status"] = res.status
                    rec["answer"] = json.dumps(neutral(res.body))
                mp = os.path.join(td, "first-run.json")
                if os.path.exists(mp):
                    with open(mp, encoding="utf-8", newline="") as fh:
                        rec["marker"] = fh.read()
                out["first_run"].append(rec)
    if page.get("diagnostics"):
        # the diagnostics package's rules: the options without the licence block, the
        # parts it refuses, the log files newest first ("{log}" stands for the log's
        # file name, the port's own written in the answer)
        import os
        import tempfile
        from ductlib import diag
        dg = page["diagnostics"]
        rec = {"options": json.dumps(diag.strip_license(dg["options"]))}
        checks = []
        for name, text in dg["checks"]:
            try:
                diag._check_member(name, text.encode("utf-8"))
                checks.append("")
            except ValueError as e:
                checks.append(str(e))
        rec["checks"] = checks
        with tempfile.TemporaryDirectory() as td:
            for f in dg["logs"]:
                with open(os.path.join(td, f.replace("{log}", diag.LOG_FILE)), "w") as fh:
                    fh.write("x")
            rec["logs"] = [f.replace(diag.LOG_FILE, "{log}") for f in diag.log_files(td)]
        out["diagnostics"] = rec
    if page.get("blank"):
        # POST /api/blank, one item at a time: the status and the answer as json.dumps
        # writes it (names reworded); the server's log lines are not written
        ui._diag.log_warning = lambda *a, **k: None
        ui._diag.log_exception = lambda *a, **k: None
        out["blank"] = []
        for it in page["blank"]:
            res = ui._dispatch("POST", "/api/blank", copy.deepcopy(it))
            out["blank"].append({"name": it.get("name", "") if isinstance(it, dict) else "",
                                 "status": res.status,
                                 "answer": json.dumps(neutral(res.body))})
    return out


def job_standards(job):
    """The standards a golden job runs on: the Python engine's neutral file (or the
    port's own with "port_standards"), the job's "standards" merged over it and its
    "standards_replace" blocks set whole."""
    import os
    from ductlib.params import Standards
    std = Standards.load()
    if job.get("port_standards"):
        here = os.path.dirname(os.path.abspath(__file__))
        std = Standards.load(os.path.join(here, "..", "..", "crates", "engine", "data",
                                          "standards.json"))
    if job.get("standards"):
        merge(std.data, job["standards"])
    for k in job.get("standards_replace") or ():
        std.data[k] = copy.deepcopy((job.get("standards") or {}).get(k, {}))
    return std


def result_meta_dump(this):
    """What every cut item of every golden job (but this one) reports beside its pieces:
    the construction its family names, a straight's face split as resolved and the spec
    engine's report - the page shows them. A refused item is left out."""
    import glob
    import os
    from ductlib import jobrun
    here = os.path.dirname(os.path.abspath(__file__))
    out = []
    for f in sorted(glob.glob(os.path.join(here, "jobs", "*.json"))):
        name = os.path.splitext(os.path.basename(f))[0]
        if name == this:
            continue
        with open(f, encoding="utf-8") as fh:
            job = json.load(fh)
        std = job_standards(job)
        for it in job.get("items") or []:
            try:
                _b, res, _p = jobrun.blanks_for_item(copy.deepcopy(it), std)
            except Exception:  # noqa: BLE001 - a refused item reports nothing
                continue
            m = getattr(res, "meta", None) or {}
            out.append({"job": name, "name": it.get("name", ""),
                        "construction": m.get("construction"),
                        "face_split": m.get("face_split_resolved") or {},
                        "auto": neutral(m.get("auto"))})
    return out


def nest_picture_dump(job, std):
    """The nest picture the command line draws beside a job's programs (cam/preview's
    render, with the CLI's title), its plotting calls recorded in order: each sheet's
    marks (lines, dashed bend lines, names, the separation cut, the coil edges) and its
    title. The plotting library is stood in for, so only what is drawn is compared."""
    import matplotlib.pyplot as plt
    from ductlib import jobrun
    from ductlib.cam import preview

    def pts(xs, ys):
        return [[round(float(x), 8), round(float(y), 8)] for x, y in zip(xs, ys)]

    class Ax:
        def __init__(self):
            self.marks, self.title = [], None

        def plot(self, xs, ys, **kw):
            self.marks.append({"line": pts(xs, ys), "dashed": kw.get("ls") == "--"})

        def text(self, x, y, s, **kw):
            self.marks.append({"text": s, "at": pts([x], [y])[0]})

        def axvline(self, x, **kw):
            self.marks.append({"cut_x": round(float(x), 8)})

        def axhline(self, y, **kw):
            self.marks.append({"edge_y": round(float(y), 8)})

        def set_aspect(self, *a, **kw):
            pass

        def grid(self, *a, **kw):
            pass

        def set_title(self, s, **kw):
            self.title = s

    class Axes:
        def __init__(self, n):
            self.all = [Ax() for _ in range(n)]
            self.flat = self.all

    class Fig:
        title = None

        def suptitle(self, s, **kw):
            Fig.title = s

        def tight_layout(self):
            pass

        def savefig(self, *a, **kw):
            pass

    rec = {}

    def subplots(n, _m, **kw):
        rec["axes"] = Axes(n)
        return Fig(), rec["axes"]

    saved = (plt.subplots, plt.close)
    plt.subplots, plt.close = subplots, (lambda *a: None)
    try:
        _b, nested, _n, _g = jobrun.run_job(job, std)
        name = str(job.get("job", "0000"))
        preview.render(nested, "unused.png", title=f"job {name}")
    finally:
        plt.subplots, plt.close = saved
    return {"title": Fig.title,
            "sheets": [{"title": ax.title, "marks": ax.marks} for ax in rec["axes"].all]}


#: what the isolated dump stopped (each a sentence); a dump with one is not written
REFUSED = []


def isolate(engine, scratch):
    """Run the engine with nothing of its folder read or written but its code.

    For a dump on a PC where the engine's folder is a working program's: an audit hook
    refuses every read in the folder but a code file of the engine package or its UI
    module (and the package's fittings folder - the descriptors and the names list its
    code loads as part of itself), every listing of a folder in it but the package's own folders (imports
    list them), and every write, move, delete and new folder in it; a refusal is kept
    and the dump is not written. The engine's data and out folders and every temporary
    file go to `scratch`, and the standards the engine loads by default are the port's
    own neutral file (crates/engine/data/standards.json), never the engine's."""
    import os
    import tempfile
    root = os.path.normcase(os.path.realpath(engine))
    pkg = os.path.join(root, os.path.normcase("ductlib"))
    descriptors = os.path.join(pkg, "fittings")

    def inside(p, top):
        return p == top or p.startswith(top + os.sep)

    def where(p):
        if isinstance(p, int) or p is None:
            return None
        try:
            return os.path.normcase(os.path.realpath(os.fsdecode(p)))
        except (TypeError, ValueError):
            return None

    def allowed(event, args):
        p = where(args[0]) if args else None
        if p is None or not inside(p, root):
            return True
        if event == "open":
            mode = args[1] if len(args) > 1 and isinstance(args[1], str) else "r"
            flags = args[2] if len(args) > 2 and isinstance(args[2], int) else 0
            if any(c in mode for c in "wax+") or flags & (os.O_WRONLY | os.O_RDWR | os.O_CREAT):
                return False
            top = os.path.dirname(p) in (root, os.path.join(root, "__pycache__"))
            if p.endswith((".py", ".pyc")) and (inside(p, pkg) or top):
                return True
            return inside(p, descriptors) and p.endswith(".json")
        if event in ("os.listdir", "os.scandir"):
            return inside(p, pkg) or p == root
        return False

    watched = {"open", "os.listdir", "os.scandir", "os.mkdir", "os.rename", "os.replace",
               "os.remove", "os.rmdir", "os.chmod", "os.utime", "os.truncate",
               "os.symlink", "os.link", "shutil.copyfile", "shutil.copytree",
               "shutil.rmtree", "shutil.move"}

    def hook(event, args):
        if event in watched and not allowed(event, args):
            what = f"{event} {args[0]!r}"
            REFUSED.append(what)
            raise PermissionError(f"the isolated dump refuses {what}")

    for d in ("data", "out", "tmp"):
        os.makedirs(os.path.join(scratch, d), exist_ok=True)
    tempfile.tempdir = os.path.join(scratch, "tmp")
    sys.addaudithook(hook)
    sys.path.insert(0, engine)
    from ductlib import runtime, params
    os.environ[runtime.DATA_DIR_ENV] = os.path.join(scratch, "data")
    os.environ[runtime.OUT_DIR_ENV] = os.path.join(scratch, "out")
    here = os.path.dirname(os.path.abspath(__file__))
    params._DEFAULT_STANDARDS = os.path.normpath(
        os.path.join(here, "..", "..", "crates", "engine", "data", "standards.json"))
    from ductlib import profiles
    profiles.NEUTRAL_PATH = params._DEFAULT_STANDARDS


#: the --trace recorder: the item being cut and every item's steps, and which `sum`
#: the engine ran on
TRACE = {"item": None, "items": [],
         "sum": "3.12, built in" if sys.version_info >= (3, 12) else "the Python's own"}


def os_name(path):
    import os
    return os.path.splitext(os.path.basename(path))[0]


def _trace_value(v):
    """A local as JSON: numbers, tuples and lists as they are, a frame by its axes, a
    strip by its flat edges; anything else is left out (None)."""
    if isinstance(v, bool) or v is None or isinstance(v, (int, float, str)):
        return v
    if isinstance(v, (list, tuple)):
        return [_trace_value(x) for x in v]
    if all(hasattr(v, a) for a in ("o", "ex", "ey", "ez")):
        return {"o": list(v.o), "ex": list(v.ex), "ey": list(v.ey), "ez": list(v.ez)}
    return None


def install_trace():
    """Record the round reducing bends' intermediate values under their own names (the
    Rust side is crates/engine/tests/trace.rs): each traced function's locals when it
    returns - `flush_nodes` (the offset bend's solve), `Chain.__init__` (the chain),
    `gore_strip` (each gore's cone, rulings, clip and flat strip) and `_decimate` (each
    gore's sampled chords)."""
    from ductlib.patterns.gap2 import gores2 as G
    keep = {
        G.flush_nodes.__code__: ("flush_nodes", ("u", "phis", "P0", "Pn", "Rm", "tu", "T",
                                                  "ell", "rx", "ry", "den", "P")),
        G.Chain.__init__.__code__: ("chain", ()),
        G.gore_strip.__code__: ("gore_strip", ("ra", "rb", "Lax", "k", "m", "R0", "R1", "fr",
                                                "us", "rul", "clipped")),
        G._decimate.__code__: ("_decimate", ()),
    }

    def local(frame, event, arg):
        if event != "return" or TRACE["item"] is None:
            return local
        what, names = keep[frame.f_code]
        loc = frame.f_locals
        # a gore's own index (flush_nodes' last loop leaves a `g` behind: not one)
        rec = {"what": what, "g": loc.get("g") if what == "gore_strip" else None}
        for k in names:
            if k in loc:
                rec[k] = _trace_value(loc[k])
        if what == "flush_nodes" and "P" not in rec and arg is not None:
            rec["P"] = _trace_value(arg[0])  # a single mitre returns its nodes whole
        if what == "chain":
            ch = loc["self"]
            rec.update({"P": _trace_value(ch.P), "T": _trace_value(ch.T),
                        "N": _trace_value(ch.N), "half": _trace_value(ch.half),
                        "dims": _trace_value(ch.dims)})
        elif what == "gore_strip" and arg is not None:
            rec.update({"a2": _trace_value(arg.a2), "b2": _trace_value(arg.b2),
                        "max_error": arg.max_error})
        elif what == "_decimate" and arg is not None:
            rec["fa"], rec["fb"] = _trace_value(arg[0]), _trace_value(arg[1])
            rec["g"] = sum(1 for s in TRACE["item"]["steps"] if s["what"] == "_decimate")
        TRACE["item"]["steps"].append(rec)
        return local

    def call(frame, event, arg):
        if frame.f_code in keep:
            frame.f_trace_lines = False
            return local
        return None

    sys.settrace(call)


def sum_312(iterable, /, start=0):
    """CPython 3.12's built-in `sum`, for a dump run by an older Python.

    From 3.12 on, `sum` adds floats with Neumaier's compensation (the compensation is
    added once at the end, when it is finite and not 0); before 3.12 it added them one
    after the other. The goldens are the engine under 3.12 or newer, and the port's
    `py_sum` is the 3.12 sum, so a dump on an older Python (the PC's 3.10) puts this one
    in place of `builtins.sum` (`--native-sum` keeps the Python's own). The order of the
    adds and the int and generic paths are CPython's: ints add exactly while the result
    is an int; the first float starts the compensated float sum; an int item in it is
    added as a float without compensation; anything else ends it and adds generically."""
    it = iter(iterable)
    result = start
    item = None
    have = False
    if type(result) is int:
        for item in it:
            if type(item) is int or type(item) is bool:
                result = result + item
                continue
            result = result + item
            have = True
            break
        else:
            return result
    if type(result) is float:
        f = result
        c = 0.0
        for item in it:
            if type(item) is float:
                t = f + item
                if abs(f) >= abs(item):
                    c += (f - t) + item
                else:
                    c += (item - t) + f
                f = t
                continue
            if isinstance(item, int) and -(1 << 63) <= item < (1 << 63):
                f += float(item)
                continue
            if c and c - c == 0.0:
                f += c
            result = f + item
            break
        else:
            if c and c - c == 0.0:
                f += c
            return f
    for item in it:
        result = result + item
    return result


def main():
    args = sys.argv[1:]
    scratch = None
    if "--isolated" in args:
        k = args.index("--isolated")
        scratch = args[k + 1]
        del args[k:k + 2]
    trace = None
    if "--trace" in args:
        k = args.index("--trace")
        trace = args[k + 1]
        del args[k:k + 2]
    native_sum = "--native-sum" in args
    if native_sum:
        args.remove("--native-sum")
    if sys.version_info < (3, 12) and not native_sum:
        import builtins
        builtins.sum = sum_312
        TRACE["sum"] = "3.12, the dump's sum_312"
    engine, job_path, out_path = args[0:3]
    if scratch:
        isolate(engine, scratch)
    else:
        sys.path.insert(0, engine)
    if trace:
        install_trace()
    from ductlib import jobrun
    from ductlib.params import Standards
    from ductlib.geometry import Line, Arc
    from ductlib.dxf import write_pattern

    with open(job_path, encoding="utf-8") as fh:
        job = json.load(fh)
    import tempfile
    machine_dir = tempfile.TemporaryDirectory()
    use_standin_machines(machine_dir.name)
    # the job's standards: "port_standards" runs on the Rust port's own neutral file (a
    # job written whole carries its standards in its snapshot, byte for byte);
    # "standards_replace" sets blocks whole (the spec engine's tables: the Python file's
    # own starter set is not the Rust port's, which ships none)
    std = job_standards(job)
    out = {"job": job.get("job", ""), "items": []}
    if job.get("machines") is not None:
        out["machines"] = machines_dump(job["machines"], std)
    if job.get("run") is not None:
        out["run"] = run_dump(job, std)
    if job.get("result_meta"):
        import os
        out["result_meta"] = result_meta_dump(os.path.splitext(os.path.basename(job_path))[0])
    if job.get("stores") is not None:
        out["stores"] = stores_dump(job["stores"])
    if job.get("descriptors") is not None:
        out["descriptors"] = descriptors_dump(job["descriptors"])
    if job.get("page") is not None:
        out["page"] = page_dump(job["page"], std, engine)
    if job.get("nest_picture"):
        out["nest_picture"] = nest_picture_dump(job, std)
    if job.get("write_job") is not None:
        with tempfile.TemporaryDirectory() as td:
            out["write_job"] = write_job_dump(job, std, td)
    for it in job["items"]:
        rec = {"name": it.get("name", "")}
        TRACE["item"] = {"name": rec["name"], "steps": []}
        TRACE["items"].append(TRACE["item"])
        try:
            blanks, _res, _p = jobrun.blanks_for_item(it, std)
        except Exception as e:  # noqa: BLE001 - every refusal is a golden too
            # the kind of refusal and its sentence word for word (names reworded)
            rec["error"] = type(e).__name__
            rec["message"] = neutral(str(e))
            TRACE["item"]["error"] = str(e)
            if getattr(e, "ask", None):
                # a question's ask (what the person can pick) is data, not wording
                rec["ask"] = e.ask
            out["items"].append(rec)
            continue
        rec["blanks"] = []
        if job.get("seam_edges"):
            # which seam edge locks to which
            rec["joints"] = list((getattr(_res, "meta", None) or {}).get("joints") or [])
        # the item's own warnings, word for word (a standards body or catalog reworded)
        rec["warnings"] = neutral(list(_res.warnings))
        if job.get("notes"):
            # the item's own notes word for word (the job notes quote the first)
            rec["notes"] = neutral(list(_res.notes))
        if job.get("rod_notes"):
            # the tie-rod holes' notes among the item's warnings, word for word
            nm = str(it.get("name") or "item") + ": "
            rec["rod_notes"] = [w for w in _res.warnings if w.startswith(nm) and "rod" in w]
        for b in blanks:
            meta = {k: b.meta[k] for k in META_KEYS
                    if k in b.meta and isinstance(b.meta[k], (int, float, str, bool))}
            rec["blanks"].append({
                "name": b.name,
                "closed": b.outline.closed,
                "outline": [ent(e, Line, Arc) for e in b.outline.entities],
                "bend_lines": [[l.a.x, l.a.y, l.b.x, l.b.y] for l in b.bend_lines],
                "meta": meta,
                "item": {k: v for k, v in (b.meta.get("item") or {}).items()
                         if k in ITEM_KEYS or (k in LABEL_KEYS + BUILDER_KEYS
                                               and v not in (None, ""))},
            })
            if b.meta.get("reinforcing"):
                rec["blanks"][-1]["reinforcing"] = neutral(list(b.meta["reinforcing"]))
            if b.meta.get("seam_edges"):
                # what the labels read off the piece's seam map: the kinds of its edges
                rec["blanks"][-1]["seam_kinds"] = sorted({e.get("kind") for e in
                                                          b.meta["seam_edges"]})
                if job.get("seam_edges"):
                    # the seam map itself: every edge's words and its net line, middle and
                    # normal in the piece's frame (what the page's seam words and 3D seam
                    # lines read)
                    rec["blanks"][-1]["seam_edges"] = neutral(b.meta["seam_edges"])
            cuts = list(b.meta.get("coil_edge_notches") or []) + list(b.meta.get("coil_edge_corners") or [])
            if cuts:
                rec["blanks"][-1]["edge_cuts"] = [[ent(e, Line, Arc) for e in h.entities]
                                                  for h in cuts]
            if b.meta.get("holes"):
                rec["blanks"][-1]["holes"] = [[ent(e, Line, Arc) for e in h.entities]
                                              for h in b.meta["holes"]]
        if job.get("kerf"):
            # the kerf offset of each piece's loops, to the scrap side by each half-width:
            # the outline wound clockwise (scrap on its left) and counter-clockwise (on its
            # right), each hole counter-clockwise (scrap on its left)
            from ductlib.cam import kerf as _kerf
            from ductlib.cam.post_base import oriented_entities
            for d, rb in ((d, r) for d in job["kerf"] for r in [rec["blanks"]]):
                for bk, b in zip(rb, blanks):
                    bk.setdefault("kerf", []).append({
                        "cw": [ent(e, Line, Arc) for e in _kerf.offset_closed(
                            oriented_entities(b.outline, "cw"), d, True)],
                        "ccw": [ent(e, Line, Arc) for e in _kerf.offset_closed(
                            oriented_entities(b.outline, "ccw"), d, False)],
                        "holes": [[ent(e, Line, Arc) for e in _kerf.offset_closed(
                            oriented_entities(h, "ccw"), d, True)]
                            for h in b.meta.get("holes") or []]})
        if job.get("dxf"):
            class _R:
                pass
            r = _R()
            r.blanks = blanks
            import tempfile, os
            with tempfile.TemporaryDirectory() as td:
                p = os.path.join(td, "x.dxf")
                write_pattern(r, p)
                with open(p, encoding="utf-8", newline="") as fh:
                    rec["dxf"] = fh.read()
        out["items"].append(rec)
    TRACE["item"] = None
    if isinstance(job.get("geometry"), dict):
        # what the page draws of the whole job (jobrun.job_geometry): every sheet's
        # pieces as polylines, holes, bends, areas, scope tags, leads, stock, programs,
        # notes, the items left out, the machine and the coil line's summary
        eng = {k: v for k, v in job.items()
               if k not in ("standards", "standards_replace", "geometry", "dxf", "nest")}
        try:
            out["geometry"] = neutral(jobrun.job_geometry(
                eng, std, skip_failed=bool(job["geometry"].get("skip_failed"))))
        except Exception as e:  # noqa: BLE001 - a refused job is a golden too
            out["geometry"] = {"error": type(e).__name__, "message": neutral(str(e))}
    if job.get("stock_1d"):
        # the stick optimizer on its own: each case's plan, or its refusal word for word
        from ductlib import stock_1d
        out["stock_1d"] = []
        for case in job["stock_1d"]:
            try:
                out["stock_1d"].append({"plan": stock_1d.optimize(
                    [tuple(c) for c in case["cuts"]], case["cfg"],
                    **({"node_limit": case["node_limit"]} if "node_limit" in case else {}))})
            except stock_1d.StockError as e:
                out["stock_1d"].append({"error": str(e)})
    if job.get("spec_items") is not None:
        # the spec engine on its own: each item settled with the job's defaults (the
        # resolved item with its report), or its refusal word for word
        from ductlib import specs
        eng = {k: v for k, v in job.items()
               if k not in ("standards", "standards_replace", "run", "dxf", "nest",
                            "labels", "spec_items")}
        out["resolved"] = []
        for it in job["items"] + job["spec_items"]:
            try:
                r = specs.resolve_item(it, std, eng)[0]
                out["resolved"].append({"item": neutral(r)})
            except specs.SpecError as e:
                out["resolved"].append({"error": neutral(str(e))})
    if isinstance(job.get("post"), dict):
        # one laid-out sheet: pieces (item index, blank index) moved by (dx, dy), posted
        # by the table's post at the job's gauge
        from ductlib.cam.nest import Sheet, Placement
        from ductlib.cam import get_post
        cut = [jobrun.blanks_for_item(it, std)[0] for it in job["items"]]
        for sh in job["post"]["sheets"]:
            pl = []
            for i, k, dx, dy in sh["pieces"]:
                b = cut[i][k].moved(dx, dy)
                pl.append(Placement(b, dx, dy))
            sheet = Sheet(0, pl, separation_x=sh["separation_x"],
                          coil_edge_seps=list(sh.get("coil_edge_seps") or []))
            post = get_post(std, gauge=sh.get("gauge"), material=sh.get("material"))
            out.setdefault("programs", []).append(post.sheet_program(sheet))
            if job["post"].get("notes"):
                out.setdefault("post_notes", []).append(list(getattr(post, "notes", [])))
    if job.get("code39"):
        # the Code 39 symbol of each text: modules, bars fitted to a width, the
        # decoder's read-back, or the refusal's words (they name no one)
        from ductlib import code39
        out["code39"] = []
        for t in job["code39"]:
            rec = {"text": t}
            try:
                rec["modules"] = [[b, w] for b, w in code39.modules(t)]
                rec["modules_r2"] = [[b, w] for b, w in code39.modules(t, 2.0)]
                rec["total"] = code39.total_units(t)
                rec["bars"] = [[x, w] for x, w in code39.bars(t, 0.25, 3.5)]
                rec["decoded"] = code39.decode_widths([w for _b, w in code39.modules(t)])
            except code39.Code39Error as e:
                rec["error"] = str(e)
            out["code39"].append(rec)
        out["charset"] = code39.CHARSET
    if job.get("qr"):
        # the QR symbol of each text as the labels draw it (error level M, the rest
        # chosen by the encoder): its modules row by row, or that it is a micro symbol
        from ductlib._vendor import segno
        out["qr"] = []
        for t in job["qr"]:
            q = segno.make(t, error="m")
            rec = {"text": t, "micro": q.is_micro, "version": q.version, "error": q.error,
                   "mask": q.mask}
            if not q.is_micro:
                rec["rows"] = ["".join("1" if v else "0" for v in row)
                               for row in q.matrix_iter(scale=1, border=0)]
            out["qr"].append(rec)
    if job.get("nest"):
        # the whole job nested (every piece the items cut, in item order), each sheet's
        # placements (piece, x, y, turn) and cuts, and its program at the job's gauge
        # (a coil-edge piece is cut against the mill edges)
        from ductlib.cam.nest import nest
        from ductlib.cam import get_post
        pieces = []
        for it in job["items"]:
            try:
                pieces += jobrun.blanks_for_item(it, std)[0]
            except Exception:  # noqa: BLE001 - a refused item cuts nothing
                pass
        res = nest(pieces, std)
        post = get_post(std, gauge=str(job.get("gauge") or "24"))
        out["nest"] = []
        for sh in res.sheets:
            rec = {"separation_x": sh.separation_x,
                   "coil_edge_seps": list(sh.coil_edge_seps),
                   "placements": [[p.blank.name, p.x, p.y, p.blank.meta.get("rot_deg", 0)]
                                  for p in sh.placements]}
            rec["program"] = post.sheet_program(sh)
            out["nest"].append(rec)
    if REFUSED:
        sys.exit("not written - the isolated dump stopped the engine from: "
                 + "; ".join(sorted(set(REFUSED))))
    with open(out_path, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(out, fh, indent=1)
        fh.write("\n")
    if trace:
        import platform
        sys.settrace(None)
        with open(trace, "w", encoding="utf-8", newline="\n") as fh:
            json.dump({"family": os_name(job_path), "python": sys.version.split()[0],
                       "platform": platform.platform(), "sum": TRACE["sum"],
                       "items": TRACE["items"]}, fh)
            fh.write("\n")


if __name__ == "__main__":
    main()
