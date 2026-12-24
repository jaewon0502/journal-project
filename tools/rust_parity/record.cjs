// Preload with NODE_OPTIONS to record every call the existing tests make to the
// source readers. The recorded answers are the expected output of the Rust port.
'use strict';
const fs = require('node:fs'), path = require('node:path'), Module = require('node:module');
const {encode, modules} = require('./codec.cjs');
const out = process.env.PARITY_OUT;
if (out) {
  const names = new Map(modules.map(name => [`evidence-${name}.js`, name])), wrapped = new Map(), seen = new Set();
  const file = path.join(out, `${process.pid}.jsonl`);
  const load = Module._load;
  const wrap = (name, fn, label) => function (...args) {
    const input = args.map(encode);
    let result, error;
    try { result = fn.apply(this, args); } catch (caught) { error = caught; }
    const chained = typeof result === 'function';
    const call = {module: name, fn: label, args: input, ...(error ? {throws: String(error.message)} : {result: encode(result)})};
    const line = JSON.stringify(call);
    if (!seen.has(line)) { seen.add(line); fs.appendFileSync(file, line + '\n'); }
    if (error) throw error;
    // registeredAmountQuestion and registeredRateQuestion return a comparison.
    return !chained ? result : function (...later) {
      const answer = result(...later);
      const next = JSON.stringify({module: name, fn: label + '()', args: [input, later.map(encode)], result: encode(answer)});
      if (!seen.has(next)) { seen.add(next); fs.appendFileSync(file, next + '\n'); }
      return answer;
    };
  };
  Module._load = function (request, parent, isMain) {
    const api = load.call(this, request, parent, isMain), name = names.get(path.basename(request));
    if (!name || !/docs[\\/]reader$/.test(path.dirname(Module._resolveFilename(request, parent)))) return api;
    if (!wrapped.has(name)) wrapped.set(name, Object.fromEntries(Object.entries(api).map(([key, value]) =>
      [key, typeof value === 'function' ? wrap(name, value, key) : value])));
    return wrapped.get(name);
  };
}
