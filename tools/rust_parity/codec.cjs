// Shared JSON encoding for JavaScript values that plain JSON would lose.
'use strict';
function encode(value) {
  if (value === undefined) return {$undefined: true};
  if (typeof value === 'function') return {$function: true};
  if (typeof value === 'bigint') return {$bigint: value.toString()};
  if (typeof value === 'number' && !Number.isFinite(value)) return {$number: String(value)};
  // The tag also names a Set or Map that a test page created.
  const tag = Object.prototype.toString.call(value);
  if (tag === '[object Set]') return {$set: [...value].map(encode)};
  if (tag === '[object Map]') return {$map: [...value].map(pair => pair.map(encode))};
  if (Array.isArray(value)) return Array.from(value, encode);
  if (value && typeof value === 'object')
    return Object.fromEntries(Object.entries(value).filter(([, v]) => v !== undefined).map(([k, v]) => [k, encode(v)]));
  return value;
}
function decode(value) {
  if (Array.isArray(value)) return value.map(decode);
  if (!value || typeof value !== 'object') return value;
  if ('$undefined' in value) return undefined;
  if ('$bigint' in value) return BigInt(value.$bigint);
  if ('$number' in value) return Number(value.$number);
  if ('$set' in value) return new Set(value.$set.map(decode));
  if ('$map' in value) return new Map(value.$map.map(pair => pair.map(decode)));
  return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, decode(v)]));
}
// The modules of crates/journal-source.
const evidence = ['fiscal', 'fiscal-table', 'period', 'columns', 'transcript', 'trend', 'finder', 'search'];
// The modules of crates/journal-review, by file name.
const review = ['factcheck-engine', 'field-citation', 'workspace-snapshot', 'article-rubric', 'revision-draft'];
const modules = [...evidence, ...review];
const fileOf = name => (evidence.includes(name) ? `evidence-${name}` : name) + '.js';
// Both sides answer call number `line` at this time, in milliseconds.
const clockAt = line => Date.UTC(2026, 0, 2, 3, 4, 5, 6) + line * 86_399_001;
// Let `now()` give the time from here on. The generators need it too, so that a seed gives the same calls again.
function setClock(now) {
  globalThis.Date = class extends Date {
    constructor(...args) { super(...(args.length ? args : [now()])); }
    static now() { return now(); }
  };
}
// docs/reader/evidence-finder.js returns the search as it is for a blank phrase and for the query itself.
// Rust never gets such a call.
const unasked = ({module, fn, args: [, query, phrase]}) => module === 'finder' && fn === 'withSourcePhrase'
  && typeof query === 'string' && typeof phrase === 'string' && ['', query.trim()].includes(phrase.trim());
module.exports = {encode, decode, evidence, review, modules, fileOf, clockAt, setClock, unasked};
