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

test('묻거나 들은 말로 옮긴 인용에는 화자 안내를 붙이지 않는다', async t => {
  const council = source('council', '○박서준 의원  버스 요금이 두 해 만에 다시 올랐습니다. 까닭이 무엇입니까?\n○교통과장 최유진  적자 노선을 줄여도 모자랍니다.');
  const asked = '“버스 요금이 두 해 만에 다시 올랐다”', answered = '“적자 노선을 줄여도 모자란다”';
  for (const right of [`최유진 교통과장은 ${asked}는 지적에 ${answered}고 답했다.`, `최유진 과장은 ${asked}고 따지자 ${answered}고 했다.`, `최유진 과장은 ${asked}며 항의한 주민들에게 ${answered}고 말했다.`,
    `최유진 과장은 ${asked}고 비판받았다.`, `박서준 의원은 ${answered}는 답변을 듣고 자료를 요구했다.`, `박서준 의원이 까닭을 묻자 ${answered}고 답했다.`, `박서준 의원은 과장의 말을 빌려 ${answered}고 전했다.`,
    ...['집행부는', '시 측은', '담당 부서는'].map(who => `박서준 의원은 ${asked}고 지적했고, ${who} ${answered}고 답했다.`), `한서진 군수는 ${asked}는 박 의원의 질타에 “검토하겠다”고 답했다.`])
    assert.deepEqual(others(right, council.excerpt), [], right);
  // The words that the article gives to him are still compared.
  for (const [mistaken, label] of [[`박서준 의원은 ${answered}고 강하게 말했다.`, '교통과장 최유진'], [`한서진 군수는 ${asked}는 지적에 ${answered}고 답했다.`, '교통과장 최유진'], [`${asked}고 한서진 군수는 밝혔다.`, '박서준 의원'],
    [`한서진 군수가 5일 본회의에서 ${asked}고 말했다.`, '박서준 의원']])
    assert.deepEqual(others(mistaken, council.excerpt), [label], mistaken);
  // Without a plain verb of saying at once after the quotation the page stays silent, right or wrong.
  for (const unread of [...['고 답변한다고 전했다', '며 책임을 떠넘긴다고 비판했다', '고 변명한다고 꼬집었다', '고 하며 책임을 피한다고 지적했다', '고 다짐을 받아냈다', '고 약속을 끌어냈다', '라고 확답을 얻어냈다', '는 입장을 밝혔다'].map(end => `박서준 의원은 ${answered}${end}.`),
    `박서준 의원은 집행부에서 ${answered}고 답했다.`, `박서준 의원은 관계자의 말을 빌려 ${answered}고 전했다.`, `한서진 군수가 5일 군의회에서 ${asked}며 고개를 숙였다.`, `${asked.replace('”', '.”')} 한서진 군수는 이렇게 말했다.`])
    assert.deepEqual(others(unread, council.excerpt), [], unread);
  const p = await page(t, `최유진 교통과장은 ${asked}는 지적에 ${answered}고 답했다.`, [council]);
  p.tick('row-sources', 'council');
  assert.deepEqual(lines(p), []);
  p.judge({status:'attribution', sources:['council'], reason:'회의록과 대조했다.'});
  assert.doesNotMatch(await p.file('export-report'), /다른 사람의 말로 적힌/);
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
  for (const who of ['초선 의원은', '무소속 의원은', '민주당 의원은', '이를 지적한 의원은', '이날 위원은', '하지만 위원은', '이어서 위원장은', '박 위원장은', '전문가 위원은']) assert.deepEqual(others(said(who), member), [], who);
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
