// A page that was saved or mailed without the files beside it.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {copyFileSync, mkdtempSync, readFileSync, readdirSync, rmSync, truncateSync} = require('node:fs');
const {tmpdir} = require('node:os');
const path = require('node:path');
const {JSDOM, VirtualConsole} = require('jsdom');
const folder = path.join(__dirname, '../docs/reader');
const pages = readdirSync(folder).filter(name => name.endsWith('.html') && /<script[^>]* src=/u.test(readFileSync(path.join(folder, name), 'utf8')));
const guard = /<script>\n\/\/ A page saved or mailed[^]*?<\/script>\n/u;

// Open a copy of the page with real script loading, beside the files that `keep` allows. `cut` keeps only the start of one.
async function open(t, name, keep, cut) {
  const place = mkdtempSync(path.join(tmpdir(), 'lone-page-'));
  t.after(() => rmSync(place, {recursive:true}));
  for (const file of readdirSync(folder)) if (file === name || keep(file)) copyFileSync(path.join(folder, file), path.join(place, file));
  if (cut) truncateSync(path.join(place, cut), 60000);
  const dom = await JSDOM.fromFile(path.join(place, name), {runScripts:'dangerously', resources:'usable', virtualConsole:new VirtualConsole()});
  t.after(() => dom.window.close());
  if (dom.window.document.readyState !== 'complete') await new Promise(resolve => dom.window.addEventListener('load', resolve));
  return dom.window;
}
const notice = w => w.document.getElementById('missing-files');
// Whether the browser would send the form and load the page again.
function leaves(w, form) {
  let left = null;
  w.addEventListener('submit', event => { left = !event.defaultPrevented; });
  form.requestSubmit();
  return left;
}

test('스크립트를 불러오는 모든 화면은 같은 안내 코드를 스크립트보다 먼저 싣는다', () => {
  assert.ok(pages.length >= 7 && pages.includes('factcheck.html'), pages.join());
  const [first, ...others] = pages.map(name => {
    const html = readFileSync(path.join(folder, name), 'utf8'), found = html.match(guard);
    assert.ok(found, name);
    assert.ok(found.index < html.search(/<script[^>]* src=/u), name);
    return found[0];
  });
  for (const other of others) assert.equal(other, first);
});

test('파일 하나만 열면 폴더가 필요하다고 알리고, 단추를 눌러도 붙여 넣은 글이 남는다', async t => {
  for (const keep of [() => false, file => file !== 'journal-core.js', file => file !== 'factcheck-ui.js']) {
    const w = await open(t, 'factcheck.html', keep), article = w.document.getElementById('article');
    assert.match(notice(w).textContent, /압축을 모두 푼/);
    assert.equal(notice(w).getAttribute('role'), 'alert');
    assert.equal(w.document.body.firstElementChild, notice(w));
    article.value = '예산은 3억 원이다.';
    assert.equal(leaves(w, w.document.getElementById('article-form')), false);
    assert.equal(article.value, '예산은 3억 원이다.');
  }
});

test('어느 스크립트가 빠져도 알리고, 화면이 일부만 작동할 수 있다고 적는다', async t => {
  const names = [...readFileSync(path.join(folder, 'factcheck.html'), 'utf8').matchAll(/<script src="([^"]+)"/gu)].map(found => found[1]);
  const listed = [];
  for (const name of names) {
    const w = await open(t, 'factcheck.html', file => file !== name);
    assert.match(notice(w)?.textContent || '', /이 화면이 제대로 작동하지 않습니다/, name);
    w.document.getElementById('article').value = '예산은 3억 원이다.';
    w.document.getElementById('article-form').requestSubmit();
    if (w.document.querySelectorAll('#row-list button').length) listed.push(name);
    assert.equal(w.document.getElementById('article').value, '예산은 3억 원이다.', name);
  }
  // The list is made without some files and not without others, so neither the notice nor the manual may promise one of them.
  assert.ok(listed.includes('field-citation.js') && !listed.includes('journal-core.js'), listed.join());
});

test('잘린 파일이 있어도 알리고, 단추를 눌러도 붙여 넣은 글이 남는다', async t => {
  for (const cut of ['journal-core.js', 'factcheck-ui.js']) {
    const w = await open(t, 'factcheck.html', () => true, cut);
    assert.match(notice(w)?.textContent || '', /없거나 깨져서/, cut);
    assert.equal(leaves(w, w.document.getElementById('article-form')), false, cut);
  }
});

test('다른 화면도 파일 하나만 열면 알린다', async t => {
  for (const name of pages) assert.ok(notice(await open(t, name, () => false)), name);
});

test('폴더가 온전하면 안내가 없다', async t => {
  for (const name of pages) assert.equal(notice(await open(t, name, () => true)), null, name);
});
