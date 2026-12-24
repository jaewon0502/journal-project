// Answer JSONL calls from stdin with the original JavaScript modules.
'use strict';
const fs = require('node:fs'), path = require('node:path');
const {encode, decode, modules} = require('./codec.cjs');
const api = Object.fromEntries(modules.map(name => [name, require(path.join(__dirname, '../../docs/reader', `evidence-${name}.js`))]));
// readline would also split at U+2028 and U+2029 inside a call.
for (const line of fs.readFileSync(0, 'utf8').split('\n')) {
  if (!line.trim()) continue;
  const call = JSON.parse(line);
  let answer;
  try {
    const chained = call.fn.endsWith('()'), fn = api[call.module][call.fn.replace(/\(\)$/, '')];
    const first = fn(...(chained ? call.args[0] : call.args).map(decode));
    answer = {result: encode(!chained ? first : first ? first(...call.args[1].map(decode)) : first)};
  } catch (error) { answer = {throws: String(error.message)}; }
  process.stdout.write(JSON.stringify(answer) + '\n');
}
