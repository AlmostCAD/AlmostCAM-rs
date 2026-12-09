// Runs the classic page's own `place` (where a field box goes on the 3D preview: its anchor, then
// rings around it, until it is clear of every box already placed) on made-up anchors.
//
//   node classic_place_harness.js <classic ui/index.html> > crates/page/tests/data/model3d_place.json
const fs = require('fs');
const src = fs.readFileSync(process.argv[2], 'utf8').split('\n');
const i = src.findIndex(l => l.includes('const BW = 680 * pvK'));
let j = src.findIndex((l, n) => n > i && l.includes("return { l: at[0].toFixed(1)"));
j += 2;
const body = src.slice(i, j).join('\n');
const make = new Function('pvK', body + '\nreturn { place, boxes, forced: () => pvForced, BW, BH };');
let s = 777;
const rnd = () => { s = (s * 1103515245 + 12345) % 2147483648; return s / 2147483648; };
const cases = [];
for (let n = 0; n < 30; n++) {
  const k = [0.35, 0.6, 0.9, 1.0, 1.3][n % 5];
  const m = make(k);
  const pre = [];
  for (let q = 0; q < Math.floor(rnd() * 4); q++) { const b = { x: rnd() * 680 * k, y: rnd() * 500 * k, w: 22 + rnd() * 60, h: 16 + rnd() * 8 }; m.boxes.push(b); pre.push(b); }
  const calls = [];
  for (let q = 0; q < 3 + Math.floor(rnd() * 8); q++) {
    const x = -300 + rnd() * 600, y = -220 + rnd() * 440, w = 80 + Math.floor(rnd() * 120), h = 28;
    const r = m.place(x, y, w, h);
    calls.push({ x, y, w, h, l: r.l, t: r.t });
  }
  cases.push({ k, pre, calls, forced: m.forced() });
}
console.log(JSON.stringify({ cases }));
