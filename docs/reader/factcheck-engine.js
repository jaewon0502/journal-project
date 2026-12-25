/* Local editorial decisions. Source suggestions never issue a verdict. */
// Rust answers: crates/journal-review/src (report.rs, receipt.rs, address.rs, filing.rs, source.rs, numbers.rs).
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('factcheck-engine');

  const prepare = (article, sources = [], receipts = []) => call('prepare', article, sources, receipts);
  // UTF-8 has no half of a surrogate pair. TextEncoder writes U+FFFD in its place.
  const sha256Text = raw => call('sha256Text', raw === undefined ? '' : String(raw).replace(/\p{Cs}/gu, '\ufffd'));

  const api = Object.freeze({
    // For the study frame and the field study: the offers, hints and refusals that they were
    // measured with, until the page closes.
    keepMeasuredRules: () => { call('keepMeasuredRules'); },
    prepare,
    // Rust has no clock in the page.
    decide: (row, decision, sources = []) => call('decide', row, decision, sources, Date.now()),
    // The field of a decision that `decide` refuses, by its name, or null.
    refusedField: (row, decision, sources = []) => call('refusedField', row, decision, sources),
    // Sign the verdict of a row again for the present source list. Only the editor asks for this.
    signAgain: (row, sources = []) => api.decide(row, row.receipt, sources),
    // The sources behind the mark sourcesChanged of a row: {cited, uncited, added}, or null.
    markedSources: (article, sources, row) => call('markedSources', article, sources, row),
    // Whether a fact or a mixed verdict on this text needs reportedFactChecked and contentSourceIds.
    // 군 통계에 따르면 … does not: that record is the source of the fact itself.
    reportsSpeech: text => call('reportsSpeech', text),
    // Whether a verdict on this text can hold contentSourceIds without needing them, as older ones do.
    citesRecord: text => call('citesRecord', text),
    // A warning about a content source that tells the speech again, or may do so, or null.
    retoldSpeechCaution: source => call('retoldSpeechCaution', source.excerpt),
    // Whether a fact or a mixed verdict on speech with this content source needs contentRecordChecked.
    needsRecordCheck: source => call('needsRecordCheck', source.excerpt),
    report: prepare,
    filingSourceCaution: (articleText, source) => call('filingSourceCaution', articleText, source &&
      {title:source.title, locator:source.locator, version:source.version, excerpt:source.excerpt}),
    sourceTarget: ({url, originUrl, pdfPage}) => call('sourceTarget', {url, originUrl, pdfPage}),
    validatePdfBinding: (hash, page) => hash === undefined ? undefined : call('validatePdfBinding', hash, page),
    // The address without its token or signature, or null when it has none.
    withoutAccess: url => call('withoutAccess', url),
    isMock: source => call('isMock', {url:source?.url, originUrl:source?.originUrl}),
    pdfPageInLocator: (locator, page) => call('pdfPageInLocator', locator, String(page)),
    // Advice beside a row, in UTF-16 offsets. It never changes a verdict. keepMeasuredRules does not cover
    // it, because the measured screens never show it.
    unsupportedNumbers: (sentence, excerpts = []) => call('unsupportedNumbers', sentence, excerpts),
    // The date of the article tells which years 지난해 and 올해 are. The call without it stays the same.
    numberCheck: (sentence, excerpts = [], articleDate) =>
      call('numberCheck', sentence, excerpts, ...(articleDate ? [articleDate] : [])),
    // Quotations that a transcript among the excerpts gives to another speaker: [{start, end, text, label}].
    otherSpeakers: (sentence, excerpts = []) => call('otherSpeakers', sentence, excerpts),
    // The year of a date such as '2026-05-04 지면 12면', or null.
    articleYear: date => call('articleYear', date),
    sameSourceDocument: (sources, a, b) => call('sameSourceDocument', sources, a, b),
    // JSON.stringify escapes half of a surrogate pair, so the checksum keeps it.
    digestValue: value => sha256Text(JSON.stringify(value)),
    sha256Text
  });
  if (node) module.exports = api;
  else root.JournalFactcheck = api;
})(typeof window === 'undefined' ? globalThis : window);
