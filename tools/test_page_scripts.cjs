// Every script that a page loads has a use on that page.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync, readdirSync} = require('node:fs');
const path = require('node:path');
const folder = path.join(__dirname, '../docs/reader');
const read = name => readFileSync(path.join(folder, name), 'utf8');
const pages = readdirSync(folder).filter(name => name.endsWith('.html'));
const scriptsOf = html => [...html.matchAll(/<script[^>]*\ssrc="([^":]+\.js)"/gu)].map(found => found[1]);

// The global names that a script makes: root.JournalX = …, window.JournalX = …, const JournalX = ….
const made = code => [...code.matchAll(/(?:(?:root|window|globalThis)\.|(?:const|let|var|class) )(Journal\w+)\s*=(?!=)/gu)].map(found => found[1]);

// The scripts without a use, for a page with these scripts. One that makes no global name works on
// the page by itself. Another one needs a reader among the scripts that are in use.
function unused(html, code = read) {
  const names = scriptsOf(html), text = new Map(names.map(name => [name, code(name)]));
  const inline = [...html.matchAll(/<script(?![^>]*\ssrc=)[^>]*>([\s\S]*?)<\/script>/gu)].map(found => found[1]).join('\n');
  const used = new Set(names.filter(name => !made(text.get(name)).length));
  for (let before = -1; before !== used.size;) {
    before = used.size;
    for (const name of names) {
      const readers = [inline, ...[...used].filter(other => other !== name).map(other => text.get(other))];
      if (made(text.get(name)).some(global => readers.some(reader => new RegExp('\\b' + global + '\\b').test(reader)))) used.add(name);
    }
  }
  return names.filter(name => !used.has(name));
}

test('각 화면이 불러오는 스크립트는 모두 그 화면에서 쓰인다', () => {
  assert.ok(pages.length >= 9);
  for (const page of pages) assert.deepEqual(unused(read(page)), [], page);
});

test('쓰지 않는 스크립트를 넣으면 찾아낸다', () => {
  for (const [page, extra] of [['factcheck.html', 'evidence-trend.js'], ['article-compare.html', 'evidence-fiscal.js'],
    ['revision-series.html', 'evidence-fiscal-table.js'], ['editor-study.html', 'field-order.js']]) {
    const html = read(page).replace('</head>', '<script src="' + extra + '" defer></script></head>');
    assert.deepEqual(unused(html), [extra], page);
  }
});
