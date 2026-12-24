// Route table searches and flag count questions when the pasted table has no visible unit.
// Rust answers: crates/journal-source/src/search.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('search');

  const api = {
    coverageNotice: (text, query) => call('coverageNotice', text, query),
    search: (documentText, query, {articleContext = '', pdfSha256} = {}) =>
      call('search', documentText, query, {articleContext, pdfSha256})
  };
  if (node) module.exports = api;
  else root.JournalEvidenceSearch = api;
})(globalThis);
