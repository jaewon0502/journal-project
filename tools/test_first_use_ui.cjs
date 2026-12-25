// What an editor meets who opens the page for the first time and takes one sentence to its verdict.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const path = require('node:path');
const {JSDOM, VirtualConsole} = require('jsdom');
const folder = path.join(__dirname, '../docs/reader');

const article = ['새별시 청년 지원금, 1년 만에 40% 늘어', '새별시는 올해 청년 지원금 예산을 140억원으로 늘렸다고 3일 밝혔다.',
  '지원 대상은 만 19세부터 34세까지다.', '이번 정책은 매우 성공적인 정책이다.'].join('\n');
const release = '새별시 보도자료\n새별시는 청년 지원금 예산을 140억원으로 편성했다고 밝혔다.\n지원 대상은 만 19세부터 34세까지다.';

function open(t, suffix = '') {
  const errors = [], blobs = [], log = new VirtualConsole();
  log.on('jsdomError', error => errors.push(error.message));
  const w = new JSDOM(readFileSync(path.join(folder, 'factcheck.html'), 'utf8'), {
    url:'https://journal.example/factcheck.html' + suffix, runScripts:'outside-only', virtualConsole:log
  }).window, doc = w.document, el = id => doc.getElementById(id);
  w.TextEncoder = TextEncoder;
  w.confirm = () => true;
  w.URL.createObjectURL = blob => { blobs.push(blob); return 'blob:journal'; };
  w.URL.revokeObjectURL = () => {};
  doc.addEventListener('click', event => { if (event.target.closest('a[download]')) event.preventDefault(); });
  for (const script of doc.querySelectorAll('script[src]')) w.eval(readFileSync(path.join(folder, script.getAttribute('src')), 'utf8'));
  t.after(() => { w.close(); assert.deepEqual(errors, []); });
  const set = (id, value) => {
    el(id).value = value;
    for (const type of ['input', 'change']) el(id).dispatchEvent(new w.Event(type, {bubbles:true}));
  };
  const p = {w, doc, el, set, blobs, click:id => el(id).click(),
    pick:number => el('row-list').querySelectorAll('button')[number - 1].click(),
    excerpt(number) { [...el('finder-results').querySelectorAll('button')].filter(b => /발췌문으로 사용/.test(b.textContent))[number - 1].click(); }};
  set('article', article);
  el('article-form').requestSubmit();
  return p;
}

test('원자료를 찾는 동안 대조할 문장이 보이고, 버튼으로 그 문장에 돌아간다', t => {
  const p = open(t);
  assert.ok(p.el('finding-for').hidden);
  p.pick(2);
  p.click('go-find');
  assert.equal(p.el('finding-for').hidden, false);
  assert.match(p.el('finding-title').textContent, /^2번 문장/);
  assert.equal(p.el('finding-text').textContent, article.split('\n')[1]);
  p.click('back-to-row');
  assert.equal(p.doc.activeElement, p.el('row-heading'));
  p.pick(3);
  assert.ok(p.el('finding-for').hidden, 'another sentence is open');
  p.click('go-add-source');
  assert.match(p.el('finding-title').textContent, /^3번 문장/);
});

test('쪽 번호가 없는 글은 문단 번호를 위치로 고를 수 있고, 고르기 전에는 비워 둔다', t => {
  const p = open(t);
  p.pick(3);
  p.click('go-find');
  p.set('document-text', release);
  p.click('find-passages');
  p.excerpt(1);
  assert.equal(p.el('source-locator').value, '');
  assert.equal(p.el('paragraph-locator').hidden, false);
  assert.match(p.el('use-paragraph').textContent, /본문 3번째 문단/);
  p.click('use-paragraph');
  assert.equal(p.el('source-locator').value, '본문 3번째 문단');
  assert.ok(p.el('paragraph-locator').hidden);
  assert.equal(p.doc.activeElement, p.el('source-title'));
  // Another excerpt does not keep the old paragraph.
  p.set('document-query', '청년 지원금 예산 140억원');
  p.click('find-passages');
  p.excerpt(1);
  assert.equal(p.el('source-locator').value, '');
  assert.doesNotMatch(p.el('use-paragraph').textContent, /3번째/);
  // An own place or an excerpt that was edited takes the offer away.
  p.set('source-locator', '2쪽');
  assert.ok(p.el('paragraph-locator').hidden);
});

test('기사 전체 평가는 쓰기 전까지 접혀 있고, 제목 줄에 집계가 숫자로 나온다', t => {
  const p = open(t);
  assert.equal(p.el('rating-panel').open, false);
  assert.match(p.el('rating-state').textContent, /^· 판정 완료 0\/4 · 편향은 평가하지 않음$/);
  p.el('rating-panel').open = true;
  p.el('article-rubric').querySelector('input[data-core-row]').click();
  assert.ok(p.el('rating-panel').open);
  assert.doesNotMatch(p.el('rating-state').textContent, /undefined|NaN|평가하지 않음/);
  // The editor's own choice to fold it stays.
  p.el('rating-panel').open = false;
  p.pick(4);
  p.set('verdict', 'opinion'); p.set('reason', '평가하는 말이다.'); p.click('acknowledged'); p.el('decision-form').requestSubmit();
  assert.equal(p.el('rating-panel').open, false);
  assert.match(p.el('rating-state').textContent, /0\/3/);
});

test('판단이 세 개 쌓이면 저장을 권하고, 내려받으면 안내가 사라진다', t => {
  const p = open(t);
  const hold = number => {
    p.pick(number);
    p.set('verdict', 'held'); p.set('reason', '자료를 기다린다.'); p.click('acknowledged'); p.el('decision-form').requestSubmit();
  };
  hold(1); hold(1);
  assert.ok(p.el('save-note').hidden);
  hold(1);
  assert.equal(p.el('save-note').hidden, false);
  assert.match(p.el('save-note-text').textContent, /3개/);
  p.click('save-from-review');
  assert.equal(p.blobs.length, 1);
  assert.ok(p.el('save-note').hidden);
  assert.match(p.el('review-status').textContent, /내려받기를 요청했습니다/);
});

test('남의 말을 전하는 문장은 판단을 고르기 전에 어느 판단이 맞는지 알려 준다', t => {
  const p = open(t);
  p.pick(2);
  assert.match(p.el('verdict-help').textContent, /‘발언자·인용 내용 확인’/);
  p.pick(3);
  assert.doesNotMatch(p.el('verdict-help').textContent, /다른 사람의 말/);
});

test('시간을 재는 현장 화면은 예전 차림 그대로다', t => {
  const p = open(t, '?field=1');
  p.pick(2);
  p.click('go-find');
  assert.ok(p.el('finding-for').hidden);
  assert.ok(p.el('rating-panel').open);
  assert.equal(p.doc.querySelector('.steps'), null);
  assert.equal(p.doc.querySelector('.intro').nextElementSibling, p.el('rubric-guide'));
  assert.doesNotMatch(p.el('verdict-help').textContent, /다른 사람의 말/);
  assert.equal(p.el('source-search').hidden, false);
});
