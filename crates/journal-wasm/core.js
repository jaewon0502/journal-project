// The Rust modules for the page, as WebAssembly inside a classic script: a page
// opened from a file can neither fetch nor import. `cargo xtask core` generates
// docs/reader/journal-core.js from crates/journal-wasm/core.js. Do not edit it.
(function (root) {
  'use strict';
  const missing = '이 브라우저에서는 원자료 분석 기능(WebAssembly)을 쓸 수 없습니다. 최신 Chrome, Edge, Safari, Firefox에서 이 파일을 다시 열어 주세요. Safari에서 차단 모드를 켰다면 이 기능이 꺼질 수 있습니다.';
  const stopped = '원자료를 분석하다가 오류가 났습니다. 표시된 결과에 빠진 내용이 있을 수 있으니 같은 작업을 다시 해 주세요.';
  // Browsers have a decoder. jsdom, which runs the tests, does not.
  const TextDecoder = root.TextDecoder || function () {
    this.decode = (bytes = []) => decodeURIComponent(Array.from(bytes, byte => '%' + byte.toString(16).padStart(2, '0')).join(''));
  };

  function bytes(binary) {
    const out = new Uint8Array(binary.length);
    for (let i = 0; i < out.length; i++) out[i] = binary.charCodeAt(i);
    return out;
  }

  let compiled, rust = null;
  // Calls are synchronous, so the start is too. Chrome allows that up to 8 MB.
  function start() {
    compiled ??= new WebAssembly.Module(bytes(atob('@WASM@')));
    @GLUE@
    bindings.initSync({module:compiled});
    return bindings;
  }

  function notice(text) {
    const body = root.document?.body;
    if (!body || body.querySelector('#journal-core-notice')) return;
    const box = root.document.createElement('p');
    box.id = 'journal-core-notice';
    box.className = 'callout';
    box.setAttribute('role', 'alert');
    box.textContent = text;
    body.prepend(box);
  }

  // JSON.stringify writes half of a surrogate pair as an escape, which a Rust
  // string cannot hold. Send an unused private character in its place: patterns
  // treat both as an unknown character of one UTF-16 unit. Checksums need the
  // original escape, so Rust also gets the list of replaced halves.
  function withoutHalves(json) {
    const halves = new Map();
    let next = 0xe000;
    const text = !json.includes('\\ud') ? json : json.replace(/\\(?:u(d[89a-f]..)|.)/gu, (escape, half) => {
      if (!half) return escape;
      if (!halves.has(half)) {
        while (json.includes(String.fromCharCode(next))) next++;
        halves.set(half, String.fromCharCode(next++));
      }
      return halves.get(half);
    });
    const restore = answer => [...halves].reduce((out, [half, char]) => out.replaceAll(char, '\\u' + half), answer);
    const replaced = JSON.stringify([...halves].map(([half, char]) => [char, parseInt(half, 16)]));
    return {text, replaced, restore};
  }

  function decode(value) {
    if (Array.isArray(value)) return value.map(decode);
    if (!value || typeof value !== 'object') return value;
    if (value.$undefined) return undefined;
    if (value.$set) return new Set(value.$set.map(decode));
    if (value.$map) return new Map(value.$map.map(decode));
    for (const key of Object.keys(value)) value[key] = decode(value[key]);
    return value;
  }

  function call(module, name, ...args) {
    const {text, replaced, restore} = withoutHalves(JSON.stringify(args));
    let answer;
    try {
      rust ??= start();
      answer = JSON.parse(restore(rust.call(module, name, text, replaced)));
    } catch (error) {
      // A stopped instance cannot be trusted. The next call starts a new one.
      rust = null;
      notice(compiled ? stopped : missing);
      throw compiled ? error : new Error(missing, {cause:error});
    }
    // The originals let the TypeError of the address parser through.
    if ('throws' in answer) throw new (answer.throws === 'Invalid URL' ? TypeError : Error)(answer.throws);
    if (answer.unported || 'untyped' in answer) throw new TypeError(module + '.' + name + ' cannot read these arguments');
    return decode(answer.result);
  }

  // Start now, so that an unsupported browser says so before any work begins.
  try { rust = start(); } catch (_) { notice(missing); }

  const api = {reader: module => (name, ...args) => call(module, name, ...args)};
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.JournalCore = api;
})(globalThis);
