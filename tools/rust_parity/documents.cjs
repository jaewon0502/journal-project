// Print calls on whole documents: documents.cjs <calls.jsonl> [text file ...]
// The tests search short excerpts. Order depends on how rare a word is in the
// whole document, so join the recorded excerpts into long ones, add the long
// texts of this repository (and any given files) and ask the recorded questions.
'use strict';
const fs = require('node:fs'), path = require('node:path');
const {encode} = require('./codec.cjs');
require('./log.cjs');
const root = path.join(__dirname, '../..');
const {search} = require('./reference/evidence-search.js');
const [file, ...extra] = process.argv.slice(2);
const calls = fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).map(JSON.parse)
  .filter(c => (c.module === 'finder' && ['find', 'withSourcePhrase'].includes(c.fn)) || c.module === 'search')
  .filter(c => typeof c.args[0] === 'string' && typeof c.args[1] === 'string');
const asked = new Map();
for (const {args: [text, query]} of calls) asked.set(text, (asked.get(text) || new Set()).add(query));
const contexts = [...new Set(calls.map(c => c.args[2]?.articleContext).filter(text => text?.trim()))];
const phrases = [...new Set(calls.filter(c => c.fn === 'withSourcePhrase').map(c => c.args[2]))];
// Every n-th item, starting at a different one each time.
const sample = (list, count, from) => Array.from({length: Math.min(count, list.length)}, (_, i) =>
  list[(from + i * Math.max(1, Math.floor(list.length / count))) % list.length]);

const documents = [], pages = [...asked.keys()].filter(text => text.trim());
for (const size of [pages.length, 160, 40]) for (let i = 0; i < pages.length; i += size) {
  const part = pages.slice(i, i + size);
  // document-file joins the pages of a PDF this way.
  documents.push({text: part.join('\n\f\n'), queries: part.flatMap(page => [...asked.get(page)])});
}
// One long page: tables follow each other without a page break.
documents.push({text: pages.join('\n'), queries: pages.flatMap(page => [...asked.get(page)])});
const texts = ['docs', 'experiments/cross-party-review'].flatMap(folder => fs.readdirSync(path.join(root, folder))
  .filter(name => /\.(?:md|txt)$/.test(name)).map(name => path.join(root, folder, name)))
  .filter(name => fs.statSync(name).size > 8000).sort();
for (const name of [...texts, ...extra]) documents.push({text: fs.readFileSync(name, 'utf8'), queries: []});

const everyQuery = [...new Set(calls.map(c => c.args[1]))].filter(query => query.length < 400);
const print = (module, fn, ...args) => process.stdout.write(JSON.stringify({module, fn, args: args.map(encode)}) + '\n');
documents.forEach(({text, queries}, d) => {
  const lines = text.split(/\r\n|[\r\n]/).map(line => line.trim()).filter(line => /\p{L}{2}/u.test(line) && line.length < 200);
  const questions = [...new Set([
    ...sample([...new Set(queries)], 24, d),
    ...sample(everyQuery, 10, d * 7),
    ...sample(lines.filter(line => /\d/.test(line)), 10, d * 3),
    ...sample(lines, 6, d * 5),
  ])];
  print('finder', 'sourceRows', text);
  print('factcheck-engine', 'sha256Text', text);
  print('finder', 'tableAmbiguities', text, '표 1과 표 2, 통계표 3의 수치');
  questions.forEach((query, i) => {
    print('search', 'search', text, query);
    if (i % 2) print('finder', 'find', text, query, {includeContext: true});
    if (i % 4 === 0) print('search', 'search', text, query, {articleContext: contexts[(d + i) % contexts.length]});
    if (i % 4 === 1) print('search', 'coverageNotice', text, query);
    if (i % 4 === 2) print('trend', 'find', text, query);
    if (i % 4 === 3) print('transcript', 'lookup', text, query);
    const phrase = i % 3 ? lines[(d + i * 13) % lines.length] : phrases[(d + i) % phrases.length];
    if (i % 3 !== 2) print('finder', 'withSourcePhrase', text, query, phrase, search(text, query), {keepPublisherTag: i % 5 === 0});
  });
});
