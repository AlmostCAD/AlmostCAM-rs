#!/usr/bin/env python3
"""The server golden: the Python engine's UI server answers the made-up requests of
tools/golden/server/requests.json, and each answer is written (as the Rust port's test
compares it) to crates/server/tests/golden/server.json.

    python3 -I tools/golden/dump_server.py <python engine folder> \\
        tools/golden/server/requests.json crates/server/tests/golden/server.json

Each session runs the server from a scratch copy of the engine folder (the server module
and the engine package - never the jobs, out or profile folders): the page's files are the
spec's made-up ones, the neutral standards and the fitting names list are the port's own
and the spec's, a hosted session names a data folder and an out folder, a profile session
puts a made-up shop profile where the program looks for one. The server is started with
`python3 -I` on a free port on 127.0.0.1 and stopped by its process id.

What an answer is compared by: its status, content type, download name and caching; a
JSON body as its value, a text body as its text, a PDF as its objects (each stream
inflated), a zip as its members' names, any other body as base64. Then, the same on both
sides: the session's folders written <root> / <data> / <out>, times, days, file stamps
and clock times written <time> / <date> / <stamp> / <clock>, a file's time <mtime>, a
PDF's or zip's size <size>, the program's version <version>, a remnant's id <id1>
<id2> ... in the order they first appear, and the reason a JSON parser gives after "bad
request body: " / "not valid JSON - " written <reason>. On the Python's side only, the
Python's own words are written the port's way (the program's name, a standards body's,
the label stock maker's, the saved jobs' format words - by pattern, so none is written
here)."""

import base64
import copy
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)


# ---------------------------------------------------------------------------------------
# the rules both sides apply (the Rust test applies the same ones)
# ---------------------------------------------------------------------------------------
TIME = re.compile(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)?")
# a day anywhere, the labels' ^FD11/30/2026 too (no word boundary before it)
DATE = re.compile(r"(?<![\d/])\d\d/\d\d/\d{4}(?![\d/])")
STAMP = re.compile(r"\b\d{8}-\d{6}\b")
CLOCK = re.compile(r"\b\d{1,2}:\d\d [AP]M\b")
# a report's day and time are set right-aligned: where they start rests on the time's width
DATED_AT = re.compile(r"[\d.]+ ([\d.]+ Td \(<date>   <clock>\))")
VERSION_WORD = re.compile(r"\bversion \d+(?:\.\d+)+\b")
COIL = re.compile(r"(sheet \d+: \d+ piece\(s\), )[^,\r\n]* of coil")
REASON = re.compile(r"(bad request body: |not valid JSON - ).*$", re.S)
HEX12 = re.compile(r"^[0-9a-f]{12}$")


def collect_ids(v, ids):
    """Remnant ids (12 hex digits under an "id" key) in the order they first appear."""
    if isinstance(v, dict):
        for k, x in v.items():
            if k == "id" and isinstance(x, str) and HEX12.match(x) and x not in ids:
                ids.append(x)
            collect_ids(x, ids)
    elif isinstance(v, list):
        for x in v:
            collect_ids(x, ids)


def common_text(s, folders, ids):
    for f, word in folders:
        s = s.replace(f, word)
    for k, i in enumerate(ids):
        s = s.replace(i, "<id%d>" % (k + 1))
    s = TIME.sub("<time>", s)
    s = STAMP.sub("<stamp>", s)
    s = DATE.sub("<date>", s)
    s = CLOCK.sub("<clock>", s)
    s = DATED_AT.sub(r"<x> \1", s)
    s = COIL.sub(lambda m: m.group(1) + "<coil> of coil", s)
    s = VERSION_WORD.sub("version <version>", s)
    return REASON.sub(lambda m: m.group(1) + "<reason>", s)


def common_json(v, folders, ids, version):
    if isinstance(v, str):
        return common_text(v, folders, ids)
    if isinstance(v, list):
        return [common_json(x, folders, ids, version) for x in v]
    if isinstance(v, dict):
        out = {}
        for k, x in v.items():
            if k == "mtime" and isinstance(x, (int, float)):
                out[k] = "<mtime>"
            elif k == "size" and isinstance(x, int) and re.search(r"\.(pdf|zip)$|-report\.txt$", str(v.get("name") or v.get("file") or "")):
                out[k] = "<size>"
            elif k in ("version", "app_version", "almostcam") and x == version:
                out[k] = "<version>"
            else:
                out[common_text(k, folders, ids)] = common_json(x, folders, ids, version)
        return out
    return v


# ---------------------------------------------------------------------------------------
# the Python's own words, written the port's way
# ---------------------------------------------------------------------------------------
def python_words(profile_name):
    """(pattern, replacement) pairs for the Python's sentences and file names."""
    import dump_python as dp
    words = [(r"\b[a-z]+-diagnostics-", "almostcam-diagnostics-"),
             (r"logs/[a-z]+\.log", "logs/almostcam.log"),
             (r"\b[A-Z][a-z]{4} (\d{4}) - ", r"\1 sheet - ")]
    words += list(dp.STORE_WORDS)
    if profile_name:
        words.append((re.escape(profile_name), "made-up-shop"))
    # the program's own name (a capitalised word ending in three capitals)
    words.append((r"\b[A-Z]{1,2}[a-z]+[A-Z]{3}\b", "AlmostCAM"))
    return words


def python_text(s, words):
    import dump_python as dp
    for a, b in words:
        s = re.sub(a, b, s)
    return dp.neutral(s)


def python_json(v, words, stock_names):
    if isinstance(v, str):
        return python_text(v, words)
    if isinstance(v, list):
        return [python_json(x, words, stock_names) for x in v]
    if isinstance(v, dict):
        out = {python_text(k, words): python_json(x, words, stock_names) for k, x in v.items()}
        if out.get("id") in stock_names and "name" in out:
            out["name"] = stock_names[out["id"]]
        if isinstance(out.get("presets"), dict):
            # the label stock's keys name its maker (a word and the stock number)
            out["presets"] = {re.sub(r"^[a-z]{5}(\d{4})$", r"sheet\1", k): x for k, x in out["presets"].items()}
        if isinstance(out.get("dxf_layers"), dict):
            out["dxf_layers"]["convention"] = re.sub(r"^[a-z]{2}cad$", "cad", out["dxf_layers"]["convention"])
        return out
    return v


def feet_inches(v):
    """A length as the port's report writes it: feet and inches to the sixteenth."""
    import math

    def shop(x):
        n = int(math.floor(abs(x) * 16 + 0.5))
        w, r = divmod(n, 16)
        if not r:
            t = str(w)
        else:
            d = 16
            while r % 2 == 0:
                r //= 2
                d //= 2
            t = f"{w}-{r}/{d}" if w else f"{r}/{d}"
        return t + '"'
    ft = math.floor(v / 12)
    return f"{ft}' {shop(v - ft * 12)}" if ft >= 1 else shop(v)


def python_file_text(t, words):
    """A text file the Python wrote, in the port's words: the program's name heading it,
    the coil of a report's sheet lines in feet and inches (the port's deviation, on
    purpose), every line reworded."""
    import dump_python as dp
    t = re.sub(dp.PROGRAM_HEAD[0], dp.PROGRAM_HEAD[1], t)
    t = re.sub(r'(?m)^(sheet \d+: \d+ piece\(s\), )([\d.]+)" of coil',
               lambda m: m.group(1) + feet_inches(float(m.group(2))) + " of coil", t)
    # a list's title line names the program: written as the port titles it
    t = re.sub(r"(?m)^(\ufeff?)[A-Z]{1,2}[a-z]+[A-Z]{3} ([a-z])(?=[a-z ]*,)",
               lambda m: m.group(1) + m.group(2).upper(), t)
    return "\r\n".join(python_text(x, words) for x in t.split("\r\n"))


TEXT_FILES = (".txt", ".cnc", ".dxf", ".json", ".zpl", ".csv")


def file_sizes(v, out, words):
    """A listed text file's size as its text in the port's words weighs (the file read
    off the out folder as the answer was given)."""
    if isinstance(v, list):
        for x in v:
            file_sizes(x, out, words)
    elif isinstance(v, dict):
        rel = v.get("rel")
        if isinstance(rel, str) and isinstance(v.get("size"), int) and rel.lower().endswith(TEXT_FILES):
            p = os.path.join(out, rel)
            if os.path.isfile(p):
                with open(p, "rb") as fh:
                    data = fh.read()
                bom = data.startswith(b"\xef\xbb\xbf")
                text = python_file_text(data.decode("utf-8-sig" if bom else "utf-8"), words)
                v["size"] = len(text.encode("utf-8")) + (3 if bom else 0)
        for x in v.values():
            file_sizes(x, out, words)


def job_bytes(v, data, words):
    """A saved job's size as its file in the port's words weighs."""
    import dump_python as dp
    for row in (v.get("jobs") or []) if isinstance(v, dict) else []:
        p = os.path.join(data, "jobs", row.get("file") or "")
        if os.path.isfile(p):
            with open(p, encoding="utf-8") as fh:
                t = fh.read()
            for a, b in dp.STORE_WORDS:
                t = re.sub(a, b, t)
            row["bytes"] = len(t.encode("utf-8"))


def python_pdf(objs):
    """A label's foot that names the program written empty, a report's footer's first
    word written "version" (the port prints the shop's name or nothing, and its own
    footer)."""
    import dump_python as dp
    for o in objs:
        if "stream" in o:
            o["stream"] = re.sub(r"(\(|   )[A-Z]{1,2}[a-z]+[A-Z]{3}\) Tj", r"\1) Tj", o["stream"])
    return dp.neutral_footer(objs)


# ---------------------------------------------------------------------------------------
# talking to the server
# ---------------------------------------------------------------------------------------
def send(port, method, path, body=None):
    """One request on its own connection -> (status, headers {lower name: value}, body)."""
    s = socket.create_connection(("127.0.0.1", port), timeout=900)
    head = f"{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
    if body is not None:
        head += f"Content-Type: application/json\r\nContent-Length: {len(body)}\r\n"
    s.sendall((head + "Connection: close\r\n\r\n").encode("latin-1") + (body or b""))
    data = b""
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    s.close()
    raw_head, _, payload = data.partition(b"\r\n\r\n")
    lines = raw_head.decode("latin-1").split("\r\n")
    status = int(lines[0].split()[1])
    headers = {}
    for ln in lines[1:]:
        k, _, v = ln.partition(":")
        headers[k.strip().lower()] = v.strip()
    return status, headers, payload


def wait_for(port, proc, seconds=120):
    t0 = time.time()
    while time.time() - t0 < seconds:
        if proc.poll() is not None:
            raise RuntimeError("the Python server stopped as it started")
        try:
            if send(port, "GET", "/api/options")[0] == 200:
                return
        except OSError:
            pass
        time.sleep(0.3)
    raise RuntimeError("the Python server did not answer")


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    p = s.getsockname()[1]
    s.close()
    return p


def pdf_objects(data):
    import dump_python as dp
    return dp.pdf_objects(data)


def zip_names(data):
    import io
    import zipfile
    return zipfile.ZipFile(io.BytesIO(data)).namelist()


def body_record(status, headers, payload):
    """What an answer is compared by (before the folder / time rules)."""
    ctype = headers.get("content-type", "")
    disp = headers.get("content-disposition")
    rec = {"status": status, "type": ctype, "disposition": disp,
           "cache": headers.get("cache-control")}
    name = re.search(r'filename="([^"]*)"', disp or "")
    ext = os.path.splitext(name.group(1))[1].lower() if name else ""
    if ctype == "application/json":
        try:
            rec["json"] = json.loads(payload)
            return rec
        except ValueError:
            pass
    if ctype == "application/pdf" or ext == ".pdf":
        rec["pdf"] = pdf_objects(payload)
    elif ext == ".zip":
        rec["zip"] = zip_names(payload)
    elif ctype.startswith("text/") or ctype == "image/svg+xml" or (
            ctype == "application/octet-stream" and ext not in (".png", ".zip")):
        rec["text"] = payload.decode("utf-8")
    else:
        rec["b64"] = base64.b64encode(payload).decode("ascii")
    return rec


def get_path(v, path):
    for k in (path.split(".") if path else []):
        v = v[int(k)] if isinstance(v, list) else v[k]
    return v


def resolve(v, refs, answers):
    """A request's "{{NAME}}" placeholders filled from the earlier answers they name."""
    if isinstance(v, str):
        def one(m):
            i, path = refs[m.group(1)]
            return str(get_path(answers[i], path))
        whole = re.fullmatch(r"\{\{(\w+)\}\}", v)
        if whole:
            i, path = refs[whole.group(1)]
            return get_path(answers[i], path)
        return re.sub(r"\{\{(\w+)\}\}", one, v)
    if isinstance(v, list):
        return [resolve(x, refs, answers) for x in v]
    if isinstance(v, dict):
        return {k: resolve(x, refs, answers) for k, x in v.items()}
    return v


def set_path(o, path, v):
    for k in path[:-1]:
        o = o[k]
    o[path[-1]] = copy.deepcopy(v)


def request_bytes(req, refs, answers):
    if "raw" in req:
        return req["raw"].encode("utf-8")
    if "body_from" in req:
        bf = req["body_from"]
        i, path = refs[bf["answer"]]
        body = copy.deepcopy(get_path(answers[i], path))
        for p, v in bf.get("set") or []:
            set_path(body, p, v)
        return json.dumps(body).encode("utf-8")
    if req["method"] == "POST":
        return json.dumps(resolve(req.get("body"), refs, answers)).encode("utf-8")
    return None


# ---------------------------------------------------------------------------------------
# a session
# ---------------------------------------------------------------------------------------
def seed(td, spec, session, engine):
    """The scratch program folder: the server module and the engine package copied, the
    port's neutral standards and the spec's names list in it, the spec's page files."""
    import glob
    ui_py = sorted(glob.glob(os.path.join(engine, "*_ui.py")))[0]
    shutil.copy(ui_py, td)
    shutil.copytree(os.path.join(engine, "ductlib"), os.path.join(td, "ductlib"),
                    ignore=shutil.ignore_patterns("__pycache__", "cnc_import"))
    # the machine files the Python engine reads: the port's own neutral stand-ins, never
    # the files the Python engine ships
    mdir = os.path.join(td, "ductlib", "machines")
    for f in glob.glob(os.path.join(mdir, "*.json")):
        os.remove(f)
    for f in sorted(glob.glob(os.path.join(HERE, "..", "..", "crates", "engine", "data", "machines", "*.json"))):
        shutil.copy(f, mdir)
    port_std = os.path.join(HERE, "..", "..", "crates", "engine", "data", "standards.json")
    shutil.copy(port_std, os.path.join(td, "ductlib", "shop_standards.json"))
    with open(os.path.join(td, "ductlib", "fittings", "taxonomy.json"), "w", encoding="utf-8") as fh:
        json.dump(spec["taxonomy"], fh, indent=1)
    for rel, text in spec["ui"].items():
        p = os.path.join(td, "ui", rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8", newline="") as fh:
            fh.write(text)
    for rel, b64 in spec["ui_b64"].items():
        p = os.path.join(td, "ui", rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "wb") as fh:
            fh.write(base64.b64decode(b64))
    data = os.path.join(td, "data") if session["hosted"] else td
    out = os.path.join(td, "outx") if session["hosted"] else os.path.join(data, "out")
    os.makedirs(data, exist_ok=True)
    profile_name = None
    if session["profile"]:
        from ductlib import profiles
        profile_name = profiles.DEFAULT_PROFILE_NAME
        with open(port_std, encoding="utf-8") as fh:
            std = json.load(fh)
        import dump_python as dp
        dp.merge(std, spec["profile_overlay"])
        os.makedirs(os.path.join(data, "profiles"), exist_ok=True)
        with open(os.path.join(data, "profiles", profile_name + ".json"), "w", encoding="utf-8") as fh:
            json.dump(std, fh, indent=2)
    return data, out, profile_name


def run_session(spec, session, engine):
    td = tempfile.mkdtemp(prefix="srvgold-")
    proc = None
    try:
        data, out, profile_name = seed(td, spec, session, engine)
        from ductlib import __version__ as version, runtime
        env = dict(os.environ, TZ="UTC", PYTHONDONTWRITEBYTECODE="1")
        for k in (runtime.DATA_DIR_ENV, runtime.OUT_DIR_ENV):
            env.pop(k, None)
        if session["hosted"]:
            env[runtime.DATA_DIR_ENV] = data
            env[runtime.OUT_DIR_ENV] = out
        port = free_port()
        log = open(os.path.join(td, "server-output.txt"), "w")
        proc = subprocess.Popen([sys.executable, "-I", os.path.join(HERE, "serve_python.py"), td,
                                 "--port", str(port), "--no-browser"],
                                cwd=td, env=env, stdout=log, stderr=subprocess.STDOUT)
        wait_for(port, proc)
        folders = sorted([(out, "<out>"), (data, "<data>"), (td, "<root>")], key=lambda f: -len(f[0]))
        folders = [f for i, f in enumerate(folders) if f[0] not in [g[0] for g in folders[:i]]]
        words = python_words(profile_name)
        import dump_python as dp
        stock = dp.STOCK_NAMES
        answers, records, ids = [], [], []
        for req in session["requests"]:
            path = resolve(req["path"], session["refs"], answers)
            body = request_bytes(req, session["refs"], answers)
            status, headers, payload = send(port, req["method"], path, body)
            rec = body_record(status, headers, payload)
            answers.append(copy.deepcopy(rec.get("json")))
            for k in req.get("ignore") or []:
                rec["json"].pop(k, None)
            if req.get("sort") and isinstance(rec.get("json"), dict) and isinstance(rec["json"].get("files"), list):
                # a listing whose order rests on the files' times (to the second)
                rec["json"]["files"].sort(key=lambda r: r.get("name") or "")
            if "json" in rec:
                collect_ids(rec["json"], ids)
                file_sizes(rec["json"], out, words)
                if path.startswith("/api/jobs") and req["method"] == "GET":
                    job_bytes(rec["json"], data, words)
                rec["json"] = common_json(python_json(rec["json"], words, stock), folders, ids, version)
            if "text" in rec:
                rec["text"] = common_text(python_file_text(rec["text"], words), folders, ids)
            if "pdf" in rec:
                for o in python_pdf(rec["pdf"]):
                    for k in list(o):
                        o[k] = common_text(dp.neutral(o[k]), folders, ids)
            if "zip" in rec:
                rec["zip"] = [common_text(python_text(n, words), folders, ids) for n in rec["zip"]]
            if rec["disposition"]:
                rec["disposition"] = common_text(python_text(rec["disposition"], words), folders, ids)
            records.append(rec)
        return {"name": session["name"], "answers": records}
    finally:
        if proc is not None:
            proc.kill()
            proc.wait()
        shutil.rmtree(td, ignore_errors=True)


def main():
    engine, spec_path, out_path = sys.argv[1:4]
    sys.path.insert(0, os.path.abspath(engine))
    with open(spec_path, encoding="utf-8") as fh:
        spec = json.load(fh)
    out = {"sessions": [run_session(spec, s, os.path.abspath(engine)) for s in spec["sessions"]]}
    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(out, fh, indent=1)
        fh.write("\n")


if __name__ == "__main__":
    main()
