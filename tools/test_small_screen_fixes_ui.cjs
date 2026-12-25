const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const path = require('node:path');
const {JSDOM, VirtualConsole} = require('jsdom');
const folder = path.join(__dirname, '../docs/reader');

function open(t) {
  const errors = [], scrolls = [], log = new VirtualConsole();
  log.on('jsdomError', error => errors.push(error.message));
  const w = new JSDOM(readFileSync(path.join(folder, 'factcheck.html'), 'utf8'), {
    url:'https://journal.example/factcheck.html', runScripts:'outside-only', virtualConsole:log
  }).window, doc = w.document;
  w.TextEncoder = TextEncoder;
  w.confirm = () => true;
  // jsdom has no layout. Record where the page asks to scroll.
  w.HTMLElement.prototype.scrollIntoView = function (options) { scrolls.push([this.id, {...options}]); };
  for (const script of doc.querySelectorAll('script[src]')) w.eval(readFileSync(path.join(folder, script.getAttribute('src')), 'utf8'));
  t.after(() => { w.close(); assert.deepEqual(errors, []); });
  const el = id => doc.getElementById(id);
  const set = (id, value) => {
    el(id).value = value;
    el(id).dispatchEvent(new w.Event('input', {bubbles:true}));
  };
  set('article', '새 산책로는 아름답다.\n이번 공사는 무모했다.\n시장의 설명은 답답했다.');
  el('article-form').requestSubmit();
  scrolls.length = 0;
  return {w, doc, el, set, scrolls};
}

test('사파리에서 한글 조합을 끝내는 Enter로는 자료를 찾지 않는다', t => {
  const {w, el, set} = open(t);
  set('document-text', 'The council approved the riverside path on Monday.');
  set('source-phrase', 'riverside path');
  const enter = options => {
    const event = new w.KeyboardEvent('keydown', {key:'Enter', bubbles:true, cancelable:true, ...options});
    el('source-phrase').dispatchEvent(event);
    return [event.defaultPrevented, el('finder-results').childElementCount > 0];
  };
  assert.deepEqual(enter({keyCode:229, isComposing:false}), [false, false]);
  assert.deepEqual(enter({keyCode:13, isComposing:true}), [false, false]);
  assert.deepEqual(enter({keyCode:13}), [true, true]);
});

test('문장을 열면 제목으로 이동하고, 목록만 바꿀 때는 화면을 움직이지 않는다', t => {
  const {w, doc, el, set, scrolls} = open(t);
  const jump = ['row-heading', {block:'start'}];
  const row = n => el('row-list').querySelectorAll('button')[n];
  row(1).click();
  assert.match(el('row-heading').textContent, /^문장 2 ·/);
  assert.equal(doc.activeElement, el('row-heading'));
  row(1).click();
  assert.deepEqual(scrolls.splice(0), [jump, jump]);

  set('verdict', 'opinion');
  set('reason', '공사를 평가한 표현이다.');
  el('acknowledged').click();
  el('decision-form').requestSubmit();
  assert.match(el('row-heading').textContent, /^문장 3 ·/);
  assert.equal(doc.activeElement, el('row-heading'));
  assert.deepEqual(scrolls.splice(0), [jump]);

  el('row-filter').value = 'all';
  el('row-filter').dispatchEvent(new w.Event('change'));
  assert.deepEqual(scrolls, []);
});

test('검토 중인 문장은 화면 위에 남되 높이를 제한하고, 키보드로 읽을 수 있으며 인쇄에는 걸리지 않는다', t => {
  const {doc, el} = open(t);
  const quote = el('row-text');
  assert.equal(quote.tabIndex, 0);
  assert.equal(quote.getAttribute('aria-label'), '검토 중인 문장');
  quote.scrollTop = 40;
  el('row-list').querySelectorAll('button')[1].click();
  assert.equal(quote.scrollTop, 0);

  const css = doc.querySelector('style').textContent;
  const screen = css.match(/@media screen\{(.*)\}$/mu)?.[1] || '';
  const sentence = screen.match(/#row-text\{([^}]*)\}/u)?.[1] || '';
  for (const rule of [/position:sticky/, /top:0/, /max-height:min\(/, /overflow:auto/]) assert.match(sentence, rule);
  // The same height stays free above a focused field.
  const height = sentence.match(/max-height:(min\([^)]*\))/u)[1];
  assert.ok(screen.includes('#decision-form:focus-within){scroll-padding-top:' + height), screen);
  // The sentence stays beside the source form as well, with the same limits.
  const target = screen.match(/#finding-for\{([^}]*)\}/u)?.[1] || '';
  for (const rule of [/position:sticky/, /top:0/, /max-height:min\(/, /overflow:auto/]) assert.match(target, rule);
  assert.equal(css.split('position:sticky').length, 3);
  assert.doesNotMatch(css, /scroll-behavior/);
});
