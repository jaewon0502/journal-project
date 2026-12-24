// Compare the page modules, which ask Rust through WebAssembly, with the JavaScript
// originals: bridge.cjs <calls.jsonl> [module]
// Stricter than compare.cjs: undefined values, functions, half surrogate pairs and
// errors must match too. The order of keys may differ. Five differences pass:
//   intended  the answers differ only in places that intended.json lists
//   crashed   both sides throw a TypeError on arguments of the wrong shape
//   untyped   the JavaScript answers, and the Rust types cannot hold the arguments. UNTYPED_OK=1 allows it.
//   cut       a quote of a rating starts or ends inside an emoji, and Rust cannot find it. The page then
//             has to answer exactly as the original does for a quote that is not in the text.
//   a key of a finder or search answer whose value is undefined, which Rust leaves out
'use strict';
const fs = require('node:fs'), path = require('node:path');
const {decode, modules, review, fileOf, clockAt, setClock} = require('./codec.cjs');
const {differences, check, report, sides} = require('./intended.cjs');
require('./log.cjs');
const [file, only] = process.argv.slice(2);
if (only && !modules.includes(only)) throw new Error(`there is no module ${only}, only ${modules.join(', ')}`);
if (!fs.statSync(file).size) throw new Error(`${file} has no calls`);
const load = folder => Object.fromEntries(modules.map(name => [name, require(path.join(__dirname, folder, fileOf(name)))]));
const original = load('reference'), page = load('../../docs/reader');
// Both sides record a verdict at the same time.
let now = 0;
setClock(() => now);

// The value as plain JSON with sorted keys, without losing what JSON cannot hold.
const plain = (value, sparse) => {
  const each = list => Array.from(list, item => plain(item, sparse));
  if (value === undefined) return {$undefined: true};
  if (typeof value === 'function') return {$function: true};
  if (typeof value === 'number' && (!Number.isFinite(value) || Object.is(value, -0))) return {$number: Object.is(value, -0) ? '-0' : String(value)};
  if (value instanceof Set) return {$set: each(value)};
  if (value instanceof Map) return {$map: each(value)};
  if (!value || typeof value !== 'object') return value;
  const keys = Object.keys(value).filter(key => !sparse || value[key] !== undefined).sort();
  if (Array.isArray(value) && keys.length === value.length) return each(value);
  const fields = Object.fromEntries(keys.map(key => [key, plain(value[key], sparse)]));
  // A regular expression match is an array with named properties.
  return Array.isArray(value) ? {$array: fields} : fields;
};
// Every group of up to four words can be the label of a printed row.
const labels = query => query.split(/\s+/u).flatMap((_, i, words) => [1, 2, 3, 4].map(n => words.slice(i, i + n).join(' ')));
function ask(api, {module, fn, args}) {
  try {
    const chained = fn.endsWith('()'), member = api[module][fn.replace(/\(\)$/, '')];
    const first = typeof member === 'function' ? member(...(chained ? args[0] : args).map(decode)) : member;
    if (fn === 'rowQuestion' && first) return {result: plain([first, labels(args[0]).map(label => [false, true].map(column =>
      [first.matchingLabel(label, column), first.matches(label, column)]))])};
    return {result: plain(!chained ? first : first ? first(...args[1].map(decode)) : first, module === 'finder' || module === 'search')};
  } catch (error) {
    const throws = `${error.name}: ${error.message}`;
    if (!(error instanceof TypeError) || /[가-힣]|^Invalid URL$/.test(error.message)) return {throws};
    return error.message.endsWith('cannot read these arguments') ? {untyped: throws} : {throws, crash: true};
  }
}

// The answer of the original when an unused character stands for each half of an emoji at the edge of a
// quote, as in core.js. Null when no quote is cut.
const strings = (value, change) => JSON.parse(JSON.stringify(value), (key, inner) => typeof inner === 'string' ? change(inner, key) : inner);
function askCut(call) {
  const json = JSON.stringify(call.args), chars = new Map();
  let next = 0xe000;
  const mark = half => {
    if (!chars.has(half)) {
      while (json.includes(String.fromCharCode(next))) next++;
      chars.set(half, String.fromCharCode(next++));
    }
    return chars.get(half);
  };
  const args = strings(call.args, (text, key) => !/quote$/i.test(key) ? text
    : text.replace(/^\s*[\udc00-\udfff]|[\ud800-\udbff]\s*$/g, edge => edge.replace(/[\ud800-\udfff]/, mark)));
  if (!chars.size) return null;
  return strings(ask(original, {...call, args}), text => [...chars].reduce((out, [half, char]) => out.replaceAll(char, half), text));
}
const table = {}, shown = {}, reviews = new Set(review);
fs.readFileSync(file, 'utf8').split('\n').forEach((line, i) => {
  if (!line) return;
  const call = JSON.parse(line), key = `${call.module}.${call.fn}`;
  if (call.module === 'url' || only && call.module !== only) return;
  now = clockAt(i);
  const row = table[key] ??= {calls: 0, intended: 0, different: 0, crashed: 0, untyped: 0, cut: 0};
  let js = ask(original, call), before = JSON.stringify(js);
  const rust = ask(page, call), after = JSON.stringify(rust);
  row.calls++;
  if (js.crash && (rust.crash || 'untyped' in rust)) { row.crashed++; return; }
  if (before === after) return;
  const cut = askCut(call), expected = JSON.stringify(cut);
  if (cut && expected !== before) {
    row.cut++;
    if (expected === after) return;
    [js, before] = [cut, expected];
  }
  const untyped = 'untyped' in rust && reviews.has(call.module);
  if (untyped && process.env.UNTYPED_OK) { row.untyped++; return; }
  const found = differences(js, rust, false);
  if (check(i + 1, call, found)) { row.intended++; return; }
  row[untyped ? 'untyped' : 'different']++; process.exitCode = 1;
  if ((shown[key] = (shown[key] || 0) + 1) <= 3)
    console.log(`\n--- ${key}\nargs ${JSON.stringify(call.args).slice(0, 1500)}\njs   ${before.slice(0, 1200)}\npage ${after.slice(0, 1200)}\nfirst at ${found[0].at.join('.')}: ${sides(found[0]).map(side => side.slice(0, 700)).join(' / ')}`);
});
console.table(table);
report();
