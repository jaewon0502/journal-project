// Notes on the figures of a sentence that the chosen excerpts do not hold.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work, study} = require('./factcheck_page.cjs');
const engine = require('../docs/reader/factcheck-engine.js');
const {sameRecord} = require('../docs/reader/workspace-snapshot.js');

const source = (id, excerpt) => ({id, title:'가상 ' + id, url:'https://club.example/' + id, version:'확정본', locator:'1쪽', excerpt});
const meaning = '이것만으로 틀렸다고 할 수는 없습니다. 같은 항목의 수치와 증감 방향을 원자료에서 확인하세요.';
const lines = (p, id) => p.el(id).hidden ? [] : [...p.el(id).children].map(line => line.textContent);
async function page(t, article, sources, suffix) {
  const p = open(t, suffix);
  await load(p, work(article, sources));
  return p;
}
const counted = '참여자는 5만 명이고 예산은 3억 원이다.';
const people = source('people', '참여자 4만 명'), money = source('money', '예산 3억 원');

test('고른 발췌에 없는 수치를 자료 목록 아래에 적고, 고른 자료가 바뀌면 다시 센다', async t => {
  const p = await page(t, counted, [people, money]);
  assert.deepEqual(lines(p, 'number-notes'), []);
  p.tick('row-sources', 'people');
  assert.deepEqual(lines(p, 'number-notes'), ['선택한 발췌에서 찾지 못한 수치 · 5만 명, 3억 원', meaning]);
  p.tick('row-sources', 'money');
  assert.deepEqual(lines(p, 'number-notes'), ['선택한 발췌에서 찾지 못한 수치 · 5만 명', meaning]);
  p.tick('row-sources', 'people'); p.tick('row-sources', 'money');
  assert.deepEqual(lines(p, 'number-notes'), []);
  // Another sentence has its own notes, and a return brings the first ones back.
  const q = await page(t, counted + '\n참여자는 4만 명이다.', [people, money]);
  q.tick('row-sources', 'people');
  q.list()[1].click();
  assert.deepEqual(lines(q, 'number-notes'), []);
  q.tick('row-sources', 'people');
  assert.deepEqual(lines(q, 'number-notes'), []);
  q.list()[0].click();
  assert.equal(lines(q, 'number-notes').length, 2);
});

test('까닭마다 다른 말로 적고, 계산한 수치에는 계산을 보인다', async t => {
  const cases = [
    ['이용률은 2026년 57%다.', '이용률(%) 2025년 57 2026년 61', ['다른 항목·연도 옆에 있는 수치 · 57%', meaning]],
    ['지지율이 3% 올랐다.', '전월 대비 3%p 상승', ['발췌에 다른 단위로 적힌 수치 · 3%', meaning]],
    ['회의록 12쪽에 신청자 420명이 적혔다.', '13쪽 신청자 420명', ['발췌에 다르게 적힌 번호 · 12쪽', meaning]],
    ['2026년 신청자는 420명이었다.', '신청자 420명', ['발췌에 적혀 있지 않은 연도 · 2026년', meaning]],
    ['격차는 5억 원이다.', '가동 52억 원, 나동 47억 원', ['발췌로 계산한 값 · 52억 원 - 47억 원 = 5억 원']],
    ['신청자는 420명이었다.', '신청자 420명', []]
  ];
  for (const [article, excerpt, expected] of cases) {
    const p = await page(t, article, [source('one', excerpt)]);
    p.tick('row-sources', 'one');
    assert.deepEqual(lines(p, 'number-notes'), expected, article);
  }
});

// A table gives its unit in the heading, so every figure of it is worked out.
const budget = source('budget', '(단위: 억 원)\n분야 | 2026년 | 2027년\n돌봄 | 320 | 378\n청소년 | 50 | 41');
test('두 쪽이 같은 계산은 적지 않고, 도움말은 찾지 못한 수치에만 붙인다', async t => {
  const same = '2026년 돌봄 예산은 320억 원이다.', close = '2026년 돌봄 예산은 320억원이다.', both = '돌봄 예산은 378억 원으로 지난해보다 58억 원 늘었고 신청자는 900명이다.';
  for (const text of [same, close]) assert.deepEqual(engine.numberCheck(text, [budget.excerpt]), {unsupported:[], calculated:[]});
  const p = await page(t, same + '\n' + both, [budget]);
  p.tick('row-sources', 'budget');
  assert.deepEqual(lines(p, 'number-notes'), []);
  p.list()[1].click();
  p.tick('row-sources', 'budget');
  assert.deepEqual(lines(p, 'number-notes'), ['선택한 발췌에서 찾지 못한 수치 · 900명', meaning,
    '발췌로 계산한 값 · 378억 원(2027년) - 320억 원(2026년) = 58억 원']);
});

test('증감 방향이 다른 수치는 찾지 못한 수치와 따로 적고, 계산한 줄에는 어느 해의 값인지 적는다', async t => {
  const table = source('table', '(단위: 억 원)\n분야 | 2026년 | 2027년 | 증감\n돌봄 | 320 | 378 | 58');
  const contracts = source('contracts', '(단위: 백만원)\n구분 | 2024년 | 2025년\n수의계약 | 8,120 | 9,630');
  const p = await page(t, '돌봄 예산은 올해보다 58억 원 줄었다.\n수의계약 금액은 지난해 81억 2000만원이었다.', [table, contracts]);
  p.judge({status:'fact', sources:['table']});
  assert.match(p.record(1).textContent, /발췌와 부호나 증감 방향이 다른 수치 · 58억 원/);
  assert.doesNotMatch(p.record(1).textContent, /찾지 못한 수치/);
  assert.match(p.text('result-summary'), /발췌에서 찾지 못한 수치가 있는 문장 1개 · 1번/);
  p.list()[0].click();
  p.tick('row-sources', 'contracts');
  assert.deepEqual(lines(p, 'number-notes'), ['발췌로 계산한 값 · 8,120백만원(2024년) = 81억 2000만원']);
});

test('요약에는 발췌에서 찾지 못한 수치가 있는 문장만 세고, 계산만 있는 문장은 세지 않는다', async t => {
  const p = await page(t, '돌봄 예산은 지난해보다 58억 원 늘었다.\n청소년 예산은 70억 원이다.', [budget]);
  p.judge({status:'fact', sources:['budget']});
  assert.match(p.record(1).textContent, /발췌로 계산한 값/);
  assert.doesNotMatch(p.text('result-summary'), /수치/);
  p.judge({status:'held', sources:['budget']});
  assert.match(p.text('result-summary'), /발췌에서 찾지 못한 수치가 있는 문장 1개 · 2번/);
  assert.match(p.text('result-summary'), /아래 자세한 기록에/);
});

test('공유본에는 계산한 줄에도 기사 수치 대신 위치를 적는다', async t => {
  const cases = [
    ['두 동의 공사비 격차는 5억 원이다.', '가동 52억 원, 나동 47억 원', '발췌로 계산한 값 · 구간 안 14번째~17번째 글자 · 52억 원 - 47억 원', '5억 원'],
    ['지난해보다 신청이 40% 늘었다.', '지난해 신청 100건, 올해 신청 140건', '발췌로 계산한 값 · 구간 안 11번째~13번째 글자 · (140건 - 100건) ÷ 100건', '40%'],
    ['집행액은 1조 2천억 원이다.', '집행액 12,034억 원', '발췌로 계산한 값 · 구간 안 6번째~13번째 글자 · 12,034억 원', '1조 2천억']
  ];
  for (const [article, excerpt, line, figure] of cases) {
    const p = await page(t, article, [source('one', excerpt)]);
    p.judge({status:'fact', sources:['one']});
    const share = await p.file('export-share-report');
    assert.ok(share.split('\n').includes(line), share);
    assert.ok(!share.includes(figure), article);
    assert.match(await p.file('export-report'), new RegExp('발췌로 계산한 값 · .*[=≒] ' + figure));
  }
});

const told = '대변인은 신청자가 지난달 420명이었다고 말했다.';
const speech = source('speech', '대변인: 신청자는 지난달 420명이었습니다.'), table = source('table', '지난달 신청자 380명');
test('전한 말은 원발언과 내용 근거를 따로 대조한다', async t => {
  const p = await page(t, told, [speech, table]);
  p.set('verdict', 'fact');
  p.tick('row-sources', 'speech'); p.tick('content-sources', 'table');
  // The transcript holds the figure by its nature, so it says nothing for the content source.
  assert.deepEqual(lines(p, 'number-notes'), []);
  assert.deepEqual(lines(p, 'content-number-notes'), ['내용 근거 · 선택한 발췌에서 찾지 못한 수치 · 420명', meaning]);
  p.tick('row-sources', 'speech'); p.tick('row-sources', 'table');
  assert.deepEqual(lines(p, 'number-notes'), ['원발언 · 선택한 발췌에서 찾지 못한 수치 · 420명', meaning]);
  // The notes on the content go with their list.
  p.set('verdict', 'attribution');
  assert.deepEqual(lines(p, 'content-number-notes'), []);
  p.set('content-status', 'supported');
  assert.equal(lines(p, 'content-number-notes').length, 2);
});

test('안내는 자료 목록과 확인란에 이어져 있고, 체크할 때마다 소리 내어 알리지 않는다', async t => {
  const p = await page(t, counted, [people, money]);
  const tied = element => (element.getAttribute('aria-describedby') || '').split(' ');
  assert.ok(tied(p.el('row-sources').closest('fieldset')).includes('number-notes'));
  assert.ok(tied(p.el('content-sources')).includes('content-number-notes'));
  assert.deepEqual(tied(p.el('acknowledged')), ['number-notes', 'content-number-notes']);
  for (const id of ['number-notes', 'content-number-notes']) {
    assert.equal(p.el(id).closest('[aria-live], [role=status], [role=alert], [role=log]'), null);
  }
});

test('글자를 칠 때는 다시 대조하지 않고, 이미 대조한 선택은 기억한다', async t => {
  const calls = [];
  const p = open(t, '', w => {
    let engine;
    Object.defineProperty(w, 'JournalFactcheck', {get:() => engine, set(real) {
      engine = {...real, numberCheck:(...input) => { calls.push(input); return real.numberCheck(...input); }};
    }});
  });
  await load(p, work(counted, [people, money]));
  p.tick('row-sources', 'people');
  const after = calls.length;
  assert.ok(after > 0);
  p.set('reason', '명부를 보았다.');
  assert.equal(calls.length, after);
  p.tick('row-sources', 'money'); p.tick('row-sources', 'money');
  assert.equal(calls.length, after + 1);
});

test('안내가 있어도 고를 수 있는 판단, 확인란과 저장되는 기록은 그대로다', async t => {
  const p = await page(t, counted, [people, money]), choices = p.choices();
  p.judge({status:'fact', sources:['people'], reason:'명부와 대조했다.'});
  assert.match(p.text('review-status'), /기록했습니다/);
  p.show('all');
  assert.equal(lines(p, 'number-notes').length, 2);
  assert.deepEqual(p.choices(), choices);
  assert.equal(p.el('acknowledged').checked, false);
  const saved = await p.work(), [row] = engine.prepare(counted, [people, money]).rows;
  const plain = engine.decide(row, {status:'fact', sourceIds:['people'], reason:'명부와 대조했다.', acknowledged:true}, [people, money]);
  assert.ok(sameRecord(saved.receipts[0], plain));
  assert.deepEqual(Object.keys(saved.receipts[0]), Object.keys(plain));
  assert.doesNotMatch(JSON.stringify(saved), /찾지 못한 수치/);
});

test('TXT에는 기록한 자료의 안내를 문장 아래에 적고, 공유본에는 기사 글자 대신 위치를 적는다', async t => {
  const p = await page(t, counted + '\n' + told, [people, money, speech, table]);
  p.judge({status:'fact', sources:['people'], reason:'명부와 대조했다.'});
  p.judge({status:'fact', sources:['speech'], contentSources:['table'], reason:'접수대장과 대조했다.', 'reported-checked':true});
  p.show('all');
  p.tick('row-sources', 'money');
  const full = await p.file('export-report'), [first, second] = full.split('\n2. ');
  // The ticks in the open form are not part of the record.
  assert.match(first, /1\. 판단 작성 중/);
  assert.doesNotMatch(first.split('\n1. ')[1], /찾지 못한 수치/);
  assert.match(second, /내용 근거 · 가상 table[^]*내용 근거 · 선택한 발췌에서 찾지 못한 수치 · 420명\n이것만으로 틀렸다고/);
  assert.doesNotMatch(second, /원발언 · 선택한/);
  const q = open(t);
  const saved = await p.work();
  await load(q, {...saved, rowDrafts:[]});
  assert.match((await q.file('export-report')).split('\n2. ')[0], /선택한 발췌에서 찾지 못한 수치 · 5만 명, 3억 원/);
  const share = await q.file('export-share-report');
  assert.match(share, /선택한 발췌에서 찾지 못한 수치 · 구간 안 6번째~9번째 글자, 구간 안 17번째~20번째 글자/);
  assert.doesNotMatch(share, /찾지 못한 수치 · 5만 명/);
  // A row without a verdict has no sources of a record.
  assert.doesNotMatch(await (await page(t, counted, [people])).file('export-report'), /찾지 못한 수치/);
});

test('시간을 재는 측정 화면에는 수치 안내가 없다', async t => {
  const frame = study(t, counted, [people]), field = await page(t, counted, [people], '?field=1');
  for (const p of [frame, field]) {
    p.tick('row-sources', 'people');
    assert.deepEqual(lines(p, 'number-notes'), []);
  }
  field.judge({status:'fact', reason:'명부와 대조했다.'});
  assert.match(field.text('result-tag'), /완료/);
  assert.doesNotMatch(await field.file('export-report'), /찾지 못한 수치/);
});
