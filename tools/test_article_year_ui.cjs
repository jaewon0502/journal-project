// The date of the article tells which years 지난해 and 올해 are, for the notes on figures.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work, study} = require('./factcheck_page.cjs');

// All articles and sources here are invented.
const source = (id, excerpt) => ({id, title:'가상 ' + id, url:'https://club.example/' + id, version:'확정본', locator:'1쪽', excerpt});
const table = source('table', '구분\t2024년\t2025년\t2026년\n관광객(만 명)\t150\t181\t200\n예산(억 원)\t47\t52\t61');
const article = '지난해 관광객은 150만 명이었다.';
const other = year => '발췌의 다른 해 값과 맞는 수치 · 150만 명(문장은 ' + year + '년, 발췌는 2024년)';
const meaning = '이것만으로 틀렸다고 할 수는 없습니다. 같은 항목의 수치와 증감 방향을 원자료에서 확인하세요.';
const lines = (p, id = 'number-notes') => p.el(id).hidden ? [] : [...p.el(id).children].map(line => line.textContent);
const counted = /수치가 있는 문장 1개 · 1번/;

test('기사 날짜를 적으면 지난해의 값인지 따지고, 날짜를 고치거나 지우면 바로 다시 따진다', async t => {
  const p = open(t);
  await load(p, work(article, [table]));
  p.tick('row-sources', 'table');
  assert.deepEqual(lines(p), []);
  for (const [date, notes] of [
    ['2026', []], ['2026-05', []], ['2026-05-04', [other(2025), meaning]], ['2026-05-04 지면 12면', [other(2025), meaning]],
    ['2025-05-04', []], ['2027년 1월 2일', [other(2026), meaning]], ['어제', []], ['2026-02-30', []], ['2026.5.4.', [other(2025), meaning]], ['', []]
  ]) {
    p.set('article-date', date);
    assert.deepEqual(lines(p), notes, date);
  }
});

test('전한 말에서는 내용 근거의 수치도 날짜로 따진다', async t => {
  const p = open(t), speech = source('speech', '대변인: 지난해 관광객은 150만 명입니다.');
  await load(p, work('대변인은 지난해 관광객이 150만 명이었다고 말했다.', [speech, table]));
  p.set('verdict', 'fact');
  p.tick('row-sources', 'speech'); p.tick('content-sources', 'table');
  p.set('article-date', '2026-05-04');
  assert.deepEqual(lines(p), []);
  assert.deepEqual(lines(p, 'content-number-notes'), ['내용 근거 · ' + other(2025), meaning]);
});

test('다른 해의 값이 계산에서 나오면 어느 해의 계산인지 보여 준다', async t => {
  const p = open(t);
  await load(p, work('지난해 예산은 전년보다 9억 원 늘었다.', [table]));
  p.tick('row-sources', 'table');
  assert.deepEqual(lines(p), ['발췌로 계산한 값 · 61억 원(2026년) - 52억 원(2025년) = 9억 원']);
  p.set('article-date', '2026-05-04');
  const steps = '발췌로 계산한 2026년 값 · 61억 원(2026년) - 52억 원(2025년) = 9억 원';
  assert.deepEqual(lines(p), ['발췌의 다른 해 값과 맞는 수치 · 9억 원(문장은 2025년, 발췌는 2026년)', steps, meaning]);
  // The source is chosen already.
  p.judge({status:'held', reason:'더 본다.'});
  assert.ok((await p.file('export-report')).split('\n').includes(steps));
  // The calculation ends with the figure of the article.
  assert.doesNotMatch(await p.file('export-share-report'), /9억 원|발췌로 계산한|문장은/);
});

test('기록한 판단의 안내, 요약과 두 결과 파일도 날짜를 따른다', async t => {
  const p = open(t);
  await load(p, work(article + '\n관광객은 200만 명이다.', [table]));
  p.judge({status:'contradicted', sources:['table'], reason:'표와 다르다.', correction:'지난해 관광객은 181만 명이었다.', 'correction-checked':true});
  assert.match(p.text('review-status'), /기록했습니다/);
  const files = async () => [await p.file('export-report'), await p.file('export-share-report')];
  const silent = async () => {
    for (const text of [p.text('report-rows'), p.text('result-summary'), ...await files()]) assert.doesNotMatch(text, /다른 해|수치가 있는 문장/);
  };
  await silent();
  p.set('article-date', '2026-05-04');
  assert.ok(p.record(1).textContent.includes(other(2025)));
  assert.match(p.text('result-summary'), counted);
  const [full, share] = await files();
  assert.ok(full.split('\n').includes(other(2025)));
  // The copy without the article holds neither the figure nor the year of the sentence.
  assert.ok(share.split('\n').includes('발췌의 다른 해 값과 맞는 수치 · 구간 안 10번째~15번째 글자'), share);
  assert.doesNotMatch(share, /150만 명|문장은|발췌는 \d/);
  for (const text of [full, share]) assert.match(text, counted);
  p.set('article-date', '2025-05-04');
  await silent();
  p.set('article-date', '2026-05-04');
  assert.match(p.text('result-summary'), counted);
  p.set('article-date', '');
  await silent();
});

test('해가 그대로면 날짜를 치는 동안 결과를 새로 그리지 않는다', async t => {
  const p = open(t);
  await load(p, work(article, [table]));
  p.judge({status:'held', sources:['table'], reason:'더 본다.'});
  p.set('article-date', '2026-05-0');
  const before = p.record(1);
  p.set('article-date', '2026-05-1');
  const after = p.record(1);
  assert.notEqual(after, before);
  p.set('article-date', '2026-05-14');
  p.set('article-date', '2026-05-14 지면');
  assert.equal(p.record(1), after);
  assert.match(p.text('result-summary'), /기사 날짜 · 2026-05-14 지면/);
});

test('안내는 작업 파일에 남지 않고, 파일을 다시 열면 적어 둔 날짜로 따진다', async t => {
  const p = open(t);
  await load(p, work(article, [table]));
  p.set('article-date', '2026-05-04');
  const choices = p.choices();
  p.judge({status:'held', sources:['table'], reason:'더 본다.'});
  p.show('all');
  assert.deepEqual(p.choices(), choices);
  assert.equal(p.el('acknowledged').checked, false);
  const saved = await p.work(), q = open(t);
  assert.equal(saved.articleDate, '2026-05-04');
  assert.doesNotMatch(JSON.stringify(saved), /다른 해|other-year|2025년"/);
  await load(q, saved);
  assert.ok(q.record(1).textContent.includes(other(2025)));
  assert.match(q.text('result-summary'), counted);
  // Without the work of the other person there is no date.
  const r = open(t);
  await load(r, saved, false);
  r.tick('row-sources', 'table');
  assert.deepEqual(lines(r), []);
});

test('측정 화면과 블라인드 평가에서는 날짜로 따지지 않는다', async t => {
  const field = open(t, '?field=1'), blind = open(t), frame = study(t, article, [table]);
  await load(field, work(article, [table]));
  await load(blind, work(article, [table], {blindReview:{pairId:'0123456789abcdef0123456789abcdef', slot:'A'}}));
  for (const p of [frame, field, blind]) {
    p.set('article-date', '2026-05-04');
    p.tick('row-sources', 'table');
    assert.deepEqual(lines(p), []);
  }
});

test('날짜 칸의 설명은 어떤 날짜를 읽는지 알려 준다', t => {
  const p = open(t), hint = p.el(p.el('article-date').getAttribute('aria-describedby')).textContent;
  assert.match(hint, /2026-12-03처럼 연월일로 시작하면/);
  assert.match(hint, /‘지난해’, ‘올해’가 어느 해인지/);
});
