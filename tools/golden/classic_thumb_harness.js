// Runs the classic page's own `stdThumb(label, group)`: the small drawing beside a Shop
// Standards row.
//
//   node classic_thumb_harness.js <classic ui/index.html> <cases.json>
//
// cases.json: [[label, group], ...]. Prints, for each, {hasThumb, tp: [{d, f, s, w, da}]}.
const fs = require('fs');
const [, , htmlPath, casesPath] = process.argv;
const src = fs.readFileSync(htmlPath, 'utf8');
const a = src.indexOf('  stdThumb(label, group) {');
const b = src.indexOf('  loadStandards() {');
if (a < 0 || b < 0) throw new Error('stdThumb not found');
const cls = new Function('class A {\n' + src.slice(a, b) + '\n}\nreturn new A();')();
const cases = JSON.parse(fs.readFileSync(casesPath, 'utf8'));
console.log(JSON.stringify(cases.map(([l, g]) => cls.stdThumb(l, g))));
