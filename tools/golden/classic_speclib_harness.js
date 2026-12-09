// Runs the classic page's own SPECIFICATIONS / CONNECTOR & SEAM LIBRARY code (ui/speclib.js) on
// made-up standards: the draft, its changes, the questions it asks and what the cards show after
// each step. The page's component, its question window and its fetch are plain stubs.
//
//   node classic_speclib_harness.js <classic ui/speclib.js> <cases.json> <classic ui/index.html>
// (the page's own `inchStrict` and `parseIn` read what is typed)
//
// cases.json: [{data, supported, ops: [...]}]. An op is {op: name, ...}: unlock, lock, type
// (id, raw), specPick (key), specAdd, specClone, specRename, specDelete, specDefault, rowAdd,
// rowDel (i), tbl (name), libAdd, libClone, libRename, libDelete, libHide, accAdd, accDel (i),
// group (name), libPick (key), fstdType (i, to), fstdField (i, to), fstdDel (i), answer (id,
// text) for the question the last op asked, reset, undoReset, saved.
const fs = require('fs');
const [, , slPath, casesPath, htmlPath] = process.argv;
global.window = { setTimeout };
global.setTimeout = () => 0;
new Function(fs.readFileSync(slPath, 'utf8'))();
const SL = global.window.JDSL;
const src = fs.readFileSync(htmlPath, 'utf8').split('\n');
const startRe = /^  ([A-Za-z_$][\w$]*)(\(.*\) \{|\s*=\s)/;
const starts = [];
src.forEach((l, i) => { const m = startRe.exec(l); if (m && i > 2000) starts.push([m[1], i]); });
const members = {};
starts.forEach(([n, i], k) => {
  const end = k + 1 < starts.length ? starts[k + 1][1] : src.length;
  if (!members[n]) members[n] = src.slice(i, end).join('\n');
});
const Page = new Function('return class C {\n' + ['inchStrict', 'parseIn', 'frac'].map((n) => members[n]).join('\n') + '\n};')();
const copy = (v) => JSON.parse(JSON.stringify(v));

function ids(o, out) {
  if (Array.isArray(o)) o.forEach((x) => ids(x, out));
  else if (o && typeof o === 'object') {
    if (typeof o.on === 'function' && o.id) out[o.id] = o;
    Object.keys(o).forEach((k) => { if (typeof o[k] === 'object') ids(o[k], out); });
  }
  return out;
}
const cell = (o) => ({ v: o.v, bad: o.inv === 'true' });
function proj(c) {
  const v = SL.vals(c), s = c.state.sl, sp = v.sp, lib = v.lib;
  return {
    specKey: s.specKey, libKey: s.libKey, tbl: s.tbl, libGroup: s.libGroup,
    msg: c.state.stdMsg ? c.state.stdMsg.text : null,
    changes: SL.changes(c), dirty: SL.dirtyRows(c).map((x) => x.label), invalid: SL.invalid(c),
    sp: {
      opts: sp.specOpts.map((o) => [o.v, o.t]), has: !!sp.has, flag: sp.flag || '', isDefault: !!sp.isDefault,
      defaultText: sp.defaultText, head: sp.head.map(cell), sels: sp.sels.map(cell), source: sp.source, note: sp.note,
      counts: sp.counts || '', rowAddText: sp.rowAddText,
      rect: sp.rect.map((r) => ({ cells: [r.up, r.ga, r.un, r.jt, r.jc, r.ja, r.jr, r.ic, r.ia, r.ir, r.is].map(cell), basis: r.basis })),
      round: sp.round.map((r) => ({ cells: [r.up, r.ga].map(cell), basis: r.basis })),
      oval: sp.oval.map((r) => ({ cells: [r.up, r.ga].map(cell), basis: r.basis })),
      styles: sp.styles.map((r) => ({ cells: [r.up, r.un, r.li].map(cell) })),
      fstd: sp.fstd.map((r) => ({ type: r.type, field: r.field, val: cell(r.val) })),
    },
    lib: { opts: lib.opts.map((o) => [o.v, o.t]), key: lib.key, has: !!lib.has, flag: lib.flag || '', kindText: lib.kindText || '', hideText: lib.hideText,
      acc: (lib.acc || []).map((a) => [a.name, a.per, a.qty, a.unit, a.cost].map(cell)) },
  };
}

const out = [];
for (const k of JSON.parse(fs.readFileSync(casesPath, 'utf8'))) {
  let asked = null;
  global.window.JDJF = { ask: (c, spec, then) => { asked = { spec, then }; } };
  const c = { state: { stdLocked: true, stdMsg: null }, _stdData: copy(k.data), _supported: k.supported, announce() {} };
  Object.setPrototypeOf(c, Page.prototype);
  c.setState = (p) => { Object.assign(c.state, typeof p === 'function' ? p(c.state) : p); };
  SL.load(c, k.data);
  const rec = { start: proj(c), steps: [] };
  for (const op of k.ops) {
    const v = SL.vals(c);
    let ask = null;
    if (op.op !== 'answer') asked = null;
    c.state.stdMsg = null;
    switch (op.op) {
      case 'unlock': c.state.stdLocked = false; break;
      case 'lock': c.state.stdLocked = true; break;
      case 'type': { const f = ids(v, {})[op.id]; if (!f) throw new Error('no field ' + op.id); f.on(op.raw); break; }
      case 'blur': { const f = ids(v, {})[op.id]; f.onBlur(); break; }
      case 'specPick': v.sp.onPick({ target: { value: op.key } }); break;
      case 'specAdd': v.sp.onAdd(); break;
      case 'specClone': v.sp.onClone(); break;
      case 'specRename': v.sp.onRename(); break;
      case 'specDelete': v.sp.onDelete(); break;
      case 'specDefault': v.sp.onDefault(); break;
      case 'rowAdd': v.sp.onRowAdd(); break;
      case 'rowDel': v.sp[op.tbl][op.i].onDel(); break;
      case 'tbl': v.sp.tabs.find((t) => t.t === op.name).on(); break;
      case 'libAdd': v.lib.onAdd(); break;
      case 'libClone': v.lib.onClone(); break;
      case 'libRename': v.lib.onRename(); break;
      case 'libDelete': v.lib.onDelete(); break;
      case 'libHide': v.lib.onHide(); break;
      case 'accAdd': v.lib.onAccAdd(); break;
      case 'accDel': v.lib.acc[op.i].onDel(); break;
      case 'group': v.lib.groups.find((t) => t.t === op.name).on(); break;
      case 'libPick': v.lib.onPick({ target: { value: op.key } }); break;
      case 'fstdType': v.sp.fstd[op.i].onType({ target: { value: op.to } }); break;
      case 'fstdField': v.sp.fstd[op.i].onField({ target: { value: op.to } }); break;
      case 'fstdDel': v.sp.fstd[op.i].onDel(); break;
      case 'answer': { const a = asked; asked = null; a.then(op.id, op.text); break; }
      case 'reset': SL.reset(c); break;
      case 'undoReset': SL.undoReset(c); break;
      default: throw new Error('op ' + op.op);
    }
    if (asked && op.op !== 'answer') ask = { title: asked.spec.title, body: asked.spec.body, input: asked.spec.input || null, buttons: asked.spec.buttons.map((b) => [b.id, b.label]) };
    rec.steps.push({ op, ask, after: proj(c) });
  }
  const d = copy(k.data);
  rec.merged = { words: SL.merge(c, d), data: d };
  out.push(rec);
}
process.stdout.write(JSON.stringify(out));
