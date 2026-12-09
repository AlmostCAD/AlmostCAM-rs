// Runs the classic page's own `docLines` (the checklist's markdown as the lines its window draws)
// on made-up texts.
//
//   node classic_docline_harness.js <classic ui/index.html> <texts.json>
const fs = require('fs');
const [, , htmlPath, textsPath] = process.argv;
const src = fs.readFileSync(htmlPath, 'utf8').split('\n');
const i = src.findIndex((l) => /^  docLines\(text\) \{/.test(l));
let j = i + 1;
while (!/^  \}$/.test(src[j])) j++;
const C = new Function('return class C {\n' + src.slice(i, j + 1).join('\n') + '\n};')();
const c = new C();
process.stdout.write(JSON.stringify(JSON.parse(fs.readFileSync(textsPath, 'utf8')).map((t) => c.docLines(t))));
