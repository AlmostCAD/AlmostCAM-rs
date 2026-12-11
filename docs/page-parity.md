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
picks, copied by `tools/golden/page_tiles.py`). The same test file holds each built
library tile's row to the classic registry's (group, family, engine type, rows and their
labels, what a pick sets, EST and the other flags: `tests/data/tile_defs.json`,
`tools/golden/page_tile_defs.py`) and holds typed tiles to what the classic page's own
`apiItem` and `dimsFor` give for the same item (`tests/data/tile_fits.json`,
`tools/golden/page_tile_fits.py`, which runs the classic's code under `node`).

The Shop Standards tab is held to the classic's own code on made-up standards (no number in
them is a shop's or a published one): `tests/standards.rs` (`tools/golden/page_standards.py`,
`classic_standards_harness.js`), `tests/speclib.rs` (`tools/golden/page_speclib.py`,
`classic_speclib_harness.js`, which runs `speclib.js`) and `tests/firstrun.rs`
(`tools/golden/page_firstrun.py`). Each also drives the tab as a person does.

On purpose, these differ from the classic:
- The connector list leaves out the one connector that names a bought product. The
  port's standards have no such end, so the engine could not cut it.
- The seam "1/2" Lap (sq2r)" is written with a plain inch mark (`"`), not the classic's
  double prime (U+2033), because the window's font has no double prime. Both spellings
  map to the same standards key.
- The Shop Standards labels write the inch mark as `"` (`2" pocket`), not the double prime
  (U+2033), and the arrows in its words as `->`, because the window's font has neither.
- UNLOCK EDITING... ends in three dots, not the ellipsis mark.
- Arrows in the size words are `->` (`20x12 -> 12x8 x 59`), because the font has no `→`.
- The fitting library's "open the full picker" button reads `ALL`, and a refused item's
  row is marked `(!)`. The classic draws icons for both.
- Two tiles' names leave out the other catalog's ids in brackets ("Branch plate tap",
  "Shoe saddle").
- The DXF LAYERS line names the layer set "the shop's layer set" (the classic names its own
  CAD program there); DOWNLOAD in the Job Files table saves a copy in the Downloads folder,
  as this window has no browser to download to.
- The run window's summary arrow is written `->`, and the Shoe style row's hover words leave out the maker's name the classic's carry.
- The shoe tap's Shoe style row names its first choice "Boot (90° shoe tap)": the
  classic's words name a maker.

## 1. Header and shell

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| AlmostCAM wordmark | header | the program's name | present |
| Company line (shop name, machine) | header | Shop Standards company name and the machine (`company.machine`, else the label of the post the standards cut with, without its note) joined by a middle dot (`shell.rs`, held to the classic's `machineName` and `companyLine` words) | present |
| Profile badge (NEUTRAL DEFAULTS / PROFILE: name) | header | which standards drive the numbers: the program sets `Page.profile` from the places' profile (the desktop app does); a page with none shows no badge, as the classic does before the engine answers | present |
| Licence badge | header | the classic's `licBadge` states from the licence the page holds (`licence.rs`, held to the classic's own words on eight made-up licences, `tests/licence.rs`); with licensing off (this build's default) no badge shows, as the classic. Differences, on purpose: the classic's subscription-account sentence names another company's product and its check, and its fallback text names the classic's own python file; this program has neither (no such check, no such file), so the card says the build carries no licence check | present |
| PROJ field (placeholder 'project') | header | the project name; posted as `proj` | present |
| JOB # field (default 1001) | header | the job number; the job's folder name (letters, digits, - and _) | present |
| Job colour picker + clear | header | a colour picker with the classic's default shown while none is set, a clear button and a band along the foot of the header; kept in the job's `paper.color` and posted as `color` (`tests/shell.rs`) | present |
| KPI: items | header | `n ITEM(S)` | present |
| KPI: pieces | header | pieces the engine cut (`n PIECE(S)`) | present |
| KPI: sheets | header | sheets nested (`n SHEET(S)`) | present |
| KPI: coil used / USED | header | the length the nest uses (the sheets' separation cuts, in feet and inches), `USED` on a sheet machine (`engine::refresh`, `shell::coil_kpi`) | present |
| KPI: job weight | header | the run's metal weight in whole pounds, a dash while the engine has none or refused the job (`shell::weight_kpi`) | present |
| GENERATE JOB button (title 'Write cut programs, DXF, labels and the job report') | header | writes the job's files (section 13) | present |
| LICENSE REQUIRED TO CUT state | header | the button's label, title and colour from `licence::view`; GENERATE refuses with the classic's words and writes nothing (`tests/licence.rs`) | present |
| Skip links (SKIP TO THE PROPERTIES / PREVIEW / JOB ITEMS / SHEET / CUT ORDER / PAGE) | top of page | the classic's link sets per tab (`skip.rs`); a link focuses the first field, the first view button, the sheet or the cut order row. SKIP TO THE PAGE lands on the page anchor and the next frame hands the keyboard on to the page's first control, as the classic focuses it (`tests/keys.rs`, `tests/shell6.rs`: skip_to_the_page_hands_the_keyboard_to_the_first_control) | present |
| Restore bar (RESTORE / DISMISS) | under the tabs | the autosaved job offered back | present |
| Live regions (announcements) | page | a polite status and an assertive alert node carry the toast words, with the classic's zero-width-mark flip so a repeat is read again (`announce.rs`, `tests/keys.rs`) | present |

## 2. Tab bar and menus

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| Tabs: TAKEOFF (DESIGN), NEST (n) (CAM), CUT PROGRAMS, ESTIMATE (SHOP DATA), SHOP STANDARDS, JOB FILES | tab bar | the pages, in this order, with their group words | present |
| Tab keys: Left / Right / Home / End | tab bar | move between tabs | present |
| FILE menu: NEW JOB | tab bar | a fresh job (asks when unsaved) | present |
| FILE menu: OPEN... | tab bar | the OPEN A JOB window (/api/jobs, /api/jobs/open) | present |
| FILE menu: SAVE (Ctrl+S) | tab bar | saves the job file (/api/jobs/save); the job file's name and the unsaved mark sit beside the menu, the autosave runs a second after a change | present |
| FILE menu: SAVE AS... (Ctrl+Shift+S) | tab bar | the SAVE JOB window | present |
| FILE menu: IMPORT JOB FILE... | tab bar | a job file or an engine job (/api/jobs/import): the engine job's items come back as takeoff items (`import.rs`: `from_api_item`, `map_engine_job`, `apply_mapped`, held to the classic's own `fromApiItem` / `mapEngineJob` on 248 items and 2 jobs, `tests/import.rs`); the report window ends it (section 14). A drawing-set reader's own job file is not tried | partly |
| FILE menu: IMPORT TAKEOFF TABLE (CSV / EXCEL / PASTE)... | tab bar | the IMPORT A TAKEOFF TABLE window (section 14), with CHOOSE FILE... (the system's file dialog, `pick.rs`) | present |
| FILE menu: RECENT list / 'No saved jobs yet' | tab bar | the saved jobs, newest first | present |
| Job file name + unsaved dot | tab bar | the open job file's name (or NOT SAVED YET) and the unsaved mark (`filemenu.rs`, `tests/files.rs`) | present |
| ENGINE OFFLINE + RETRY | tab bar | cannot happen here: the engine runs inside this program (no separate engine process, no connection to lose), so there is nothing to retry and no banner to show. Left partly on purpose | partly |
| HELP menu: DIAGNOSTICS... | tab bar | the DIAGNOSTICS window: writes the zip (`labels::diagnostics::build`) and shows file, size and when with COPY PATH, OPEN FOLDER, CLOSE and DOWNLOAD (`diagwin.rs`, `tests/keys.rs`) | present |
| RESET LAYOUT | tab bar | every window back to its default place and size and out of the tray, every pane back to its default width and unfolded (the kept layout file is removed), and the sheet view back to the whole sheet (`panes::Layout::reset`, `chrome::forget_all`, `tests/shell6.rs`: the_layout_is_remembered_and_reset_layout_forgets_it) | present |
| Panes: resize splitters, minimise to strips, double-click to reset | every tab | the side panes (Takeoff: library and items, specification; Nest: tools, inspector; Cut Programs: program list) have the classic's widths and limits (`panes::cols`, held to the classic's `winCols` rules), a splitter on the inner edge that is a slider named `Resize <pane>` (drag; Left / Right 10 points, Shift 50, Home / End to the limits, Enter folds; a double click puts the width back), a HIDE button that folds the pane to a 28 point strip with a `Restore <title>` button, the keyboard following the fold and a reader told; widths and folds are kept in `_ui_layout.json` in the jobs folder in the classic's own shape (`Page::set_layout_file`), and the file's reader keeps only numbers and booleans (`tests/shell6.rs`, unit tests in `panes.rs`). Not built: the centre pane and the panes' inner sections (library, items, computed, job table) do not fold, and floating windows' places are not kept between runs | partly |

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
| Chip keys (arrows rove the chips) | quick bar | the arrow keys, Home and End move the focus along the chips (the classic `onRoveKey`); `tests/library.rs` presses them | present |

## 4. Takeoff: fitting library

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| FITTING LIBRARY section (collapsible) | left pane | the tiles by group | present |
| Tile size S / M / L | left pane | three sizes (4 / 3 / 2 columns, the classic icon widths, names 'Small tiles' ...); the choice is kept in the engine's `ui_prefs` (`fit_density`) like the classic's; `tests/library.rs` | present |
| Open the full fitting picker | left pane | opens CHOOSE A FITTING | present |
| Find a fitting (placeholder 'Find a fitting... e.g. square bend, boot, takeoff') | left pane | filters by name, group, the tile's tip and its aliases, held to the classic's own `matchesFitQ` / `passes` on 224 cases (queries x families x SHOW; `tools/golden/page_tile_find.py`, `tests/data/tile_find.json`) | present |
| Show filter: ALL / favourites / ... | left pane | ALL / CUT / EST / FAVORITES, with the FAVORITES group first as the classic builds it; same 224 cases | present |
| Family buttons | left pane | the classic's family column, one family at a time, arrows move among them; same 224 cases | present |
| Tiles (icon, name, EST tag) | left pane | a click sets the selected item's fitting and the row lights; all 136 tiles are built with the classic's 62 baked icon paths, drawn as filled polygons the even-odd way the classic's SVG fills them, so a ring inside a ring is a hole (`flat::fill_triangles`, `tests/library.rs`: an_icon_part_with_a_ring_inside_it_has_a_hole), the EST tag, the star, F to star and arrow roving (`ui/libtab.rs`); the EST tag sits top right in the warm word colour with the classic's tip "Display only - not cut yet" and the star top left, as the classic lays them; the custom part has its own icon and its picked tile turns the preview (section 18); the library scrolls on its own so JOB ITEMS stays in view | present |
| Tile star (favourite) | left pane | a star on each tile and the F key mark a favourite, kept in `ui_prefs` (`favs`); stars are drawn as polygons; `tests/library.rs` | present |
| FITTINGS floating button | narrow window | a FITTINGS button opens the picker when the window is under 900 wide; `tests/library.rs` | present |

## 5. Takeoff: job items

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| JOB ITEMS (n) section | left pane | the item rows | present |
| Key hint 'ENTER ADVANCES · CTRL+D DUPLICATES · DELETE REMOVES' | left pane | the keys | present |
| Empty line 'No items — click a fitting above to add the first one.' | left pane | an empty job | present |
| Row: id, size words, xqty | left pane | the item at a glance (the classic `dimsFor`) | present |
| Row: spec line (fitting · gauge · connectors · seam) | left pane | the classic row's second line | present |
| Row: error line (the engine's sentence, or what a question waits on) | left pane | an item the engine cannot cut | present |
| Row: thumbnail of the blank | left pane | the engine's first piece drawn small, as the classic `flat(it)` does once the engine has answered (`flat.rs`, `ui/flatdraw.rs`, golden paths in `tests/flats.rs`); a tile the engine does not cut shows the classic's own flat estimate instead (`estflat.rs`, held to the classic's code in `tests/estflat.rs`: tap, cone, pants, gore, end cap, panel, plate, fish, four-way transition); the exhaust hood falls to the classic's transition trapezoid (`estflat.rs`, three hood cases in `tests/data/est_flats.json`) | present |
| Row: x remove (aria 'Remove A-01') | left pane | deletes the item, with UNDO | present |
| Row keys: Up / Down / Delete | left pane | walk the rows, delete the row's item | present |
| Row flash after a change | left pane | the row of an item lights for a second after a size set, + ADD, DUPLICATE, Ctrl+D or a fitting pick (`flash_sel`); `tests/library.rs` | present |
| + ADD | left pane | a new item copying the last, then the picker opens (toast 'Added A-02 — choose its fitting') | present |
| + RUN... | left pane | opens ADD A STRAIGHT RUN | present |
| DUPLICATE <id> (Ctrl+D) | left pane | a copy of the selected item at the end (toast 'Added A-03 — a copy of A-01') | present |

## 6. Takeoff: preview

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| Empty card: NO ITEMS, LOAD SAMPLE JOB, + STRAIGHT DUCT | middle | the empty job | present |
| PREVIEW — ITEM <id> | middle | the selected item's title | present |
| Chip: EST — DISPLAY ONLY / PREVIEW ONLY — NOT CUT YET / SHAPE NOT DRAWN YET / the tile's piece chip | middle | the classic's one chip in the preview bar, a warm tag: EST - DISPLAY ONLY (an EST tile the engine does not cut), PREVIEW ONLY - NOT CUT YET (any other tile it does not cut) and SHAPE NOT DRAWN YET (the engine's mesh is a sized box); the on-model chips of the size and connector words (W, D, LEN, SIDE A, SIDE B, SEAM) are the classic's `ovW` words, held to its `place()` (`tests/model3d.rs`), and the size boxes' chip is the classic's `--color-accent-900` (#1d2d3d, read from its design system's styles; `scenedraw::DIM_CHIP`). The tile's own piece chip shows on the construction button, as the classic shows it | present |
| Construction segmented buttons | middle | a straight duct offers TWO L PIECES / ONE-PIECE WRAP / 4 PANELS / PINWHEEL, a plain transition its four wraps (pressed one marked, written to `construction` / `transCon`); the ogee, curbs, a boot (STRIP + PLATE with its STR, or U + SCOOP), the pinwheel offset and the other transitions show the classic's one fixed word; any other fitting its chip or name; `tests/page.rs` | present |
| View buttons ISO / FRT / BCK / LFT / RGT / TOP | middle | ISO / FRT / BCK / LFT / RGT / TOP / BTM, rotate 15 degrees either way, zoom (x1.2, 0.4 to 2.2); turn and tilt held to the classic's own `buildTrueMesh3D` on 20 cases (`tools/golden/page_mesh3d.py`, `tests/preview.rs`) | present |
| DIMS toggle | middle | shows or hides the dimension lines and size words on the model for the classic's procedural models (held to the classic's own build), and the item's size words under an engine mesh; a size box sits on each dimension line (the grid's own field: typing writes the item, `tests/page.rs`: the_boxes_on_the_model_edit_the_item_as_the_grid_does) | present |
| Banners (face larger than stock ...) with their buttons | middle | the amber notice for the selected item with the classic's words and buttons: the engine's face split question (CENTERED, FULL SHEET + FILLER, AT..., KEEP AS IS, WHY...), CUT AS 4 PANELS, OK for a fitting too big for the stock; it writes the item's seam rule or construction only when a button is pressed (`stockask.rs`, `ui/stockwin.rs`, `tests/stock.rs`). Fittings with their own coil-fit rows (boot, ogee, wrap, pinwheel, tees) use the engine's own `fits` flag of each piece, not the classic's own row sums | partly |
| 3D preview (faces, seams, dims, edge words, tags) | middle | the classic's own procedural models are built in `model3d/` (the radius elbow, the square elbows, the boot, the screen frame, the ogee, the square to round and the plain straight / transition box with its round and flat proxies), each with faces, standing and corner seams, connector bands, dimension lines, A/B badges and the seam, connector and size words on the edges, and each held to the classic's own 3D build under node on the PC (`tests/model3d.rs`, `tools/golden/page_model3d.py`). `ui/meshdraw.rs` draws that scene first and the engine's mesh only where the classic has no procedural model (the custom part's slab and the engine-mesh tiles stay). The edge words are placed by the classic's `fitEdgeLabels` (`model3d/fit.rs`, 40 cases of the classic's own code in `tests/data/model3d_fit.json`), clear of the field boxes the classic's `place()` lays (`model3d/overlay.rs`, 30 cases), and painted in the classic's colours, word sizes and order (`scenedraw.rs`: faces even-odd #33465c, seams dashed #c23b2c, wire-mesh seams #7b8ca0, edge words #3d4650 and dimension words #1d1f20, a 3 px paper halo; `tests/model3d.rs` holds the primitives it hands the painter; the painting itself, `scenedraw::paint`, has no pixel test, so the picture is held through what it is handed). The letter spacing is the classic's (0.09 em on an edge word, 0.04 em on a size word: `Prim::Text.spacing`, held in `tests/model3d.rs`) | present |
| Overlay pickers: SIDE A / SIDE B / SEAM, size inputs on the model | middle | SIDE A, SIDE B and SEAM pickers (the classic's orange, blue and red), a size box on every dimension line, and the flange and lip boxes sit on the model where the classic's `place()` puts them and write the item as the grid's rows do (`ui/meshdraw.rs`; `tests/page.rs`: the_boxes_on_the_model_edit_the_item_as_the_grid_does on the straight tile, and the_boxes_on_the_model_edit_the_item_on_every_tile_that_has_them, which picks every tile, types into each size box and picks from each connector and seam box on the middle pane and checks the item's own key changed; a tile with no box must be one the engine draws). A size box carries the classic's tip "Inches - fractions OK" | present |
| Notes (drives on ..., flange meets Pittsburgh, wrap w/ breaks ...) | middle | the item's notes | present |
| BLANK OUTLINES — THIS ITEM | middle | the strip the classic shows for a boot: each piece drawn from the engine's flats with its bends, holes and size words, held to the classic's `T`, `pathFrom` and `bendPath` (`flat.rs`, `tests/flats.rs`); other fittings show none, as in the classic | present |
| Verify flash + dismiss | middle | the classic's dark notice at the bottom left of the preview with its dismiss button and fourteen seconds (`ui/verify.rs`, `tests/page.rs`: the_verify_flash_says_its_words_and_is_dismissed). The classic raises it only inside `applyStockSplit`, which nothing in its page calls (the face question writes `fsplit` instead), so nothing in this page raises it either: `raise_verify_flash` is the one door, with the classic's words (the engine's first warning or "mid-face split: VERIFY first article", then the piece count) | present |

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
| Fields of the tiles not built (heel radius, arms, throat legs, vanes, band, breaks, curb sizes, branch sizes ...) | right pane | every one of the 136 tiles holds the classic's dimension rows, labels, group, family, engine type, what a pick sets, chip, EST flag and connector rows (`tests/tiles.rs`, `every_built_library_tile_holds_the_classic_row`, against the classic's own registry); a cleared field shows the tile's preset and rows a choice gates are hidden and not posted | present |
| Choice rows of the second-batch tiles (construction, face, shape ...) | right pane | the classic gives choice rows only to its 34 second-batch tiles; all are built (`Tile::sels`, posted into `fit_params` by `item::gap2_fit`) and held to the classic's picks and posts (`tests/tiles.rs`, `tests/page.rs`) | present |
| ROUND POSITION: Along width (Central / Flat left / Flat right / Past left by / Past right by) + inches | right pane | eccentric square to round | present |
| ROUND POSITION: Along depth (Central / Flat back / Flat front / Past back by / Past front by) + inches | right pane | eccentric square to round | present |
| 'Round centre works out ... off the square centre' | right pane | the worked-out centre shift | present |
| Seam on (Depth sides (shop default) / Width / Shortest / Longest) + first-article warning | right pane | square to round seam | present |
| LOAD DXF... + Units / Mirror / Name | right pane | LOAD DXF, Units, Mirror and Name write the custom part (`tests/page.rs`, a_custom_part_loads_a_dxf_file...) | present |
| Shoe style (Boot / Tilted branch) | right pane | Boot / Tilted branch with its Main dia row (`tests/page.rs`) | present |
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
| Face split rows (Not split / Centered / Full sheet + filler / At...) + Seam at + Seam stands | right pane | on 4 panels: W face seam and D face seam (Not split / Centered / Full sheet + filler / At...), Seam at (typed distances, comma or semicolon), the engine's note (n sheets, seam at ...), Seam stands (outside / inside); written to `fsplit` as the classic's `fsplitSet`; `tests/page.rs` | present |
| Wrap construction (4 panels (tab + pocket), Wrap w/ breaks, Panels + cheeks, 4 panels (book)) | right pane | plain transition / offset; default by the classic rule | present |
| Lip, start / end (depth in, placeholder '0 = none'; dir Up / Down) | right pane | wrap w/ breaks lips | present |
| Pressure class (1/2" ... 10" wg, -1/2" ... -10" wg; default 2" wg) | right pane | item `pressure` | present |
| Spec (Auto — by pressure class + the shop's specs) | right pane | the pick list is held to the classic's own `specPick` (`tools/golden/classic_specpick_harness.js`, `tests/specrows.rs`) | present |
| Job spec (None — the shop's default spec + specs) | right pane | kept in the job (`kept_ui.jobSpec`) and posted with each item as `job_defaults.spec`; `tests/specrows.rs` | present |
| Auto lines (what Auto resolved to) | right pane | the classic's `autoLines` on 11 cases, with `->` where the classic draws an arrow (the window font has none); `tests/specrows.rs` | present |
| JOB METADATA: Piece # (default 101, +1 per new item) | right pane | item `piece` | present |
| Location / Zone | right pane | item `location` | present |
| Liner (No Liner, 1/2", 1", 1-1/2", 2" Liner) | right pane | item `liner` | present |
| Special instr. (placeholder 'e.g. SEE ME BEFORE FORMING') | right pane | item `special` | present |
| Bought out (checkbox 'not cut - on the bought-out list') | right pane | item `buyout` | present |
| SCOPE: Drawing (e.g. M-201), Floor (e.g. 2), System (e.g. SA-1), Change order (e.g. CO-3), User 1, User 2 | right pane | scope tags, posted tidied | present |
| 'more below' hint | right pane | the pane counts the property rows whose bottom is past its edge and says "n MORE FIELDS BELOW" at the foot, as the classic's `fieldsMeasure` does (`tests/page.rs`) | present |
| Enter advances to the next field | right pane | the classic `focusNext` | present |
| COMPUTED card (girth, blank sizes, weights ...) | right pane | COMPUTED - THIS ITEM under the properties, folded to one line when closed: how the item is built (the classic's construction words), girth per piece, blank size(s), blanks this item (copies x the engine's pieces), coil / sheet fit with the spare, the engine's refusal, and a custom part's size, net area, weight and holes (`computed.rs`, `tests/computed.rs`). Each construction has the classic's own rows (ogee cheek and wrapper, wrap with breaks, panels and cheeks, pinwheel, boot U / scoop / strip / plate, four panels with the tab and pocket pairs and the split face's sheets and standing seam, the round and branch tiles' piece list, the other tiles' engine rows), the square elbows' stretchout rows, `Sheet fit` against a machine's own width and hold-offs (`stockask::stock_card`) and `computing…` until a coil is named: held to the classic's own COMPUTED code for 41 made-up items and answers (`tests/computed.rs`, `tools/golden/page_computed.py`). A straight duct the engine has not answered shows the classic's own estimate of it (`estflat`, the classic's `flat` block: its blank, 2 blanks for two L pieces or 1 for a wrap, the faces held to the coil for two L pieces; held to its code on 5 more made-up straights in `tests/estflat.rs` and `tests/computed.rs`). The first row, Engine, says a question from a refusal as the classic does (amber NOT CUT - PICK WHERE THE STANDING SEAM GOES / PICK 4 PANELS OR A SHORTER JOINT, red REFUSED - NOT CUT; `computed::engine_row`), and the folded line leaves the fit off for a sheet machine exactly as the classic does | present |

## 8. Takeoff: JOB table (bottom)

`crates/page/src/jobtable.rs`. The scope rules (SHOW, SORT, CO VIEW, SET, the tags) are held to the classic's own
`paper.js` run on made-up items (`tools/golden/page_jobtable.py` made `tests/data/jobtable_words.json`;
`tests/jobtable.rs`). Each item's square feet are the engine's own blank (`labels::page::blank`, asked once per item
and kept); pounds come from the standards' weights and dollars from the standards' `estimating` rates by the classic's
`itemEstimate` formula: with no rates the `$` column and the `est` on the line are not shown, as in the classic.

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| JOB section + totals line | bottom | the job's totals (`n items . sf . lb . $ est`); the line hides and shows the table | present |
| SHOW (scope key) + value filter, SORT, CO VIEW, SHOW ALL | bottom | filter and sort the items by scope tag | present |
| SET (scope key) + value + set button | bottom | a tag set on the ticked items | present |
| Table: tick, #, FITTING, SIZE, QTY, MAT, CONN, SF, LOC, DWG, CO, $, DEL | bottom | every item in a row; a click anywhere on a row selects its item (`tests/page.rs`); a custom part's CONN cell is a dash | present |

## 9. Nest

The engine's own sheets (`job_geometry`), read as the classic reads them (`nest.rs`: the cut path, pierces, time,
utilization and cut order of `sheetCalc`, `insStats`, `orderRows`), drawn in `ui/nesttab.rs`; and the hand changes
(`hand.rs`, with no window in it: `Session`). `tests/nest.rs` holds every sheet's parts, utilization, pierces and time to
the Cut Programs' own numbers for the same sheets, and drives the zoom, the navigator, the stats and the cut order.
`tests/hand.rs` holds the hand changes to the classic's own code (`tools/golden/page_hand.py` and
`classic_hand_harness.js` run the classic's `nudgeSel`, `rotateSel`, `mirrorSel`, `alignSel`, `sendSelTo`, the drag in
`startPartDrag`, `nestRefusal`, `moveOrder`, `simTick`, `machineOptList`, `stockOptList` and `machineSummary` on made-up
nests: `tests/data/hand_words.json`) and drives the tab as a person does (the selects, the buttons, the keys, a refused
move, the torch).

How the hand changes work, here and in the classic: the job's layout (`kept_ui` `layout`: each part's sheet, x, y, turn
and mirror) and cut order (`cutOrder`) ride in the job the engine is asked about, so the Nest tab, the stats and the Cut
Programs all follow them and a saved job keeps them. The engine refuses an overlap or a part off the stock; the page
then undoes the move, says why and names the nearest clear spot (the red part and the green dashes), and REDO does it
again. With nothing to undo it nests the job again by itself. Without a window the same is `hand::Session`
(`change`, `do_undo`, `do_redo`, `move_cut`, `auto_nest`, `set_machine`, `set_stock`); the layout in a job payload does the
same for the engine alone (`tools/golden/jobs/run_manual*.json`).

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| Tools column (select, measure, filler, CAD tools ...) | nest | SELECT (shift adds, a drag on empty metal is a marquee), PAN, MEASURE, MOVE, ITEM, SEP CUT, LABEL, DIM, NOTE, FILLER, LINE, RECT, CIRCLE, ETCH and ERASE (`ui/nestextra.rs`, rules in `nestdraw.rs`); one tool at a time. The sketch rules are held by `tests/nestopts.rs`; pointer tests in `tests/nest.rs` drive MEASURE, DIM, LINE, ERASE and the marquee on a sheet | present |
| NEST — coil · JOB n, STALE tag, MACHINE select, stock select, machine tag | nest | the title, the STALE tag, the MACHINE and stock selects (the engine's machine list, "Default — ..." first, "(verify)") and the machine's tag; a pick nests the job again on the new stock and drops the hand layout and cut order but keeps the steps to undo, as the classic does | present |
| Zoom -, %, +, FIT; sheet < n/m >; UNDO / REDO; CUT ORDER; GRID; SNAP; CLEAR DIMS; PRINT MAP; RE-NEST AUTO | nest | zoom (40% to 400%, Ctrl + wheel), FIT, the sheet arrows, UNDO / REDO, CUT ORDER, GRID, SNAP, CLEAR DIMS, RE-NEST AUTO and PRINT MAP (the map of the sheets is written as a PDF in the job's folder and handed to the system's PDF viewer to print; `printpdf::map_pdf`). `tests/nest.rs` drives the zoom, CLEAR DIMS and the sheets row. The PDF is the map's lines and words, not a screenshot of the egui sheet | present |
| Sheet navigator (JOB + a chip per sheet) | nest | the sheets at a glance: sheet number, a small drawing, the utilization in its colour | present |
| Sheets (parts, kerf, bends, labels, cut order, torch, dims, notes, CAD, stock, leads, separation, measure, marquee, room, refused spot, guides) | nest | parts, the separation cut, the stock outline, leads, the grid, cut order badges, the torch, a click picks a part, a drag moves it, the refused part and the nearest clear spot; the kerf stroke, dims, notes, sketch, measure, marquee, shared-edge hints and the remnant outline (`nestextra.rs`). The marquee, measure, dim, line, erase and zoom are driven by pointer tests (`tests/nest.rs`) | present |
| Empty: NOTHING TO NEST + GO TO TAKEOFF / LOAD SAMPLE JOB; EVERYTHING GOES TO THE COIL LINE | nest | both empty states, each with a test | present |
| Inspector: SELECTION (ROTATE 90, MIRROR, ALIGN LEFT / TOP, SEND TO) | nest | the picked part's name, blank, place, turn and sheet (or the parts' count and area), the four changes and SEND TO each sheet or a new one, all held to the classic's numbers | present |
| Inspector: SHEET n — STATS | nest | the sheet's numbers | present |
| Inspector: CUTTING OPTIONS | nest | KERF DISPLAY, COMMON-LINE CUTTING and COIL-EDGE with the classic's words and the sheet's numbers (`nestopts::cutting_options`); toggled by a test in `tests/nest.rs` | present |
| Inspector: TORCH SIMULATION (play, speeds) | nest | SIMULATE / PAUSE, 1x, 10x, 50x, the bar and the line under it ("... min of torch time left", "paused", "F... ready", "no feed set for this gauge"), at the classic's pace (a tick every 50 ms) along the sheet's cut path; a finished path starts over | present |
| Inspector: CUT ORDER (rows, up / down) | nest | the rows, pick, cut earlier / later, Enter (takes the part to the sheet) and Alt + Up / Down (earlier / later) on a row, Up / Down / Home / End walk the rows | present |
| Inspector: FILLER SUGGESTIONS (ADD) | nest | the gaps the sheet has left, the classic's words and an ADD that makes a filler blank item (`filler_suggestions`, `add_filler_item`); held by `tests/nestopts.rs` and `tests/nest.rs` | present |
| Inspector: OVERSIZE PIECES (method, CUT BY HAND...) | nest | the method select, the line under it with the seam from Shop Standards, the items too big for the table, each with CUT BY HAND... (window: section 14); the item posts `segmenting: manual` with its cut lines. Tested in `tests/nest.rs` and `tests/nestopts.rs` | present |
| Inspector: FILLER PARTS (on/off, MAX, ADD SELECTED ITEM, ADD PLATE..., SAVE AS SHOP LIST) | nest | filler on / off, MAX, ADD SELECTED ITEM, ADD PLATE... and SAVE AS SHOP LIST (the server's cleaning); the list is driven in `tests/nest.rs`. One difference on purpose: a job that turned fillers off posts `on: false` | present |
| Inspector: REMNANTS (SAVE, use, drop) | nest | SAVE (this sheet's drop), USE (the next nest starts on it), drop, the list and its foot, in the jobs folder's `_remnants.json`; a job that started on a remnant marks it used when GENERATE writes. Driven in `tests/nest.rs` | present |
| Nest keys: Ctrl+Z / Ctrl+Y, Page Up / Down, Esc, arrows (1/16", Shift 1"), R | nest | see section 15 | present |

On purpose, these differ from the classic:
- The sentence naming the nearest clear spot ends a length in `"` once; the classic writes a second mark (`11-1/4"''`)
  after the one its own fraction function already adds.
- The Rotation row of the inspector shows the engine's turn of the part, and a layout's sheet numbers are the engine's
  sheets with nothing on them taken out.
- CUT ORDER (UP / DOWN, Alt + arrows) before any hand change does not make a layout of the engine's nest the way the
  classic's state does; the order alone is kept in the job.
- The engine's refusal is read when the Nest tab is drawn (the classic reads it when its answer comes back), so a job
  opened with a layout the engine refuses is nested again by itself the first time the tab is shown.
- The window's font has no double prime or arrows: inch marks are `"`, the speeds read `1x`... with the multiplication
  sign, and the arrows in the key hints are words.

## 10. Cut programs

The programs are the engine's own (`job_geometry`'s `programs`, the text GENERATE JOB writes); the list's and the head's
words are the classic's `renderVals` formulas (`crates/page/src/cut.rs`), held to the Python engine's own job geometry by
`crates/page/tests/cut.rs` (`tools/golden/page_cut_words.py` made `tests/data/cut_words.json`).

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| CUT PROGRAMS (n) list (name, meta, stock) | cut | a program per sheet | present |
| G-CODE — name, STALE, COPY, SAVE .CNC, PRINT, summary, note | cut | the name, STALE, the summary and note, COPY and SAVE .CNC are built and driven in `tests/cut.rs`. PRINT writes the title, summary and program as a PDF (Helvetica; marks outside it print as ?) in the job's folder and opens it in the system's PDF viewer to print; the test checks the PDF | present |
| Empty: NO CUT PROGRAMS + GO TO TAKEOFF / LOAD SAMPLE JOB | cut | empty state | present |

Differences, on purpose: SAVE .CNC writes the program into the job's folder (there is no browser download) and says
where; PRINT writes the program with its title and summary as a PDF in the job's folder and opens it in the system's PDF viewer
(the classic prints the page). The summary's
machine name is the job's machine only (the classic falls back to the shop's COMPANY machine, which is not built).

## 11. Estimate

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| PLACEHOLDER RATES banner + EDIT SHOP RATES | estimate | the banner while the standards flag the rates VERIFY, with the classic's words; EDIT SHOP RATES (and the footer's) opens the Shop Standards tab at its ESTIMATING card (`tests/estimate.rs`, `tests/standards.rs`) | present |
| JOB TOTALS: METAL, ACCESSORIES, LABOR, TOTAL, line, minutes | estimate | the roll-up of the classic's `estimateJob` (each item's `itemEstimate`, the connector library's cost and labor on top), its tiles, `sf` and `lb` line, shop minutes and the library's accessories line; held to the classic's own code on seven made-up jobs (`tests/estimate.rs`, `tools/golden/page_estimate.py`) | present |
| PER ITEM table (#, FITTING, SIZE, QTY, MAT, SF, LB, $) + TOTALS | estimate | a row per item and the totals row, the same words and dashes as the classic | present |
| Empty: NOTHING TO ESTIMATE | estimate | NOTHING TO ESTIMATE with GO TO TAKEOFF and LOAD SAMPLE JOB | present |

## 12. Shop standards

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| SHOP STANDARDS head, state, unsaved words, SETUP GUIDE, UNLOCK EDITING..., CANCEL, SAVE & LOCK | standards | edit and save the standards (/api/standards): the tab is locked until UNLOCK EDITING... is confirmed; CANCEL puts every row and the cards' draft back; SAVE & LOCK checks every row first and writes through the engine's own save (`standards.rs`: `StdUi`, held to the classic's `loadStandards`, `stdRowError`, `saveStandards`, `cancelStandards` and `undoStandardsSave` on ten made-up cases, `tests/standards.rs`); leaving the tab with typed numbers asks first | present |
| Message line + UNDO + dismiss | standards | what was saved ("Saved N change(s): ... and K more", "Saved - nothing had changed.") or refused ("Not saved - N value(s) need fixing first: ... Nothing was written."); UNDO writes the file before the save back (or puts back what CANCEL discarded) | present |
| FIRST RUN — SET UP YOUR SHOP (steps 1-3, family ticks, PRINT CHECKLIST..., done) | standards | /api/first_run, /api/first_cut_checklist: the guide opens on the Shop Standards tab while the first run is pending; the ticks are the page's own choice (`setup_checks`, beside the jobs); DONE writes the engine's marker; PRINT CHECKLIST... opens the FIRST-CUT CHECKLIST window with COPY and PRINT, its lines held to the classic's `docLines` (`firstrun.rs`, `tests/firstrun.rs`). PRINT writes `first_cut_checklist.pdf` in the output folder and opens it in the viewer | present |
| Standards groups: a row per key (thumb, value, unit, MEASURED / VERIFY, was, hint, error) | standards | every standards number, with the classic's limits and words; Enter moves to the next field. The small row drawings are drawn from the classic's `stdThumb` rules (`thumbs.rs`, held to its own answers on 88 made-up rows, `tests/thumbs.rs`). A row that differs from the file reads on an accent ground with a bar at its left (the classic's `data-changed`) and a refused value has a red border and tint (`ui/stdtab.rs`). A blank row whose key the file does not have is left out of the save and not refused; the classic writes an empty value into the key there; this page does not give a missing key an empty value (a deliberate difference, not tested against the engine's reading of it) | partly |
| SPECIFICATIONS card (spec pick, ADD, CLONE, RENAME, DELETE, default; head fields; RECT / ROUND / OVAL / STYLES / FITTING STANDARDS tables) | standards | the spec engine's tables, edited in a draft the tab's one SAVE & LOCK writes (`speclib.rs`: `Draft`, held step by step to the classic's own `speclib.js` on seven made-up scripts, `tests/speclib.rs`) | present |
| CONNECTOR & SEAM LIBRARY (groups, entry, ADD, CLONE, RENAME, HIDE, DELETE; fields; accessories table) | standards | the ends and seams; a built-in entry is hidden, never deleted (same draft and test as the specs) | present |
| CORNER NOTCH DESIGNER (kinds, START FROM THE CURRENT CORNER, USE THE CODED CORNER, cut depth, seam lines, lines, preview) | standards | the engine's own corner (`notch_designer::preview`) and the shop's drawn one (`chain`, the classic's `chain_from_design`), drawn to one scale that fits the card; the lines, ticks and dashes are the classic's (`speclib::ruler`, `tests/thumbs.rs`) | present |
| Licence card + PRIVACY | standards | the licence rows, help and the privacy sentence, from `licence::view` (`tests/licence.rs`) | present |

## 13. Job files

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| JOB FILES — <job number> | files | the job's folder | present |
| OPEN FOLDER, REFRESH | files | show / re-read the folder; OPEN FOLDER shows only where the PC can (`files::can_open_folder`), as the classic's `canOpen` | present |
| NOTHING WAS WRITTEN — <why> + RETRY + dismiss | files | a refused GENERATE | present |
| ENGINE OFFLINE banner | files | cannot happen here: the engine runs in this process, so it cannot be offline. Left partly on purpose | partly |
| FILES NOT LISTED + TRY AGAIN | files | a folder that cannot be read (`ui.rs` `files`) | present |
| NO FILES FOR THIS JOB YET + GENERATE JOB | files | an ungenerated job | present |
| FILES (n) table: FILE, TYPE, SIZE, WRITTEN | files | the folder's files, newest first then by name (read directly, not /api/job_files); the type words are the classic's `fileType`, held to its own answers on 33 names (`tests/reports.rs`) | present |
| FILES table: DOWNLOAD, OPEN FOLDER, COPY PATH | files | per-file actions; OPEN FOLDER and COPY PATH as the classic. DOWNLOAD saves a copy in the Downloads folder (a name already there is never replaced) because this window has no browser to download to; a native save dialog is not used. Left partly on purpose | partly |
| 'Written to <folder>' | files | where the files are | present |
| REPORTS: DXF LAYERS line | files | the layer set the programs' DXFs are written with (`files::dxf_layer_text`); the set's name is in the shop's words, not the classic's | present |
| REPORTS: SHOP TICKET PDF / CSV + last written | files | `engine::report` (the labels crate's `report_pack::report`, the server's own call), written beside the programs; the toast and the "Last written" line are the classic's; `tests/reports.rs` writes each and reads it back | present |
| REPORTS: CUT LIST PDF / CSV + last written | files | the same call | present |
| REPORTS: report pack rows (PDF / CSV each) | files | the same call, the eight lists and the whole pack | present |
| LABELS: template select, PREVIEW, LABEL DESIGNER... | files | `ui/recutui.rs`: the template select (the shop's own 6-up label, the built-in and saved templates; the job keeps it as `paper.labelTpl`), PREVIEW (the job's first 12 labels on that template, as a PDF in the job's folder opened in the viewer; with the shop's own label it says to pick a template, as the classic does) and LABEL DESIGNER...; held by `tests/recut.rs` | present |
| RECUT / REPRINT A LABEL: COPIES, FILTER, rows, REPRINT, RECUT | files | `ui/recutui.rs`, `engine::recut`: COPIES read as the classic's `parseInt` clamp, 1 to 99 (`files::copies_of`, held to the classic's answers on 16 inputs), FILTER, a row per item (its size and quantity, how many pieces, the pieces on show; `Page::rc_list`) with RECUT ALL / REPRINT LABELS and, for each piece, RECUT / REPRINT LABEL; the engine's `only` writes `<job>-RC<n>-...` (a second recut is RC2, the first stays) or `<job>-labels-RP<n>`, the programs already written are not touched (`tests/recut.rs` compares the bytes), and a job with an item the engine refuses writes nothing, as `/api/generate` without `skip_failed` does. The list shows the first 60 items, as the classic does | present |

## 14. Windows

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| CHOOSE A FITTING (search, filters, families, tiles with descriptions, stars, close) | window | `ui/pickwin.rs`: the classic's full picker: it opens as large as the frame with the search holding the keyboard, SHOW (ALL / CUT-READY / EST / FAVS) beside it, the families down the left by their full names (ALL FAMILIES first), wide tiles in cards of 168 points or more by group (78 point icon, name, the tile's own description, EST tag, star), arrows / Home / End / F as on the docked library, close by the X or Esc, and a tile picked closes it (`tests/shell6.rs`: the_picker_is_the_wide_one..., `tests/page.rs`: the picker picks) | present |
| ADD A STRAIGHT RUN (WIDTH, DEPTH, TOTAL RUN (FT-IN), JOINT LENGTH default 59, summary, CANCEL, ADD RUN) | window | full joints + the odd piece | present |
| GENERATE THE REST? (the lines, 'The rest of the job is cut as it stands.', CANCEL, GENERATE THE REST) | window | items that will not be cut | present |
| SAVE THIS SPECIFICATION (NAME, CANCEL, SAVE) | window | a named preset | present |
| LABEL DESIGNER | window | `ui/designwin.rs`, model in `labeldesign.rs` (the classic's `openDesigner`, `pick`, `newFromPreset`, `setSeries`, `setField`, `addField`, `delField`, `save`, `remove`, `preview`, `dragStart`), held to the classic by `tests/design.rs` (words from `tools/golden/classic_design_harness.js`): templates, stock presets, fields, logo, SAVE, SAVE AS NEW, PREVIEW (a PDF), USE FOR THIS JOB, CLOSE. A pointer test drags a field and its corner on the label and holds the result to the classic's rules (sixteenth steps, inside the label, never below a sixteenth) | present |
| CUT <piece> BY HAND | window | the cut-line window (`segcut.rs`, `ui/segwin.rs`): reads the pieces the table cannot place, + VERTICAL CUT / + HORIZONTAL CUT, drag a line, type inches, remove, the words under each piece, CLEAR CUTS, CANCEL, SAVE CUTS. Held to the classic's members by `tests/segcut.rs`. One difference: the piece is drawn as an outline, not a filled shape | present |
| FACE LARGER THAN STOCK (KEEP AS IS, AT..., FULL SHEET + FILLER, yes) | window | the question window: JOIN <id> WITH A STANDING SEAM? (the drawing of each choice, KEEP AS IS, AT..., FULL SHEET + FILLER, CENTERED), CUT <id> AS 4 PANELS? and TOO BIG FOR THE COIL; it opens by itself once per size and construction when the engine asks and no field has the keyboard, and each answer is the classic's `chooseSplit` held to it (`tests/stock.rs`). The classic's `/api/split` proposal (`applyStockSplit`) has no caller in the classic page either, so there is nothing more to carry; Esc closes it like the classic's close | present |
| UNLOCK SHOP STANDARDS? (CANCEL, UNLOCK EDITING) | window | UNLOCK SHOP STANDARDS? with CANCEL and UNLOCK EDITING (`ui/stdtab.rs`, `tests/standards.rs`) | present |
| Leave with unsaved standards (STAY HERE, DISCARD CHANGES, SAVE & LOCK) | window | the question on leaving with typed numbers: STAY HERE, DISCARD CHANGES, SAVE & LOCK (`ui/stdtab.rs`, `tests/standards.rs`) | present |
| FIRST-CUT CHECKLIST (COPY, PRINT, close) | window | the window with COPY and PRINT; PRINT makes `first_cut_checklist.pdf` in the output folder and opens it in the system's PDF viewer; the window's own tests (`tests/firstrun.rs`) read the PDF | present |
| PIECE LABEL card | window | the Nest tab's LABEL tool: a click on a part opens the card beside it (piece, item, blank, place, gauge, connectors, seam, piece number, location) and picks the part (`nest::label_card`, `tests/shell.rs`) | present |
| Ask window (title, lines, input, buttons) | window | the Ask window has its title, lines, an input line and buttons (`filemenu::Ask`); the keyboard starts in the line and Enter in it is the primary button, as the classic's `onAskKey`; Esc is the cancel (`tests/shell6.rs`: ask_has_the_keyboard_in_its_line...); the input is used by ADD PLATE..., the filler blank question, NOTE and ETCH on the Nest tab | present |
| SAVE JOB (JOB NAME, error, ask, where, CANCEL, SAVE) | window | /api/jobs/save | present |
| OPEN A JOB (rows: DELETE, OPEN; OPEN FOLDER, CLOSE) | window | /api/jobs, /api/jobs/open, /api/jobs/delete | present |
| Import report (counts, sections, bulk yes / no, notes, COPY REPORT, CLOSE) | window | `ui/importwin.rs`: the engine's report, each question's bulk YES / NO, the notes, COPY REPORT, CLOSE and the compare step (the engine's `compare_cut` run a few pairs a frame, so the window stays open); it opens at the classic's width (720) and Esc closes it; tests cover the engine-job round trip, an unmapped item listed, nothing mappable, the bulk answers | present |
| IMPORT A TAKEOFF TABLE (CHOOSE FILE..., UNITS, HEADER ROW, SHEET, paste, COLUMNS, OK / ASK / ERROR, SHOW, COPY ERRORS, CANCEL, import) | window | CSV, pasted text and Excel (`labels::table_import`, `xlsx`); a pasted table and an empty one are tested; CHOOSE FILE... asks the app for the system's file dialog (`pick.rs`, `ui/pickui.rs`; the desktop app shows it with `craft-dialogs`) and reads the file chosen at once; a page with no dialog (tests, automation) keeps the typed FILE line and READ FILE. `tests/pick.rs` holds the ask and the answer; the dialog itself is the system's | present |
| DIAGNOSTICS (file, size, when, folder, COPY PATH, OPEN FOLDER, CLOSE, DOWNLOAD) | window | the page is given the logs folder and the standards file's path (`set_diag_paths`); the window lists the package's file, size, time and folder, with COPY PATH, OPEN FOLDER, CLOSE and DOWNLOAD (a copy in Downloads); built from `labels::diagnostics` (`ui/diagwin.rs`, `tests/diagnostics.rs`) | present |
| Window chrome: drag, double-click maximise, minimise to tray, resize handles, tray chips | windows | `ui/chrome.rs`: every floating window has a title bar of its own (the classic's `.jdw-bar`: the title at the left, MINIMIZE, MAXIMIZE and, for a window with a close, CLOSE at the right; egui's bar is off), MINIMIZE to the tray (chips at the bottom left, "Restore <title>"; a window that closes leaves the tray), MAXIMIZE / RESTORE (the button or a double click on the title bar; it fills the frame and goes back where it was), a drag on the title bar to move it (a drag on the body does not) and egui's edges and corners to size it; all driven by the pointer in `tests/chrome.rs` (`the_buttons_sit_in_the_title_bar_and_answer_the_pointer_there` clicks the buttons where they sit). A window is as tall as its rows and no taller than the screen, what does not fit scrolls (`tests/chrome.rs`: a_window_is_as_tall_as_its_rows_and_never_runs_past_the_screen). A window an opener asks for again while it sits in the tray comes back out of it (`chrome::show_again`, `tests/shell6.rs`) | partly: the classic keeps a height the person drags on a top or bottom edge; here an edge changes the width and the height always follows the content (egui sizes a window to what it shows) |

Differences, on purpose (windows and measuring): the marks Δ ∠ ∥ ⊥ are the classic's characters in the measure text and are drawn as shapes on the sheet (`marked_text` in `ui/nestextra.rs`), because the program's UI font does not carry them; PDFs made here (PRINT MAP, G-code PRINT, the checklist) use the PDF base font, which prints any other mark as ?. The window chrome of the classic (minimise tray, double-click maximise, resize handles) is built (see the Window chrome row).

## 15. Keyboard

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| Ctrl+D (Takeoff, not typing, no window) | page | duplicates the selected item | present |
| Ctrl+Z (Takeoff, toast with UNDO, not typing) | page | undoes the last change | present |
| Enter in the property grid | right pane | next field | present |
| Up / Down / Delete on an item row | left pane | walk / remove | present |
| Esc closes the top window; Tab trapped in a modal; a click behind a modal window | windows | Esc closes the top window for every window (the stock, spec-ask, import-report, import-table, cut-by-hand and piece-label windows now too: `winkeys.rs`), else retires the toast; every modal window (all but the first-cut checklist and the piece label card, as the classic's `modal` flags; both now say so in code) keeps Tab inside it, via egui's modal layer, and has the classic's backdrop: a dim layer (the classic's ink at 45 percent) just under the window that takes every click and drag outside it, so the tab bar and the page do not answer (`chrome::Win`; `tests/shell6.rs`: tab_stays_inside_a_modal_window_and_comes_round, a_click_behind_a_modal_window_does_not_reach_the_tab_bar, a_window_in_the_tray_does_not_block_what_is_behind_it_and_a_non_modal_one_never_does). A click on the backdrop closes the picker and the job list, as in the classic (`Win::light_dismiss`) | present (a non-modal window opened from a modal one is not kept under it, as the classic's z-order does; none opens that way) |
| Ctrl+S / Ctrl+Shift+S | page | save / save as | present |
| Tab bar Left / Right / Home / End | tab bar | tab keys | present |
| Nest keys (section 9) | nest | Page Up / Page Down change the sheet, Esc clears the parts picked (and gives the keyboard back to the cut order row), Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z undo and redo, the arrows nudge a part picked (Shift an inch) and R turns it | present |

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
| Run window summary ('-> 6 joints @ 59"  +  1 odd piece @ 36"   =   32' 6" of 20x12') | run window | the classic's own line, held to its `runCalc` and `runSummary` run under node on 11 made-up runs (`tools/golden/page_run.py`, `tests/run.rs`); its arrow is written `->` | present |
| Notes: 'Drives on ... · slips on ... — labeling + folding only', 'Flange meets Pittsburgh: ...', '...: wrap w/ breaks — ...' | preview | the item's notes | present |
| First-article warning for Seam on | right pane | a non-standard seam side | present |
| Every other tab's, window's and toast's words (save, open, import, standards, nest refusals, licence ...) | page | compared string by string with the classic (a script over its `jobfiles.js` toasts, 30 distinct, and every visible word, tip and placeholder in its `index.html`, 346 distinct, against this page's own): the toasts are all carried but the 'could not reach the engine' variants (no server) and the fallbacks of an error the engine did not word; the item editor's row tips, the DIMS, zoom, grid, snap, EST and size-box tips and the first-article tick's tip are now the classic's. Not yet carried: the panes' landmark names, the Nest tab's tips for the cut-order arrows, the simulation speed, the stock select and the fillers' MAX box, the spec card's own paragraph and the delete-row titles of the Shop Standards cards, the import window's blurbs and its working lines ('Reading the table with the engine ...'), and the words of the parts that are not built (the remnants list, the shop's filler list) | partly |

## 17. API calls (the classic page's server calls and what the Rust page does instead)

Tests for this section: `crates/page/tests/apicalls.rs` (the one-item calls on the job's machine and
stock, the saved specifications, the choices and remnant files, the job run against the preview's
answer, the job files list), `crates/labels/tests/stores.rs` (the remnant, choices and job files held
call for call to the classic's own, `golden/stores`), `crates/labels/tests/page.rs` and
`crates/server/tests/server.rs` (each call's answer held to the classic's, made-up requests).

| Classic element | Where | What it does | Rust |
|---|---|---|---|
| POST /api/preview | page | the job run: item errors, pieces, sheets -> `engine::refresh` (`run_job_with_errors`, the accessories roll-up and the metal weight); the sheets and placements are read by the Nest tab, the programs and coil line by Cut Programs (the job's hand layout, cut order, machine and stock go with the job as the classic posts them); a refused hand move is undone with the classic's words. `tests/apicalls.rs` holds the counts, the flagged items and the accessories to what `job_geometry` (the server's `/api/preview`) answers. The classic page reads no `notes` from it | present |
| POST /api/generate | page | -> `engine::generate` (`job_files_of_run`, files into `<out>/<job>/`); a recut posts `only` (`engine::recut`, RECUT on the Job Files tab), and refuses a job whose items fail as the server does | present |
| GET /api/job_files | page | -> the job folder read directly (`files::list`: newest first, then by name, no folders, no dot files; a job number that is no folder name says why: FILES NOT LISTED); held by `tests/apicalls.rs` | present |
| GET /api/options | page | the lists it carries are read where the classic reads them: the machines for the Nest tab (`nest::machines_of`), the DXF layer set, the posts, the company line and profile badge (`shell.rs`), the weights and estimating rates from the standards (`jobtable.rs`), the specs (`speclib::spec_pick`, held to the classic's own) and the library editor's fields (`labels::page::END_FIELDS`); the connector and seam lists are the classic page's own fixed lists (`catalog.rs`) | present |
| POST /api/blank | page | one item's pieces, seam edges, report -> `labels::page::blank` through the page's blank cache, with the job's spec, machine and stock riding on the item as the classic's `engItem` posts them (`jobtable::eng_item`); the cut-line window cuts on them too (`segcut::seg_fetch_on`); new standards empty the cache | present |
| POST /api/mesh | page | 3D meshes -> `labels::page::mesh` (`meshdraw.rs`, asked once per item); where the engine has no model the preview draws the sized box | present |
| POST /api/split | page | `labels::page::split` answers it (server, automation); the page asks on the engine's own face-split question (the blank's `ask`, section 14) instead of calling it. The classic page asks it only for a Two-L straight and reads it into `twoLFaceOver`, which no word on its page reads once the blank has answered (a straight's question and its Coil fit row come from the blank's `ask` and `fits`), and `applyStockSplit` has no caller | present |
| POST /api/spec_resolve | page | the classic page never calls it (an API client does); the Auto fields it shows come from the blank's `auto` report. `labels::page::spec_resolve` answers it for the server and automation | present |
| GET /api/standards, POST /api/standards | page | standards read (the desktop reads the standards file in use directly) / SAVE & LOCK and its UNDO (`labels::standards_save::save_answer`); the saved specifications are kept in the file's `ui.presets` and come back at the next start (`Takeoff::presets_from_standards`, `Page::persist_presets`); a save empties the answers kept on the old numbers | present |
| POST /api/notch_preview | page | -> `notch_designer::preview` in-process | present |
| GET /api/first_cut_checklist, POST /api/first_run | page | -> the first-run window and the engine's marker (`firstrun.rs`) | present |
| GET /api/jobs, /api/jobs/open, POST /api/jobs/save, /api/jobs/delete, /api/jobs/autosave (GET/POST) | page | job files and autosave -> `labels::stores` in-process (`ui/filemenu.rs`: SAVE and SAVE AS with the name-exists question, OPEN with the damaged-file backup question, DELETE to `_deleted`, the recent five, the restore bar, the autosave and the Recovered job); `tests/files.rs`. The browser's own copy the classic falls back to has no counterpart | present |
| POST /api/jobs/import, /api/jobs/compare, /api/jobs/import_table | page | -> `labels::job_import::{import_doc, compare_cut}` and `table_import`, in-process | present |
| POST /api/dxf/parse | page | custom part -> `labels::page::dxf_parse` from LOAD DXF (the file read, a binary DXF or a DWG sent as bytes, the units, every further shape onto a new item, the classic's words); `tests/page.rs` | present |
| POST /api/report, /api/labels | page | -> `engine::report` (reports); /api/labels is REPRINT LABEL (`engine::recut` with labels only), and /api/label_preview is PREVIEW (`labeldesign::preview_template`) | present |
| GET /api/remnants, POST /api/remnants/save, /delete, /import | page | remnants -> `labels::stores` in the classic's own `_remnants.json` (`ui/nestextra.rs`: the list, SAVE, use for the next nest, remove; GENERATE marks the used one). The import moves the old browser list over once; this window has no browser list, so nothing calls it (the engine function is held to the classic's own) | present |
| GET /api/ui_prefs, POST /api/ui_prefs/set, /import | page | page choices (favourites, tile size, first-run ticks, import columns) -> `labels::stores` in the classic's own `_ui_prefs.json` (`library.rs`, `firstrun.rs`, `ui/importwin.rs`). The import moves the old browser choices over once; this window has none, so nothing calls it | present |
| GET /api/label_templates, /get, POST /save, /delete, /api/label_preview | page | in process: the template list and PREVIEW (`labeldesign::preview_template`), and the label designer's save and delete (`labeldesign.rs`, `ui/designwin.rs`) | present |
| POST /api/fillers/shop_list | page | SAVE AS SHOP LIST on the Nest tab -> `labels::page::{filler_parts_clean, set_shop_fillers}`, the one rule the server also uses (MAX a whole number, a name 80 characters, 200 parts, a part names its item); `tests/nest.rs` | present |
| GET /api/diagnostics, POST /api/open_folder | page | -> `files::open_folder` (the desktop's file manager); the DIAGNOSTICS window makes the package in process (`labels::diagnostics`) | present |
| GET /api/download | page | -> a copy in the Downloads folder (`files::download`, a name already there is never replaced); this window has no browser to download to and no Save As dialog | partly |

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
| Boot / U-body | TRANSITIONS & OFFSETS | type `boot_rect`; fields: d, w, d2, w2, len, str | present |
| Offset · pinwheel TDC | TRANSITIONS & OFFSETS | type `offset_pinwheel`; fields: w, d, len, offx, offy | present |
| Ogee offset | TRANSITIONS & OFFSETS | type `ogee_offset`; fields: w, d, len, offy | present |
| Radius elbow | RECT ELBOWS | type `radius_elbow`; fields: w, d, throat, angle | present |
| Radius elbow 45° | RECT ELBOWS | type `radius_elbow`; fields: w, d, throat, angle | present |
| Radius elbow 60° | RECT ELBOWS | type `radius_elbow`; fields: w, d, throat, angle | present |
| Square throat elbow | RECT ELBOWS | type `radius_elbow`; fields: w, d, heelR, armA, armB | present |
| Sq throat & heel elbow | RECT ELBOWS | type `elbow_sq_throat_heel`; fields: w, d, w2, bc, cd, ang | present |
| Hard 90° vaned | RECT ELBOWS | type `radius_elbow`; fields: w, d, vaneCount | present |
| Drop cheek elbow | RECT ELBOWS | type `drop_cheek_elbow`; fields: w, d, w2, throat, angle | present |
| Sq-to-round | SQ-TO-ROUND | type `square_to_round`; fields: w, d, len, dia | present |
| Ecc sq-to-round | SQ-TO-ROUND | type `ecc_square_to_round`; fields: w, d, len, dia | present |
| Flat-back sq-to-round | SQ-TO-ROUND | type `ecc_square_to_round`; fields: w, d, len, dia | present |
| Tap | TAPS & COLLARS | type `tap_rect`; fields: w, d, len - the engine does not cut this type: shown, never posted (as the classic) | present |
| Rect tap collar | TAPS & COLLARS | type `rect_tap`; fields: w, d, len | present |
| Box on round | TAPS & COLLARS | type `box_on_round`; fields: w, d, dia | present |
| Shoe tap 45° | TAPS & COLLARS | type `shoe_tap`; fields: dia, dia2, angle, len | present |
| Dovetail tap | TAPS & COLLARS | type `dovetail_tap` (EST: display only); fields: w, d, len | present |
| Round tap collar | TAPS & COLLARS | type `round_collar`; fields: dia, len | present |
| Saddle tap | TAPS & COLLARS | type `saddle_tap`; fields: dia, dia2, len | present |
| Bellmouth | TAPS & COLLARS | type `bellmouth` (EST: display only); fields: dia, dia2, len | present |
| Pants / breeches | BRANCHES | type `pants_rect` (EST: display only); fields: w, d, w2, len | present |
| Square tee | BRANCHES | type `tee_rect`; fields: w, d, w2, bd, len, bl | present |
| Y-branch 45° | BRANCHES | type `y_branch` (EST: display only); fields: w, d, w2, len | present |
| Side takeoff | BRANCHES | type `side_takeoff` (EST: display only); fields: w, d, w2, len | present |
| Round duct | ROUND | type `straight_round`; fields: dia, len | present |
| Gored elbow 90° | ROUND | type `gore_elbow`; fields: dia, angle, gores, throat | present |
| Gored elbow 45° | ROUND | type `gore_elbow`; fields: dia, angle, gores, throat | present |
| Round reducer | ROUND | type `cone_reducer`; fields: dia, dia2, len | present |
| Round coupling | ROUND | type `round_coupling`; fields: dia, len | present |
| Round end cap | ROUND | type `round_cap`; fields: dia | present |
| Round damper | ROUND | type `round_damper`; fields: dia | present |
| Flex connector | STRAIGHT & STOCK | type `flex_section`; fields: w, d | present |
| Round offset | ROUND | type `round_offset` (EST: display only); fields: dia, angle, gores | present |
| Rain cap | ROUND | type `rain_cap` (EST: display only); fields: dia, dia2, len | present |
| End cap | CAPS & PANELS | type `end_cap`; fields: w, d | present |
| Flat panel | CAPS & PANELS | type `panel`; fields: w, len, breaks | present |
| Blank-off plate | CAPS & PANELS | type `blank_off`; fields: w, d - the engine does not cut this type: shown, never posted (as the classic) | present |
| Screen frame | CAPS & PANELS | type `screen_frame`; fields: w, d, band | present |
| Curb | CURBS & ADAPTERS | type `curb`; fields: w, d, wall, base, top, ret | present |
| Curb — no return | CURBS & ADAPTERS | type `curb`; fields: w, d, wall, base, top | present |
| Curb — end flange corner | CURBS & ADAPTERS | type `curb`; fields: w, d, wall, hem, top, endFl | present |
| Curb adapter | CURBS & ADAPTERS | type `curb_adapter`; fields: w, d, w2, d2, legOut, legIn, rise | present |
| Access panel | CAPS & PANELS | type `access_panel` (EST: display only); fields: w, d | present |
| Access door | CAPS & PANELS | type `access_door` (EST: display only); fields: w, d | present |
| Round tee | ROUND | type `round_tee`; fields: dia, dia2, len, bl | present |
| Round cross | ROUND | type `round_cross`; fields: dia, dia2, len, bl | present |
| Round lateral 45° | ROUND | type `round_lateral`; fields: dia, dia2, len, angle, bl | present |
| Ecc round reducer | ROUND | type `ecc_cone_reducer`; fields: dia, dia2, len | present |
| Flat oval duct | FLAT OVAL | type `oval_straight`; fields: w, d, len | present |
| Flat oval elbow | FLAT OVAL | type `oval_elbow`; fields: w, d, angle, gores, throat | present |
| Flat oval cap | FLAT OVAL | type `oval_cap`; fields: w, d, len | present |
| Flat oval tee | FLAT OVAL | type `oval_tee`; fields: w, d, dia, len, bl | present |
| Tap on flat oval | FLAT OVAL | type `oval_tap`; fields: w, d, dia, bl | present |
| Oval to round | FLAT OVAL | type `oval_to_round`; fields: w, d, dia, len | present |
| Oval reducer | FLAT OVAL | type `oval_reducer`; fields: w, d, w2, d2, len | present |
| Rect to oval | FLAT OVAL | type `rect_to_oval`; fields: w, d, w2, d2, len | present |
| Branch plate tap | TAPS & COLLARS | type `branch_plate` (EST: display only); fields: w, d, dia | present |
| Shoe saddle | TAPS & COLLARS | type `shoe_saddle` (EST: display only); fields: dia, dia2, len | present |
| Rect cross | BRANCHES | type `cross_rect`; fields: w, d, w2, bd, len, bl | present |
| Exhaust hood | CAPS & PANELS | type `exhaust_hood` (EST: display only); fields: w, d, len, w2, d2 | present |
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
| Custom part (DXF) | CUSTOM | type `dxf_part`; fields: - (the drawing's size is the item's W and D; LOAD DXF, Units, Mirror, Name rows; no connector, drive, seam or construction rows; the size bar is off). The sample plate, the payload (outline, holes, mirror, part name) and the Units rescale are held to the classic; the file is picked with the system's dialog in the desktop window (CHOOSE FILE..., `pick.rs`), by typing its path where the window has none, the preview draws the drawing as a slab and the COMPUTED card gives its rows; the tile's pick turns the view to 0 and tilts it to 90, as the classic's `dxfOnPick` does (`tests/page.rs`: picking_the_custom_part_turns_the_preview_flat holds that pick) | present |

## Totals

| Section | Present | Partly | Missing |
|---|---|---|---|
| Header and shell | 17 | 0 | 0 |
| Tab bar and menus | 11 | 3 | 0 |
| Takeoff: quick entry bar | 8 | 0 | 0 |
| Takeoff: fitting library | 9 | 0 | 0 |
| Takeoff: job items | 13 | 0 | 0 |
| Takeoff: preview | 11 | 1 | 0 |
| Takeoff: properties | 49 | 0 | 0 |
| Takeoff: JOB table | 4 | 0 | 0 |
| Nest | 16 | 0 | 0 |
| Cut programs | 3 | 0 | 0 |
| Estimate | 4 | 0 | 0 |
| Shop standards | 7 | 1 | 0 |
| Job files | 13 | 2 | 0 |
| Windows | 17 | 1 | 0 |
| Keyboard | 8 | 0 | 0 |
| Messages | 14 | 1 | 0 |
| API calls | 20 | 1 | 0 |
| Fitting tiles | 136 | 0 | 0 |
| **All rows** | **360** | **10** | **0** |
