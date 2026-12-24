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
    prepare,
    // Rust has no clock in the page.
    decide: (row, decision, sources = []) => call('decide', row, decision, sources, Date.now()),
    report: prepare,
    filingSourceCaution: (articleText, source) => call('filingSourceCaution', articleText, source &&
      {title:source.title, locator:source.locator, version:source.version, excerpt:source.excerpt}),
    sourceTarget: ({url, originUrl, pdfPage}) => call('sourceTarget', {url, originUrl, pdfPage}),
    validatePdfBinding: (hash, page) => hash === undefined ? undefined : call('validatePdfBinding', hash, page),
    isMock: source => call('isMock', {url:source?.url, originUrl:source?.originUrl}),
    pdfPageInLocator: (locator, page) => call('pdfPageInLocator', locator, String(page)),
    // Advice beside a row, in UTF-16 offsets. It never changes a verdict.
    unsupportedNumbers: (sentence, excerpts = []) => call('unsupportedNumbers', sentence, excerpts),
    numberCheck: (sentence, excerpts = []) => call('numberCheck', sentence, excerpts),
    sameSourceDocument: (sources, a, b) => call('sameSourceDocument', sources, a, b),
    // JSON.stringify escapes half of a surrogate pair, so the checksum keeps it.
    digestValue: value => sha256Text(JSON.stringify(value)),
    sha256Text
  });
  if (node) module.exports = api;
  else root.JournalFactcheck = api;
})(typeof window === 'undefined' ? globalThis : window);
