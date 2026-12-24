// Only accept reports rebuilt by JournalFactcheck or JournalWorkspaceSnapshot.
// Saved JSON and unsaved form values are not validated review decisions.
// Rust answers: crates/journal-review/src/revision_draft.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('revision-draft');

  const api = Object.freeze({
    proposals: report => call('proposals', report),
    apply: (report, selections) => call('apply', report, selections)
  });
  if (node) module.exports = api;
  else root.JournalRevisionDraft = api;
})(globalThis);
