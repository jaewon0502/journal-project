// What stays of a review when the article is changed, and the one step back.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work} = require('./factcheck_page.cjs');
const workspace = require('../docs/reader/workspace-snapshot.js');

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

test('고쳤다가 되돌린 문장에는 고친 문장이라고 적지 않는다', async t => {
  const p = await reviewed(t);
  p.start(changed);
  p.start(article.replace('77억', '78억'));
  p.show('all'); p.row(4);
  assert.deepEqual([p.el('verdict').value, p.el('reason').value], ['', '이유 4']);
  assert.match(p.text('prior-note'), /이 문장은 그대로지만.*고치기 전에 기록한 판단은 ‘원자료와 충돌’/);
  assert.doesNotMatch(p.text('prior-note'), /고치기 전 문장은/);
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
