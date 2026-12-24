// The form keeps the name, address and version of the last source for the next passage of that document.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load} = require('./factcheck_page.cjs');

const first = {title:'화재 통계', url:'https://fire.example/2026', version:'2026 확정본', locator:'표 12', excerpt:'화재 95건'};
function page(t, suffix) {
  const p = open(t, suffix);
  p.start('화재는 95건이었다.\n의회는 예산을 승인했다.');
  for (const [key, value] of Object.entries(first)) p.set('source-' + key, value);
  p.click('source-save');
  assert.equal(p.text('source-count'), '· 1개');
  return p;
}
const waits = p => !p.el('source-location-review').hidden;
const saved = async p => (await p.work()).sources.map(({title, url, version, locator}) => [title, url, version, locator]);

test('앞 자료의 이름·주소·판본을 그대로 두고 다음 발췌를 등록하려면 확인란을 선택해야 한다', async t => {
  const p = page(t);
  assert.equal(waits(p), false);
  p.set('source-locator', '9쪽');
  p.set('source-excerpt', '○ 의회 회의록 문장');
  assert.ok(waits(p));
  assert.equal(p.text('source-location-summary'), '화재 통계 · https://fire.example/2026 · 2026 확정본 · 9쪽');
  p.click('source-save');
  assert.equal(p.text('source-count'), '· 1개');
  assert.match(p.text('source-status'), /자료 이름·주소·판본을 원문에서 대조한 뒤 확인란/);
  assert.equal(p.doc.activeElement, p.el('source-location-checked'));
  p.click('source-location-checked');
  p.click('source-save');
  assert.deepEqual(await saved(p), [['화재 통계', first.url, first.version, '표 12'], ['화재 통계', first.url, first.version, '9쪽']]);
});

test('입력 이벤트 없이 채운 칸도 등록할 때 확인한다', t => {
  const p = page(t);
  p.el('source-locator').value = '9쪽';
  p.el('source-excerpt').value = '○ 의회 회의록 문장';
  p.el('source-form').requestSubmit(p.el('source-save'));
  assert.equal(p.text('source-count'), '· 1개');
  assert.ok(waits(p));
});

test('자료 정보를 모두 고치면 묻지 않고, 하나라도 남으면 남은 것을 확인하게 한다', async t => {
  const p = page(t);
  p.set('source-excerpt', '○ 의회 회의록 문장');
  p.set('source-title', '의회 회의록');
  p.set('source-url', 'https://council.example/7');
  assert.ok(waits(p));
  p.set('source-version', '제7호');
  assert.equal(waits(p), false);
  p.set('source-locator', '9쪽');
  p.click('source-save');
  assert.deepEqual((await saved(p))[1], ['의회 회의록', 'https://council.example/7', '제7호', '9쪽']);
});

test('판본만 앞 자료의 것으로 남아도 확인하게 하고, 같은 판본을 직접 적으면 묻지 않는다', t => {
  for (const typed of [false, true]) {
    const p = page(t);
    p.set('source-title', '의회 회의록');
    p.set('source-url', 'https://council.example/7');
    if (typed) p.set('source-version', first.version);
    p.set('source-excerpt', '○ 의회 회의록 문장');
    assert.equal(waits(p), !typed);
  }
});

test('앞 자료의 최초 원문 주소만 남아도 확인하게 하고, 그 주소를 요약에 적는다', async t => {
  const origin = 'https://origin.example/fire', next = {title:'의회 회의록', url:'https://council.example/7', version:'제7호', locator:'9쪽', excerpt:'○ 의회 회의록 문장'};
  // The excerpt can come before the details or after them.
  const orders = [Object.entries(next), Object.entries(next).reverse()];
  for (const text of ['', '회의 순서\n○ 의회 회의록 문장\n산회']) for (const fields of orders) for (const answer of ['tick', 'clear', 'same']) {
    const p = open(t);
    p.start('화재는 95건이었다.');
    for (const [key, value] of Object.entries({...first, originUrl:origin})) p.set('source-' + key, value);
    p.click('source-save');
    p.set('document-text', text);
    for (const [key, value] of fields) p.set('source-' + key, value);
    assert.ok(waits(p));
    assert.equal(p.text('source-location-summary'), '의회 회의록 · https://council.example/7 · 제7호 · 최초 원문 ' + origin + ' · 9쪽');
    p.click('source-save');
    assert.equal(p.text('source-count'), '· 1개');
    if (answer === 'tick') p.click('source-location-checked');
    else p.set('source-originUrl', answer === 'same' ? origin : '');
    assert.equal(waits(p), answer === 'tick');
    p.click('source-save');
    assert.equal((await p.work()).sources[1]?.originUrl, answer === 'clear' ? '' : origin, p.text('source-status'));
  }
});

test('같은 본문에 든 발췌라도 주소를 바꾸면 최초 원문 주소를 확인하고, 같은 주소를 다시 적으면 묻지 않는다', async t => {
  const p = open(t), origin = 'https://origin.example/fire';
  p.start('화재는 95건이었다.');
  p.set('document-text', '화재 95건\n구급 출동 40건');
  for (const [key, value] of Object.entries({...first, originUrl:origin})) p.set('source-' + key, value);
  p.click('source-save');
  p.set('source-excerpt', '구급 출동 40건');
  p.set('source-locator', '표 13');
  p.set('source-title', '기록관 보존본');
  assert.equal(waits(p), false);
  p.set('source-url', 'https://library.example/fire');
  p.set('source-version', '보존본');
  assert.ok(waits(p));
  p.set('source-originUrl', origin);
  assert.equal(waits(p), false);
  p.click('source-save');
  assert.equal((await p.work()).sources[1]?.originUrl, origin);
});

test('작업 파일을 다시 열어도 확인할 정보를 그대로 보여 주고, 모두 고치면 확인란이 사라진다', async t => {
  const origin = 'https://origin.example/fire';
  for (const [typed, left] of [[{}, '화재 통계 · https://fire.example/2026 · 2026 확정본 · 최초 원문 ' + origin + ' · 표 12'],
    [{title:'의회 회의록', url:'https://council.example/7', version:'제7호'}, '의회 회의록 · https://council.example/7 · 제7호 · 최초 원문 ' + origin + ' · 표 12']]) {
    const p = open(t);
    p.start('화재는 95건이었다.');
    for (const [key, value] of Object.entries({...first, originUrl:origin})) p.set('source-' + key, value);
    p.click('source-save');
    for (const [key, value] of Object.entries({...typed, locator:'표 12', excerpt:'○ 의회 회의록 문장'})) p.set('source-' + key, value);
    assert.equal(p.text('source-location-summary'), left);
    const q = open(t);
    await load(q, await p.work());
    assert.ok(waits(q));
    assert.equal(q.text('source-location-summary'), left);
    for (const [key, value] of Object.entries({title:'의회 회의 기록', url:'https://council.example/8', version:'제8호', originUrl:''})) q.set('source-' + key, value);
    assert.equal(waits(q), false);
    q.click('source-save');
    assert.equal(q.text('source-count'), '· 2개');
  }
});

test('발췌문을 적었다가 지우면 확인란과 등록 전 안내도 사라진다', t => {
  const p = page(t);
  p.set('document-text', '회의록\n의회는 예산을 승인했다.');
  assert.equal(p.el('save-find-next').hidden, false);
  p.set('source-excerpt', '가');
  assert.ok(waits(p));
  assert.ok(p.el('save-find-next').hidden);
  p.set('source-excerpt', '');
  assert.equal(waits(p), false);
  assert.equal(p.text('source-draft-note'), '');
  assert.ok(p.el('result-source-draft').hidden);
  assert.equal(p.el('save-find-next').hidden, false);
});

test('같은 본문에서 이어서 옮겨 적은 발췌는 다시 확인하지 않는다', t => {
  const p = open(t);
  p.start('화재는 95건이었다.');
  p.set('document-text', '화재 95건\n구급 출동 40건');
  for (const [key, value] of Object.entries(first)) p.set('source-' + key, value);
  p.click('source-save');
  p.set('source-locator', '표 13');
  p.set('source-excerpt', '구급 출동 40건');
  assert.equal(waits(p), false);
  p.click('source-save');
  assert.equal(p.text('source-count'), '· 2개');
});

test('손으로 옮긴 첫 발췌가 든 본문에서 다음 발췌를 고르면 다시 확인하지 않는다', t => {
  const p = page(t);
  p.set('document-text', '화재 95건\n구급 출동 40건');
  p.set('document-query', '구급 출동');
  p.click('find-passages');
  [...p.el('finder-results').querySelectorAll('button')].find(button => button.textContent.includes('발췌')).click();
  assert.equal(p.el('source-excerpt').value, '구급 출동 40건');
  p.set('source-locator', '표 13');
  assert.equal(waits(p), false);
  // Text from somewhere else in the same form is another matter.
  p.set('source-excerpt', '○ 의회 회의록 문장');
  assert.ok(waits(p));
});

test('현장 측정에서는 다음 자료를 전과 같이 바로 등록한다', t => {
  const p = page(t, '?field=1');
  p.set('source-locator', '9쪽');
  p.set('source-excerpt', '○ 의회 회의록 문장');
  assert.equal(waits(p), false);
  p.click('source-save');
  assert.equal(p.text('source-count'), '· 2개');
});
