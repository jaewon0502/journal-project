// The mark on verdicts and ratings that were recorded with another list of sources.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work, study} = require('./factcheck_page.cjs');

const article = '참여자는 50명이다.\n예산은 3억 원이다.\n새 산책로는 아름답다.';
const source = (id, excerpt, more = {}) => ({id, title:'가상 ' + id, url:'https://club.example/' + id, version:'확정본', locator:'1쪽', excerpt, ...more});
const roll = source('roll', '참여자 50명.'), budget = source('budget', '예산 3억 원.'), plan = source('plan', '다음 회의는 6월에 열린다.');
const note = '자료가 추가되거나 바뀌었습니다. 이 판단에 영향을 주는지 다시 보세요.';
const label = '자료 변경 뒤 다시 보기';

// Two sentences are confirmed with their own source and the third is an opinion.
async function reviewed(t, extra, suffix) {
  const p = open(t, suffix);
  await load(p, work(article, [roll, budget], extra));
  p.show('all');
  p.row(1); p.judge({status:'fact', sources:['roll']});
  p.row(2); p.judge({status:'fact', sources:['budget']});
  p.row(3); p.judge({status:'opinion'});
  p.show('all');
  assert.equal(p.text('result-tag'), '문장 검토 완료');
  return p;
}
const seen = p => !p.el('marked-part').hidden;

test('자료를 더하면 판단은 남고, 목록·제목·결과·TXT에 다시 볼 판단이라고 적는다', async t => {
  const p = await reviewed(t);
  const before = (await p.work()).receipts;
  p.row(2);
  assert.equal(seen(p), false);
  const choices = p.choices();
  p.addSource(plan);
  assert.match(p.text('source-status'), /원자료를 저장했습니다.*다시 볼 판단은 3개/);
  assert.deepEqual(p.listed(), ['1 · 사실 확인 · ' + label, '2 · 사실 확인 · ' + label, '3 · 의견·가치판단 · ' + label]);
  assert.equal(p.text('row-heading'), '문장 2 · 사실 확인 · ' + label);
  assert.equal(p.text('prior-note'), note);
  assert.match(p.text('counts'), /추가 확인 0개 · 다시 볼 판단 3개/);
  assert.equal(p.text('result-tag'), '문장 검토 완료 · 다시 볼 판단 3개');
  assert.match(p.text('result-scope'), /다시 보지 않은 판단이 3개/);
  assert.match(p.text('result-counts'), /다시 볼 판단 3개/);
  const part = p.record(1), described = p.el(part.getAttribute('aria-describedby'));
  assert.equal(described.textContent, note);
  assert.ok(part.contains(described));
  assert.match(part.textContent, /1 · 사실 확인 · 자료 변경 뒤 다시 보기/);
  for (const button of ['export-report', 'export-share-report']) {
    const text = await p.file(button);
    assert.match(text, /다시 볼 판단 3개/, button);
    assert.match(text, /1\. 사실 확인 · 자료 변경 뒤 다시 보기/, button);
    assert.equal(text.split(note).length, 4, button);
  }
  // The mark is advice. Verdicts, options and saved receipts stay as they were.
  assert.deepEqual((await p.work()).receipts, before);
  assert.deepEqual(p.choices(), choices);
  assert.equal(p.el('verdict').value, 'fact');
  assert.equal(p.el('acknowledged').checked, false);
});

test('다시 볼 문장만 골라 보고, ‘다시 봤음’을 누르면 표시만 지우고 다음 문장으로 간다', async t => {
  const p = await reviewed(t);
  p.addSource(plan);
  const before = (await p.work()).receipts;
  p.show('open');
  assert.equal(p.list().length, 0);
  p.show('marked');
  assert.equal(p.list().length, 3);
  p.list()[1].click();
  assert.equal(p.el('row-filter').value, 'marked');
  assert.match(p.text('row-heading'), /^문장 2 /);
  p.el('sign-again').focus();
  p.click('sign-again');
  assert.equal(p.el('row-filter').value, 'marked');
  assert.match(p.text('row-heading'), /^문장 3 /);
  assert.equal(p.doc.activeElement, p.el('row-heading'));
  assert.match(p.text('review-status'), /2번 문장을 다시 본 것으로 기록했습니다.*2개 남았습니다/);
  p.click('sign-again');
  assert.match(p.text('row-heading'), /^문장 1 /);
  p.click('sign-again');
  // Nothing is left to look at again, so the full list opens on the same sentence.
  assert.equal(p.el('row-filter').value, 'all');
  assert.equal(p.text('row-heading'), '문장 1 · 사실 확인');
  assert.equal(p.doc.activeElement, p.el('row-heading'));
  assert.match(p.text('review-status'), /1번 문장을 다시 본 것으로 기록했습니다.*다시 볼 판단이 더 없습니다/);
  assert.equal(seen(p), false);
  assert.equal(p.text('result-tag'), '문장 검토 완료');

  const saved = await p.work(), {sameRecord} = p.w.JournalWorkspaceSnapshot;
  assert.equal(saved.receipts.length, 3);
  for (const old of before) {
    const signed = saved.receipts.find(receipt => receipt.rowId === old.rowId);
    assert.ok(sameRecord(old, signed));
    assert.notEqual(old.binding, signed.binding);
  }
  const again = open(t);
  await load(again, saved);
  assert.equal(again.text('result-tag'), '문장 검토 완료');
  again.addSource(source('later', '창구는 두 곳이다.'));
  assert.equal(again.text('result-tag'), '문장 검토 완료 · 다시 볼 판단 3개');
});

test('모든 문장 목록에서 ‘다시 봤음’을 누르면 그 문장에 머문다', async t => {
  const p = await reviewed(t);
  p.addSource(plan);
  p.show('open');
  p.row(2);
  assert.equal(p.el('row-filter').value, 'all');
  p.click('sign-again');
  assert.equal(p.text('row-heading'), '문장 2 · 사실 확인');
  assert.equal(p.doc.activeElement, p.el('row-heading'));
  assert.deepEqual(p.listed().map(text => text.includes(label)), [true, false, true]);
});

test('단추 옆에 인용하지 않은 자료를 적고, 판단 뒤에 더한 자료는 따로 적는다', async t => {
  const p = await reviewed(t);
  p.addSource(plan);
  p.row(1);
  const part = p.text('marked-part');
  assert.match(part, /판단한 뒤에 추가한 자료.*가상 plan.*인용하지 않은 다른 자료.*가상 budget/s);
  assert.doesNotMatch(part, /가상 roll/);
  assert.ok(part.includes(plan.excerpt));
  const described = p.el('sign-again').getAttribute('aria-describedby').split(' ').map(id => p.text(id));
  assert.ok(described.includes(note));
  // The record does not tell which of the uncited sources was edited.
  const q = await reviewed(t);
  q.editSource(2, {excerpt:'예산 3억 원. 의결일 5월 2일.'});
  q.row(1);
  assert.match(q.text('marked-part'), /인용하지 않은 자료.*어느 자료가 달라졌는지.*가상 budget/s);
  assert.doesNotMatch(q.text('marked-part'), /판단한 뒤에 추가한 자료/);
});

test('원자료 목록이 판단할 때와 같아지면 표시도 저절로 사라진다', async t => {
  const p = await reviewed(t);
  p.editSource(2, {locator:'2쪽'});
  const marks = () => p.listed().map(text => text.includes(label));
  assert.deepEqual(marks(), [true, false, true]);
  assert.match(p.text('source-status'), /판단 1개를 다시 확인할 초안.*다시 볼 판단은 2개/);
  p.editSource(2, {locator:'1쪽'});
  assert.deepEqual(marks(), [false, false, false]);
  assert.doesNotMatch(p.text('source-status'), /다시 볼 판단/);
  // The page has no control that removes a source. Only a file can hold a shorter list.
  const saved = await p.work(), q = open(t);
  await load(q, {...saved, rowDrafts:[], sources:[roll]});
  assert.match(q.text('result-counts'), /다시 볼 판단 2개/);
  q.row(1);
  assert.match(q.text('marked-part'), /빠진 자료/);
  await load(q, {...saved, rowDrafts:[], sources:[roll, budget]});
  assert.doesNotMatch(q.text('result-counts'), /다시 볼 판단/);
});

test('표시된 문장을 고치는 동안에는 목록에서 사라지지 않고, 되돌리면 표시가 돌아온다', async t => {
  const p = await reviewed(t);
  p.addSource(plan);
  p.show('marked');
  p.row(2);
  p.el('reason').focus();
  p.set('reason', '새 자료를 보고 다시 적는 중이다.');
  assert.match(p.text('row-heading'), /^문장 2 · 판단 작성 중$/);
  assert.equal(p.list().length, 3);
  assert.equal(p.doc.activeElement, p.el('reason'));
  assert.equal(seen(p), false);
  p.set('reason', '자료와 대조했다.');
  assert.equal(p.text('row-heading'), '문장 2 · 사실 확인 · ' + label);
  assert.equal(seen(p), true);
  // A new verdict is recorded with the present list, and the next marked sentence opens.
  p.set('reason', '새 자료까지 대조했다.');
  p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.equal(p.el('row-filter').value, 'marked');
  assert.match(p.text('row-heading'), /^문장 3 /);
  assert.deepEqual(p.listed(), ['1 · 사실 확인 · ' + label, '3 · 의견·가치판단 · ' + label]);
});

test('고른 목록은 작업 파일에 남고, 다시 볼 문장이 없는 파일은 남은 문장을 연다', async t => {
  const p = await reviewed(t);
  p.addSource(plan);
  p.show('marked');
  p.row(3);
  const saved = await p.work(), q = open(t);
  assert.equal(saved.rowFilter, 'marked');
  await load(q, saved);
  assert.equal(q.el('row-filter').value, 'marked');
  assert.match(q.text('row-heading'), /^문장 3 /);
  await load(q, {...saved, sources:[roll, budget]});
  assert.equal(q.el('row-filter').value, 'open');
});

const said = '회장은 “참여자는 50명이었다.”라고 말했다.';
const speech = source('speech', '회장: 참여자는 50명이었다.'), copy = source('copy', '참여자 50명.');

test('더한 자료로 두 자료가 같은 문서임이 드러나면, 고친 자료라고 하지 않고 그 까닭을 적는다', async t => {
  const p = open(t);
  await load(p, work(said, [speech, copy]));
  p.judge({status:'attribution', sources:['speech'], content:'supported', contentSources:['copy'], 'content-reason':'명부와 같다.', 'content-checked':true});
  assert.equal(p.text('result-tag'), '문장 검토 완료');
  p.addSource({...source('link', '붙임 자료'), url:copy.url, originUrl:speech.url});
  assert.match(p.text('source-status'), /같은 문서로 드러난 판단 1개/);
  assert.doesNotMatch(p.text('source-status'), /인용한 판단|다시 볼 판단/);
  assert.match(p.text('prior-note'), /같은 문서임이 드러나/);
  assert.doesNotMatch(p.text('prior-note'), /인용한 원자료를 수정/);
  assert.equal(p.el('content-status').value, 'supported');
  assert.equal(p.el('content-checked').checked, false);
  assert.equal(p.text('result-tag'), '추가 확인 필요');
  const q = open(t);
  await load(q, await p.work());
  assert.match(q.text('prior-note'), /같은 문서임이 드러나/);
});

// Ratings of the whole article.
const citation = (row, cited) => ({level:1, rowId:row.id, quote:row.text, sourceId:cited.id, sourceQuote:cited.excerpt, reason:'규모를 견주었다.', impact:'규모를 다르게 읽는다.'});
async function ratedPage(t) {
  const p = open(t);
  await load(p, work(article, [roll, budget, plan]));
  p.show('all');
  p.row(1); p.judge({status:'fact', sources:['roll']});
  p.row(2); p.judge({status:'fact', sources:['budget']});
  const saved = await p.work(), report = p.w.JournalFactcheck.report(article, saved.sources, saved.receipts), [one, two] = report.rows;
  saved.articleAssessment = p.w.JournalArticleRubric.save(report, saved.sources, {coreRowIds:[one.id],
    ratings:{wording:citation(one, roll), omission:citation(two, plan), standards:{level:'na', reason:'견줄 주장이 없다.'}}});
  await load(p, saved);
  assert.match(p.text('article-rubric'), /근거로 채점 2\/4/);
  p.show('all');
  return p;
}
const axis = (p, id) => p.doc.querySelector('[data-section="dim-' + id + '"]');
const ratings = async p => (await p.work()).articleAssessment;

test('자료를 더해도 기사 평가가 남고, 평가마다 다시 볼 표시와 까닭을 화면과 TXT에 적는다', async t => {
  const p = await ratedPage(t);
  p.addSource(source('later', '창구는 두 곳이다.'));
  assert.match(p.text('article-rubric'), /근거로 채점 2\/4.*다시 볼 평가 3/);
  assert.match(axis(p, 'wording').querySelector('.rub-badge').textContent, /1단계.*자료 변경 뒤 다시 보기/);
  assert.match(axis(p, 'wording').textContent, /이 평가에 영향을 주는지.*1번 문장의 판단도/s);
  assert.match(p.text('source-status'), /다시 볼 기사 평가는 3개/);
  for (const button of ['export-report', 'export-share-report']) {
    const text = await p.file(button);
    assert.match(text, /표현과 발언 귀속 · 1단계[^\n]*자료 변경 뒤 다시 보기/, button);
    assert.match(text, /당사자에게 적용한 검증 기준 · 해당 없음[^\n]*자료 변경 뒤 다시 보기/, button);
    assert.match(text, /평가에 인용한 1번 문장의 판단도/, button);
  }
  const marked = await ratings(p);
  assert.deepEqual(marked.sourcesChanged, ['wording', 'omission', 'standards']);

  // Signing a verdict again keeps the ratings and their marks.
  p.row(1);
  p.click('sign-again');
  assert.deepEqual((await ratings(p)).sourcesChanged, marked.sourcesChanged);
  assert.match(p.text('article-rubric'), /근거로 채점 2\/4/);
  assert.doesNotMatch(axis(p, 'wording').textContent, /1번 문장의 판단도/);

  // Choosing a core sentence is no new look at the ratings.
  p.doc.querySelectorAll('input[data-core-row]')[1].click();
  assert.deepEqual((await ratings(p)).sourcesChanged, marked.sourcesChanged);
  // Opening a rating and leaving it brings the mark back. Recording it again clears the mark.
  const press = (id, text) => [...axis(p, id).querySelectorAll('button')].find(button => button.textContent === text).click();
  press('wording', '이 판단 수정');
  press('wording', '작성 취소');
  assert.deepEqual((await ratings(p)).sourcesChanged, marked.sourcesChanged);
  press('wording', '이 판단 수정');
  axis(p, 'wording').querySelector('form').requestSubmit();
  assert.deepEqual((await ratings(p)).sourcesChanged, ['omission', 'standards']);
  assert.doesNotMatch(axis(p, 'wording').querySelector('.rub-badge').textContent, /다시 보기/);
  press('omission', '미평가로 되돌리기');
  assert.deepEqual((await ratings(p)).sourcesChanged, ['standards']);
  // The marks are in the file.
  const q = open(t);
  await load(q, await p.work());
  assert.match(q.text('article-rubric'), /다시 볼 평가 1/);
});

test('인용한 자료가 바뀐 기사 평가만 빠지고, 어느 항목인지 알린다', async t => {
  const p = await ratedPage(t);
  p.editSource(3, {excerpt:'다음 회의는 7월에 열린다.'});
  assert.match(p.text('source-status'), /‘근거 선택과 맥락 누락’/);
  assert.doesNotMatch(p.text('source-status'), /‘표현과 발언 귀속’/);
  assert.deepEqual(Object.keys((await ratings(p)).ratings), ['wording', 'standards']);
  assert.match(axis(p, 'omission').querySelector('.rub-badge').textContent, /미평가/);
});

test('현재 문장에 자료를 이어 붙여도, 판단이 없던 문장이면 기사 평가가 남고 있던 문장이면 빠진다', async t => {
  const p = await ratedPage(t), later = source('later', '산책로 완공 사진.');
  p.row(3);
  p.click('go-add-source');
  p.addSource(later, 'source-save-link');
  assert.match(p.text('row-heading'), /^문장 3 · 판단 작성 중/);
  assert.equal(p.doc.activeElement, p.el('verdict'));
  assert.match(p.text('article-rubric'), /근거로 채점 2\/4/);
  const q = await ratedPage(t);
  q.row(1);
  q.click('go-add-source');
  q.addSource(later, 'source-save-link');
  assert.match(q.text('row-heading'), /^문장 1 · 판단 작성 중/);
  assert.match(q.text('article-rubric'), /집계에서 제외.*근거로 채점 0\/4/s);
});

test('작성 중인 기사 평가도 자료를 더할 때 남는다', async t => {
  const p = await ratedPage(t), form = () => axis(p, 'framing').querySelector('form');
  const level = form().querySelector('select');
  level.value = '1'; level.dispatchEvent(new p.w.Event('change'));
  const reason = [...form().querySelectorAll('label')].find(field => field.firstChild.textContent === '판단 이유').lastChild;
  reason.value = '제목이 넓다.'; reason.dispatchEvent(new p.w.Event('input'));
  p.addSource(source('later', '창구는 두 곳이다.'));
  assert.match(axis(p, 'framing').querySelector('.rub-badge').textContent, /작성 중/);
  assert.equal((await p.work()).articleAssessmentDraft.entries.framing.reason, '제목이 넓다.');
});

test('자료를 저장하면 앞서 적은 ‘다시 볼 판단이 더 없습니다’를 지운다', async t => {
  const p = await reviewed(t);
  p.addSource(plan);
  for (const n of [1, 2, 3]) { p.row(n); p.click('sign-again'); }
  assert.match(p.text('review-status'), /더 없습니다/);
  p.addSource(source('later', '창구는 두 곳이다.'));
  assert.match(p.text('counts'), /다시 볼 판단 3개/);
  assert.equal(p.text('review-status'), '');
});

test('‘다시 봤음’에 초점이 있을 때도 화면 위에 남은 문장이 가리지 않는다', t => {
  const p = open(t);
  const rules = [...p.doc.styleSheets].flatMap(sheet => [...sheet.cssRules]).flatMap(rule => [...(rule.cssRules || [rule])]);
  const [padded] = rules.filter(rule => /scroll-padding-top/.test(rule.cssText));
  assert.match(padded.cssText, /#marked-part:focus-within/);
  assert.equal(p.el('decision-form').contains(p.el('marked-part')), false);
});

test('기록한 판단을 고치던 중에 자료나 기사를 고쳐도 기록했던 판단과 이유가 남는다', async t => {
  const kept = /고치기 전에 기록한 판단은 ‘사실 확인’, 이유는 ‘자료와 대조했다.’입니다/;
  const p = await reviewed(t);
  p.row(1);
  p.set('reason', '아직 쓰는 중이다.');
  p.editSource(1, {locator:'2쪽'});
  p.show('all'); p.row(1);
  assert.equal(p.el('reason').value, '아직 쓰는 중이다.');
  assert.match(p.text('prior-note'), kept);
  // It stays while the editor writes on, and in the file, until a verdict is recorded.
  p.set('reason', '계속 쓰는 중이다.');
  const q = open(t);
  await load(q, await p.work());
  q.show('all'); q.row(1);
  assert.match(q.text('prior-note'), kept);
  q.start(article.replace('새 산책로는', '그 산책로는'));
  q.show('all'); q.row(1);
  assert.match(q.text('prior-note'), kept);
  q.judge({status:'fact', reason:'명부를 다시 보았다.'});
  const rest = await q.work();
  assert.ok(!JSON.stringify(rest).includes('아직 쓰는') && !rest.rowDrafts.some(({rowId}) => rowId === 'unit-0'));

  // An edit of the article alone takes the record back as well.
  const r = await reviewed(t);
  r.row(1);
  r.set('reason', '명부를 다시 찾는다.');
  r.start(article.replace('새 산책로는', '그 산책로는'));
  r.show('all'); r.row(1);
  assert.equal(r.el('reason').value, '명부를 다시 찾는다.');
  assert.match(r.text('prior-note'), kept);
  // Without another text there is nothing to keep apart.
  const s = await reviewed(t);
  s.start(article.replace('새 산책로는', '그 산책로는'));
  s.show('all'); s.row(1);
  assert.equal(s.el('reason').value, '자료와 대조했다.');
  assert.doesNotMatch(s.text('prior-note'), /고치기 전에/);
});

test('시간을 재는 측정 화면에서는 전처럼 자료를 더하면 모든 판단을 다시 기록한다', async t => {
  const field = await reviewed(t, {}, '?field=1'), before = (await field.work()).receipts;
  field.addSource(plan);
  field.show('open');
  assert.deepEqual(field.listed(), ['1 · 미검토', '2 · 미검토', '3 · 미검토']);
  field.row(1);
  assert.equal(field.text('row-heading'), '문장 1 · 미검토');
  assert.match(field.text('prior-note'), /^이전 판단을 초안으로 불러왔습니다\. .*자료 목록이 달라졌습니다.*다시 기록하세요\.$/);
  assert.deepEqual([field.el('verdict').value, field.el('reason').value, field.chosen('row-sources'), field.el('acknowledged').checked],
    ['fact', '자료와 대조했다.', ['roll'], false]);
  assert.equal(seen(field), false);
  assert.deepEqual([...field.el('row-filter').options].map(option => option.value), ['open', 'all']);
  assert.equal(field.text('result-tag'), '추가 확인 필요');
  assert.match(field.text('counts'), /추가 확인 3개$/);
  assert.doesNotMatch(field.text('source-status') + field.text('counts') + field.text('result-counts'), /다시 볼 판단/);
  assert.doesNotMatch(await field.file('export-report'), /다시 보/);
  assert.deepEqual((await field.work()).receipts, before);
  field.click('acknowledged');
  field.el('decision-form').requestSubmit();
  assert.match(field.text('counts'), /추가 확인 2개$/);
  // The file of a work in which a source came later is opened in the same way.
  const p = await reviewed(t);
  p.addSource(plan);
  const again = open(t, '?field=1');
  await load(again, await p.work());
  assert.match(again.text('counts'), /추가 확인 3개$/);
  const frame = study(t, article, [roll, budget]);
  assert.deepEqual([...frame.el('row-filter').options].map(option => option.value), ['open', 'all']);
});

test('독립 평가용 파일에는 표시가 따라가지 않는다', async t => {
  const p = await reviewed(t);
  p.addSource(plan);
  const copy = JSON.parse(await p.file('save-review-input')), q = open(t);
  await load(q, copy);
  assert.equal(q.list().length, 3);
  assert.doesNotMatch(q.text('workspace').replace(q.text('row-filter'), ''), /자료 변경 뒤 다시 보기|다시 볼 판단/);
});
