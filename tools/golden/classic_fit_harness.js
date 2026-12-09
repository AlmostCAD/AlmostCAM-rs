// Runs the classic page's own `fitEdgeLabels` on made-up edge words, field boxes and fixed boxes
// (a seeded generator, so the same file comes out every time).
//
//   node classic_fit_harness.js <classic ui/index.html> > crates/page/tests/data/model3d_fit.json
const fs = require('fs');
const src = fs.readFileSync(process.argv[2], 'utf8').split('\n');
const i = src.findIndex(l => l.startsWith('  fitEdgeLabels('));
let j = i + 1;
while (!/^  [A-Za-z_$][\w$]*\(.*\) \{/.test(src[j])) j++;
const C = new Function('return class C {\n' + src.slice(i, j).join('\n') + '\n};')();
const c = new C();
let s = 12345;
const rnd = () => { s = (s * 1103515245 + 12345) % 2147483648; return s / 2147483648; };
const kinds = ['seam', 'conn', 'dim', 'seam', 'other'];
const words = ['PITTS', 'BIG PITTS', 'BUTTON PUNCH', '12"', '1\' 6"', 'POCKET LOCK', 'W', 'BAR SLIP'];
const cases = [];
for (let n = 0; n < 40; n++) {
  const k = 0.5 + rnd() * 1.0;
  const labels = [];
  const nl = 2 + Math.floor(rnd() * 9);
  for (let q = 0; q < nl; q++) {
    const ax = -250 + rnd() * 500, ay = -200 + rnd() * 400;
    const ang = -80 + rnd() * 160, len = 20 + rnd() * 220;
    const bx = ax + len * Math.cos(ang * Math.PI / 180), by = ay + len * Math.sin(ang * Math.PI / 180);
    const nx = -Math.sin(ang * Math.PI / 180), ny = Math.cos(ang * Math.PI / 180);
    labels.push({ txt: words[Math.floor(rnd() * words.length)], kind: kinds[Math.floor(rnd() * kinds.length)],
      ax, ay, bx, by, nx, ny, o: rnd() < 0.8 ? 11 : 0, f: [0.5, 0.15, 0.85, 0.32][Math.floor(rnd() * 4)], ang, len });
  }
  const boxes = [];
  for (let q = 0; q < Math.floor(rnd() * 5); q++) boxes.push({ x: rnd() * 680 * k, y: rnd() * 500 * k, w: 40 + rnd() * 120, h: 28 });
  const fixed = [];
  for (let q = 0; q < Math.floor(rnd() * 4); q++) fixed.push({ cx: rnd() * 680 * k, cy: rnd() * 500 * k, ux: 1, uy: 0, vx: 0, vy: 1, hw: 11 + rnd() * 20, hh: 8 + rnd() * 3 });
  const out = c.fitEdgeLabels(labels, boxes, k, fixed);
  cases.push({ k, labels, boxes, fixed, out: out.map(o => ({ txt: o.txt, fs: o.fs, sw: o.sw, tf: o.tf })) });
}
console.log(JSON.stringify({ cases }));
