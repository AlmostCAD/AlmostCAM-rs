# The AlmostCAM page: classic (HTML/JS) against the page in Rust

The classic page is the `ui/` folder of the classic program (`index.html` with its
`jobfiles.js`, `speclib.js`, `paper.js`, `support.js`), served by `almostcam serve`. The
page in Rust is `crates/page` (`almostcam-page`, egui) in the desktop window
`apps/almostcam` (`almostcam-desktop`). It calls the engine and labels crates in-process,
with no server.

Status: **present** = built with the classic's words, defaults and behaviour, and a kittest
or unit test covers it; **partly** = built, with the gap named; **missing** = not built yet.
Sizes are inches. A field takes `12`, `12.5`, `12 1/2`, `12-1/2` or `1/2`, as the classic
`parseIn` reads them. Sizes are shown to the sixteenth (`12-1/2"`) and coil lengths in feet
and inches (`12' 4-1/2"`) (`units.rs`).

Tests: `crates/page/src/*.rs` (unit), `crates/page/tests/page.rs` (kittest: every
built control is clicked, typed into or picked from) and `crates/page/tests/tiles.rs`: every
built tile picked on the seed item holds and posts what the classic page holds and posts
(`tests/data/tile_picks.json`, the classic program's own capture of its page's fresh tile
picks, copied by `tools/golden/page_tiles.py`).

On purpose, these differ from the classic:
- The connector list leaves out the one connector that names a bought product. The
  port's standards have no such end, so the engine could not cut it.
- The seam "1/2" Lap (sq2r)" is written with a plain inch mark (`"`), not the classic's
  double prime (U+2033), because the window's font has no double prime. Both spellings
  map to the same standards key.
- Arrows in the size words are `->` (`20x12 -> 12x8 x 59`), because the font has no `→`.
- The fitting library's "open the full picker" button reads `ALL`, and a refused item's
  row is marked `(!)`. The classic draws icons for both.
- Two tiles' names leave out the other catalog's ids in brackets ("Branch plate tap",
  "Shoe saddle").

## 1. Header and shell

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| AlmostCAM wordmark | header | the program's name | present |
| Company line (shop name, machine) | header | Shop Standards company + the job's machine | missing |
| Profile badge (NEUTRAL DEFAULTS / PROFILE: name) | header | which standards drive the numbers | missing |
| Licence badge | header | licence state (licensing is off by default) | missing |
| PROJ field (placeholder 'project') | header | the project name; posted as `proj` | present |
| JOB # field (default 1001) | header | the job number; the job's folder name (letters, digits, - and _) | present |
| Job colour picker + clear | header | a colour band for the job's labels | missing |
| KPI: items | header | `n ITEM(S)` | present |
| KPI: pieces | header | pieces the engine cut (`n PIECE(S)`) | present |
| KPI: sheets | header | sheets nested (`n SHEET(S)`) | present |
| KPI: coil used / USED | header | the coil or sheet length used | missing |
| KPI: job weight | header | the job's weight | missing |
| GENERATE JOB button (title 'Write cut programs, DXF, labels and the job report') | header | writes the job's files (section 13) | present |
| LICENSE REQUIRED TO CUT state | header | the button when licensing refuses | missing |
| Skip links (SKIP TO THE PROPERTIES / PREVIEW / JOB ITEMS / SHEET / CUT ORDER / PAGE) | top of page | keyboard skip links | missing |
| Restore bar (RESTORE / DISMISS) | under the tabs | the autosaved job offered back | missing |
| Live regions (announcements) | page | screen-reader messages | missing |

## 2. Tab bar and menus

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| Tabs: TAKEOFF (DESIGN), NEST (n) (CAM), CUT PROGRAMS, ESTIMATE (SHOP DATA), SHOP STANDARDS, JOB FILES | tab bar | the pages, in this order, with their group words | present |
| Tab keys: Left / Right / Home / End | tab bar | move between tabs | missing |
| FILE menu: NEW JOB | tab bar | a fresh job (asks when unsaved) | missing |
| FILE menu: OPEN... | tab bar | the OPEN A JOB window (/api/jobs, /api/jobs/open) | missing |
| FILE menu: SAVE (Ctrl+S) | tab bar | saves the job file (/api/jobs/save) | missing |
| FILE menu: SAVE AS... (Ctrl+Shift+S) | tab bar | the SAVE JOB window | missing |
| FILE menu: IMPORT JOB FILE... | tab bar | a job file or a drawing-set reader's job (/api/jobs/import) | missing |
| FILE menu: IMPORT TAKEOFF TABLE (CSV / EXCEL / PASTE)... | tab bar | the IMPORT A TAKEOFF TABLE window | missing |
| FILE menu: RECENT list / 'No saved jobs yet' | tab bar | the saved jobs, newest first | missing |
| Job file name + unsaved dot | tab bar | the open job file's name; a dot when changed | missing |
| ENGINE OFFLINE + RETRY | tab bar | the engine not answering (no server here: never offline) | missing |
| HELP menu: DIAGNOSTICS... | tab bar | the DIAGNOSTICS window (/api/diagnostics) | missing |
| RESET LAYOUT | tab bar | every pane and window back to its default | missing |
| Panes: resize splitters, minimise to strips, double-click to reset | every tab | the window layout, remembered per browser | missing |

## 3. Takeoff: quick entry bar

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| Size label + 12 size chips (8x8 ... 24x12) | quick bar | sets W x D of the selected item | present |
| W / D fields + SET | quick bar | sets a typed size (both > 0) | present |
| NEW ITEMS COPY: SIZE / SPEC / LOCATION (all ticked) | quick bar | what a new item copies from the last | present |
| System select (SA, RA, EA, OA, GEX, -) | quick bar | the selected item's system tag | present |
| Phase field | quick bar | the selected item's phase tag | present |
| Tag / AHU field | quick bar | the selected item's tag | present |
| + RUN... | quick bar | opens ADD A STRAIGHT RUN | present |
| Chip keys (arrows rove the chips) | quick bar | keyboard roving | missing |

## 4. Takeoff: fitting library

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| FITTING LIBRARY section (collapsible) | left pane | the tiles by group | present |
| Tile size S / M / L | left pane | the tiles' size (a page choice) | missing |
| Open the full fitting picker | left pane | opens CHOOSE A FITTING | present |
| Find a fitting (placeholder 'Find a fitting... e.g. square bend, boot, takeoff') | left pane | filters by name and group (the classic also searches each tile's aliases) | partly |
| Show filter: ALL / favourites / ... | left pane | the filter buttons | missing |
| Family buttons | left pane | one family at a time | missing |
| Tiles (icon, name, EST tag) | left pane | a click sets the selected item's fitting; 92 of the 136 tiles are built (section 18); the library scrolls on its own so JOB ITEMS stays in view | partly |
| Tile star (favourite) | left pane | marks a favourite (/api/ui_prefs/set) | missing |
| FITTINGS floating button | narrow window | opens the picker | missing |

## 5. Takeoff: job items

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| JOB ITEMS (n) section | left pane | the item rows | present |
| Key hint 'ENTER ADVANCES · CTRL+D DUPLICATES · DELETE REMOVES' | left pane | the keys | present |
| Empty line 'No items — click a fitting above to add the first one.' | left pane | an empty job | present |
| Row: id, size words, xqty | left pane | the item at a glance (the classic `dimsFor`) | present |
| Row: spec line (fitting · gauge · connectors · seam) | left pane | the classic row's second line | present |
| Row: error line (the engine's sentence, or what a question waits on) | left pane | an item the engine cannot cut | present |
| Row: thumbnail of the blank | left pane | the item's outline | missing |
| Row: x remove (aria 'Remove A-01') | left pane | deletes the item, with UNDO | present |
| Row keys: Up / Down / Delete | left pane | walk the rows, delete the row's item | present |
| Row flash after a change | left pane | the changed row lights | missing |
| + ADD | left pane | a new item copying the last, then the picker opens (toast 'Added A-02 — choose its fitting') | present |
| + RUN... | left pane | opens ADD A STRAIGHT RUN | present |
| DUPLICATE <id> (Ctrl+D) | left pane | a copy of the selected item at the end (toast 'Added A-03 — a copy of A-01') | present |

## 6. Takeoff: preview

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| Empty card: NO ITEMS, LOAD SAMPLE JOB, + STRAIGHT DUCT | middle | the empty job | present |
| PREVIEW — ITEM <id> | middle | the selected item's title | present |
| Chip: EST — DISPLAY ONLY / PREVIEW ONLY — NOT CUT YET / SHAPE NOT DRAWN YET / the tile's piece chip | middle | what the preview is | partly |
| Construction segmented buttons | middle | the item's construction choices | missing |
| View buttons ISO / FRT / BCK / LFT / RGT / TOP | middle | the 3D view's turn and tilt | missing |
| DIMS toggle | middle | dimensions on the 3D preview | missing |
| Banners (face larger than stock ...) with their buttons | middle | the engine's questions on the preview | missing |
| 3D preview (faces, seams, dims, edge words, tags) | middle | the item in 3D (/api/mesh) | missing |
| Overlay pickers: SIDE A / SIDE B / SEAM, size inputs on the model | middle | the grid's fields on the model | missing |
| Notes (drives on ..., flange meets Pittsburgh, wrap w/ breaks ...) | middle | the item's notes | present |
| BLANK OUTLINES — THIS ITEM | middle | the engine's flats (/api/blank) | missing |
| Verify flash + dismiss | middle | a VERIFY number in use | missing |

## 7. Takeoff: properties (the item editor)

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| PRESET select (24ga S&D Pittsburgh, 22ga TDC Pittsburgh) | right pane | sets gauge, connectors, drive, lock, construction, pressure | present |
| SAVE AS... (preset) | right pane | the SAVE THIS SPECIFICATION window (name defaults to '<gauge>ga custom') | present |
| DIMENSIONS — INSIDE, INCHES | right pane | the head over the sizes | present |
| Width (in, default 20) | right pane | item `w` | present |
| Depth (in, default 12) | right pane | item `d` | present |
| Length (in, default 59) | right pane | item `len` | present |
| Side B width / Side B depth (in; cleared = Side A) | right pane | transition far end `w2` / `d2` | present |
| Offset X / Offset Y (in, default 0) | right pane | transition offsets | present |
| Throat radius (in, default 4) | right pane | elbows, gores | present |
| Turn angle / Sweep (deg, default 90) | right pane | elbows, gores | present |
| Diameter / tile labels (Round dia, Dia, Duct dia, Collar dia, Blade dia, Large dia) (in, default 12) | right pane | round sizes | present |
| Second dia / Small dia (in, default 8) | right pane | reducer small end | present |
| Gores (default 5) | right pane | gored elbows | present |
| Tile-labelled sizes (Base width, Base depth, Height, Tap length, Collar height ...) | right pane | the tile's own labels | present |
| Fields of the tiles not built (heel radius, arms, throat legs, vanes, band, breaks, curb sizes, branch sizes ...) | right pane | the other tiles' fields; the 65 gap2 tiles' own fields are built (labels, `FDEF`, a cleared field shows the tile's preset, rows a choice gates are hidden and not posted) | partly |
| Choice rows of the second-batch tiles (construction, face, shape ...) | right pane | selects per tile; built for the 65 gap2 tiles (`Tile::sels`, posted into `fit_params` by `item::gap2_fit`), not yet for the other tiles | partly |
| ROUND POSITION: Along width (Central / Flat left / Flat right / Past left by / Past right by) + inches | right pane | eccentric square to round | present |
| ROUND POSITION: Along depth (Central / Flat back / Flat front / Past back by / Past front by) + inches | right pane | eccentric square to round | present |
| 'Round centre works out ... off the square centre' | right pane | the worked-out centre shift | present |
| Seam on (Depth sides (shop default) / Width / Shortest / Longest) + first-article warning | right pane | square to round seam | present |
| LOAD DXF... + Units / Mirror / Name | right pane | the custom part (/api/dxf/parse) | missing |
| Shoe style (Boot / Tilted branch) | right pane | shoe tap | missing |
| Quantity (default 1) | right pane | item `qty` | present |
| MATERIAL: Gauge (Auto (spec), 26 ... 16 ga; default 24) | right pane | item `gauge` | present |
| MATERIAL: Material (Galvanized, Stainless, Black Iron, Aluminum; default Galvanized) | right pane | item `mat` | present |
| CONNECTORS: Side A conn. (Auto (spec) + the connectors; default Slip & Drive) | right pane | item `connIn`; raw flanges left off round tiles | present |
| Side A flange depth (in, default 1) | right pane | shown for Flange out / in | present |
| Side B conn. (default Slip & Drive; not on a square to round) | right pane | item `connOut` | present |
| Side B flange depth (in, default 1) | right pane | shown for Flange out / in | present |
| Drive on (Auto — shorter side / square: throat & heel; Width — n sides; Depth — n sides) | right pane | item `driveOn`; elbows say cheeks / throat & heel | present |
| SEAM & CONSTRUCTION: Lock (Auto (spec), Pittsburgh ... ; the lap only on square to round) | right pane | item `lock` | present |
| Cut on (Table (nest + cut) / Coil line (shear to length)) | right pane | straights and blanks | present |
| Construction (Two L pieces, One-piece wrap, 4 panels (tab + pocket), Pinwheel (4 broke panels), Auto (spec)) | right pane | item `construction`; a flanged straight shows Pinwheel | present |
| Face split rows (Not split / Centered / Full sheet + filler / At...) + Seam at + Seam stands | right pane | 4-panel straight face split | missing |
| Wrap construction (4 panels (tab + pocket), Wrap w/ breaks, Panels + cheeks, 4 panels (book)) | right pane | plain transition / offset; default by the classic rule | present |
| Lip, start / end (depth in, placeholder '0 = none'; dir Up / Down) | right pane | wrap w/ breaks lips | present |
| Pressure class (1/2" ... 10" wg, -1/2" ... -10" wg; default 2" wg) | right pane | item `pressure` | present |
| Spec (Auto — by pressure class + the shop's specs) | right pane | the spec engine's spec | missing |
| Job spec (None — the shop's default spec + specs) | right pane | the job's fallback spec | missing |
| Auto lines (what Auto resolved to) | right pane | the spec engine's answers | missing |
| JOB METADATA: Piece # (default 101, +1 per new item) | right pane | item `piece` | present |
| Location / Zone | right pane | item `location` | present |
| Liner (No Liner, 1/2", 1", 1-1/2", 2" Liner) | right pane | item `liner` | present |
| Special instr. (placeholder 'e.g. SEE ME BEFORE FORMING') | right pane | item `special` | present |
| Bought out (checkbox 'not cut - on the bought-out list') | right pane | item `buyout` | present |
| SCOPE: Drawing (e.g. M-201), Floor (e.g. 2), System (e.g. SA-1), Change order (e.g. CO-3), User 1, User 2 | right pane | scope tags, posted tidied | present |
| 'more below' hint | right pane | fields below the fold | missing |
| Enter advances to the next field | right pane | the classic `focusNext` | present |
| COMPUTED card (girth, blank sizes, weights ...) | right pane | the engine's numbers for the item | missing |

## 8. Takeoff: JOB table (bottom)

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| JOB section + totals line | bottom | the job's totals | missing |
| SHOW (scope key) + value filter, SORT, CO VIEW, SHOW ALL | bottom | filter and sort the items by scope tag | missing |
| SET (scope key) + value + set button | bottom | a tag set on the ticked items | missing |
| Table: tick, #, FITTING, SIZE, QTY, MAT, CONN, SF, LOC, DWG, CO, $, DEL | bottom | every item in a row | missing |

## 9. Nest

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| Tools column (select, measure, filler, CAD tools ...) | nest | the sheet tools | missing |
| NEST — coil · JOB n, STALE tag, MACHINE select, stock select, machine tag | nest | the run's machine and stock | missing |
| Zoom -, %, +, FIT; sheet < n/m >; UNDO / REDO; CUT ORDER; GRID; SNAP; CLEAR DIMS; PRINT MAP; RE-NEST AUTO | nest | the sheet bar | missing |
| Sheet navigator (JOB + a chip per sheet) | nest | the sheets at a glance | missing |
| Sheets (parts, kerf, bends, labels, cut order, torch, dims, notes, CAD, stock, leads, separation, measure, marquee, room, refused spot, guides) | nest | the nested sheets, drag to move | missing |
| Empty: NOTHING TO NEST + GO TO TAKEOFF / LOAD SAMPLE JOB; EVERYTHING GOES TO THE COIL LINE | nest | empty states | missing |
| Inspector: SELECTION (ROTATE 90, MIRROR, ALIGN LEFT / TOP, SEND TO) | nest | the picked parts | missing |
| Inspector: SHEET n — STATS | nest | the sheet's numbers | missing |
| Inspector: CUTTING OPTIONS | nest | common cuts, coil edge ... | missing |
| Inspector: TORCH SIMULATION (play, speeds) | nest | the torch's path | missing |
| Inspector: CUT ORDER (rows, up / down) | nest | the pierce order | missing |
| Inspector: FILLER SUGGESTIONS (ADD) | nest | parts for the gaps | missing |
| Inspector: OVERSIZE PIECES (method, CUT BY HAND...) | nest | pieces too big for the table | missing |
| Inspector: FILLER PARTS (on/off, MAX, ADD SELECTED ITEM, ADD PLATE..., SAVE AS SHOP LIST) | nest | /api/fillers/shop_list | missing |
| Inspector: REMNANTS (SAVE, use, drop) | nest | /api/remnants* | missing |
| Nest keys: Ctrl+Z / Ctrl+Y, Page Up / Down, Esc, arrows (1/16", Shift 1"), R | nest | the sheet's keys | missing |

## 10. Cut programs

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| CUT PROGRAMS (n) list (name, meta, stock) | cut | a program per sheet | missing |
| G-CODE — name, STALE, COPY, SAVE .CNC, PRINT, summary, note | cut | the program text | missing |
| Empty: NO CUT PROGRAMS + GO TO TAKEOFF / LOAD SAMPLE JOB | cut | empty state | missing |

## 11. Estimate

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| PLACEHOLDER RATES banner + EDIT SHOP RATES | estimate | rates still the shipped placeholders | missing |
| JOB TOTALS: METAL, ACCESSORIES, LABOR, TOTAL, line, minutes | estimate | the job's estimate | missing |
| PER ITEM table (#, FITTING, SIZE, QTY, MAT, SF, LB, $) + TOTALS | estimate | each item's estimate | missing |
| Empty: NOTHING TO ESTIMATE | estimate | empty state | missing |

## 12. Shop standards

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| SHOP STANDARDS head, state, unsaved words, SETUP GUIDE, UNLOCK EDITING..., CANCEL, SAVE & LOCK | standards | edit and save the standards (/api/standards) | missing |
| Message line + UNDO + dismiss | standards | what was saved or refused | missing |
| FIRST RUN — SET UP YOUR SHOP (steps 1-3, family ticks, PRINT CHECKLIST..., done) | standards | /api/first_run, /api/first_cut_checklist | missing |
| Standards groups: a row per key (thumb, value, unit, MEASURED / VERIFY, was, hint, error) | standards | every standards number | missing |
| SPECIFICATIONS card (spec pick, ADD, CLONE, RENAME, DELETE, default; head fields; RECT / ROUND / OVAL / STYLES / FITTING STANDARDS tables) | standards | the spec engine's tables | missing |
| CONNECTOR & SEAM LIBRARY (groups, entry, ADD, CLONE, RENAME, HIDE, DELETE; fields; accessories table) | standards | the ends and seams | missing |
| CORNER NOTCH DESIGNER (kinds, START FROM THE CURRENT CORNER, USE THE CODED CORNER, cut depth, seam lines, lines, preview) | standards | /api/notch_preview | missing |
| Licence card + PRIVACY | standards | licence state | missing |

## 13. Job files

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| JOB FILES — <job number> | files | the job's folder | present |
| OPEN FOLDER, REFRESH | files | show / re-read the folder (/api/open_folder) | missing |
| NOTHING WAS WRITTEN — <why> + RETRY + dismiss | files | a refused GENERATE | present |
| ENGINE OFFLINE banner | files | no server here | missing |
| FILES NOT LISTED + TRY AGAIN | files | a folder that cannot be read | missing |
| NO FILES FOR THIS JOB YET + GENERATE JOB | files | an ungenerated job | present |
| FILES (n) table: FILE, TYPE, SIZE | files | the folder's files (read directly, not /api/job_files) | partly |
| FILES table: WRITTEN, DOWNLOAD, OPEN FOLDER, COPY PATH | files | per-file actions | missing |
| 'Written to <folder>' | files | where the files are | present |
| REPORTS: DXF LAYERS line | files | the layer set | missing |
| REPORTS: SHOP TICKET PDF / CSV + last written | files | /api/report | missing |
| REPORTS: CUT LIST PDF / CSV + last written | files | /api/report | missing |
| REPORTS: report pack rows (PDF / CSV each) | files | /api/report | missing |
| LABELS: template select, PREVIEW, LABEL DESIGNER... | files | /api/label_templates, /api/label_preview | missing |
| RECUT / REPRINT A LABEL: COPIES, FILTER, rows, REPRINT, RECUT | files | /api/generate only, /api/labels | missing |

## 14. Windows

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| CHOOSE A FITTING (search, filters, families, tiles with descriptions, stars, close) | window | the full picker; search and tiles built | partly |
| ADD A STRAIGHT RUN (WIDTH, DEPTH, TOTAL RUN (FT-IN), JOINT LENGTH default 59, summary, CANCEL, ADD RUN) | window | full joints + the odd piece | present |
| GENERATE THE REST? (the lines, 'The rest of the job is cut as it stands.', CANCEL, GENERATE THE REST) | window | items that will not be cut | present |
| SAVE THIS SPECIFICATION (NAME, CANCEL, SAVE) | window | a named preset | present |
| LABEL DESIGNER | window | templates, stock, fields, logo, preview, save | missing |
| CUT <piece> BY HAND | window | manual cut lines on an oversize piece | missing |
| FACE LARGER THAN STOCK (KEEP AS IS, AT..., FULL SHEET + FILLER, yes) | window | /api/split | missing |
| UNLOCK SHOP STANDARDS? (CANCEL, UNLOCK EDITING) | window | standards lock | missing |
| Leave with unsaved standards (STAY HERE, DISCARD CHANGES, SAVE & LOCK) | window | standards guard | missing |
| FIRST-CUT CHECKLIST (COPY, PRINT, close) | window | /api/first_cut_checklist | missing |
| PIECE LABEL card | window | a nested piece's label | missing |
| Ask window (title, lines, input, buttons) | window | the page's own questions | partly |
| SAVE JOB (JOB NAME, error, ask, where, CANCEL, SAVE) | window | /api/jobs/save | missing |
| OPEN A JOB (rows: DELETE, OPEN; OPEN FOLDER, CLOSE) | window | /api/jobs, /api/jobs/open, /api/jobs/delete | missing |
| Import report (counts, sections, bulk yes / no, notes, COPY REPORT, CLOSE) | window | /api/jobs/import, /api/jobs/compare | missing |
| IMPORT A TAKEOFF TABLE (CHOOSE FILE..., UNITS, HEADER ROW, SHEET, paste, COLUMNS, OK / ASK / ERROR, SHOW, COPY ERRORS, CANCEL, import) | window | /api/jobs/import_table | missing |
| DIAGNOSTICS (file, size, when, folder, COPY PATH, OPEN FOLDER, CLOSE, DOWNLOAD) | window | /api/diagnostics | missing |
| Window chrome: drag, double-click maximise, minimise to tray, resize handles, tray chips | windows | the classic's movable windows (egui windows move and close) | partly |

## 15. Keyboard

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| Ctrl+D (Takeoff, not typing, no window) | page | duplicates the selected item | present |
| Ctrl+Z (Takeoff, toast with UNDO, not typing) | page | undoes the last change | present |
| Enter in the property grid | right pane | next field | present |
| Up / Down / Delete on an item row | left pane | walk / remove | present |
| Esc closes the top window; Tab trapped in a modal | windows | window keys | missing |
| Ctrl+S / Ctrl+Shift+S | page | save / save as | missing |
| Tab bar Left / Right / Home / End | tab bar | tab keys | missing |
| Nest keys (section 9) | nest | sheet keys | missing |

## 16. Messages

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| 'Added A-02 — choose its fitting' + UNDO | toast | after + ADD | present |
| 'Added A-03 — a copy of A-01' + UNDO | toast | after DUPLICATE / Ctrl+D | present |
| 'Deleted A-03 — <size words>' + UNDO | toast | after a delete | present |
| 'A-01 changed from X to Y' (+ what was snapped: 'Side A Flange out is not used on a Sq-to-round — now Slip & Drive', 'seam ... is not used on a ...') | toast | after a fitting pick | present |
| 'Add at least one item first.' | toast | GENERATE on an empty job | present |
| '<n> item(s) in this job are EST / display-only fittings ...' | GENERATE THE REST? | items never cut | present |
| '<n> item(s) in this job cannot be cut (flagged red in the job table) ...' | GENERATE THE REST? | items the engine refuses | present |
| 'job number must be alphanumeric' | Job Files | a job number that is no folder name | present |
| The engine's refusal sentences | item rows, preview | word for word from the engine | present |
| 'Not cut — a face will not fit the table: pick where the standing seam goes' / '... a Two-L this size will not fit the table: pick 4 panels or a shorter joint' | item rows | the engine asking | present |
| Run window: 'Enter width and depth.', 'Enter a joint length.', 'Enter the total run — e.g. 32' 6' | run window | the run's checks | present |
| Run window summary ('32' 6" run: 6 x 59 joints + 1 x 36 odd piece') | run window | what ADD RUN adds (the Rust page's own words; the classic shows its own summary line) | partly |
| Notes: 'Drives on ... · slips on ... — labeling + folding only', 'Flange meets Pittsburgh: ...', '...: wrap w/ breaks — ...' | preview | the item's notes | present |
| First-article warning for Seam on | right pane | a non-standard seam side | present |
| Every other tab's, window's and toast's words (save, open, import, standards, nest refusals, licence ...) | page | the rest | missing |

## 17. API calls (the classic page's server calls and what the Rust page does instead)

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| POST /api/preview | page | the job run: item errors, pieces, sheets -> `engine::refresh` (`run_job_with_errors`); sheets, placements, notes, accessories not shown yet | partly |
| POST /api/generate | page | -> `engine::generate` (`job_files_of_run`, files into `<out>/<job>/`); recuts (`only`) not built | partly |
| GET /api/job_files | page | -> the job folder read directly (names, sizes) | partly |
| GET /api/options | page | connectors, seams, machines, specs, layers ... -> the page's own lists (catalog.rs); machines, specs, the shop's own ends not read | partly |
| POST /api/blank | page | one item's pieces, seam edges, report | missing |
| POST /api/mesh | page | 3D meshes | missing |
| POST /api/split | page | face split proposals | missing |
| POST /api/spec_resolve | page | Auto fields | missing |
| GET /api/standards, POST /api/standards | page | standards read (the desktop reads the standards file in use directly) / SAVE & LOCK | partly |
| POST /api/notch_preview | page | corner designer | missing |
| GET /api/first_cut_checklist, POST /api/first_run | page | first run | missing |
| GET /api/jobs, /api/jobs/open, POST /api/jobs/save, /api/jobs/delete, /api/jobs/autosave (GET/POST) | page | job files and autosave | missing |
| POST /api/jobs/import, /api/jobs/compare, /api/jobs/import_table | page | imports | missing |
| POST /api/dxf/parse | page | custom part | missing |
| POST /api/report, /api/labels | page | reports, reprints | missing |
| GET /api/remnants, POST /api/remnants/save, /delete, /import | page | remnants | missing |
| GET /api/ui_prefs, POST /api/ui_prefs/set, /import | page | page choices (favourites, tile size, first-run ticks, columns) | missing |
| GET /api/label_templates, /get, POST /save, /delete, /api/label_preview | page | label designer | missing |
| POST /api/fillers/shop_list | page | filler shop list | missing |
| GET /api/diagnostics, POST /api/open_folder | page | diagnostics, folders | missing |
| GET /api/download | page | downloads (the desktop shows the folder instead) | missing |

## 18. Fitting tiles (the classic library, in its order)

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| Straight duct | STRAIGHT & STOCK | type `straight_rect`; fields: w, d, len | present |
| Sleeve / joint | STRAIGHT & STOCK | type `straight_rect`; fields: w, d, len | present |
| Blank | STRAIGHT & STOCK | type `blank`; fields: w, len | present |
| Plenum section | STRAIGHT & STOCK | type `straight_rect`; fields: w, d, len | present |
| Transition | TRANSITIONS & OFFSETS | type `transition_rect`; fields: w, d, len, w2, d2, offx, offy | present |
| Ecc transition — flat back | TRANSITIONS & OFFSETS | type `transition_rect`; fields: w, d, len, w2, d2, offx | present |
| Ecc transition — flat side | TRANSITIONS & OFFSETS | type `transition_rect`; fields: w, d, len, w2, d2, offy | present |
| Transition + offset | TRANSITIONS & OFFSETS | type `transition_rect`; fields: w, d, len, w2, d2, offx, offy | present |
| Offset | TRANSITIONS & OFFSETS | type `transition_rect`; fields: w, d, len, offx, offy | present |
| Boot / U-body | TRANSITIONS & OFFSETS | type `boot_rect`; fields: d, w, d2, w2, len, str | missing |
| Offset · pinwheel TDC | TRANSITIONS & OFFSETS | type `offset_pinwheel`; fields: w, d, len, offx, offy | missing |
| Ogee offset | TRANSITIONS & OFFSETS | type `ogee_offset`; fields: w, d, len, offy | missing |
| Radius elbow | RECT ELBOWS | type `radius_elbow`; fields: w, d, throat, angle | present |
| Radius elbow 45° | RECT ELBOWS | type `radius_elbow`; fields: w, d, throat, angle | present |
| Radius elbow 60° | RECT ELBOWS | type `radius_elbow`; fields: w, d, throat, angle | present |
| Square throat elbow | RECT ELBOWS | type `radius_elbow`; fields: w, d, heelR, armA, armB | missing |
| Sq throat & heel elbow | RECT ELBOWS | type `elbow_sq_throat_heel`; fields: w, d, w2, bc, cd, ang | missing |
| Hard 90° vaned | RECT ELBOWS | type `radius_elbow`; fields: w, d, vaneCount | missing |
| Drop cheek elbow | RECT ELBOWS | type `drop_cheek_elbow`; fields: w, d, w2, throat, angle | missing |
| Sq-to-round | SQ-TO-ROUND | type `square_to_round`; fields: w, d, len, dia | present |
| Ecc sq-to-round | SQ-TO-ROUND | type `ecc_square_to_round`; fields: w, d, len, dia | present |
| Flat-back sq-to-round | SQ-TO-ROUND | type `ecc_square_to_round`; fields: w, d, len, dia | present |
| Tap | TAPS & COLLARS | type `tap_rect`; fields: w, d, len - the engine does not cut this type: shown, never posted (as the classic) | present |
| Rect tap collar | TAPS & COLLARS | type `rect_tap`; fields: w, d, len | missing |
| Box on round | TAPS & COLLARS | type `box_on_round`; fields: w, d, dia | missing |
| Shoe tap 45° | TAPS & COLLARS | type `shoe_tap`; fields: dia, dia2, angle, len | missing |
| Dovetail tap | TAPS & COLLARS | type `dovetail_tap` (EST: display only); fields: w, d, len | missing |
| Round tap collar | TAPS & COLLARS | type `round_collar`; fields: dia, len | present |
| Saddle tap | TAPS & COLLARS | type `saddle_tap`; fields: dia, dia2, len | missing |
| Bellmouth | TAPS & COLLARS | type `bellmouth` (EST: display only); fields: dia, dia2, len | missing |
| Pants / breeches | BRANCHES | type `pants_rect` (EST: display only); fields: w, d, w2, len | missing |
| Square tee | BRANCHES | type `tee_rect`; fields: w, d, w2, bd, len, bl | missing |
| Y-branch 45° | BRANCHES | type `y_branch` (EST: display only); fields: w, d, w2, len | missing |
| Side takeoff | BRANCHES | type `side_takeoff` (EST: display only); fields: w, d, w2, len | missing |
| Round duct | ROUND | type `straight_round`; fields: dia, len | present |
| Gored elbow 90° | ROUND | type `gore_elbow`; fields: dia, angle, gores, throat | present |
| Gored elbow 45° | ROUND | type `gore_elbow`; fields: dia, angle, gores, throat | present |
| Round reducer | ROUND | type `cone_reducer`; fields: dia, dia2, len | present |
| Round coupling | ROUND | type `round_coupling`; fields: dia, len | present |
| Round end cap | ROUND | type `round_cap`; fields: dia | present |
| Round damper | ROUND | type `round_damper`; fields: dia | present |
| Flex connector | STRAIGHT & STOCK | type `flex_section`; fields: w, d | present |
| Round offset | ROUND | type `round_offset` (EST: display only); fields: dia, angle, gores | missing |
| Rain cap | ROUND | type `rain_cap` (EST: display only); fields: dia, dia2, len | missing |
| End cap | CAPS & PANELS | type `end_cap`; fields: w, d | present |
| Flat panel | CAPS & PANELS | type `panel`; fields: w, len, breaks | missing |
| Blank-off plate | CAPS & PANELS | type `blank_off`; fields: w, d - the engine does not cut this type: shown, never posted (as the classic) | present |
| Screen frame | CAPS & PANELS | type `screen_frame`; fields: w, d, band | missing |
| Curb | CURBS & ADAPTERS | type `curb`; fields: w, d, wall, base, top, ret | missing |
| Curb — no return | CURBS & ADAPTERS | type `curb`; fields: w, d, wall, base, top | missing |
| Curb — end flange corner | CURBS & ADAPTERS | type `curb`; fields: w, d, wall, hem, top, endFl | missing |
| Curb adapter | CURBS & ADAPTERS | type `curb_adapter`; fields: w, d, w2, d2, legOut, legIn, rise | missing |
| Access panel | CAPS & PANELS | type `access_panel` (EST: display only); fields: w, d | missing |
| Access door | CAPS & PANELS | type `access_door` (EST: display only); fields: w, d | missing |
| Round tee | ROUND | type `round_tee`; fields: dia, dia2, len, bl | missing |
| Round cross | ROUND | type `round_cross`; fields: dia, dia2, len, bl | missing |
| Round lateral 45° | ROUND | type `round_lateral`; fields: dia, dia2, len, angle, bl | missing |
| Ecc round reducer | ROUND | type `ecc_cone_reducer`; fields: dia, dia2, len | missing |
| Flat oval duct | FLAT OVAL | type `oval_straight`; fields: w, d, len | missing |
| Flat oval elbow | FLAT OVAL | type `oval_elbow`; fields: w, d, angle, gores, throat | missing |
| Flat oval cap | FLAT OVAL | type `oval_cap`; fields: w, d, len | missing |
| Flat oval tee | FLAT OVAL | type `oval_tee`; fields: w, d, dia, len, bl | missing |
| Tap on flat oval | FLAT OVAL | type `oval_tap`; fields: w, d, dia, bl | missing |
| Oval to round | FLAT OVAL | type `oval_to_round`; fields: w, d, dia, len | missing |
| Oval reducer | FLAT OVAL | type `oval_reducer`; fields: w, d, w2, d2, len | missing |
| Rect to oval | FLAT OVAL | type `rect_to_oval`; fields: w, d, w2, d2, len | missing |
| Branch plate tap | TAPS & COLLARS | type `branch_plate` (EST: display only); fields: w, d, dia | missing |
| Shoe saddle | TAPS & COLLARS | type `shoe_saddle` (EST: display only); fields: dia, dia2, len | missing |
| Rect cross | BRANCHES | type `cross_rect`; fields: w, d, w2, bd, len, bl | missing |
| Exhaust hood | CAPS & PANELS | type `exhaust_hood` (EST: display only); fields: w, d, len, w2, d2 | missing |
| Y branch | BRANCHES | type `rect_y_branch`; fields: w, d, g_trunk_straight, g_width_left, g_width_right, g_leg_length, g_angle_left, g_angle_right, g_throat_radius | present |
| Three-way branch | BRANCHES | type `rect_three_way`; fields: w, d, g_trunk_straight, g_width_left, g_width_centre, g_width_right, g_leg_length, g_leg_length_centre, g_angle_left, g_angle_right, g_throat_radius | present |
| Junction twin bend | BRANCHES | type `rect_pants`; fields: w, d, g_trunk_straight, g_width_left, g_width_right, g_leg_length, g_leg_angle, g_throat_radius | present |
| Reducing elbow | RECT ELBOWS | type `reducing_elbow`; fields: w, g_width_b, d, throat, angle, g_throat_vertical, g_throat_horizontal, g_angle_deg | present |
| Radius throat tee | BRANCHES | type `radius_tee`; fields: w, d, len, g_branch_width, g_branch_length, g_throat_radius | present |
| Square elbow, angled back | RECT ELBOWS | type `sq_elbow_angled_back`; fields: w, g_width_b, d, g_throat_vertical, g_throat_horizontal, g_angle_deg, g_chamfer | present |
| Radius elbow, angled front | RECT ELBOWS | type `radius_elbow_angled_front`; fields: w, g_width_b, d, throat, angle, g_end_angle_deg | present |
| Radius elbow, adjustable back | RECT ELBOWS | type `radius_elbow_adj_back`; fields: w, d, throat, g_heel_radius, angle | present |
| Octagonal elbow | RECT ELBOWS | type `octagonal_elbow`; fields: w, d, throat, g_throat_leg, g_heel_radius, angle, g_facets | present |
| Offset-branch tee | BRANCHES | type `offset_tee_rect`; fields: w, d, len, g_branch_width, g_branch_length, g_branch_offset, g_offset_length | present |
| Radius transition | TRANSITIONS & OFFSETS | type `radius_transition`; fields: w, g_width_b, d, len, g_offset_x | present |
| Angled transition | TRANSITIONS & OFFSETS | type `transition_angled`; fields: w, d, w2, d2, len, g_tilt_deg, g_tilt_other_deg | present |
| Twisted transition | TRANSITIONS & OFFSETS | type `transition_twisted`; fields: w, d, w2, d2, len, g_twist_deg | present |
| Taper, unequal straights | TRANSITIONS & OFFSETS | type `taper_unequal_ext`; fields: w, d, w2, d2, len, g_ext_a, g_ext_b | present |
| Two-way offset | TRANSITIONS & OFFSETS | type `offset_two_way`; fields: w, d, len, offx, offy | present |
| Double offset | TRANSITIONS & OFFSETS | type `double_offset`; fields: w, d, g_offset1, g_run1, g_straight, g_offset2, g_run2 | present |
| Plenum box | BOXES & PLENUMS | type `plenum_box`; fields: w, d, len, g_collar_dia | present |
| Grille box | BOXES & PLENUMS | type `grille_box`; fields: w, d, len, g_collar_dia, g_slope_deg | present |
| Filter box | BOXES & PLENUMS | type `filter_box`; fields: w, d, len, g_slot_w, g_slot_h, g_slot_y, g_collar_dia | present |
| Slotted plenum | BOXES & PLENUMS | type `slotted_plenum`; fields: w, d, len, g_slot_w, g_slot_l, g_collar_dia | present |
| Skip box | BOXES & PLENUMS | type `skip_box`; fields: w, d, len, g_hem | present |
| Pyramid hood | HOODS & COWLS | type `pyramid_hood`; fields: w, d, w2, d2, len | present |
| Canopy hood | HOODS & COWLS | type `canopy_hood`; fields: w, d, w2, d2, len, g_h_skirt | present |
| Weather skirt | HOODS & COWLS | type `weather_skirt`; fields: w, d, len, g_apron_run, g_apron_slope_deg, g_clearance | present |
| Rectangular cowl | HOODS & COWLS | type `cowl_rect`; fields: w, d, throat, g_straight | present |
| Twin roof hood | HOODS & COWLS | type `twin_roof_hood`; fields: w, d, len, g_pitch_deg, g_open_w, g_open_h, g_overhang | present |
| Straight, access door | DAMPERS & SPECIALS | type `straight_access_door`; fields: w, d, len, g_door_w, g_door_h | present |
| Rect cap with hole | CAPS & PANELS | type `cap_with_hole`; fields: w, d, g_hole_dia, g_hole_w, g_hole_h | present |
| Tap plate | CAPS & PANELS | type `tap_plate`; fields: w, len, g_hole_dia, g_hole_w, g_hole_h | present |
| Rect damper sleeve | DAMPERS & SPECIALS | type `damper_sleeve_rect`; fields: w, d, len, g_blades, g_shaft_dia | present |
| Rect damper box | DAMPERS & SPECIALS | type `damper_box_rect`; fields: w, d, len, g_blades, g_shaft_dia | present |
| Straight with splitter | DAMPERS & SPECIALS | type `straight_splitter`; fields: w, d, len, g_split_pos | present |
| Rising branch straight | BRANCHES | type `trunking_rising_branch`; fields: w, d, len, g_branch_w, g_branch_d, g_branch_len, g_branch_x | present |
| Perforated tray | CAPS & PANELS | type `tray_holes`; fields: w, d, len, g_hem, g_rows, g_cols, g_hole_dia, g_pitch_x, g_pitch_y | present |
| Multi tap | ROUND | type `round_multi_tap`; fields: g_main_dia, g_tap_count, g_tap_dia, g_tap_angle, len | present |
| Rect multi tap | BRANCHES | type `rect_multi_tap`; fields: w, d, g_tap_count, g_tap_w, g_tap_d, g_tap_dia, len | present |
| Tangential saddle | ROUND | type `tangential_saddle`; fields: g_main_dia, dia, g_branch_width, g_branch_depth, angle, len | present |
| Helix outlet | ROUND | type `helix_outlet`; fields: g_main_dia, dia, angle, len | present |
| Oval cross | FLAT OVAL | type `oval_cross`; fields: w, d, dia, len | present |
| Oval shoe tap | FLAT OVAL | type `oval_shoe`; fields: w, d, dia, len | present |
| Oval branch on round | FLAT OVAL | type `oval_branch_on_round`; fields: g_main_dia, g_branch_major, g_branch_minor, angle, len | present |
| Branch on rect duct | BRANCHES | type `oval_tap_rect`; fields: w, d, g_branch_major, g_branch_minor, dia, angle, len | present |
| Round cap with hole | CAPS & PANELS | type `round_cap_hole`; fields: dia, w, d, g_hole_dia | present |
| Saddle access panel | ROUND | type `saddle_access_panel`; fields: g_main_dia, g_opening_w, g_opening_d, len | present |
| Branch plate | CAPS & PANELS | type `branch_plate`; fields: w, d, dia, g_hole_dia | present |
| Round Y branch | ROUND | type `round_y_branch`; fields: dia, g_dia_left, g_dia_right, g_angle_left, g_angle_right, len | present |
| Round three-way | ROUND | type `round_three_way`; fields: dia, g_dia_left, g_dia_center, g_dia_right, g_angle_left, g_angle_center, g_angle_right, len | present |
| Oval Y branch | FLAT OVAL | type `oval_y_branch`; fields: w, d, g_angle_left, g_angle_right, len | present |
| Oval to round breeches | FLAT OVAL | type `oval_to_round_breeches`; fields: w, d, g_dia_left, g_dia_right, g_angle_left, g_angle_right, len | present |
| Reducer + tap | ROUND | type `reducer_tap`; fields: dia, dia2, len, g_ecc, g_branch_dia, g_branch_station, g_branch_count, g_branch_around, g_branch_angle, g_branch_length | present |
| Conical tee | ROUND | type `conical_tee`; fields: dia, g_dia_big, dia2, len | present |
| Reducing gored elbow | ROUND | type `reducing_gore_elbow`; fields: g_dia_a, g_dia_b, angle, g_pieces | present |
| Gored offset | ROUND | type `gored_offset`; fields: dia, g_offset, angle, g_pieces, g_straight | present |
| Offset reducing bend | ROUND | type `offset_reducing_bend`; fields: g_dia_a, g_dia_b, angle, g_pieces | present |
| Oval offset | FLAT OVAL | type `oval_offset`; fields: w, d, angle, g_pieces, g_offset | present |
| Reducing oval elbow | FLAT OVAL | type `reducing_oval_elbow`; fields: w, d, g_width2, g_depth2, angle, g_pieces | present |
| Round to oval offset | FLAT OVAL | type `round_to_oval_offset`; fields: w, d, len, dia, g_offset_x, g_offset_y | present |
| Oval reducer offset | FLAT OVAL | type `oval_reducer_offset`; fields: w, d, len, g_width2, g_depth2, g_offset_x, g_offset_y | present |
| Angled square to round | SQ-TO-ROUND | type `s2r_angled`; fields: w, d, len, dia, g_tilt_deg | present |
| Right angled square to round | SQ-TO-ROUND | type `s2r_side_outlet`; fields: w, d, len, dia | present |
| Shoed square to round | SQ-TO-ROUND | type `s2r_shoed`; fields: w, d, len, dia, g_rake_deg | present |
| Twisted offset square to round | SQ-TO-ROUND | type `s2r_twisted_offset`; fields: w, d, len, dia, g_twist_deg, g_offset_x | present |
| Elliptical reducer | ROUND | type `elliptical_reducer`; fields: w, d, len, dia | present |
| Split cone with holes | ROUND | type `split_cone_holes`; fields: len, dia, dia2, g_pitch, g_hole_dia | present |
| Oval damper | FLAT OVAL | type `oval_damper`; fields: w, d, len | present |
| Custom part (DXF) | CUSTOM | type `dxf_part`; fields: - | missing |

## Totals

| Section | Present | Partly | Missing |
|---|---|---|---|
| Header and shell | 7 | 0 | 10 |
| Tab bar and menus | 1 | 0 | 13 |
| Takeoff: quick entry bar | 7 | 0 | 1 |
| Takeoff: fitting library | 2 | 2 | 5 |
| Takeoff: job items | 11 | 0 | 2 |
| Takeoff: preview | 3 | 1 | 8 |
| Takeoff: properties | 39 | 2 | 8 |
| Takeoff: JOB table | 0 | 0 | 4 |
| Nest | 0 | 0 | 16 |
| Cut programs | 0 | 0 | 3 |
| Estimate | 0 | 0 | 4 |
| Shop standards | 0 | 0 | 8 |
| Job files | 4 | 1 | 10 |
| Windows | 3 | 3 | 12 |
| Keyboard | 4 | 0 | 4 |
| Messages | 13 | 1 | 1 |
| API calls | 0 | 5 | 16 |
| Fitting tiles | 92 | 0 | 44 |
| **All rows** | **186** | **15** | **169** |
