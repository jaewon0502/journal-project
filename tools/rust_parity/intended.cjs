// Differences between Rust and the JavaScript originals that are meant.
//
// The originals are frozen, so an improvement of the Rust code makes the two sides differ.
// intended.json names what an improvement changes, one entry for each place in an answer:
//   {"item": 3, "module": "factcheck-engine", "path": "result.rows.*.allowedStatuses.*", "reason": "…"}
// `item` is the number of the improvement. A path starts with `result`, or it is `throws`
// (a refusal on one side, or two messages), `untyped` or `crash`. `*` stands for one name or
// index and `**` for any number of them. `$order` is the order of the keys of an object.
// "fn" limits an entry to one function. "needs" is the path of a second place that must differ in the
// same call: a receipt may be missing because the sentence was cut differently, and only then.
// "says" is a text that the answer of Rust must hold in that place, and "asks" one that the arguments
// of the call must hold.
// A checksum stored in a file can never be meant.
//
// compare.cjs and bridge.cjs give every differing place of every call to `check`. A call
// passes only when each of its places has an entry. With an empty list nothing differs.
'use strict';
const fs = require('node:fs'), path = require('node:path');
const {modules} = require('./codec.cjs');

const file = process.env.INTENDED || path.join(__dirname, 'intended.json');
const entries = JSON.parse(fs.readFileSync(file, 'utf8')).map((entry, i) => {
  const {item, module, fn, path: pattern, needs, says, asks, reason, ...others} = entry, [start, ...names] = String(pattern).split('.');
  const wrong = !['number', 'string'].includes(typeof item) || !/^\w+$/.test(item) ? 'item' : !modules.includes(module) ? 'module' : !/\S/.test(reason ?? '') ? 'reason'
    : !(start === 'result' || ['throws', 'untyped', 'crash'].includes(pattern)) ? 'path'
    : needs !== undefined && !/^result\.[^*]/.test(needs) ? 'needs'
    : says !== undefined && !(typeof says === 'string' && says.trim()) ? 'says'
    : asks !== undefined && !(typeof asks === 'string' && asks) ? 'asks'
    // Such a path would accept every answer.
    : names.includes('**') && names.every(name => /^\*+$/.test(name)) ? 'path' : Object.keys(others)[0];
  if (wrong) throw new Error(`${file}: entry ${i + 1} has a wrong ${wrong}`);
  return {item, module, fn, pattern: [start, ...names], needs: needs?.split('.'), says, asks, used: false};
});

const fits = ([name, ...later], at) => name === undefined ? !at.length
  : name === '**' ? fits(later, at) || at.length > 0 && fits([name, ...later], at.slice(1))
  : at.length > 0 && (name === '*' || name === at[0]) && fits(later, at.slice(1));

// Every place where two values differ. `ordered`: compare the order of keys too, and take -0 for 0,
// as JSON text does.
function places(js, rust, ordered, at) {
  const inner = value => value !== null && typeof value === 'object';
  if (!inner(js) || !inner(rust) || Array.isArray(js) !== Array.isArray(rust))
    return (ordered ? js === rust : Object.is(js, rust)) ? [] : [{at, js, rust}];
  const has = Object.hasOwn, keys = [...new Set([...Object.keys(js), ...Object.keys(rust)])];
  const found = keys.flatMap(key => has(js, key) && has(rust, key) ? places(js[key], rust[key], ordered, [...at, key])
    : [{at: [...at, key], js: js[key], rust: rust[key]}]);
  const [before, after] = [js, rust].map(value => Object.keys(value).filter(key => has(js, key) && has(rust, key)));
  if (ordered && before.join('\0') !== after.join('\0')) found.push({at: [...at, '$order'], js: before, rust: after});
  return found;
}

// The places of two outcomes: {result}, {throws}, {throws, crash} or {untyped}.
function differences(js, rust, ordered) {
  const start = 'untyped' in rust ? 'untyped' : js.crash || rust.crash ? 'crash' : 'throws' in js || 'throws' in rust ? 'throws' : 'result';
  const whole = [{at: [start], js: js.throws ?? js.result, rust: rust.untyped ?? rust.throws ?? rust.result}];
  const found = start === 'result' ? places(js.result, rust.result, ordered, [start]) : whole;
  return found.length ? found : whole;
}

// Both values of a place as text, with everything that differs. `+N` counts the characters at the start or
// the end of two long strings that are left out, because they are equal.
function sides({js, rust}) {
  if (typeof js !== 'string' || typeof rust !== 'string') return [js, rust].map(value => JSON.stringify(value) ?? 'missing');
  const least = Math.min(js.length, rust.length), around = 60;
  let start = 0, end = 0;
  while (start < least && js[start] === rust[start]) start++;
  while (end < least - start && js.at(-1 - end) === rust.at(-1 - end)) end++;
  [start, end] = [start, end].map(equal => equal > 2 * around ? equal - around : 0);
  return [js, rust].map(value => (start ? `+${start} ` : '') + JSON.stringify(value.slice(start, value.length - end)) + (end ? ` +${end}` : ''));
}

const total = new Map();
let paths;
// Whether every place of this call has an entry. `line` counts from 1 in the file of calls.
// Every place goes to the file PATHS.
function check(line, {module, fn, args}, found) {
  if (process.env.PATHS && paths === undefined) {
    paths = fs.openSync(process.env.PATHS, 'w');
    fs.writeSync(paths, 'item\tfunction\tline\tplace\tjs\trust\n');
  }
  const holds = (value, text) => !text || (JSON.stringify(value) ?? '').includes(text);
  const met = ({needs, says, asks}, rust) => (!needs || found.some(({at}) => fits(needs, at))) && holds(rust, says) && holds(args, asks);
  return found.map(({at, js, rust}) => {
    const entry = entries.find(e => e.module === module && (!e.fn || e.fn === fn) && fits(e.pattern, at) && met(e, rust));
    if (entry) entry.used = true;
    const item = entry ? String(entry.item) : 'NONE', name = `${module}.${fn}`;
    if (paths !== undefined) fs.writeSync(paths, [item, name, line, at.join('.'), ...sides({js, rust})].join('\t') + '\n');
    const place = at.map(key => /^\d+$/.test(key) ? '*' : key).join('.'), key = [item, name, place].join('\t');
    const sum = total.get(key) ?? total.set(key, {item, function: name, place, count: 0, 'first line': line}).get(key);
    sum.count++;
    return Boolean(entry);
  }).every(Boolean);
}

// Print the places by item.
function report() {
  if (total.size) {
    console.log('\nPlaces that differ:');
    console.table([...total.values()].sort((a, b) => (b.item === 'NONE') - (a.item === 'NONE') || a.item.localeCompare(b.item, 'en', {numeric: true})));
    if (paths !== undefined) console.log(`each place of each call: ${process.env.PATHS}`);
  }
  for (const {item, module, pattern, used} of entries) if (!used) console.log(`not seen here: item ${item}, ${module} ${pattern.join('.')}`);
}

module.exports = {differences, check, report, sides};
