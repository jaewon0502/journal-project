// Notes on a quotation that the chosen minutes give to another speaker.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work, study} = require('./factcheck_page.cjs');
const engine = require('../docs/reader/factcheck-engine.js');
const {lookup} = require('../docs/reader/evidence-transcript.js');

const source = (id, excerpt) => ({id, title:'가상 ' + id, url:'https://council.example/' + id, version:'확정본', locator:'1쪽', excerpt});
const minutes = source('minutes', '○최가람 의원  내년 예산은 어떻게 됩니까?\n○기획실장 오민재  내년 예산은 줄이지 않겠습니다. 도서관은 그대로 두겠습니다.');
const mayor = source('mayor', '○군수 한서진  네, 내년 예산은 줄이지 않겠습니다.');
const wrong = '한서진 군수는 “내년 예산은 줄이지 않겠다”고 말했다.', right = '오민재 기획실장은 “내년 예산은 줄이지 않겠다”고 말했다.';
const both = '한서진 군수는 5일 “내년 예산은 줄이지 않겠습니다”며 “도서관은 그대로 두겠습니다”라고 말했다.';
const advice = '기사가 말한 사람을 맞게 적었는지 원자료의 화자 표기를 확인하세요. 발췌에 빠진 발언이 있을 수도 있습니다.';
const line = text => '발췌에서 ‘기획실장 오민재’의 말로 적힌 인용 · ' + text;
const lines = p => p.el('number-notes').hidden ? [] : [...p.el('number-notes').children].map(child => child.textContent);
async function page(t, article, sources, suffix) {
  const p = open(t, suffix);
  await load(p, work(article, sources));
  return p;
}

test('고른 회의록에 다른 사람의 말로 적힌 인용을 자료 목록 아래에 적는다', async t => {
  const p = await page(t, wrong, [minutes, mayor]);
  assert.deepEqual(lines(p), []);
  p.tick('row-sources', 'minutes');
  assert.deepEqual(lines(p), [line('“내년 예산은 줄이지 않겠다”'), advice]);
  // The turn of the named speaker takes the note away.
  p.tick('row-sources', 'mayor');
  assert.deepEqual(lines(p), []);
  for (const [article, expected] of [[right, []], [both, [line('“내년 예산은 줄이지 않겠습니다”, “도서관은 그대로 두겠습니다”'), advice]]]) {
    const q = await page(t, article, [minutes]);
    q.tick('row-sources', 'minutes');
    assert.deepEqual(lines(q), expected, article);
  }
});

test('화자 표기가 없는 발췌에는 아무 말도 하지 않는다', async t => {
  const p = await page(t, wrong, [source('press', '내년 예산은 줄이지 않겠습니다.')]);
  p.tick('row-sources', 'press');
  assert.deepEqual(lines(p), []);
});

test('검토 결과와 TXT에도 적되 판단은 바꾸지 않고, 공유본에는 인용 대신 위치를 적는다', async t => {
  const p = await page(t, wrong, [minutes]), choices = p.choices();
  p.judge({status:'attribution', sources:['minutes'], reason:'회의록과 대조했다.'});
  assert.match(p.text('review-status'), /기록했습니다/);
  assert.match(p.record(1).textContent, /기획실장 오민재’의 말로 적힌 인용/);
  assert.match(p.text('result-summary'), /발췌에 다른 사람의 말로 적힌 인용이 있는 문장 1개 · 1번/);
  const saved = await p.work(), [row] = engine.prepare(wrong, [minutes]).rows;
  assert.deepEqual(row.allowedStatuses, choices);
  assert.equal(saved.receipts[0].status, 'attribution');
  assert.doesNotMatch(JSON.stringify(saved), /말로 적힌/);
  assert.ok((await p.file('export-report')).split('\n').includes(line('“내년 예산은 줄이지 않겠다”')));
  const share = (await p.file('export-share-report')).split('\n');
  assert.ok(share.includes(line('구간 안 10번째~23번째 글자')), share.join('\n'));
  assert.ok(share.every(text => !text.includes('줄이지 않겠다')));
});

const others = (sentence, ...excerpts) => engine.otherSpeakers(sentence, excerpts).map(({label}) => label);
test('직함 앞에 이름이 아닌 말이 있으면 화자를 가리지 않는다', () => {
  const chair = '○의장 정하윤 개의하겠습니다.\n○군수 한서진 버스 요금은 올해 올리지 않겠습니다.\n○박서준 의원 알겠습니다.';
  const said = who => who + ' “버스 요금은 올해 올리지 않겠다”고 말했다.';
  for (const who of ['이날 군수는', '하지만 군수는', '이날 회의에서 군수는', '이후 군수는', '그러자 군수는', '특히 군수는', '현직 군수는', '무소속 군수는', '민선 8기 군수는', '하늬군 군수는', '한 군수는'])
    assert.deepEqual(others(said(who), chair), [], who);
  const mayor = chair.replace('군수', '시장'), section = '○문화체육과장 최유진 버스 요금은 올해 올리지 않겠습니다.\n○김가은 위원 알겠습니다.';
  for (const who of ['서울 시장은', '성남 시장은', '의정부 시장은', '남양주 시장은', '한편 시장은']) assert.deepEqual(others(said(who), mayor), [], who);
  for (const who of ['주무 과장은', '최모 과장은', '담당 과장은', '문화 과장은']) assert.deepEqual(others(said(who), section), [], who);
  const member = '○박서준 의원 버스 요금은 올해 올리지 않겠습니다.\n○김가은 의원 버스가 부족합니다.';
  for (const who of ['초선 의원은', '무소속 의원은', '민주당 의원은', '이를 지적한 의원은', '이날 위원은', '하지만 위원은', '이어서 위원장은', '박 위원장은']) assert.deepEqual(others(said(who), member), [], who);
  // A name that has another turn, a full name of a member, and another title are clear.
  for (const who of ['김가은 의원은', '최가람 의원은', '이하나 위원은', '한서진 군수는', '정 군수는']) assert.deepEqual(others(said(who), member), ['박서준 의원'], who);
});

test('화자 표기가 없는 다른 발췌가 같은 말을 전하면 화자를 가리지 않는다', () => {
  const sentence = '한서진 시장은 5일 기자회견에서 “재정 여건이 매우 어렵다”고 말했다.';
  const said = '○기획실장 오민재 재정 여건이 매우 어렵습니다.\n○박서준 의원 네.';
  assert.deepEqual(others(sentence, said), ['기획실장 오민재']);
  for (const report of [sentence, '시장 기자회견문\n재정 여건이 매우 어렵습니다.']) assert.deepEqual(others(sentence, said, report), [], report);
  assert.deepEqual(others(sentence, said, '기자회견은 5일 열렸다.'), ['기획실장 오민재']);
});

test('시간을 재는 측정 화면에는 화자 안내가 없다', async t => {
  for (const p of [study(t, wrong, [minutes]), await page(t, wrong, [minutes], '?field=1')]) {
    p.tick('row-sources', 'minutes');
    assert.deepEqual(lines(p), []);
  }
});

test('자료 찾기는 한 사람의 두 인용을 모두 읽고, 일부만 찾았으면 그렇게 말한다', () => {
  const query = '오민재 기획실장은 “내년 예산은 줄이지 않겠습니다”며 “도서관은 그대로 두겠습니다”고 말했다.';
  const found = lookup(minutes.excerpt, query);
  assert.deepEqual(found.passages.map(passage => [passage.paragraph, passage.speaker.exactQuote]), [[2, true]]);
  assert.match(found.notice, /발언 위치를 찾았습니다/);
  assert.match(lookup(minutes.excerpt, query.replace('도서관은 그대로 두겠습니다', '체육관을 새로 짓겠습니다')).notice, /가운데 일부만/);
  assert.match(lookup(minutes.excerpt, '한서진 군수는 “내년 예산은 줄이지 않겠습니다”며 “도서관은 그대로 두겠습니다”고 말했다.').notice, /찾지 못했습니다/);
});
