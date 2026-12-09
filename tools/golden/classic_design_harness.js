// Runs the classic page's own LABEL DESIGNER edits (`ui/paper.js`: `newFromPreset`, `addField`,
// `delField`, `setSeries`, `setField`, `dragStart`, `fieldKey`) on made-up templates.
//
//   node classic_design_harness.js <classic ui/paper.js> <cases.json>
//
// cases.json: [{tpl, tpls: {presets, series_default}, sel, steps: [{op, ...}]}]
// Prints, for each case, the template and the picked field after each step.
const fs = require('fs');
const [, , jsPath, casesPath] = process.argv;
const listeners = {};
global.window = { addEventListener(k, f) { listeners[k] = f; }, removeEventListener(k) { delete listeners[k]; } };
new Function(fs.readFileSync(jsPath, 'utf8'))();
const P = global.window.JDPAPER;
const out = [];
for (const k of JSON.parse(fs.readFileSync(casesPath, 'utf8'))) {
  const c = { state: { pp: { ld: { open: true, tpl: k.tpl ? JSON.parse(JSON.stringify(k.tpl)) : null, sel: k.sel == null ? -1 : k.sel, zoom: 1 }, tpls: k.tpls } }, paper: {} };
  c.setState = function (f, cb) { const o = typeof f === 'function' ? f(this.state) : f; this.state = { ...this.state, ...o }; if (cb) cb(); };
  const steps = [];
  for (const s of k.steps) {
    if (s.op === 'preset') P.newFromPreset(c, s.preset);
    else if (s.op === 'add') P.addField(c, s.kind, s.key);
    else if (s.op === 'del') P.delField(c);
    else if (s.op === 'series') P.setSeries(c, s.k, s.v);
    else if (s.op === 'field') P.setField(c, s.i, s.k, s.v);
    else if (s.op === 'key') P.fieldKey(c, { key: s.key, shiftKey: !!s.shift, altKey: !!s.alt, preventDefault() {} }, s.i);
    else if (s.op === 'drag') {
      P.dragStart(c, { clientX: 0, clientY: 0, preventDefault() {}, stopPropagation() {} }, s.i, s.mode);
      listeners.pointermove({ clientX: s.dx * 96, clientY: s.dy * 96 });
      listeners.pointerup({});
    }
    const L = c.state.pp.ld;
    steps.push({ tpl: L.tpl, sel: L.sel, dirty: !!L.dirty });
  }
  out.push(steps);
}
process.stdout.write(JSON.stringify(out));
