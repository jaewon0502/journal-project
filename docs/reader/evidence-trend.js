// Locate comparable annual changes in layout-preserving text. A hit is a source
// row with labelled years, never a verdict about the article or its publication date.
// Rust answers: crates/journal-source/src/trend.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('trend');

  const api = {
    find: (documentText, query, {articleContext = ''} = {}) => call('find', documentText, query, {articleContext})
  };
  if (node) module.exports = api;
  else root.JournalEvidenceTrend = api;
})(globalThis);
