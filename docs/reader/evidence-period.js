// Describe explicit dates in a query and the first cell of a candidate row.
// Rust answers: crates/journal-source/src/period.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('period');
  const row = value => ({paragraph:value?.paragraph, text:value?.text});

  const api = {
    different: (query, hit) => call('different', query, {...row(hit), context:(hit?.context || []).map(row)}),
    requestedPeriod: query => call('requestedPeriod', query),
    matchesTablePeriod: (asked, text) => call('matchesTablePeriod', asked, text),
    dateCell: text => call('dateCell', text)
  };
  if (node) module.exports = api;
  else root.JournalEvidencePeriod = api;
})(globalThis);
