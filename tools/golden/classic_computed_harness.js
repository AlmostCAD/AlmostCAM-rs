// Runs the classic page's own COMPUTED rows (`computed`, its `sqRows`, the coil numbers `nestCoil`
// and the folded summary) on typed items and made-up engine answers. The rows are cut out of the
// classic's render function (from `const CU = this.nestCoil()` to the folded summary) and run with
// the page's own member functions; what the render function gets from the engine (the pieces, the
// face split, the machine's stock numbers) comes from each case.
//
//   node classic_computed_harness.js <classic ui/index.html> <tile_picks.json> <cases.json>
//
// cases.json: [{"fit": name, "set": {key: value}, "eng": {"blanks": [engine blanks]|null,
//   "faceSplit": {..}|null, "refused": ""|text}, "cam": {standards cam numbers}, "server": {..}|null,
//   "machines": [..], "machine": id, "stock": id, "folded": bool}]
// Prints [{rows: [{k, v, col}], summary, sumCol, coil: {w, lo, hi}|null, word}].
const fs = require('fs');
const [, , htmlPath, picksPath, casesPath] = process.argv;
const src = fs.readFileSync(htmlPath, 'utf8').split('\n');

const rows = [];
for (const line of src) {
  const t = line.trim();
  if (!t.startsWith("{ name: '") || t.indexOf("cat: '") < 0) continue;
  rows.push(t.replace(/aka: \[[^\]]*\],/, '').replace(/ icon: [^,]*,/, '')
    .replace(/ tip: '(?:[^'\\]|\\.)*',/, '').replace(/ note: '(?:[^'\\]|\\.)*'/, '').replace(/,$/, ''));
}
const reg = {};
for (const d of eval('[' + rows.join(',\n') + ']')) reg[d.name.replace(/ \(CID \d+\)$/, '')] = d;

const startRe = /^  ([A-Za-z_$][\w$]*)(\(.*\) \{|\s*=\s)/;
const starts = [];
src.forEach((l, i) => { const m = startRe.exec(l); if (m && i > 2000) starts.push([m[1], i]); });
const members = {};
starts.forEach(([n, i], k) => {
  const end = k + 1 < starts.length ? starts[k + 1][1] : src.length;
  if (!members[n]) members[n] = src.slice(i, end).join('\n');
});
members.bkey = '  bkey(it) { return "k"; }';
// the straight duct's own estimate `flat` draws before the engine answers: the block after the transition's
{
  const f0 = src.findIndex(l => /^  flat\(it\) \{/.test(l));
  const a = src.findIndex((l, n) => n > f0 && /^    const sa = this\.seamAllow\(it\.lock\), p = sa\.p, t = sa\.t;/.test(l));
  const b = src.findIndex((l, n) => n > a && /^    return \{ X, H, pts, bends, twoL \};/.test(l));
  members.flatStraight = '  flatStraight(it) {\n    const w = this.parseIn(it.w), d = this.parseIn(it.d), L = this.parseIn(it.len);\n' + src.slice(a, b + 1).join('\n') + '\n  }';
}

// the render function's own text: the definitions the rows read, then the rows themselves
const find = (re, from = 0) => { const i = src.findIndex((l, n) => n >= from && re.test(l)); if (i < 0) throw new Error('not found: ' + re); return i; };
const defsFrom = find(/^    const selMeta = this\.fitMeta\(selFit\);/), defsTo = find(/^    const isPinwheelSel = /);
const defs = src.slice(defsFrom, defsTo + 1).filter(l => /^    (const|\/\/)/.test(l) || /^      /.test(l)).join('\n');
const rowsFrom = find(/^    const CU = this\.nestCoil\(\);/), rowsTo = find(/^    const compSumCol = /, rowsFrom);
const body = src.slice(rowsFrom, rowsTo + 1).join('\n');

const seen = new Set(), queue = ['flatStraight', 'ENGINE_FLAT_GENS', 'normFit', 'nestCoil', 'stockWord', 'frac', 'parseIn', 'engineGirth', 'sqElbowProfile', 'transConDefault', 'effStrCon', 'dispStrCon', 'bootStr', 'fitMeta', 'engineFaceSplit', 'engineBlank', 'cuttable', 'postable'];
for (const m of (body + defs).matchAll(/this\.([A-Za-z_$][\w$]*)/g)) queue.push(m[1]);
while (queue.length) {
  const n = queue.pop();
  if (seen.has(n) || !members[n]) continue;
  seen.add(n);
  for (const m of members[n].matchAll(/this\.([A-Za-z_$][\w$]*)/g)) queue.push(m[1]);
}
['state', 'isoIcons', 'fitlib', 'setState', 'fetchBlank', 'fetchSplit', 'announce', 'winSt', 'maybeStockWarn', 'itemErrFor', 'postable'].forEach(n => seen.delete(n));
let pre = '';
for (const c of ['FDV', 'SPEC_AUTO', 'LOCK_OPTIONS', 'CONN_OPTIONS', 'SQ2R_APIS', 'G2_KIND']) {
  const i = src.findIndex(l => new RegExp('^const ' + c + '\\b').test(l));
  if (i >= 0) { let j = i; while (!/;\s*$/.test(src[j])) j++; pre += src.slice(i, j + 1).join('\n') + '\n'; }
}
globalThis.window = globalThis.window || {};
const C = new Function(pre + 'return class C {\n' + [...seen].map(n => members[n]).join('\n') + '\n};')();

const fn = new Function('self', 'it', 'flat',
  'with (new Proxy({}, { has: (t, n) => typeof n === "string" && !["self", "it", "flat"].includes(n) && !(n in globalThis), get: (t, n) => { if (n === Symbol.unscopables) return undefined; throw new Error("free: " + String(n)); } })) {\n' +
  'return (function () {\n' +
  'const sel = it;\nconst S = this.state;\nconst emptyJob = false;\nconst selFit = sel.fit || "Straight duct";\n' + defs + '\n' +
  'const notes = [];\nconst flSel = flat(sel);\n' + body + '\n' +
  'return { rows: computed, summary: compSummary, sumCol: compSumCol, coil: CU, word: SWD };\n}).call(self);\n}');

const picks = JSON.parse(fs.readFileSync(picksPath, 'utf8'));
const out = [];
for (const k of JSON.parse(fs.readFileSync(casesPath, 'utf8'))) {
  const c = new C();
  const it = { ...picks[k.fit].item, ...k.set };
  const eng = k.eng || {};
  const T = (bl) => ({
    name: bl.name, X: bl.H, H: bl.W, pts: [], holes: [], area: null, bends: [],
    fits: bl.fits !== false, seamEdges: bl.seam_edges || [], connRole: bl.conn_role || '',
    face: bl.face || '', facePc: bl.face_pc || 0, facePcs: bl.face_pcs || 0
  });
  c.state = { items: [it], selId: it.id, jobSpec: '', machines: k.machines || [], machine: k.machine || '', machineDefault: '', mStock: k.stock || '',
              server: k.server || null };
  c._fmap = reg;
  c.fitlib = () => {};
  if (k.supported) c._supported = k.supported;
  c._stdData = { cam: k.cam || {}, seams: k.seams || {} };
  c._bk = {}; c._bkErr = {}; c._bkAsk = {}; c._sk = {};
  const blanks = eng.blanks && eng.blanks.length ? eng.blanks.map(T) : null;
  if (blanks) c._bk.k = { ...blanks[0], all: blanks, faceSplit: eng.faceSplit || null, auto: null, warnings: [], notes: [], joints: [], construction: '' };
  if (eng.refused) c._bkErr.k = eng.refused;
  c.postable = () => k.postable !== false;
  c.winSt = () => ({ min: !!k.folded });
  c.fetchSplit = () => {};
  c.maybeStockWarn = () => null;
  c.DLG = { stock: {} };
  c.itemErrFor = () => null;
  const flat = (sel) => {
    const FM = c.fitMeta(sel.fit);
    const FG = FM ? FM.gen : 'straight';
    // no engine answer: a straight duct's own estimate, any other tile a stand-in
    if (!blanks && FG === 'straight' && !['Transition', 'Offset'].includes(c.normFit(sel))) return c.flatStraight(sel);
    if (!blanks) return { X: 8, H: 8, pts: [], bends: [], twoL: false, count: 1 };
    if ((FM && FM.tmesh) || (FM && c.ENGINE_FLAT_GENS.includes(FG)))
      return { ...blanks[0], pieces: blanks, all: blanks, count: blanks.length, twoL: false };
    const fit = c.normFit(sel);
    const isT = fit === 'Transition' || fit === 'Offset';
    const sv = c._bk.k;
    const strCon = !isT ? c.dispStrCon(sel) : null;
    return { X: sv.X, H: sv.H, pts: sv.pts, bends: sv.bends, all: sv.all, construction: '', twoL: !isT && strCon === 'Two L pieces', count: sv.all.length };
  };
  let r;
  try { r = fn(c, it, flat); } catch (e) { throw new Error(k.fit + ': ' + e.message); }
  out.push(JSON.parse(JSON.stringify(r)));
}
console.log(JSON.stringify(out));
