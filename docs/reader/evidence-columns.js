// Read year columns and annual rows of a printed table.
// Rust answers: crates/journal-source/src/columns.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('columns');
  const aboutRow = name => (documentText, query, passage) =>
    call(name, documentText, query, {paragraph:passage?.paragraph, text:passage?.text});

  const api = {
    forRow: aboutRow('forRow'),
    inspectAnnualRow: aboutRow('inspectAnnualRow'),
    annualMetricCell: aboutRow('annualMetricCell'),
    parseYearMatrix: documentText => call('parseYearMatrix', documentText),
    findYearMatrixCell: (source, query) => call('findYearMatrixCell', source, query),
    findYearMatrixRow: (matrix, query) => call('findYearMatrixRow', matrix, query),
    changeNote: aboutRow('changeNote')
  };
  if (node) module.exports = api;
  else root.JournalEvidenceColumns = api;
})(globalThis);
