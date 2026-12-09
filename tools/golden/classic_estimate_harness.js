// Runs the classic page's own `itemEstimate`, `estimateJob`, `fmtUsd` and the strings its `vals`
// builds for the ESTIMATE tab on made-up jobs. The members are read from the page's component
// class (`index.html`); the three the cases stand in for (`bkey`, `itemGauge`, `dimsFor`) are
// plain stubs: a case gives each item's engine pieces, its resolved gauge and its size words.
//
//   node classic_estimate_harness.js <classic ui/index.html> <cases.json>
//
// cases.json: [{rates, weights, lib, items: [{id, fit, qty, mat, gauge, auto, dims, pieces: [{X, H, area?}]}],
// verify}]. Prints, per case, the job's tiles and table words, and each item's estimate.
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
const want = ['itemEstimate', 'estimateJob', 'fmtUsd', 'pieceSf', 'mapMat'];
const C = new Function('return class C {\n' + want.map(n => members[n]).join('\n') + '\n};')();
const c = new C();
c.bkey = (it) => it.id;
c.itemGauge = (it) => (it.gauge === 'Auto' ? (it.auto || '') : it.gauge);
c.itemGaugeWord = (it) => { if (!it) return ''; if (it.gauge !== 'Auto') return it.gauge || ''; const g = c.itemGauge(it); return g ? g + ' (auto)' : 'Auto'; };

const out = [];
for (const k of JSON.parse(fs.readFileSync(casesPath, 'utf8'))) {
  c._rates = k.rates; c._weights = k.weights; c._bk = {};
  const S = { items: k.items, server: { accessories: k.lib || null } };
  c.state = S;
  k.items.forEach(it => { c._bk[it.id] = it.pieces && it.pieces.length ? { all: it.pieces } : undefined; });
  // the strings `vals` builds (index.html, the ESTIMATE tab block), written out as it writes them
  const je = c.estimateJob(S.items);
  const on = !!(c._rates && c._rates.material_per_lb);
  const tiles = on ? {
    estMetal: c.fmtUsd(je.metal), estAcc: c.fmtUsd(je.acc), estLabor: c.fmtUsd(je.labor), estTotal: c.fmtUsd(je.total),
    estLine: je.sf.toFixed(1) + ' sf · ' + (je.lbOk ? je.lb.toFixed(1) : '—') + ' lb',
    estMin: je.mins.toFixed(0) + ' shop min',
  } : { estMetal: '', estAcc: '', estLabor: '', estTotal: '', estLine: '', estMin: '' };
  const rows = S.items.map(it => {
    const bk = c._bk[it.id];
    const pieces = bk && bk.all ? bk.all : (bk ? [bk] : []);
    const q = parseInt(it.qty) || 1;
    let isf = 0; pieces.forEach(b => { if (b && b.X && b.H) isf += c.pieceSf(b); });
    isf *= q;
    const wmap = c._weights && c._weights[c.mapMat(it.mat)];
    const w1 = wmap && wmap[c.itemGauge(it)];
    const ilb = w1 ? isf * w1 : null;
    const e = c.itemEstimate(it);
    return { id: it.id, fit: it.fit || 'Straight duct', dims: it.dims, qty: it.qty || '1',
      mat: c.itemGaugeWord(it) + ' ' + (it.mat === 'Galvanized' ? 'Galv' : (it.mat || '')),
      sf: isf ? isf.toFixed(1) : '—', lb: ilb ? ilb.toFixed(1) : '—',
      cost: e ? ('$' + Math.round(e.total)) : '—' };
  });
  const a = S.server && S.server.accessories;
  const libAcc = (a && a.lines && a.lines.length) ? 'From the connector library: ' + a.lines.map(l => (l.unit === 'ea' ? l.qty : (Math.round(l.qty * 10) / 10)) + ' ' + (l.unit === 'ea' ? '' : l.unit + ' ') + l.name).join(' · ') : '';
  let tq = 0; S.items.forEach(it => tq += parseInt(it.qty) || 1);
  out.push({
    tiles, rows, libAcc, totQty: String(tq),
    totSf: je.sf ? je.sf.toFixed(1) : '—',
    totLb: (je.lbOk && je.lb) ? je.lb.toFixed(1) : '—',
    totCost: (je.dOk && je.total) ? ('$' + Math.round(je.total)) : '—',
    ratesVerify: !!(k.estimatingBlock && (k.estimatingBlock.verify === true || (k.estimatingBlock.material_per_lb || {})._verify)),
    est: S.items.map(it => c.itemEstimate(it)),
    job: { sf: je.sf, lb: je.lb, mins: je.mins, metal: je.metal, acc: je.acc, labor: je.labor, total: je.total, qty: je.qty, lbOk: je.lbOk, dOk: je.dOk },
  });
}
console.log(JSON.stringify(out));
