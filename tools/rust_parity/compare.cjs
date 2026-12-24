// Compare Rust answers with JavaScript answers: compare.cjs <calls.jsonl> <answers.jsonl> [module]
// Int/float spelling does not matter. Error messages do. Key order matters for the review modules,
// whose answers go into work files.
//   crashed  the JavaScript fails with a TypeError on arguments of the wrong shape
//   untyped  the JavaScript answers, and the Rust types cannot hold the arguments
// A call with a `stored` value, a checksum in a saved file, must also give exactly that value.
'use strict';
const fs = require('node:fs'), {isDeepStrictEqual} = require('node:util'), {review} = require('./codec.cjs');
const read = file => fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).map(JSON.parse);
const [calls, answers] = process.argv.slice(2, 4).map(read), only = process.argv[4];
if (calls.length !== answers.length) throw new Error(`${calls.length} calls, ${answers.length} answers`);
const table = {}, shown = {}, reviews = new Set(review);
const equal = (module, a, b) => reviews.has(module) ? JSON.stringify(a) === JSON.stringify(b) : isDeepStrictEqual(a, b);
let failed = 0, stored = 0;
// The first place where two values differ.
const place = (a, b, at = '') => {
  if (a === null || b === null || typeof a !== 'object' || typeof b !== 'object') return `${at || 'answer'}: ${JSON.stringify(a)} / ${JSON.stringify(b)}`;
  const key = [...new Set([...Object.keys(a), ...Object.keys(b)])].find(key => !isDeepStrictEqual(a[key], b[key]));
  if (key === undefined) return `${at || 'answer'}: key order ${Object.keys(a)} / ${Object.keys(b)}`;
  return place(a[key] ?? undefined, b[key] ?? undefined, `${at}.${key}`);
};
const show = (key, kind, i, call, answer) => {
  if ((shown[key + kind] = (shown[key + kind] || 0) + 1) > 3) return;
  const short = value => JSON.stringify(value ?? null).slice(0, 700);
  console.log(`\n--- ${key} ${kind} (line ${i + 1})\nargs ${short(call.args)}\njs   ${short(call.throws ?? call.result)}\nrust ${short(answer.untyped ?? answer.throws ?? answer.result)}${'result' in call && 'result' in answer ? '\nfirst at ' + place(call.result, answer.result).slice(0, 700) : ''}`);
};
calls.forEach((call, i) => {
  if (only && call.module !== only) return;
  const key = `${call.module}.${call.fn}`, answer = answers[i];
  const row = table[key] ??= {calls: 0, same: 0, refused: 0, different: 0, crashed: 0, untyped: 0, unported: 0};
  row.calls++;
  if (answer.unported) { row.unported++; failed++; return; }
  if (call.crash) { row.crashed++; return; }
  const agrees = 'throws' in call ? call.throws === answer.throws : equal(call.module, call.result, answer.result);
  if (agrees && (!('stored' in call) || call.stored === answer.result)) {
    if ('stored' in call) stored++;
    row['throws' in call ? 'refused' : 'same']++;
    return;
  }
  if ('untyped' in answer) { row.untyped++; show(key, 'untyped', i, call, answer); return; }
  row.different++; failed++;
  show(key, 'different', i, call, answer);
});
console.table(table);
if (stored) console.log(`${stored} checksums stored in files are equal to both answers`);
process.exitCode = failed ? 1 : 0;
