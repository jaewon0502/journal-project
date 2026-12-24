// Compare Rust answers with JavaScript answers: compare.cjs <calls.jsonl> <answers.jsonl> [module]
// Object key order and int/float spelling do not matter. Everything else does.
'use strict';
const fs = require('node:fs'), {isDeepStrictEqual} = require('node:util');
const read = file => fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).map(JSON.parse);
const [calls, answers] = process.argv.slice(2, 4).map(read), only = process.argv[4];
if (calls.length !== answers.length) throw new Error(`${calls.length} calls, ${answers.length} answers`);
const table = {}, shown = {};
let failed = 0;
calls.forEach((call, i) => {
  if (only && call.module !== only) return;
  const key = `${call.module}.${call.fn}`, row = table[key] ??= {calls: 0, same: 0, different: 0, unported: 0};
  row.calls++;
  if (answers[i].unported) { row.unported++; failed++; return; }
  if (!('throws' in call) && isDeepStrictEqual(call.result, answers[i].result)) { row.same++; return; }
  row.different++; failed++;
  if ((shown[key] = (shown[key] || 0) + 1) <= 3)
    console.log(`\n--- ${key} (line ${i + 1})\nargs ${JSON.stringify(call.args).slice(0, 1500)}\njs   ${JSON.stringify(call.throws ?? call.result).slice(0, 1200)}\nrust ${JSON.stringify(answers[i].result).slice(0, 1200)}`);
});
console.table(table);
process.exitCode = failed ? 1 : 0;
