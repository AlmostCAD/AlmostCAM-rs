// Runs the classic page's own CUT BY HAND members on a made-up window: `segRole`, `addSegCut`,
// `dropSegCut`, `moveSegCut` and `saveSegCut`. The members are read from the page's component
// class (`index.html`); the state is a plain object, `setState` applies itself at once, and the
// calls out to the engine, the autosave and the announcer are stubs that say what was asked.
//
//   node classic_seg_harness.js <classic ui/index.html> <cases.json>
//
// cases.json: [{base: [{role, W, H}], cuts: {role: [{axis, at}]}, items: [{id, segCuts?}],
//   steps: [{op: 'add'|'drop'|'move'|'save'|'clear', role?, axis?, i?, v?}]}]
// Prints, for each case, the cut lines, the items' segCuts, whether the layout was dropped and
// the words announced after each step.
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
const roots = ['segRole', 'snap16', 'setSegCuts', 'addSegCut', 'dropSegCut', 'moveSegCut', 'saveSegCut', 'parseIn'];
const deny = new Set(['state', 'setState', 'previewSegCut', 'announce', 'syncServer']);
const seen = new Set();
const queue = roots.slice();
while (queue.length) {
  const n = queue.pop();
  if (seen.has(n) || deny.has(n) || !members[n]) continue;
  seen.add(n);
  for (const m of members[n].matchAll(/this\.([A-Za-z_$][\w$]*)/g)) queue.push(m[1]);
}
global.window = {};
const C = new Function('return class C {\n' + [...seen].map(n => members[n]).join('\n') + '\n};')();
const out = [];
for (const k of JSON.parse(fs.readFileSync(casesPath, 'utf8'))) {
  const c = new C();
  c.state = { segCut: { id: k.items[0].id, base: k.base, cuts: JSON.parse(JSON.stringify(k.cuts)), res: {}, err: '' }, items: JSON.parse(JSON.stringify(k.items)), layout: { keep: 1 }, cutOrder: ['a'] };
  c.setState = function (f, cb) { const o = typeof f === 'function' ? f(this.state) : f; this.state = { ...this.state, ...o }; if (cb) cb(); };
  let said = '';
  c.previewSegCut = () => {};
  c.announce = (w) => { said = w; };
  c.syncServer = () => {};
  const steps = [];
  for (const s of k.steps) {
    said = '';
    if (s.op === 'add') c.addSegCut(s.role, s.axis);
    else if (s.op === 'drop') c.dropSegCut(s.role, s.i);
    else if (s.op === 'move') c.moveSegCut(s.role, s.i, s.v);
    else if (s.op === 'save') c.saveSegCut(false);
    else if (s.op === 'clear') c.saveSegCut(true);
    steps.push({ cuts: c.state.segCut ? c.state.segCut.cuts : null, items: c.state.items.map(i => ({ id: i.id, segCuts: i.segCuts || null })), layout_dropped: c.state.layout === null && c.state.cutOrder === null, said });
  }
  out.push(steps);
}
process.stdout.write(JSON.stringify(out));
