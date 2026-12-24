// Navigate quoted claims to explicitly attributed turns in Korean minutes.
// Rust answers: crates/journal-source/src/transcript.rs.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const call = (node ? require('./journal-core.js') : root.JournalCore).reader('transcript');

  const api = {
    lookup: (source, query) => call('lookup', source, query),
    englishSpeakerContexts: (text, passages) => call('englishSpeakerContexts', text,
      passages.length ? passages.map(({paragraph, text}) => ({paragraph, text})) : [])
  };
  if (node) module.exports = api;
  else root.JournalEvidenceTranscript = api;
})(globalThis);
