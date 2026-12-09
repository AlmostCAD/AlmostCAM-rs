// Runs the classic page's own `splitDraw` (the tiny drawing in FACE LARGER THAN STOCK) and
// `chooseSplit` (what CENTERED / FULL SHEET + FILLER / AT... write on the item) on made-up
// engine questions. Used by `page_stock.py`.
//
//   node classic_split_harness.js <classic ui/index.html> <cases.json>
//
// cases.json: [{ask, fsplit}] (fsplit: what the item already carries, or null).
// Prints [{draw, chosen: {equal, max, at}}] (chosen: the `fsplit` the answer wrote).
const fs = require('fs');
const [, , htmlPath, casesPath] = process.argv;
const src = fs.readFileSync(htmlPath, 'utf8').split('\n');
const startRe = /^  ([A-Za-z_$][\w$]*)(\(.*\) \{|\s*=\s)/;
const starts = [];
src.forEach((l, i) => { const m = startRe.exec(l); if (m && i > 2000) starts.push([m[1], i]); });
const members = {};
starts.forEach(([n, i], k) => {
  const end = k + 1 < starts.length ? starts[k + 1][1] : src.length;
  if (!members[n]) members[n] = src.slice(i, end).join('\n');
});
const want = ['chooseSplit', 'splitDraw', 'frac'];
const C = new Function('return class C {\n' + want.map(n => members[n]).join('\n') + '\n};')();
const out = [];
for (const k of JSON.parse(fs.readFileSync(casesPath, 'utf8'))) {
  const c = new C();
  const sel = { id: 'A-01', fsplit: k.fsplit || undefined };
  c.state = { items: [sel], selId: 'A-01' };
  c.bkey = () => 'k';
  c._bkAsk = { k: k.ask };
  c.setState = () => {};
  let got;
  c.setField = (f, v) => { got = v; };
  const chosen = {};
  ['equal', 'max', 'at'].forEach(m => { got = null; c.chooseSplit(m); chosen[m] = got; });
  out.push({ draw: c.splitDraw(k.ask).map(d => ({ label: d.label, txt: d.txt, bg: d.bg })), chosen });
}
console.log(JSON.stringify(out));
