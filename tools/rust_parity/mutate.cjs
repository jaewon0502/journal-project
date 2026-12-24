// Print seeded variations of recorded calls: mutate.cjs <calls.jsonl> <count> [seed] [module]
// Small edits (a year, a digit, a missing line) reach branches the tests do not.
'use strict';
const fs = require('node:fs'), {review, unasked} = require('./codec.cjs');
const [file, count, seed = '1', only] = process.argv.slice(2);
const {random, pick, edit} = require('./variations.cjs')(seed);
const calls = fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).map(JSON.parse).filter(c => !only || c.module === only);
const groups = Object.values(Object.groupBy(calls, c => `${c.module}.${c.fn}`));
// Names and checksums that only a program writes. Most changes to them end in the same refusal.
const written = new Set(['id', 'status', 'contentStatus', 'allowedStatuses', 'start', 'end', 'level', 'rowId', 'sourceId', 'protocol', 'binding',
  'articleBinding', 'coreBinding', 'references', 'checksum', 'sourceKey', 'recordedAt', 'category', 'format', 'version']);
const reviews = new Set(review);
// These keys of the source readers hold fixed codes, not text. A search answer goes back into
// withSourcePhrase, and only the program writes it: a damaged code there tests nothing.
const codes = new Set(['state', 'reason', 'fiscalStage', 'stage', 'match', 'requestedUnit', 'phraseSearch', 'phraseMatch']);
const code = (key, value) => codes.has(key) || key === 'unit' && /^%p?$/.test(value);
const change = (value, donor, keep) => {
  if (typeof value === 'string') {
    if (random() < .12 && typeof donor === 'string') return donor;
    for (let n = 1 + Math.floor(random() * 3); random() < .75 && n > 0; n--) value = edit(value);
    return value;
  }
  if (Array.isArray(value)) return value.map((v, i) => change(v, donor?.[i], keep));
  if (value && typeof value === 'object') return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, k.startsWith('$') || k === 'year' && random() < .8 || (keep ? written.has(k) && random() < .97 : code(k, v)) ? v : change(v, donor?.[k], keep)]));
  if (typeof value === 'number' && random() < .1) return Math.max(0, value + pick([-1, 1]));
  return value;
};
for (let i = 0; i < Number(count); i++) {
  const group = pick(groups);
  let made;
  // Draw again when the page would answer alone, because such a call compares nothing.
  for (let tries = 0; tries < 20 && (!made || unasked(made)); tries++) {
    const call = pick(group);
    made = {module: call.module, fn: call.fn, args: change(call.args, pick(group).args, reviews.has(call.module))};
  }
  process.stdout.write(JSON.stringify(made) + '\n');
}
