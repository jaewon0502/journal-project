// Answer JSONL calls from stdin with the original JavaScript modules in reference/.
'use strict';
const fs = require('node:fs'), path = require('node:path');
const {encode, decode, modules, fileOf, clockAt} = require('./codec.cjs');
require('./log.cjs');
const api = Object.fromEntries(modules.map(name => [name, require(path.join(__dirname, 'reference', fileOf(name)))]));
// The address parser of the browser, for comparison with the url crate.
api.url = {
  parse: (address, base) => { const {href, origin, protocol, username, password, host, hostname, port, pathname, search, hash} = new URL(address, base);
    return {href, origin, protocol, username, password, host, hostname, port, pathname, search, hash}; },
  setHash: (address, hash) => { const url = new URL(address); url.hash = hash; return url.href; },
  query: text => [...new URLSearchParams(text)],
  writeQuery: pairs => { const query = new URLSearchParams(pairs); query.sort(); return query.toString(); },
};
const RealDate = Date;
let now = 0;
globalThis.Date = class extends RealDate { constructor(...args) { super(...(args.length ? args : [now])); } };
// readline would also split at U+2028 and U+2029 inside a call.
fs.readFileSync(0, 'utf8').split('\n').forEach((line, i) => {
  if (!line.trim()) return;
  now = clockAt(i);
  const call = JSON.parse(line);
  let answer;
  try {
    const chained = call.fn.endsWith('()'), fn = api[call.module][call.fn.replace(/\(\)$/, '')];
    const first = typeof fn === 'function' ? fn(...(chained ? call.args[0] : call.args).map(decode)) : fn;
    // The Rust sources keep only the fields of a source. `read` hands on whatever else the file holds.
    if (call.module === 'workspace-snapshot' && call.fn === 'read') first.sources = first.sources.map(api[call.module].sourceInput);
    answer = {result: encode(!chained ? first : first ? first(...call.args[1].map(decode)) : first)};
  } catch (error) {
    // A TypeError or RangeError without a Korean message is a crash on input of the wrong shape.
    answer = {throws: String(error.message), ...(/[가-힣]|^Invalid URL$/.test(error.message) ? {} : {crash: true})};
  }
  process.stdout.write(JSON.stringify(answer) + '\n');
});
