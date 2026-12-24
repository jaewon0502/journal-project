// Compare the page modules, which ask Rust through WebAssembly, with the JavaScript
// originals: bridge.cjs <calls.jsonl> [module]
// Stricter than compare.cjs: undefined values, functions, half surrogate pairs and
// errors must match too. The order of keys may differ. Three differences pass:
//   crashed  both sides throw a TypeError on arguments of the wrong shape
//   untyped  the JavaScript answers, and the Rust types cannot hold the arguments
//   a key of a finder or search answer whose value is undefined, which Rust leaves out
'use strict';
const fs = require('node:fs'), path = require('node:path');
const {decode, modules, review, fileOf, clockAt} = require('./codec.cjs');
require('./log.cjs');
const [file, only] = process.argv.slice(2);
const load = folder => Object.fromEntries(modules.map(name => [name, require(path.join(__dirname, folder, fileOf(name)))]));
const original = load('reference'), page = load('../../docs/reader');
// Both sides record a verdict at the same time.
const RealDate = Date;
let now = 0;
globalThis.Date = class extends RealDate {
  constructor(...args) { super(...(args.length ? args : [now])); }
  static now() { return now; }
};

const show = (value, sparse) => {
  if (typeof value === 'function') return 'function';
  if (value instanceof Set || value instanceof Map) return value.constructor.name + show([...value], sparse);
  if (!value || typeof value !== 'object') return Object.is(value, -0) ? '-0' : JSON.stringify(value) ?? String(value);
  // A regular expression match is an array with named properties.
  return (Array.isArray(value) ? 'array' : 'object') + '{' + Object.keys(value).filter(key => !sparse || value[key] !== undefined).sort()
    .map(key => key + ':' + show(value[key], sparse)).join() + '}';
};
// Every group of up to four words can be the label of a printed row.
const labels = query => query.split(/\s+/u).flatMap((_, i, words) => [1, 2, 3, 4].map(n => words.slice(i, i + n).join(' ')));
const crash = 'TypeError', unread = 'cannot read these arguments';
function ask(api, {module, fn, args}) {
  try {
    const chained = fn.endsWith('()'), member = api[module][fn.replace(/\(\)$/, '')];
    const first = typeof member === 'function' ? member(...(chained ? args[0] : args).map(decode)) : member;
    if (fn === 'rowQuestion' && first) return show([first, labels(args[0]).map(label => [false, true].map(column =>
      [first.matchingLabel(label, column), first.matches(label, column)]))]);
    return show(!chained ? first : first ? first(...args[1].map(decode)) : first, module === 'finder' || module === 'search');
  } catch (error) {
    if (error instanceof TypeError && !/[가-힣]|^Invalid URL$/.test(error.message)) return error.message.endsWith(unread) ? unread : crash;
    return `${error.name}: ${error.message}`;
  }
}

const table = {}, shown = {}, reviews = new Set(review);
fs.readFileSync(file, 'utf8').split('\n').forEach((line, i) => {
  if (!line) return;
  const call = JSON.parse(line), key = `${call.module}.${call.fn}`;
  if (call.module === 'url' || only && call.module !== only) return;
  now = clockAt(i);
  const row = table[key] ??= {calls: 0, different: 0, crashed: 0, untyped: 0}, [js, rust] = [original, page].map(api => ask(api, call));
  row.calls++;
  if (js === crash && [crash, unread].includes(rust)) { row.crashed++; return; }
  if (js === rust) return;
  if (rust === unread && reviews.has(call.module)) { row.untyped++; return; }
  row.different++; process.exitCode = 1;
  if ((shown[key] = (shown[key] || 0) + 1) <= 3)
    console.log(`\n--- ${key}\nargs ${JSON.stringify(call.args).slice(0, 1500)}\njs   ${js.slice(0, 1200)}\npage ${rust.slice(0, 1200)}`);
});
console.table(table);
