// A stage is a search constraint. It says nothing about whether an amount is correct.
// Rust answers: crates/journal-source/src/fiscal.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('fiscal');

  const api = {
    otherExecutionMeasure: text => call('otherExecutionMeasure', String(text)),
    stages: value => call('stages', String(value || '')),
    request: text => call('request', String(text || '')),
    years: text => call('years', text),
    project: text => call('project', String(text)),
    clauses: text => call('clauses', text),
    gap: stage => call('gap', stage),
    label: stage => call('label', stage)
  };
  if (node) module.exports = api;
  else root.JournalEvidenceFiscal = api;
})(globalThis);
