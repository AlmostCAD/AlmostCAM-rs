// Runs the classic page's own `apiItem` and `dimsFor` on typed items: the page's component
// class is read from its source, only the members those two need (found by following
// `this.name` references) are kept, and the registry rows are read the way
// `page_tile_defs.py` reads them. Used by `page_tile_fits.py`.
//
//   node classic_page_harness.js <classic ui/index.html> <tile_picks.json> <cases.json>
//
// cases.json: [{"fit": name, "set": {key: value, ...}}]; an item is the classic's fresh pick
// of the tile with the keys set. Prints [{fit, set, payload, dims}].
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
const seen = new Set(), queue = ['apiItem', 'dimsFor'];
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

const picks = JSON.parse(fs.readFileSync(picksPath, 'utf8'));
const out = [];
for (const k of JSON.parse(fs.readFileSync(casesPath, 'utf8'))) {
  const it = { ...picks[k.fit].item, ...k.set };
  out.push({ fit: k.fit, set: k.set, payload: JSON.parse(JSON.stringify(c.apiItem(it))), dims: c.dimsFor(it) });
}
console.log(JSON.stringify(out));
