#!/usr/bin/env python3
"""Run the Python engine's UI server from a scratch copy of its folder, for the server
golden (tools/golden/dump_server.py):

    python3 -I serve_python.py <scratch program folder> --port N --no-browser

The server module is imported by its file (the one beside the engine package whose name
ends in "_ui.py"), so nothing here names the program. The files the job writer, the
labels and the coil line write in text mode get CR LF line ends, as on the shop's PC -
what the Rust port writes."""

import builtins
import glob
import importlib.util
import os
import sys


def win_open(file, mode="r", buffering=-1, encoding=None, errors=None, newline=None,
             *a, **k):
    if "b" not in mode and ("w" in mode or "a" in mode) and newline is None:
        newline = "\r\n"
    return builtins.open(file, mode, buffering, encoding, errors, newline, *a, **k)


def main():
    folder = os.path.abspath(sys.argv[1])
    sys.path.insert(0, folder)
    path = sorted(glob.glob(os.path.join(folder, "*_ui.py")))[0]
    spec = importlib.util.spec_from_file_location("ui_server", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    from ductlib import coil_line, jobrun, label_designer, labels
    for m in (jobrun, labels, label_designer, coil_line):
        m.open = win_open
    mod.main(sys.argv[2:])


if __name__ == "__main__":
    main()
