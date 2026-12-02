# AlmostCAM (Rust)

The shop's duct CAM: a job of duct fittings in, flat patterns, nests and plasma-table
programs out. This is the Rust rewrite of the Python engine. Inside, every size is in inches; the
crates below say where each part of the job's run lives.

- `crates/engine` - job reader, standards, geometry, flat patterns, notching, outline
  checks, the nest, the whole job run (one gauge and one material per sheet, remnants,
  hand layouts) and the duplicate-cut cleanup.
- `crates/dxf` - DXF R12 out of a pattern or a nested sheet (true arcs, inches).
- `crates/post` - the plasma table's program for a sheet, and a job's programs named
  `<job>-001.cnc` ...
- `crates/labels` - piece labels and shop reports; so far the Code 39 barcode.
- `crates/server` - the classic page's local server on 127.0.0.1: the page's files from
  the program folder and every endpoint the page calls, on the ported engine.
- `apps/almostcam-cli` - `almostcam <job.json> [--standards <file>] [--out <folder>]
  [--skip-failed] [--dxf <folder>]`: cuts and nests the whole job, and with `--out`
  writes every sheet's program and DXF and the job report. `almostcam serve [--port N]
  [--root <program folder>] [--data <folder>] [--out <folder>] [--no-browser]` runs the
  page's server.

Golden tests check every piece against the Python engine run on made-up jobs
(`tools/golden/`).

License: MIT OR Apache-2.0, at your option (`LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`). The licenses of everything it is
built from are in `THIRD-PARTY-LICENSES.md` (made by `python3 tools/third_party_licenses.py`). The AlmostCAD-family
names, logos and icons are not covered by those licenses: all rights reserved.
