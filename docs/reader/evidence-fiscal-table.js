// Locate a printed fiscal table cell using the named row, year, measure and original unit.
// Rust answers: crates/journal-source/src/fiscal_table.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('fiscal-table');
  const cited = source => ({locator:source?.locator, excerpt:source?.excerpt});
  // A name that ends in '()' calls the function that the plain name returned.
  const comparison = name => text => call(name, text) && (source => call(name + '()', [text], [cited(source)]));

  function rowQuestion(query) {
    const ask = call('rowQuestion', query);
    if (!ask) return null;
    function matchingLabel(label, projectColumn = false) {
      const found = call('matchingLabel', query, label, projectColumn);
      return found && Object.assign([found.text], {index:found.index, input:found.input, groups:undefined});
    }
    return {...ask, matchingLabel, matches:(label, projectColumn) => !!matchingLabel(label, projectColumn)};
  }

  const api = {
    lookup: (text, query) => call('lookup', text, query),
    rowQuestion,
    printedReserveRows: (text, query) => call('printedReserveRows', text, query),
    printedReserveUses: (text, query) => call('printedReserveUses', text, query),
    registeredCell: source => call('registeredCell', cited(source)),
    registeredAmountQuestion: comparison('registeredAmountQuestion'),
    registeredRateCell: source => call('registeredRateCell', cited(source)),
    registeredRateQuestion: comparison('registeredRateQuestion')
  };
  if (node) module.exports = api;
  else root.JournalEvidenceFiscalTable = api;
})(globalThis);
