#!/usr/bin/env python3
"""The classic page's job table rules, run on made-up items.

    python3 -I tools/golden/page_jobtable.py <classic program folder> crates/page/tests/data/jobtable_words.json

Loads the classic page's own `ui/paper.js` (the scope tags, the SHOW / SORT / CO VIEW filter, SET) in
node and records what it answers on a made-up set of items: each item's tags, the rows each filter and
sort leaves, what SET says and does, and the SHOW values and button words. The test is
crates/page/tests/jobtable.rs.
"""
import json
import os
import subprocess
import sys
import tempfile

HARNESS = r'''
const fs = require('fs'), vm = require('vm');
const src = fs.readFileSync(process.argv[2], 'utf8');
const win = { jdFetch: null };
const ctx = vm.createContext({ window: win, console, setTimeout: () => 0, Math, Object, Array, JSON, String, Number, parseInt, parseFloat, isFinite });
vm.runInContext(src, ctx);
const P = win.JDPAPER;
const items = [
  { id: 'A-01', change_order: 'CO-10', drawing: 'M-201', location: '2 / SA-1' },
  { id: 'A-02', change_order: 'CO-2', drawing: ' M-201 ', location: '' },
  { id: 'A-03', change_order: '', drawing: 'M-3', floor: '3', system: 'EA-2' },
  { id: 'A-04', change_order: 'co-2', drawing: '', location: 'Roof' },
  { id: 'A-05', change_order: 'CO-1', drawing: 'M-10', location: 'a/b/c' },
];
const msgs = [];
win.JDJF = { toast: (c, k, m) => msgs.push([k, m]) };
function mk(pp, sel) {
  const c = { state: { items: items.map(i => Object.assign({}, i)), selId: sel || '', pp }, setState(f) { const r = typeof f === 'function' ? f(this.state) : f; Object.assign(this.state, r); } };
  return c;
}
const out = { items, tags: {}, visible: [], bulk: [], vals: [] };
items.forEach(it => { out.tags[it.id] = ['drawing', 'floor', 'system', 'change_order'].map(k => P.tagOf(it, k)); });
const cases = [
  {}, { sort: 'change_order' }, { sort: 'drawing' }, { coView: true }, { fKey: 'change_order', fVal: 'co-2' }, { fKey: 'drawing', fVal: '-' },
  { fKey: 'floor', fVal: '3' }, { fKey: 'system', fVal: 'SA-1' }, { fKey: 'drawing', fVal: 'M-201', sort: 'change_order' },
];
cases.forEach(pp => { const c = mk(pp); out.visible.push({ pp, ids: P.visible(c, c.state.items).map(i => i.id) }); });
const bulks = [
  { checked: { 'A-01': true, 'A-03': true }, bulkKey: 'drawing', bulkVal: '  M-9   x ' },
  { checked: {}, bulkKey: 'floor', bulkVal: '' , sel: 'A-04' },
  { checked: {}, bulkKey: 'floor', bulkVal: '2' },
  { checked: { 'A-02': true }, bulkKey: 'user1', bulkVal: 'x'.repeat(61) },
  { checked: { 'A-02': true }, bulkKey: 'change_order', bulkVal: '' },
];
bulks.forEach(b => { const c = mk({ checked: b.checked, bulkKey: b.bulkKey, bulkVal: b.bulkVal }, b.sel); msgs.length = 0; c.syncServer = () => {}; P.bulkSet(c);
  out.bulk.push({ b, msg: msgs.slice(), items: c.state.items.map(i => [i.id, i[b.bulkKey] === undefined ? null : i[b.bulkKey]]) }); });
[{ fKey: 'change_order' }, { fKey: 'drawing', checked: { 'A-01': true, 'A-02': true }, coView: false }, { fKey: 'floor', fVal: '3', checked: { 'A-09': true } }].forEach(pp => {
  const c = mk(pp);
  try { const v = P.vals(c); out.vals.push({ pp, fVals: v.fVals.map(x => [x.v, x.t]), shown: v.shown, bulkBtn: v.bulkBtn, coLabel: v.coLabel, allChecked: v.allChecked }); } catch (e) { out.vals.push({ pp, err: String(e) }); }
});
console.log(JSON.stringify(out));
'''


def main():
    src, out = sys.argv[1], sys.argv[2]
    with tempfile.TemporaryDirectory() as d:
        h = os.path.join(d, "harness.js")
        with open(h, "w", encoding="utf-8") as fh:
            fh.write(HARNESS)
        res = subprocess.run(["node", h, os.path.join(src, "ui", "paper.js")], check=True, capture_output=True, text=True)
    data = json.loads(res.stdout)
    with open(out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(data, fh, indent=1, ensure_ascii=True)
        fh.write("\n")


if __name__ == "__main__":
    main()
