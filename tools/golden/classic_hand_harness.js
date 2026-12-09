// Runs the classic page's own Nest code on a made-up nest: the hand changes (`nudgeSel`,
// `rotateSel`, `mirrorSel`, `alignSel`, `sendSelTo`), UNDO / REDO (`pushUndo`, `undo`, `redo`),
// the cut order (`moveOrder`), the part drag (`startPartDrag`), the refusal words and the spot
// it names (`nestRefusal`), the torch tick (`simTick`) and the machine selects
// (`machineOptList`, `stockOptList`, `machineSummary`). The members are read from the page's
// component class (`index.html`); the page's state is a plain object, the engine's answer is
// the made-up `server` (what `/api/preview` would return), and the calls to the engine are
// stubs that count themselves.
//
//   node classic_hand_harness.js <classic ui/index.html> <cases.json>
//
// cases.json: [{server, cam, machines?, steps: [...]}]. Prints, for each case, one record per
// step: the layout, the cut order, the steps to undo and redo, the parts as the page draws them
// and whatever the step asked for.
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
// the members the steps run, and what they reach (found by following `this.name`), except the
// parts of the page that make a nest without the engine (the page never uses them with a server)
const roots = ['snap16', 'snapG', 'pname', 'ensureLayout', 'pushUndo', 'undo', 'redo', 'mutateLayout',
  'nudgeSel', 'rotateSel', 'mirrorSel', 'alignSel', 'sendSelTo', 'orderFor', 'moveOrder', 'nestRefusal',
  'simTick', 'effParts', 'partMap', 'nestAll', 'rotLocal', 'rotPt', 'nestCoil', 'frac', 'startPartDrag',
  'machinePicked', 'machineOptList', 'stockOptList', 'machineSummary', 'setMachine', 'setStock',
  'stockPicked', 'stockWord', 'stockDesc'];
const deny = new Set(['flat', 'state', 'svgPoint', 'persistSession', 'syncServer', 'announce', 'setState']);
const seen = new Set();
const queue = roots.slice();
while (queue.length) {
  const n = queue.pop();
  if (seen.has(n) || deny.has(n) || !members[n]) continue;
  seen.add(n);
  for (const m of members[n].matchAll(/this\.([A-Za-z_$][\w$]*)/g)) queue.push(m[1]);
}
global.window = { listeners: {}, addEventListener(k, f) { this.listeners[k] = f; }, removeEventListener(k) { delete this.listeners[k]; } };
const C = new Function('return class C {\n' + [...seen].map(n => members[n]).join('\n') + '\n};')();

const clone = (v) => JSON.parse(JSON.stringify(v));
const r4 = (v) => Math.round(v * 1e4) / 1e4;
const layoutOf = (L) => {
  if (!L) return null;
  const o = {};
  Object.keys(L).sort().forEach(k => {
    if (k === 'sep') return;
    const e = L[k];
    o[k] = { sheet: e.sheet, x: r4(e.x), y: r4(e.y), rot: e.rot || 0, flip: e.flip ? 1 : 0 };
  });
  return o;
};
const partsOf = (c) => c.effParts().map(p => ({ pid: p.pid, name: c.pname(p), sheet: p.sheet, px: r4(p.px), py: r4(p.py), w: r4(p.w), h: r4(p.h) }));

const out = [];
for (const k of JSON.parse(fs.readFileSync(casesPath, 'utf8'))) {
  const c = new C();
  let syncs = 0;
  c.state = {
    server: clone(k.server), layout: k.layout ? clone(k.layout) : null, cutOrder: k.cutOrder ? clone(k.cutOrder) : null, undoStack: [], redoStack: [], nestSel: [],
    cadEnts: [], items: [], actSheet: 0, grid: { on: false, snap: false, size: 1 }, alignGuides: [],
    sim: { playing: false, dist: 0, speed: 10 }, machines: k.machines || [], machineDefault: k.machineDefault || '',
    machine: '', mStock: '', nestTool: 'select', nestRefused: null,
  };
  c._stdData = { cam: k.cam };
  c.setState = (p, cb) => { const patch = typeof p === 'function' ? p(c.state) : p; Object.assign(c.state, patch); if (cb) cb(); };
  c.persistSession = () => {};
  c.syncServer = () => { syncs++; };
  c.announce = () => {};
  c.svgPoint = (evt) => ({ x: evt.x, y: evt.y });
  const recs = [];
  for (const step of k.steps) {
    const rec = { step: step.do };
    if (step.sel) c.state.nestSel = step.sel.slice();
    syncs = 0;
    switch (step.do) {
      case 'nudge': c.nudgeSel(step.d); break;
      case 'rotate': c.rotateSel(); break;
      case 'mirror': c.mirrorSel(); break;
      case 'align': c.alignSel(step.axis); break;
      case 'send': c.sendSelTo(step.to); break;
      case 'undo': c.undo(); break;
      case 'redo': c.redo(); break;
      case 'order': {
        const ps = c.effParts().filter(p => p.sheet === step.sheet);
        c.moveOrder(step.sheet, step.idx, step.dir, c.orderFor(step.sheet, ps));
        break;
      }
      case 'drag': {
        c.state.grid.snap = !!step.snap;
        const pm = c.partMap();
        const evt = { x: step.press[0], y: step.press[1], preventDefault() {}, currentTarget: { ownerSVGElement: {} } };
        c.startPartDrag(evt, pm[step.lead], 1);
        rec.moves = [];
        for (const m of step.moves) {
          window.listeners.pointermove({ x: m[0], y: m[1] });
          rec.moves.push({ layout: layoutOf(c.state.layout), guides: clone(c.state.alignGuides) });
        }
        window.listeners.pointerup();
        break;
      }
      case 'refusal': {
        // the move was refused: the layout the person made is on the page, the one before it
        // is the last step to undo
        c.state.undoStack = [{ layout: clone(step.before), cutOrder: null, cadEnts: [] }];
        c.state.layout = clone(step.after);
        const ref = c.nestRefusal(step.msg);
        rec.refusal = ref;
        break;
      }
      case 'sim': {
        c.state.sim = { playing: true, dist: step.dist || 0, speed: step.speed };
        c._simRate = step.feed / 60 * 0.05 * step.speed;   // the rate renderVals hands the timer
        c._simTotal = step.total;
        rec.dists = [];
        for (let i = 0; i < step.ticks; i++) { c.simTick(); rec.dists.push([r4(c.state.sim.dist), c.state.sim.playing]); }
        break;
      }
      case 'machines': {
        rec.opts = c.machineOptList();
        rec.picked = {};
        for (const id of step.ids) {
          c.state.machine = id;
          rec.picked[id] = { stocks: c.stockOptList(), tag: c.machineSummary(), desc: c.stockDesc(step.w || 60), word: c.stockWord() };
        }
        break;
      }
      case 'set_machine': c.setMachine(step.id); break;
      case 'set_stock': c.setStock(step.id); break;
      default: throw new Error('no step ' + step.do);
    }
    rec.layout = layoutOf(c.state.layout);
    rec.order = clone(c.state.cutOrder);
    rec.undo = c.state.undoStack.length;
    rec.redo = c.state.redoStack.length;
    rec.act = c.state.actSheet;
    rec.syncs = syncs;
    rec.parts = partsOf(c);
    recs.push(rec);
  }
  out.push(recs);
}
console.log(JSON.stringify(out));
