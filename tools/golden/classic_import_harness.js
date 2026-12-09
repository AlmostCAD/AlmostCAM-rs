// Runs the classic page's own `fromApiItem` and `mapEngineJob` (ui/jobfiles.js) on engine
// items: the page's component class is read from its source (every member reachable from the
// ones the mapping uses, found by following `this.name` references) and `jobfiles.js` runs in a
// vm on it. Used by `page_import_items.py`.
//
//   node classic_import_harness.js <ui/index.html> <ui/jobfiles.js> <tile_picks.json> <cases.json>
//
// cases.json: {"items": [{"id", "engine": {...}} or {"id", "fit", "set": {...}}],
//              "jobs": [{"id", "engine": {"items": [...], ...}}]}
// A case with `fit` makes its engine item by the classic's own `apiItem` of the tile's fresh pick
// with `set` typed in. Prints {items: [...], jobs: [...]}.
const fs = require('fs'), vm = require('vm');
const [, , htmlPath, jfPath, picksPath, casesPath] = process.argv;
const src = fs.readFileSync(htmlPath, 'utf8').split('\n');
const startRe = /^  ([A-Za-z_$][\w$]*)(\(.*\) \{|\s*=\s)/;
const starts = [];
src.forEach((l, i) => { const m = startRe.exec(l); if (m && i > 2000) starts.push([m[1], i]); });
const members = {};
starts.forEach(([n, i], k) => {
  const end = k + 1 < starts.length ? starts[k + 1][1] : src.length;
  if (!members[n]) members[n] = src.slice(i, end).join('\n');
});
const seen = new Set(), queue = ['apiItem', 'dimsFor', 'setFit', 'setField', 'seedItem', 'fitlib', 'fitMeta', 'cuttable', 'postable',
  'deriveRoundPos', 'dxfMeasure', 'parseIn'];
while (queue.length) {
  const n = queue.pop();
  if (seen.has(n) || !members[n]) continue;
  seen.add(n);
  for (const m of members[n].matchAll(/this\.([A-Za-z_$][\w$]*)/g)) queue.push(m[1]);
}
['state', 'setState', 'syncServer', 'persistSession', 'forceUpdate'].forEach(n => seen.delete(n));
let pre = '';
for (const c of ['FDV', 'SPEC_AUTO', 'LOCK_OPTIONS', 'CONN_OPTIONS', 'SQ2R_APIS', 'G2_KIND']) {
  const i = src.findIndex(l => new RegExp('^const ' + c + '\\b').test(l));
  if (i >= 0) { let j = i; while (!/;\s*$/.test(src[j])) j++; pre += src.slice(i, j + 1).join('\n') + '\n'; }
}
globalThis.window = globalThis.window || {};
const C = new Function(pre + 'return class C {\n' + [...seen].map(n => members[n]).join('\n') + '\n};')();
const c = new C();
c.isoIcons = () => new Proxy({}, { get: () => '' });
c.state = { jobSpec: '', items: [], jobNumber: '1001', projName: '' };
c.setState = function (p) { const patch = typeof p === 'function' ? p(this.state) : p; if (patch) this.state = Object.assign({}, this.state, patch); };
c.syncServer = () => {}; c.persistSession = () => {}; c.forceUpdate = () => {};
c._supported = ['straight_rect', 'transition_rect', 'blank'];

const win = {};
const jfSrc = fs.readFileSync(jfPath, 'utf8');
const ctx = vm.createContext({ window: win, console, setTimeout: () => 0, Math, Object, Array, JSON, String, Number, parseInt, parseFloat, isFinite, Promise, Date, isNaN,
  localStorage: undefined, document: undefined });
vm.runInContext(jfSrc, ctx);
// the paper module posts the scope tags (drawing, floor, change order ...) with every item
vm.runInContext(fs.readFileSync(require('path').join(require('path').dirname(jfPath), 'paper.js'), 'utf8'), ctx);
const JF = win.JDJF;
globalThis.window.JDPAPER = win.JDPAPER;

const picks = JSON.parse(fs.readFileSync(picksPath, 'utf8'));
const cases = JSON.parse(fs.readFileSync(casesPath, 'utf8'));
// the engine's supported types come with the cases (the Rust engine's list), as the page reads them from /api/options
if (cases.supported) c._supported = cases.supported;
if (cases.std) c._stdData = cases.std;
const strip = n => String(n).replace(/ \(CID \d+\)$/, '');
const classicName = {};
c.fitlib().forEach(f => { classicName[strip(f.name)] = f.name; });
const clean = v => JSON.parse(JSON.stringify(v === undefined ? null : v));
const out = { items: [], jobs: [] };
for (const k of cases.items || []) {
  let e = k.engine;
  if (k.fit) e = clean(c.apiItem({ ...picks[k.fit].item, fit: classicName[k.fit] || k.fit, ...(k.set || {}) }));
  const r = JF.fromApiItem(c, e, k.name || (e && e.name) || 'A-01');
  out.items.push({ id: k.id, engine: e, item: r.item ? clean(r.item) : null, why: r.why || null, tile: r.tile ? strip(r.tile) : null,
    lost: clean(r.lost || []), added: clean(r.added || []), pass: clean(r.pass || []), notes: clean(r.notes || []),
    api: r.api ? clean(r.api) : null, score: r.score === undefined ? null : r.score });
}
for (const k of cases.jobs || []) {
  const rep = JF.mapEngineJob(c, k.engine, {});
  out.jobs.push({ id: k.id, source: k.engine, items: clean(rep.items), nextId: rep.nextId, unmapped: clean(rep.unmapped), keyed: clean(rep.keyed.map(k => ({ ...k, tile: strip(k.tile) }))),
    tiles: clean(Object.fromEntries(Object.entries(rep.tiles).map(([k, v]) => [strip(k), v]))), added: clean(rep.added), idOf: clean(rep.idOf), jobSpec: rep.jobSpec,
    pairs: clean(rep.pairs.map(p => ({ name: p.name, b: p.b }))) });
}
console.log(JSON.stringify(out));
