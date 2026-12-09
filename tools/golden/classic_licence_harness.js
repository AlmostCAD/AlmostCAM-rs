// Runs the classic page's own licence code (the header badge, the card's title, rows and
// footnotes, the GENERATE button's words) on made-up licence states.
//
//   node classic_licence_harness.js <classic ui/index.html> <cases.json>
//
// cases.json: a list of licence objects (or null). Prints, for each, the words the classic
// builds from it.
const fs = require('fs');
const [, , htmlPath, casesPath] = process.argv;
const src = fs.readFileSync(htmlPath, 'utf8');
const a = src.indexOf("const L = S.license || null;");
const b = src.indexOf("const genStyle = ");
if (a < 0 || b < 0) throw new Error('licence code not found');
const body = src.slice(a, b) + "\nreturn { badge: licBadge, title: licTitle, help: licHelp, privacy: licPrivacyFusion, card: licCardTitle, rows: licRows, canCut, genLabel, genTitle };";
const f = new Function('S', body);
const cases = JSON.parse(fs.readFileSync(casesPath, 'utf8'));
console.log(JSON.stringify(cases.map((l) => f({ license: l }))));
