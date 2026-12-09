// Runs the classic page's own Shop Standards code on made-up standards: `loadStandards` (the
// rows the tab builds from the file), `stdRowError` (a row's refusal words), `saveStandards`
// (what it posts and what it says), `cancelStandards` and `undoStandardsSave`. The members are
// read from the page's component class (`index.html`); the page's state, its fetch and its
// live-region speaker are plain stubs.
//
//   node classic_standards_harness.js <classic ui/index.html> <cases.json>
//
// cases.json: [{data, typed: [[label, text]], saveAnswer?, steps: [...]}] where a step is
// "save", "cancel", "undo" (UNDO of the message), "unlock". Prints, per case, the rows as
// loaded, each row's error and dirt, and one record per step (the body posted, the message,
// the rows' values after).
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
const want = ['loadStandards', 'inchStrict', 'stdRule', 'stdRowError', 'stdFid', 'stdRowsFlat', 'stdGet', 'stdShow',
  'saveStandards', 'stdSaved', 'stdDirty', 'stdDirtyRows', 'cancelStandards', 'undoStandardsSave', 'undoStandardsDiscard',
  'parseIn', 'frac'];
global.window = {};
let fetchAnswer = { ok: true };
let posted = [];
global.jdFetch = (url, opts) => {
  if (opts && opts.body) posted.push({ url, body: JSON.parse(opts.body) });
  const ans = url === '/api/standards' && opts && opts.method === 'POST' ? fetchAnswer : JSON.parse(JSON.stringify(global.__data));
  return Promise.resolve({ json: () => Promise.resolve(ans) });
};
global.fetch = () => Promise.reject(new Error('no mock'));
const C = new Function('return class C {\n' + want.map(n => members[n]).join('\n') + '\n};')();
const flush = () => new Promise(r => setTimeout(r, 0));

const rowsOf = (c) => c.state.std.map(g => ({ title: g.title, rows: g.rows.map(r => ({ label: r.label, val: r.val, unit: r.unit, st: r.st, text: !!r.text, path: r.path })) }));
const vals = (c) => c.state.std.map(g => g.rows.map(r => r.val));

(async () => {
  const out = [];
  for (const k of JSON.parse(fs.readFileSync(casesPath, 'utf8'))) {
    global.__data = k.data;
    posted = [];
    const c = new C();
    c.state = { std: [], stdLocked: true, stdMsg: null, stdTouched: {}, stdTried: false, company: {}, presets: [], presetName: '', liveMsg: '', liveErr: '' };
    c.setState = (p) => { const patch = typeof p === 'function' ? p(c.state) : p; Object.assign(c.state, patch); };
    c.announce = () => {};
    c.syncServer = () => {};
    c.loadStandards();
    await flush();
    const loaded = rowsOf(c);
    const rec = { loaded, steps: [] };
    // a typed value goes into the row with that label (the first one)
    for (const [label, text] of k.typed || []) {
      const r = c.stdRowsFlat().find(x => x.label === label);
      if (!r) throw new Error('no row ' + label);
      r.val = text;
    }
    rec.errors = c.stdRowsFlat().map(r => [r.label, c.stdRowError(r)]);
    rec.dirty = c.stdRowsFlat().filter(r => c.stdDirty(r)).map(r => r.label);
    c.state.stdLocked = false;
    for (const step of k.steps || []) {
      posted = [];
      if (step === 'save') {
        fetchAnswer = k.saveAnswer || { ok: true };
        c.state.stdMsg = null;
        const r = c.saveStandards();
        await flush();
        rec.steps.push({ step, returned: r, posted, msg: c.state.stdMsg, locked: c.state.stdLocked, vals: vals(c), tried: c.state.stdTried });
      } else if (step === 'cancel') {
        c.cancelStandards();
        rec.steps.push({ step, msg: c.state.stdMsg, locked: c.state.stdLocked, vals: vals(c) });
      } else if (step === 'undo') {
        c.undoStandardsSave();
        await flush();
        rec.steps.push({ step, posted, msg: c.state.stdMsg });
      } else if (step === 'undo-discard') {
        c.undoStandardsDiscard();
        rec.steps.push({ step, msg: c.state.stdMsg, locked: c.state.stdLocked, vals: vals(c) });
      }
    }
    out.push(rec);
  }
  console.log(JSON.stringify(out));
})();
