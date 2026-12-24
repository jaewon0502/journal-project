/* The input report is the current JournalFactcheck.report output. Only that engine
   restores and validates claim receipts. Never pass rows reconstructed from file labels. */
// Rust answers: crates/journal-review/src/article_rubric.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('article-rubric');

  const api = Object.freeze({
    version: call('version'),
    severityLabels: call('severityLabels'),
    dimensions: call('dimensions'),
    bind: report => call('bind', report),
    matches: (binding, report) => call('matches', binding, report),
    save: (report, sources, input) => call('save', report, sources, input),
    evaluate: (report, sources, stored = null) => call('evaluate', report, sources, stored),
    draftFields: call('draftFields'),
    copyFields: raw => call('copyFields', raw),
    restoreDraft: (report, sources, raw, saved = null) => call('restoreDraft', report, sources, raw, saved)
  });
  if (node) module.exports = api;
  else root.JournalArticleRubric = api;
})(globalThis);
