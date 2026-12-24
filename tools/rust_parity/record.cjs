// Preload with NODE_OPTIONS to record every call the existing tests make to the
// ported modules. The tests run on the JavaScript originals in reference/, which
// also call each other. oracle.cjs and the Rust port then answer the same calls.
'use strict';
const fs = require('node:fs'), path = require('node:path'), Module = require('node:module');
const {encode, modules, fileOf} = require('./codec.cjs');
const out = process.env.PARITY_OUT;
if (out) {
  const names = new Map(modules.map(name => [fileOf(name), name])), wrapped = new Map(), seen = new Set();
  const file = path.join(out, `${process.pid}.jsonl`);
  const {_load: load} = Module, {readFileSync: read} = fs;
  const write = call => {
    const line = JSON.stringify(call);
    if (!seen.has(line)) { seen.add(line); fs.appendFileSync(file, line + '\n'); }
  };
  const wrap = (name, fn, label) => function (...args) {
    const input = args.map(encode);
    // A passage filter cannot be replayed. The search that builds it is recorded too.
    if (!args.some(arg => typeof arg?.passageFilter === 'function')) write({module: name, fn: label, args: input});
    const result = fn.apply(this, args);
    // registeredAmountQuestion and registeredRateQuestion return a comparison.
    return typeof result !== 'function' ? result : function (...later) {
      write({module: name, fn: label + '()', args: [input, later.map(encode)]});
      return result(...later);
    };
  };
  const wrapApi = (name, api) => Object.fromEntries(Object.entries(api).map(([key, value]) =>
    [key, typeof value === 'function' ? wrap(name, value, key) : value]));
  const reference = path.join(__dirname, 'reference'), reader = path.join(__dirname, '../../docs/reader');
  const nameOf = (filename, ...folders) => folders.includes(path.dirname(filename)) && names.get(path.basename(filename));
  Module._load = function (request, parent, isMain) {
    const name = names.has(path.basename(request)) && nameOf(Module._resolveFilename(request, parent), reader, reference);
    const api = load.call(this, name ? path.join(reference, fileOf(name)) : request, parent, isMain);
    // Test pages run in their own global scope and find the recorder there.
    if (request === 'jsdom') return {...api, JSDOM: class extends api.JSDOM {
      constructor(...args) { super(...args); this.window.parityRecord = wrapApi; }
    }};
    if (!name) return api;
    if (!wrapped.has(name)) wrapped.set(name, wrapApi(name, api));
    return wrapped.get(name);
  };
  // Test pages evaluate the module files, which then register their API on the window.
  fs.readFileSync = function (filename, ...options) {
    const name = typeof filename === 'string' && nameOf(path.resolve(filename), reader);
    const text = read.call(this, name ? path.join(reference, fileOf(name)) : filename, ...options);
    return !name || typeof text !== 'string' ? text : text.replace(/else (root\.\w+) = api;/u,
      `else $1 = root.parityRecord ? root.parityRecord('${name}', api) : api;`);
  };
}
