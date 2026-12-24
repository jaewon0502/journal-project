// The timed answer receives only the public document address and the editor's locator.
// Rust answers: crates/journal-review/src/field_citation.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('field-citation');

  const api = Object.freeze({
    fromSource: source => call('fromSource', source),
    encode: location => call('encode', location),
    decode: text => call('decode', text),
    registered: work => call('registered', work)
  });
  if (node) module.exports = api;
  else root.JournalFieldCitation = api;
})(globalThis);
