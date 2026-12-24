// What stays of a review when the article is changed, and the one step back.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work} = require('./factcheck_page.cjs');
const workspace = require('../docs/reader/workspace-snapshot.js');
const engine = require('../docs/reader/factcheck-engine.js');

const lines = ['가온시 내년 예산 5,120억 원 편성', '가온시는 내년도 예산안을 5,120억 원으로 편성했다.', '청년 예산은 212억 원이다.',
  '소매업 폐업은 95건이었다.', '도로 정비비는 77억 원이다.', '사진=가온시 제공'];
const article = lines.join('\n'), changed = article.replace('95건', '59건');
const table = {id:'table', title:'가온시 예산안', url:'https://gaon.example/budget', version:'확정본', locator:'3쪽',
  excerpt:'합계 5,120억 원\n청년 212억 원\n소매업 폐업 59건\n도로 정비 77억 원'};
const minutes = {id:'minutes', title:'의회 회의록', url:'https://gaon.example/minutes', version:'2026-12-16', locator:'7쪽', excerpt:'다음 회의는 6월에 열린다.'};
const verdicts = ['fact', 'fact', 'fact', 'contradicted', 'fact', 'no-claim'];

function judge(p, list = verdicts) {
  p.show('all');
  list.forEach((status, i) => {
    p.row(i + 1);
    p.judge({status, sources:status === 'no-claim' ? [] : ['table'], reason:'이유 ' + (i + 1)});
    p.show('all');
  });
}
async function reviewed(t, suffix, text = article, list) {
  const p = open(t, suffix);
  await load(p, work(text, [table]));
  judge(p, list);
  p.asked = [];
  p.w.confirm = question => { p.asked.push(question); return true; };
  return p;
}
// Verdict, reason and sources of each sentence, as the form shows them. The list has to show them all.
const forms = p => p.listed().map((_, i) => {
  p.row(i + 1);
  return [p.el('verdict').value, p.el('reason').value, p.chosen('row-sources').length];
});
const kept = verdicts.map((status, i) => [status, '이유 ' + (i + 1), status === 'no-claim' ? 0 : 1]);

test('한 문장의 수치를 고치면 다른 문장의 판단은 초안으로 남고, 고친 문장은 이유와 자료만 남는다', async t => {
  const p = await reviewed(t);
  p.start(changed);
  assert.equal(p.asked.length, 1);
  assert.match(p.asked[0], /고친 문장 4번 /);
  assert.doesNotMatch(p.asked[0], /찾지 못한/);
  p.show('all');
  assert.deepEqual(forms(p), kept.with(3, ['', '이유 4', 1]));
  assert.ok(p.listed().every(name => name.endsWith('판단 작성 중')));
  assert.match(p.text('review-status'), /이전 입력 6개.*고친 4번 문장.*판단을 새로 고르세요/);
  assert.deepEqual((await p.work()).receipts, []);
  p.row(4);
  assert.match(p.text('prior-note'), /고치기 전 문장은 ‘소매업 폐업은 95건이었다\.’.*‘원자료와 충돌’/);
  assert.equal(p.el('acknowledged').checked, false);
  // Its neighbours changed, so the note does not say that they are the same.
  p.row(3);
  assert.match(p.text('prior-note'), /원문 수정 전의 판단/);
  assert.doesNotMatch(p.text('prior-note'), /주변 문맥은 같으며/);
  // The note about the earlier sentence stays while the editor writes, and in the file.
  p.row(4);
  p.set('reason', '표의 59건과 같다.');
  assert.match(p.text('prior-note'), /95건/);
  const saved = await p.work();
  workspace.validateWork(saved);
  const q = open(t);
  await load(q, saved);
  q.show('all'); q.row(4);
  assert.deepEqual([q.el('verdict').value, q.el('reason').value], ['', '표의 59건과 같다.']);
  assert.match(q.text('prior-note'), /95건/);
  p.judge({status:'fact', reason:'표의 59건과 같다.'});
  assert.match(p.text('review-status'), /4번 문장에 ‘사실 확인’/);
});

test('직전 기사로 한 번 되돌리면 기록한 판단이 그대로 돌아오고, 되돌리기 전의 내용도 잃지 않는다', async t => {
  const p = await reviewed(t), before = await p.work();
  assert.ok(p.el('undo-article').hidden);
  p.start(changed);
  p.show('all'); p.row(4);
  p.judge({status:'fact', reason:'고친 뒤의 이유'});
  assert.equal(p.el('undo-article').hidden, false);
  assert.match(p.asked[0], new RegExp(p.text('undo-article')));
  p.click('undo-article');
  assert.equal(p.asked.length, 1);
  assert.match(p.text('review-status'), /되돌렸습니다/);
  const after = await p.work();
  assert.deepEqual([after.article, after.receipts, after.rowDrafts], [article, before.receipts, []]);
  p.show('all');
  assert.deepEqual(p.listed().map(name => name.split(' · ')[1]), ['사실 확인', '사실 확인', '사실 확인', '원자료와 충돌', '사실 확인', '확인할 주장 없음']);
  // The other way round, for a click by mistake.
  p.click('undo-article');
  assert.equal((await p.work()).article, changed);
  p.show('all');
  assert.deepEqual(forms(p), kept.with(3, ['fact', '고친 뒤의 이유', 1]));
  // The earlier text pasted by hand does the same.
  p.start(article);
  assert.deepEqual((await p.work()).receipts, before.receipts);
  // Another work has no step back.
  p.click('load-demo');
  assert.ok(p.el('undo-article').hidden);
});

test('고친 뒤에 더 기록하고 예전 글을 다시 적어도, 그동안 적은 내용이 말없이 사라지지 않는다', async t => {
  const p = await reviewed(t, '', article, ['fact', 'fact']);
  p.start(changed);
  p.show('all');
  for (let n = 1; n <= 6; n++) {
    p.row(n);
    if (n !== 6 && !p.chosen('row-sources').length) p.tick('row-sources', 'table');
    p.judge({status:n === 6 ? 'no-claim' : 'fact', reason:'나중 이유 ' + n});
    p.show('all');
  }
  assert.equal((await p.work()).receipts.length, 6);
  p.asked.length = 0;
  p.start(article);
  assert.deepEqual(p.asked, []);
  // The records of that time stand. Sentences without one take what was written since.
  p.show('all');
  const back = [['fact', '이유 1', 1], ['fact', '이유 2', 1], ['fact', '나중 이유 3', 1], ['', '나중 이유 4', 1], ['fact', '나중 이유 5', 1], ['no-claim', '나중 이유 6', 0]];
  assert.match(p.text('review-status'), /새로 적은 3~6번 문장의 내용은 확인 전 초안.*고친 4번 문장은 이유와 자료만.*1, 2번 문장은 두 기사에 적은 내용이 달라 그때 것.*‘직전 기사로 되돌리기’를 한 번 더/);
  assert.deepEqual(forms(p), back);
  assert.deepEqual((await p.work()).receipts.map(({reason}) => reason), ['이유 1', '이유 2']);
  p.row(4);
  assert.match(p.text('prior-note'), /고치기 전 문장은 ‘소매업 폐업은 59건이었다\.’/);
  // The button brings the later records back, all of them.
  p.click('undo-article');
  assert.deepEqual((await p.work()).receipts.map(({reason}) => reason), [1, 2, 3, 4, 5, 6].map(n => '나중 이유 ' + n));
  p.click('undo-article');
  p.show('all');
  assert.deepEqual(forms(p), back);
  // One more change forgets the two that are not on the page, so it asks first.
  assert.deepEqual(p.asked, []);
  p.start(article + '\n새 문장이다.');
  assert.match(p.asked[0], /직전 기사에만 남은 내용 2개/);
  p.asked.length = 0;
  p.start(article + '\n새 문장이다.\n또 새 문장이다.');
  assert.deepEqual(p.asked, []);
});

test('되돌린 기사에 없는 문장에 적은 내용은 빠졌다고 알린다', async t => {
  const p = await reviewed(t);
  p.start(article + '\n다음 회의는 6월에 열린다.');
  p.click('undo-article');
  assert.doesNotMatch(p.text('review-status'), /빠진 내용/);
  p.click('undo-article');
  p.show('all'); p.row(7);
  p.judge({status:'held', reason:'일정표가 필요하다.'});
  p.click('undo-article');
  assert.match(p.text('review-status'), /이 기사에 없는 문장에 적은 내용 1개.*빠진 내용은 ‘직전 기사로 되돌리기’/);
});

test('줄바꿈이 다른 파일에서 연 기사도 화면의 글로 되돌아온다', async t => {
  const text = article.replaceAll('\n', '\r\n'), p = await reviewed(t, '', text), before = await p.work();
  p.start(changed);
  p.start(article);
  const after = await p.work();
  assert.deepEqual([after.article, after.receipts], [text, before.receipts]);
});

test('띄어쓰기만 고친 문장도 이유와 자료를 잃지 않는다', async t => {
  const p = await reviewed(t);
  p.start(article.replace('212억 원', '212억원'));
  assert.match(p.asked[0], /고친 문장 3번 /);
  p.show('all');
  assert.deepEqual(forms(p), kept.with(2, ['', '이유 3', 1]));
});

test('바꾸기 전 물음에 취소하면 기사와 판단이 그대로다', async t => {
  const p = await reviewed(t), before = await p.work();
  p.w.confirm = () => false;
  p.start(changed);
  assert.equal(p.el('article').value, article);
  assert.ok(p.el('undo-article').hidden);
  assert.deepEqual((await p.work()).receipts, before.receipts);
});

test('문장을 넣거나 자리를 옮겨도 판단은 초안으로 따라가고 묻지 않는다', async t => {
  const p = await reviewed(t);
  p.start([lines[1], '새 문장은 여기에 들어왔다.', lines[4], lines[0], lines[2], lines[3], lines[5]].join('\n'));
  assert.deepEqual(p.asked, []);
  p.show('all');
  assert.deepEqual(forms(p), [kept[1], ['', '', 0], kept[4], kept[0], kept[2], kept[3], kept[5]]);
});

test('두 문장의 수치를 맞바꿔도 이유와 자료는 제 문장을 따라가고, 번호는 차례로 적는다', async t => {
  for (const [before, after] of [
    ['남구 신청자는 310명이었다.\n북구 신청자는 210명이었다.', '남구 신청자는 210명이었다.\n북구 신청자는 310명이었다.'],
    ['지난해 남구의 청년수당 신청자는 1,310명이었다.\n지난해 북구의 청년수당 신청자는 2,240명이었다.',
      '지난해 남구의 청년수당 신청자는 2,240명이었다.\n지난해 북구의 청년수당 신청자는 1,310명이었다.'],
    // The second one also changed its place.
    ['서구 예산은 7억 원이다.\n남구 예산은 3억 원이다.\n북구 예산은 5억 원이다.', '남구 예산은 5억 원이다.\n북구 예산은 3억 원이다.\n서구 예산은 7억 원이다.']
  ]) {
    const p = await reviewed(t, '', before, before.split('\n').map(() => 'fact'));
    p.start(after);
    assert.match(p.text('review-status'), /고친 1, 2번 문장/);
    p.show('all');
    after.split('\n').forEach((line, i) => {
      p.row(i + 1);
      const name = line.match(/[남북서]구/u)[0], old = before.split('\n').findIndex(text => text.includes(name));
      assert.equal(p.el('reason').value, '이유 ' + (old + 1), line);
      if (p.text('prior-note').includes('고치기 전 문장')) assert.match(p.text('prior-note'), new RegExp('고치기 전 문장은 ‘[^’]*' + name));
    });
  }
});

test('고쳤다가 되돌린 문장에는 고친 문장이나 그대로인 문장이라고 적지 않는다', async t => {
  const p = await reviewed(t);
  p.start(changed);
  p.start(article.replace('77억', '78억'));
  assert.match(p.text('review-status'), /고친 4, 5번 문장은 이유와 자료만 옮겼으니 판단을 새로 고르세요/);
  p.show('all'); p.row(4);
  assert.deepEqual([p.el('verdict').value, p.el('reason').value], ['', '이유 4']);
  assert.match(p.text('prior-note'), /^고쳤다가 되돌린 문장이라 이유와 자료만.*판단은 새로 고르세요.*고치기 전에 기록한 판단은 ‘원자료와 충돌’/);
  assert.doesNotMatch(p.text('prior-note'), /고치기 전 문장은|그대로지만/);
  const q = open(t);
  await load(q, await p.work());
  q.show('all'); q.row(4);
  assert.match(q.text('prior-note'), /^고쳤다가 되돌린 문장이라/);
});

// Drafts with the sentence itself as the reason. Returns which sentence the reason of each new one came from.
async function carried(t, before, after) {
  const p = open(t), {rows} = engine.prepare(before.join('\n'), [table]);
  assert.deepEqual(rows.map(row => row.text), before);
  await load(p, work(before.join('\n'), [table], {rowDrafts:rows.map(({id, text}) =>
    ({rowId:id, data:{status:'held', reason:text, sourceIds:['table'], factSpan:'', opinionSpan:''}}))}));
  const asked = [];
  p.w.confirm = question => { asked.push(question); return true; };
  p.start(after.join('\n'));
  const now = engine.prepare(after.join('\n'), [table]).rows;
  assert.deepEqual(now.map(row => row.text), after);
  const drafts = new Map((await p.work()).rowDrafts.map(({rowId, data}) => [rowId, data.reason]));
  return {from:now.map(row => drafts.get(row.id) ?? null), asked:asked.join('\n')};
}

test('이름이 되는 숫자만 다른 문장끼리는 서로의 내용을 받지 않는다', async t => {
  const pair = (line, values) => [line(0, values[0]), line(1, values[1])];
  // The two figures were exchanged and are put right.
  for (const [line, ...values] of [
    [(i, v) => [30, 40][i] + '대 실업률은 ' + v + '%였다.', '4.1', '2.6'],
    [(i, v) => [2024, 2025][i] + '년 화재는 ' + v + '건이었다.', '2314', '2487'],
    [(i, v) => [1, 2][i] + '분기 매출은 ' + v + '억 원이었다.', '320', '410'],
    [(i, v) => [2023, 2026][i] + '년 도로 예산은 ' + v + '억 원이다.', '120', '95'],
    [(i, v) => [3, 5][i] + '층에서 ' + v + '명이 구조됐다.', '12', '4'],
    [(i, v) => '지하철 ' + [2, 4][i] + '호선 고장은 ' + v + '건이었다.', '38', '61'],
    [(i, v) => [8, 9][i] + '월 수출 물동량은 ' + v + '톤이었다.', '5만4000', '6만1000'],
    [(i, v) => '도 통계과에 따르면 ' + [2023, 2026][i] + '년 취업자는 ' + v + '를 차지했다.', '3만2100명으로 전체의 21.4%', '2만7800명으로 전체의 18.9%']
  ]) {
    const before = pair(line, values), after = pair(line, values.toReversed());
    const {from, asked} = await carried(t, ['시가 통계를 냈다.', ...before], ['시가 통계를 냈다.', ...after]);
    assert.deepEqual(from, ['시가 통계를 냈다.', ...before], after[0]);
    assert.match(asked, /고친 문장 2, 3번 /);
  }
  const years = ['2022년 화재는 88건이었다.', '2023년 화재는 104건이었다.', '2024년 화재는 97건이었다.'];
  assert.deepEqual((await carried(t, years, ['2022년 화재는 97건이었다.', '2023년 화재는 88건이었다.', '2024년 화재는 104건이었다.'])).from, years);
});

test('이름만 다른 두 문장 가운데 하나를 지우고 남은 문장을 고치면, 남은 문장의 내용만 따라간다', async t => {
  const months = ['8월 수출 물동량은 5만4000톤이었다.', '9월 수출 물동량은 6만1000톤이었다.'], now = '9월 수출 물동량은 5만4500톤이었다.';
  const {from, asked} = await carried(t, ['항만공사가 물동량을 냈다.', ...months], ['항만공사가 물동량을 냈다.', now]);
  assert.deepEqual(from, ['항만공사가 물동량을 냈다.', months[1]]);
  assert.match(asked, /고친 문장 3번 .*\n옮길 곳을 찾지 못한 문장 2번 /);
  // Other words at the end do not outweigh the month at the beginning.
  const other = [months[0], '9월 수출 물동량은 6만1000톤으로 늘었다.'];
  assert.notEqual((await carried(t, other, [now])).from[0], months[0]);
});

test('이름이 되는 낱말만 다른 문장끼리도 서로의 내용을 받지 않고, 번호를 알린다', async t => {
  const plain = '시는 자료를 냈다.';
  for (const [line, ...words] of [
    [(i, v) => ['동구', '서구'][i] + ' 인구는 지난해보다 ' + v + '.', '늘었다', '줄었다'],
    [(i, v) => ['김', '이'][i] + ' 의원은 “' + v + '”고 말했다.', '예산을 깎아야 한다', '예산을 늘려야 한다'],
    // The two quotations have hardly a letter in common.
    [(i, v) => ['최', '한'][i] + ' 장관은 “' + v + '”고 말했다.', '재정 여력이 있는 만큼 지원을 서두르겠다', '세수가 줄어 새 사업을 벌이기 어렵다'],
    [(i, v) => '“' + v + '”고 ' + ['오', '윤'][i] + ' 의원은 말했다.', '버스 노선을 줄이면 안 된다', '요금을 먼저 올려야 한다'],
    [(i, v) => [20, 30][i] + '대는 ' + v + '.', '조금 줄었다', '많이 늘었다']
  ]) {
    const before = [line(0, words[0]), line(1, words[1]), plain], [first, second] = [line(0, words[1]), line(1, words[0])];
    // Exchanged, exchanged in the other order, one deleted and the other corrected.
    for (const [after, lost] of [[[first, second, plain], '1, 2'], [[second, first, plain], '1, 2'], [[second, plain], '1, 2'], [[first, plain], '1, 2']]) {
      const {from, asked} = await carried(t, before, after);
      assert.deepEqual(from, after.map(text => text === plain ? plain : null), after.join(' '));
      assert.match(asked, new RegExp('옮길 곳을 찾지 못한 문장 ' + lost + '번 '));
    }
  }
  // An amount of two letters more is no name either: 14마리가.
  assert.deepEqual((await carried(t, ['14마리가 북쪽에서 죽었다.', '9마리가 남쪽에서 죽었다.'], ['9마리가 북쪽에서 죽었다.', '14마리가 남쪽에서 죽었다.'])).from, [null, null]);
});

test('이름이 다른 새 문장은 그대로 둔 비슷한 문장 너머에서 지운 문장의 내용을 받지 않는다', async t => {
  const plain = '시는 자료를 냈다.';
  for (const [gone, stays, added, edited] of [
    ['8월 수출은 늘었다.', '9월 수출은 줄었다.', '10월 수출은 늘었다.', '9월 수출은 크게 줄었다.'],
    ['9월 상승률은 1.6%였다.', '10월 상승률은 1.3%였다.', '11월 상승률은 1.6%였다.', '10월 상승률은 1.4%였다.'],
    ['월요일 회의는 취소됐다.', '화요일 회의는 열렸다.', '수요일 회의는 취소됐다.', '화요일 회의는 늦게 열렸다.'],
    ['20대는 줄었다.', '30대는 늘었다.', '40대는 줄었다.', '30대는 조금 늘었다.']
  ]) {
    assert.deepEqual((await carried(t, [gone, stays, plain], [stays, added, plain])).from, [stays, null, plain], added);
    // The sentence between them was edited, too.
    assert.equal((await carried(t, [gone, stays, plain], [edited, added, plain])).from[1], null, added);
    assert.deepEqual((await carried(t, [gone, plain], [plain, added])).from, [plain, null], added);
  }
  // The month stands in the middle, without a particle.
  assert.equal((await carried(t, ['방문객은 7월 3만 명이었다.', '방문객은 8월 5만 명이었다.', plain], ['방문객은 8월 6만 명이었다.', '방문객은 9월 3만 명이었다.', plain])).from[1], null);
  // A sentence that was moved and corrected keeps its name.
  assert.deepEqual((await carried(t, ['8월 수출은 늘었다.', '9월 수출은 줄었다.', plain], ['9월 수출은 줄었다.', '8월 수출은 조금 늘었다.', plain])).from,
    ['9월 수출은 줄었다.', '8월 수출은 늘었다.', plain]);
});

test('한 문장만 고쳤으면 비슷한 문장이 곁에 그대로 있어도 그 문장의 내용이 이어진다', async t => {
  const plain = '시는 대책을 마련한다.';
  for (const [old, now, beside] of [
    ['지난해 수출은 6838억달러다.', '2024년 수출은 6838억달러다.', '2023년 수출은 6322억달러다.'],
    ['30대는 4.1%였다.', '30대는 4.3%로 높아졌다.', '40대는 2.6%였다.'],
    ['9월 상승률은 1.6%였다.', '지난 9월 상승률은 1.7%였다.', '10월 상승률은 1.3%였다.'],
    ['24명이 3층에서 구조됐다.', '26명이 3층에서 숨졌다.', '11명이 5층에서 구조됐다.'],
    ['35명이 북문으로 빠져나왔다.', '37명이 북문으로 대피했다.', '18명이 남문으로 빠져나왔다.'],
    ['2021년 졸업생은 312명이다.', '2022년 졸업생은 301명이다.', '2023년 졸업생은 287명이다.'],
    ['동구 인구는 늘었다.', '남구 인구는 늘었다.', '서구 인구는 늘었다.'],
    ['어제보다 12원 올랐다.', '어제보다 13원 올랐다.', '어제보다 15원 올랐다.']
  ]) for (const [before, after] of [[[old, beside, plain], [now, beside, plain]], [[plain, beside, old], [plain, beside, now]]]) {
    const {from, asked} = await carried(t, before, after);
    assert.deepEqual(from, before, now);
    assert.doesNotMatch(asked, /찾지 못한/);
  }
  // The same correction in two sentences side by side.
  for (const [year, next] of [[2024, 2025], [2025, 2024]]) {
    const both = n => [n + '년 수출은 6838억달러였다.', n + '년 수입은 6320억달러였다.', plain];
    assert.deepEqual((await carried(t, both(year), both(next))).from, both(year));
  }
  // Two such edits in two places. A sentence that has nothing to do with the old one takes nothing.
  assert.deepEqual((await carried(t, ['지난해 수출은 6838억달러다.', '2023년 수출은 6322억달러다.', plain, '환율은 1380원이다.'],
    ['2024년 수출은 6838억달러다.', '2023년 수출은 6322억달러다.', plain, '환율은 1391원이다.'])).from,
    ['지난해 수출은 6838억달러다.', '2023년 수출은 6322억달러다.', plain, '환율은 1380원이다.']);
  assert.deepEqual((await carried(t, ['가로등 200개를 새로 달았다.', plain], ['경찰은 순찰차 세 대를 더 보냈다.', plain])).from, [null, plain]);
});

test('어느 문장인지 분명하지 않으면 옮기지 않고 번호를 알린다', async t => {
  for (const [before, after] of [
    // The figure of the deleted sentence stands in the one that stayed.
    [['30대 실업률은 4.1%였다.', '40대 실업률은 2.6%였다.'], ['40대 실업률은 4.1%였다.']],
    // Nothing but the figure tells these two apart.
    [['지난해보다 4.3% 늘었다.', '지난해보다 2.1% 늘었다.'], ['지난해보다 4.5% 늘었다.', '지난해보다 2.4% 늘었다.']],
    // The count stands first, so what stays before the difference is not the name.
    [['5만4000톤이 8월에 수출됐다.', '6만1000톤이 9월에 수출됐다.'], ['6만1000톤이 8월에 수출됐다.', '5만4000톤이 9월에 수출됐다.']],
    [['5만4000톤이 8월에 수출됐다.', '6만1000톤이 9월에 수출됐다.'], ['5만4000톤이 9월에 수출됐다.']]
  ]) {
    const {from, asked} = await carried(t, before, after);
    assert.deepEqual(from, after.map(() => null), after[0]);
    assert.match(asked, /옮길 곳을 찾지 못한 문장 1, 2번 /);
  }
});

test('숫자나 낱말만 다른 문장을 마구 고쳐도 다른 문장의 내용이 붙지 않는다', async t => {
  let seed = 141;
  const pick = n => {
    seed = seed + 0x6d2b79f5 | 0;
    let bits = Math.imul(seed ^ seed >>> 15, seed | 1);
    bits ^= bits + Math.imul(bits ^ bits >>> 7, bits | 61);
    return ((bits ^ bits >>> 14) >>> 0) % n;
  };
  const kinds = [[['20대', '30대', '40대', '50대'], (l, v) => `${l} 실업률은 ${v}%였다.`], [['2023년', '2024년', '2025년', '2026년'], (l, v) => `${l} 예산은 ${v}억 원이다.`],
    [['2층', '3층', '4층', '5층'], (l, v) => `${l}에서 ${v}명이 구조됐다.`], [['6월', '7월', '8월', '9월'], (l, v) => `${v}톤이 ${l}에 수출됐다.`],
    [['남구', '북구', '서구', '동구'], (l, v) => `${l} 신청자는 ${v}명이었다.`],
    [['남구', '북구', '서구', '동구'], (l, v) => `${l} 인구는 ${v % 2 ? '늘었다' : '줄었다'}.`], [['1차', '2차', '3차', '4차'], (l, v) => `${l} 회의는 ${['서울', '부산', '세종'][v % 3]}에서 열렸다.`]];
  let placed = 0;
  for (let n = 0; n < 84; n++) {
    const [labels, line] = kinds[n % kinds.length], list = labels.slice(0, 3).map(label => ({label, value:100 + pick(900)})), say = ({label, value}) => line(label, value);
    const before = ['시가 통계를 냈다.', ...list.map(say)], next = list.map(item => ({...item})), at = pick(3), [a, b, c] = [0, 1, 2].map(i => next[(i + at) % 3]);
    const change = pick(5);
    if (change === 0) [a.value, b.value] = [b.value, a.value];
    if (change === 1) [a.value, b.value, c.value] = [b.value, c.value, a.value];
    if (change === 2) { b.value = pick(3) ? 100 + pick(900) : a.value; next.splice(next.indexOf(a), 1); }
    // At the end of the list it would stand where the deleted one stood, like one edited sentence.
    if (change === 3) { next.splice(pick(2), 1); next.push({label:labels[3], value:100 + pick(900)}); }
    if (change === 4) { a.value = 100 + pick(900); next.reverse(); }
    const {from} = await carried(t, before, [before[0], ...next.map(say)]);
    next.forEach(({label}, i) => {
      if (from[i + 1] === null) return;
      placed++;
      assert.ok(from[i + 1].includes(label), before.join(' ') + ' / ' + next.map(say).join(' ') + ' / ' + from[i + 1]);
    });
  }
  assert.ok(placed > 110, placed);
});

test('같은 문장이 고친 수치의 앞뒤에 있어도 수가 그대로면 차례대로 이어진다', async t => {
  const same = '남구 예산은 3억 원이다.\n전년과 같다.\n북구 예산은 5억 원이다.\n전년과 같다.\n서구 예산은 7억 원이다.';
  const p = await reviewed(t, '', same, ['fact', 'fact', 'fact', 'held', 'fact']);
  p.start(same.replace('5억', '6억'));
  assert.match(p.asked[0], /고친 문장 3번 /);
  assert.doesNotMatch(p.asked[0], /찾지 못한/);
  p.show('all');
  assert.deepEqual(forms(p).map(([status, reason]) => [status, reason]),
    [['fact', '이유 1'], ['fact', '이유 2'], ['', '이유 3'], ['held', '이유 4'], ['fact', '이유 5']]);
});

test('같은 문장이 여러 곳에 있으면 앞뒤 문장으로 가리고, 가리지 못한 문장은 번호를 알린다', async t => {
  const twice = '참여자는 50명이다.\n예산은 3억 원이다.\n회의는 6월에 열린다.\n참여자는 50명이다.\n결과는 7월에 나온다.';
  const p = await reviewed(t, '', twice, ['fact', 'fact', 'fact', 'held', 'fact']);
  p.start(twice.replace('7월', '8월'));
  assert.match(p.asked[0], /고친 문장 5번 /);
  p.show('all');
  assert.deepEqual(forms(p).map(([status]) => status), ['fact', 'fact', 'fact', 'held', '']);
  // Both neighbourhoods are new and one of the two places is gone.
  p.asked.length = 0;
  p.start('예산은 3억 원이다.\n날씨는 맑았다.\n참여자는 50명이다.\n바람이 불었다.\n회의는 6월에 열린다.');
  assert.match(p.asked[0], /옮길 곳을 찾지 못한 문장 1, 4, 5번 /);
  p.show('all');
  assert.deepEqual(forms(p).map(([status]) => status), ['fact', '', '', '', 'fact']);
});

test('아주 다른 기사에는 이전 이유를 옮기지 않는다', async t => {
  const p = await reviewed(t);
  p.start('올겨울 첫 한파주의보가 내려졌다.\n시장이 문을 닫았다.\n다리가 놓였다.\n주민들은 반겼다.\n버스 노선이 늘었다.\n내일은 눈이 온다.');
  assert.match(p.asked[0], /찾지 못한 문장 1~6번 /);
  assert.doesNotMatch(p.asked[0], /고친 문장/);
  assert.deepEqual((await p.work()).rowDrafts, []);
  p.click('undo-article');
  assert.equal((await p.work()).receipts.length, 6);
});

test('기사를 바꾼 뒤 자료를 더하거나 고쳤어도, 되돌리면 적은 내용이 남는다', async t => {
  const p = await reviewed(t);
  p.start(changed);
  p.addSource(minutes);
  p.click('undo-article');
  p.show('all');
  assert.ok(p.listed().every(name => name.endsWith('자료 변경 뒤 다시 보기')));
  assert.equal((await p.work()).receipts.length, 6);
  p.click('undo-article');
  p.editSource(1, {excerpt:table.excerpt + '\n주석 1'});
  p.click('undo-article');
  p.show('all');
  assert.deepEqual(forms(p), kept);
  assert.match(p.text('review-status'), /다시 확인할 초안으로 옮긴 판단은 5개/);
  assert.deepEqual((await p.work()).receipts.map(receipt => receipt.status), ['no-claim']);
  p.row(4);
  assert.match(p.text('prior-note'), /인용한 원자료를 수정해/);
});

test('기사 평가와 기사 주소도 되돌린 기사와 함께 돌아온다', async t => {
  const p = await reviewed(t);
  p.set('share-article-url', 'https://news.example/1');
  const boxes = () => [...p.el('article-rubric').querySelectorAll('input[data-core-row]')];
  boxes()[0].click();
  const rated = (await p.work()).articleAssessment;
  assert.equal(rated.coreRowIds.length, 1);
  p.start(changed);
  assert.equal(p.el('share-article-url').value, '');
  boxes()[2].click();
  assert.notDeepEqual((await p.work()).articleAssessment, rated);
  p.click('undo-article');
  assert.deepEqual((await p.work()).articleAssessment, rated);
  assert.deepEqual(boxes().map(box => box.checked), [true, false, false, false, false, false]);
  assert.equal(p.el('share-article-url').value, 'https://news.example/1');
});

// Fill in one rating of the article.
function rate(p, id, {row = 1, record = true, ...fields} = {}) {
  const form = p.el('article-rubric').querySelector('[data-section="dim-' + id + '"] form');
  const put = (label, value) => {
    const input = [...form.querySelectorAll('label')].find(field => field.textContent.startsWith(label)).querySelector('select, textarea');
    input.value = value;
    input.dispatchEvent(new p.w.Event(input.tagName === 'SELECT' ? 'change' : 'input', {bubbles:true}));
  };
  for (const [label, value] of [['판정 단계', '1'], ['대조할 기사 구간', engine.prepare(p.el('article').value, []).rows[row - 1].id],
    ['원자료와 확인 위치', 'table'], ['판단 이유', fields.reason || '빠진 기준이 있다.'], ['이 차이가', '크게 읽힌다.']]) put(label, value);
  if (record) form.requestSubmit();
}
const ratings = async p => {
  const {articleAssessment:saved, articleAssessmentDraft:open} = await p.work();
  return [Object.keys(saved?.ratings || {}), Object.keys(open?.entries || {}), saved?.coreRowIds.length || 0];
};

test('되돌릴 때 방금까지 보던 기사의 평가와 핵심 주장 표시, 쓰다 만 평가를 말없이 버리지 않는다', async t => {
  for (const typed of [false, true]) {
    const p = await reviewed(t), longer = article + '\n새 문장이다.';
    const back = () => typed ? p.start(article) : p.click('undo-article');
    p.start(longer);
    rate(p, 'omission');
    rate(p, 'wording', {record:false});
    p.el('article-rubric').querySelector('input[data-core-row]').click();
    const there = await ratings(p);
    assert.deepEqual(there, [['omission'], ['wording'], 1]);
    back();
    assert.match(p.text('review-status'), /방금까지 보던 기사에만 있는 기사 평가는 넣지 않았습니다 · ‘표현과 발언 귀속’\(작성 중\), ‘근거 선택과 맥락 누락’, 핵심 주장 표시 1개\..*빠진 내용은 ‘직전 기사로 되돌리기’를 한 번 더/);
    // As after a pasted old article in earlier versions, the file keeps them and the page says that they do not count.
    assert.deepEqual(await ratings(p), there);
    assert.match(p.text('article-rubric'), /이전 평가를 집계에서 제외했습니다/);
    p.click('undo-article');
    assert.doesNotMatch(p.text('review-status'), /기사 평가/);
    assert.match(p.el('article-rubric').querySelector('[data-section="dim-omission"]').textContent, /1단계/);
    back();
    p.asked.length = 0;
    p.w.confirm = question => { p.asked.push(question); return false; };
    p.start(article + '\n또 다른 문장이다.');
    assert.match(p.asked[0], /직전 기사에만 남은 내용 3개\(기사 평가 ‘표현과 발언 귀속’\(작성 중\), ‘근거 선택과 맥락 누락’, 핵심 주장 표시 1개\) · 계속하면/);
    p.click('undo-article');
    assert.deepEqual(await ratings(p), there);
  }
});

test('두 기사에 모두 평가가 있으면 그때 것을 불러오고, 같은 평가는 빠졌다고 하지 않는다', async t => {
  const p = await reviewed(t);
  rate(p, 'omission', {reason:'앞 기사의 이유'});
  p.start(article + '\n새 문장이다.');
  rate(p, 'omission', {reason:'앞 기사의 이유'});
  p.click('undo-article');
  assert.doesNotMatch(p.text('review-status'), /기사 평가/);
  p.click('undo-article');
  [...p.el('article-rubric').querySelectorAll('[data-section="dim-omission"] button')].find(button => button.textContent === '미평가로 되돌리기').click();
  rate(p, 'omission', {reason:'뒤 기사의 이유'});
  // Typing on a sentence hides the ratings for a while. They are still there.
  p.show('all'); p.row(1);
  p.set('reason', '쓰는 중이다.');
  p.click('undo-article');
  assert.match(p.text('review-status'), /기사 평가는 넣지 않았습니다 · ‘근거 선택과 맥락 누락’\./);
  assert.equal((await p.work()).articleAssessment.ratings.omission.reason, '앞 기사의 이유');
});

test('배부받은 원문으로 되돌리면 A/B 표지도 돌아온다', async t => {
  const p = open(t), blindReview = {pairId:'a'.repeat(32), slot:'B'};
  await load(p, work(article, [table], {blindReview}));
  p.start(changed);
  assert.match(p.text('review-status'), /A\/B 표지를 해제/);
  p.set('article-date', '2026-12-11');
  p.click('undo-article');
  const saved = await p.work();
  assert.deepEqual(saved.blindReview, blindReview);
  assert.ok(!Object.hasOwn(saved, 'articleDate'));
});

test('현장 측정에서는 기사를 바꿀 때 전과 같이 묻고 되돌리기 단추가 없다', async t => {
  const p = await reviewed(t, '?field=1', article, verdicts.with(5, 'held'));
  p.start(changed);
  assert.deepEqual(p.asked, ['검토한 구간 또는 주변 문맥이 달라져 이전 입력 3개를 새 기사에 옮길 수 없습니다. 계속할까요? 취소하면 기존 기사를 유지하므로 작업 파일을 먼저 저장할 수 있습니다.']);
  assert.equal(p.text('review-status'), '이전 입력 3개를 확인 전 초안으로 옮겼습니다. 문맥이 달라 옮기지 않은 입력은 3개입니다.');
  assert.ok(p.el('undo-article').hidden);
  p.show('all');
  assert.deepEqual(forms(p).map(([status]) => status), ['fact', 'fact', '', '', '', 'held']);
  p.row(1);
  assert.match(p.text('prior-note'), /이 구간과 주변 문맥은 같으며/);
});
