// Locate candidate passages in a local document. Word overlap gives no verdict.
// Rust answers: crates/journal-source/src/finder.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('finder');
  const sourceRows = text => call('sourceRows', text);

  function find(documentText, query, {includeContext = false, matrixCell = null, matrixNavigation = null,
      fiscalTargets = null, industryContext = '', passageFilter = null} = {}) {
    return call('find', documentText, query, {includeContext, matrixCell, matrixNavigation, industryContext,
      fiscalTargets: fiscalTargets && {$map:[...fiscalTargets]},
      // A function cannot cross. Rust gets the texts of the rows that it accepts.
      passageFilter: passageFilter && sourceRows(documentText).map(row => row.text).filter(text => passageFilter(text))});
  }

  function withSourcePhrase(documentText, articleQuery, sourcePhrase, lookup, {keepPublisherTag = false} = {}) {
    const phrase = sourcePhrase.trim();
    if (!phrase || phrase === articleQuery.trim()) return lookup;
    const answer = call('withSourcePhrase', documentText, articleQuery, sourcePhrase, lookup, {keepPublisherTag});
    // Without a match the passages are the caller's own, not a copy.
    return answer.phraseSearch === 'matched' ? answer : {...answer, passages:lookup.passages};
  }

  const api = {
    find,
    joinedColumns: documentText => call('joinedColumns', documentText),
    qualifyingLines: (documentText, query, offered) => call('qualifyingLines', documentText, query, offered),
    tableAmbiguities: (documentText, query) => call('tableAmbiguities', documentText, query),
    passageQuery: query => call('passageQuery', query),
    sourceRows,
    withSourcePhrase
  };
  if (node) module.exports = api;
  else root.JournalEvidenceFinder = api;
})(globalThis);
