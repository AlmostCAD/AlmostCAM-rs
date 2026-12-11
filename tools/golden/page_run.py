#!/usr/bin/env python3
"""What the classic's ADD A STRAIGHT RUN window says for made-up runs: its own `runCalc` and the `runSummary`
line of its render function, run under `node`.

    python3 -I tools/golden/page_run.py <classic program folder> crates/page/tests/data/run_summary.json
"""
import json
import os
import re
import subprocess
import sys

CASES = [
    {"w": "20", "d": "12", "total": "32' 6", "joint": "59"},
    {"w": "20", "d": "12", "total": "118", "joint": "59"},
    {"w": "20", "d": "12", "total": "119", "joint": "59"},
    {"w": "20", "d": "12", "total": "118 1/2", "joint": "59"},
    {"w": "14 1/2", "d": "9", "total": "5'", "joint": "48"},
    {"w": "20", "d": "12", "total": "40", "joint": "59"},
    {"w": "20", "d": "12", "total": "0' 5", "joint": "59"},
    {"w": "", "d": "12", "total": "32' 6", "joint": "59"},
    {"w": "20", "d": "12", "total": "32' 6", "joint": ""},
    {"w": "20", "d": "12", "total": "", "joint": "59"},
    {"w": "20", "d": "12", "total": "32 ft 6 1/2", "joint": "60"},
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

    methods = "\n".join(member(n) for n in ["parseIn", "parseFtIn", "frac", "fmtIn", "runCalc"])
    a = next(k for k, l in enumerate(lines) if l.startswith("      runSummary: (() => {"))
    b = next(k for k in range(a, a + 15) if lines[k].startswith("      })(),"))
    summary = "\n".join(lines[a + 1 : b]).replace("      runSummary: ", "")
    js = (
        "class C {\n%s\nsummary(){\n%s\n}\n}\n"
        "const cases=%s;\nconsole.log(JSON.stringify(cases.map(k=>{const c=new C();c.state={runW:k.w,runD:k.d,runTotal:k.total,runJoint:k.joint};return c.summary();})));"
    ) % (methods, summary, json.dumps(CASES))
    r = subprocess.run(["node", "-e", js], capture_output=True, text=True)
    if r.returncode:
        sys.stderr.write(r.stderr[:1500])
        sys.exit(1)
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump({"cases": CASES, "classic": json.loads(r.stdout)}, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


main()
