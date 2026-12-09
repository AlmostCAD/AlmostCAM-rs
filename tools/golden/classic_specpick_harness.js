// Runs the classic page's own spec picker and Auto lines (ui/speclib.js `SL.specPick`,
// `SL.autoLines`) on made-up standards and engine answers.
//
//   node classic_specpick_harness.js <classic ui/speclib.js> <cases.json>
//
// cases.json: {data, picks: [autoWord], lines: [{item, auto, err}]}. Prints {picks, lines}.
const fs = require('fs');
const [, , slPath, casesPath] = process.argv;
global.window = { setTimeout };
global.setTimeout = () => 0;
new Function(fs.readFileSync(slPath, 'utf8'))();
const SL = global.window.JDSL;
const spec = JSON.parse(fs.readFileSync(casesPath, 'utf8'));
const out = { picks: [], lines: [] };
for (const w of spec.picks) out.picks.push(SL.specPick({ _stdData: spec.data }, w));
for (const c of spec.lines) {
  const ctx = {
    _stdData: spec.data,
    _bk: c.auto === undefined ? {} : { k: c.auto === null ? { auto: null } : { auto: c.auto } },
    _bkErr: c.err ? { k: c.err } : {},
    bkey: () => 'k',
  };
  if (c.pending) ctx._bk.k = 'pending';
  out.lines.push(SL.autoLines(ctx, c.item));
}
console.log(JSON.stringify(out));
