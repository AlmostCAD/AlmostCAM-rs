// Runs the classic page's own `build3D` (and the builders it picks: frame, elbow, boot ...) on typed
// items. The page's component class is read from its source, only the members the builders need
// (found by following `this.name` references) are kept, and the registry rows are read the way
// `page_tile_defs.py` reads them. What the engine answers (seam words, joints, the face split, the
// auto connector names, the boot's mesh) comes from each case. Used by `page_model3d.py`.
//
//   node classic_model3d_harness.js <classic ui/index.html> <tile_picks.json> <cases.json>
//
// cases.json: [{"fit": name, "set": {key: value}, "view": {turn, tilt, zoom}, "dims": bool,
//               "eng": {"seamEdges": [..]|null, "joints": [..]|null, "faceSplit": {..}|null,
//                        "auto": {"A": name, "B": name}, "mesh": {..}|null, "meshKind": str|null}}]
// Prints [{builder, scene}] (the builder is the one build3D chose).
const fs = require('fs');
const [, , htmlPath, picksPath, casesPath] = process.argv;
const src = fs.readFileSync(htmlPath, 'utf8').split('\n');

const rows = [];
for (const line of src) {
  const t = line.trim();
  if (!t.startsWith("{ name: '") || t.indexOf("cat: '") < 0 || t.indexOf('g2: true') >= 0) continue;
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
// what the engine answered is read from the case, not fetched
members.engineSeamEdges = '  engineSeamEdges(it) { return this._eng.seamEdges; }';
members.engineSeamJoints = '  engineSeamJoints(it) { return this._eng.joints; }';
members.engineFaceSplit = '  engineFaceSplit(it) { return this._eng.faceSplit; }';
members.autoConnName = '  autoConnName(it, side) { return this._eng.auto[side] || "AUTO"; }';
members.bkey = '  bkey(it) { return "k"; }';
const seen = new Set(), queue = ['build3D'];
while (queue.length) {
  const n = queue.pop();
  if (seen.has(n) || !members[n]) continue;
  seen.add(n);
  for (const m of members[n].matchAll(/this\.([A-Za-z_$][\w$]*)/g)) queue.push(m[1]);
}
['state', 'isoIcons', 'fitlib'].forEach(n => seen.delete(n));
let pre = '';
for (const c of ['FDV', 'SPEC_AUTO', 'LOCK_OPTIONS', 'CONN_OPTIONS', 'SQ2R_APIS', 'G2_KIND']) {
  const i = src.findIndex(l => new RegExp('^const ' + c + '\\b').test(l));
  if (i >= 0) { let j = i; while (!/;\s*$/.test(src[j])) j++; pre += src.slice(i, j + 1).join('\n') + '\n'; }
}
globalThis.window = globalThis.window || {};
const C = new Function(pre + 'return class C {\n' + [...seen].map(n => members[n]).join('\n') + '\n};')();
const c = new C();
c.state = { jobSpec: '', items: [] };
c._fmap = reg;
c.fitlib = () => {};
const used = [];
['buildFrame3D', 'buildPolyElbow3D', 'buildElbow3D', 'buildS2R3D', 'buildOgee3D', 'buildBoot3D', 'buildMesh3D',
 'buildTrueMesh3D', 'buildDxf3D'].forEach(n => {
  const f = c[n];
  if (f) c[n] = function (...a) { used.push(n); return f.apply(this, a); };
});

const picks = JSON.parse(fs.readFileSync(picksPath, 'utf8'));
const out = [];
for (const k of JSON.parse(fs.readFileSync(casesPath, 'utf8'))) {
  const it = { ...picks[k.fit].item, ...k.set };
  const eng = k.eng || {};
  c._eng = { seamEdges: eng.seamEdges || null, joints: eng.joints || null, faceSplit: eng.faceSplit || null, auto: eng.auto || {} };
  c._mk = eng.mesh ? { k: eng.mesh } : (eng.meshKind ? { k: { kind: eng.meshKind } } : {});
  used.length = 0;
  const t = c.build3D(it, k.view, k.dims);
  out.push({ builder: used[0] || 'box', scene: JSON.parse(JSON.stringify(t)) });
}
console.log(JSON.stringify(out));
