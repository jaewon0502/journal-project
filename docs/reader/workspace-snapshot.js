// Both the editor and file comparison replay the same committed decisions and in-progress edits.
// Rust answers: crates/journal-review/src/workspace_snapshot.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('workspace-snapshot');
  const engine = node ? require('./factcheck-engine.js') : root.JournalFactcheck;

  const api = Object.freeze({
    schema: call('schema'),
    sourceFields: call('sourceFields'),
    sourceDefaults: (source = {}) => call('sourceDefaults', source),
    sourceIdentity: source => call('sourceIdentity', source),
    sourceIdentities: sources => call('sourceIdentities', sources),
    sourceInput: source => call('sourceInput', source),
    isMock: engine.isMock,
    validateWork: work => call('validateWork', work),
    hasSourceDraft: work => call('hasSourceDraft', work),
    activeReport: (article, sources, receipts, drafts) =>
      call('activeReport', article, sources, receipts, {$map:[...drafts]}),
    draftChangesRecord: (draft, previous) =>
      previous === undefined ? call('draftChangesRecord', draft) : call('draftChangesRecord', draft, previous),
    // Whether two receipts record the same judgment. A verdict signed again is no new one.
    sameRecord: (a, b) => Boolean(a && b) && call('sameRecord', a, b),
    review: (report, sources, saved, rawDraft) => call('review', report, sources, saved, rawDraft),
    // The caller gets its own source objects back.
    read: work => ({...call('read', work), sources:work.sources}),
    independentInput: work => call('independentInput', work),
    blindTag: value => call('blindTag', value)
  });
  if (node) module.exports = api;
  else root.JournalWorkspaceSnapshot = api;
})(globalThis);
