// Compare Rust answers with JavaScript answers: compare.cjs <calls.jsonl> <answers.jsonl> [module]
// Int/float spelling does not matter. Error messages do. Key order matters for the review modules,
// whose answers go into work files.
//   intended  the answers differ only in places that intended.json lists
//   crashed   the JavaScript fails with a TypeError on arguments of the wrong shape, and Rust gives no result
//   untyped   the JavaScript answers, and the Rust types cannot hold the arguments. UNTYPED_OK=1 allows it.
//   unasked   the page answers without Rust
// A call with a `stored` value, a checksum in a saved file, must also give exactly that value.
'use strict';
const fs = require('node:fs'), {isDeepStrictEqual} = require('node:util'), {review, unasked} = require('./codec.cjs');
const {differences, check, report, sides} = require('./intended.cjs');
const read = file => fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).map(JSON.parse);
const [calls, answers] = process.argv.slice(2, 4).map(read), only = process.argv[4];
if (calls.length !== answers.length) throw new Error(`${calls.length} calls, ${answers.length} answers`);
const table = {}, shown = {}, reviews = new Set(review);
const equal = (module, a, b) => reviews.has(module) ? JSON.stringify(a) === JSON.stringify(b) : isDeepStrictEqual(a, b);
let failed = 0, stored = 0;
const show = (key, kind, i, call, answer, found) => {
  if ((shown[key + kind] = (shown[key + kind] || 0) + 1) > 3) return;
  const short = value => (JSON.stringify(value) ?? 'missing').slice(0, 700);
  console.log(`\n--- ${key} ${kind} (line ${i + 1})\nargs ${short(call.args)}\njs   ${short(call.throws ?? call.result)}\nrust ${short(answer.untyped ?? answer.throws ?? answer.result)}`);
  if (found) console.log(`first at ${found[0].at.join('.')}: ${sides(found[0]).map(side => side.slice(0, 700)).join(' / ')}`);
};
calls.forEach((call, i) => {
  if (only && call.module !== only) return;
  const key = `${call.module}.${call.fn}`, answer = answers[i];
  const row = table[key] ??= {calls: 0, same: 0, refused: 0, intended: 0, different: 0, crashed: 0, untyped: 0, unported: 0, unasked: 0};
  row.calls++;
  if (unasked(call)) { row.unasked++; return; }
  if (call.crash && !('result' in answer)) { row.crashed++; return; }
  if (answer.unported) { row.unported++; failed++; return; }
  const agrees = !call.crash && ('throws' in call ? call.throws === answer.throws : equal(call.module, call.result, answer.result));
  if (agrees && (!('stored' in call) || call.stored === answer.result)) {
    if ('stored' in call) stored++;
    row['throws' in call ? 'refused' : 'same']++;
    return;
  }
  if ('untyped' in answer && process.env.UNTYPED_OK) { row.untyped++; show(key, 'untyped', i, call, answer); return; }
  const found = 'stored' in call ? [{at: ['stored'], js: call.stored, rust: answer.result}] : differences(call, answer, reviews.has(call.module));
  if (check(i + 1, call, found)) { row.intended++; return; }
  row['untyped' in answer ? 'untyped' : 'different']++; failed++;
  show(key, 'different', i, call, answer, found);
});
console.table(table);
if (stored) console.log(`${stored} checksums stored in files are equal to both answers`);
report();
process.exitCode = failed ? 1 : 0;
