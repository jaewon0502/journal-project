// Facts that somebody tells, sentences without a claim, and files from before the sentences were cut anew.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work, study} = require('./factcheck_page.cjs');
const engine = require('../docs/reader/factcheck-engine.js');
const workspace = require('../docs/reader/workspace-snapshot.js');

const told = '대변인은 신청자가 지난달 420명이었다고 말했다.';
const both = '시장은 “지난달 신청자는 420명이었고 의회는 무책임하다”고 말했다.';
const plain = '참여자는 50명이다.', credit = '사진=가상 도서관 제공';
const source = (id, excerpt, more = {}) => ({id, title:'가상 ' + id, url:'https://club.example/' + id, version:'확정본', locator:'1쪽', excerpt, ...more});
const minutes = source('minutes', '대변인: 신청자는 지난달 420명이었습니다. 시장: 지난달 신청자는 420명이었고 의회는 무책임합니다.');
const table = source('table', '지난달 신청자 420명'), later = source('later', '이달 신청자 380명');
const news = source('news', '대변인은 신청자가 지난달 420명이었다고 밝혔다.'), office = source('office', '구청장 결재 문서. 지난달 신청자 420명');
const all = [minutes, table, later, news, office];
const hint = '이 문장은 다른 사람의 말을 전합니다. 이 판단은 말한 내용이 맞는지까지 별도 자료로 확인했을 때 고르세요. 그렇게 말했다는 것만 확인했으면 위에서 ‘발언자·인용 내용 확인’을 고르세요.';
const other = '‘말한 내용을 확인한 자료’에서 자료를 하나 이상 고르세요. 원발언 자료는 쓸 수 없습니다.';

const seen = (p, id) => { for (let part = p.el(id); part; part = part.parentElement) if (part.hidden) return false; return true; };
async function page(t, article, extra, suffix) {
  const p = open(t, suffix);
  await load(p, work(article, all, extra));
  return p;
}
const data = async p => (await p.work()).rowDrafts[0].data;

test('전한 말을 사실로 고르면 안내와 별도 자료, 확인란이 나오고 직접 체크해야 기록된다', async t => {
  const p = await page(t, told);
  assert.deepEqual([seen(p, 'reported-part'), seen(p, 'content-sources'), seen(p, 'reported-hint')], [false, false, false]);
  p.set('verdict', 'fact');
  assert.deepEqual([seen(p, 'reported-part'), seen(p, 'content-sources'), seen(p, 'reported-hint'), seen(p, 'attribution-part')], [true, true, true, false]);
  assert.equal(p.text('reported-hint'), hint);
  // The part has one name for what was said, and it tells which source does not count.
  assert.match(p.el('content-sources').previousElementSibling.textContent, /말한 내용을 직접 확인한 별도 자료.*옮긴 기사는 근거가 되지 않습니다/);
  assert.equal(p.el('content-sources').getAttribute('aria-label'), p.el('reported-part').querySelector('legend').textContent);
  assert.ok(p.el('verdict').getAttribute('aria-describedby').split(' ').includes('reported-hint'));
  assert.equal(p.el('reported-checked').checked, false);
  assert.deepEqual(p.chosen('content-sources'), []);
  p.tick('row-sources', 'minutes');
  p.set('reason', '접수대장과 대조했다.');
  p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.equal(p.el('reported-checked').validity.valueMissing, true);
  p.click('reported-checked'); p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.equal(p.text('decision-status'), other);
  p.boxes('content-sources')[1].focus();
  p.tick('content-sources', 'table');
  assert.equal(p.doc.activeElement, p.boxes('content-sources')[1]);
  p.click('reported-checked'); p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  const [receipt] = (await p.work()).receipts;
  assert.deepEqual([receipt.status, receipt.sourceIds, receipt.contentSourceIds, receipt.reportedFactChecked, receipt.contentRecordChecked],
    ['fact', ['minutes'], ['table'], true, undefined]);
  // The transcript is not printed as the proof of the fact.
  const summaries = [...p.record(1).querySelectorAll('details > summary')].map(line => line.textContent);
  assert.deepEqual(summaries, ['원발언 · 가상 minutes · 확정본 · 1쪽', '내용 근거 · 가상 table · 확정본 · 1쪽']);
  assert.match(p.record(1).textContent, /발언 내용 · 별도 원자료로 사실 확인/);
  for (const button of ['export-report', 'export-share-report']) {
    const text = await p.file(button);
    assert.match(text, /발언 내용 · 별도 원자료로 사실 확인[^]*원발언 · 가상 minutes[^]*내용 근거 · 가상 table/, button);
    assert.doesNotMatch(text, /^근거 · 가상/m, button);
  }
  // Opened again, nothing is ticked for the editor.
  p.show('all');
  assert.deepEqual([p.el('verdict').value, p.chosen('content-sources'), p.el('reported-checked').checked, p.el('acknowledged').checked],
    ['fact', ['table'], false, false]);
  const q = open(t);
  await load(q, await p.work());
  assert.match(q.text('row-heading') + q.text('result-tag'), /문장 검토 완료/);
});

test('다른 문장을 사실로 고르면 전한 말의 확인란이 없고 내용 자료를 보내지 않는다', async t => {
  const p = await page(t, plain + '\n' + told);
  p.set('verdict', 'fact');
  assert.equal(seen(p, 'reported-part'), false);
  p.tick('row-sources', 'table');
  const draft = await data(p);
  assert.deepEqual([draft.contentSourceIds, 'reportedFactChecked' in draft], [[], false]);
  p.set('reason', '명부와 대조했다.'); p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.equal((await p.work()).receipts[0].status, 'fact');
});

test('판단·자료·구절을 바꾸면 확인란이 지워지고, 이유를 고치면 남는다', async t => {
  const p = await page(t, both);
  const reset = () => { if (!p.el('reported-checked').checked) p.click('reported-checked'); };
  p.set('verdict', 'mixed');
  p.tick('row-sources', 'minutes');
  p.tick('content-sources', 'office');
  assert.equal(seen(p, 'record-checked'), true);
  const both_ = () => [p.el('reported-checked').checked, p.el('record-checked').checked];
  const change = {
    verdict:() => { p.set('verdict', 'held'); p.set('verdict', 'mixed'); },
    source:() => p.tick('row-sources', 'later'),
    content:() => p.tick('content-sources', 'later'),
    fact:() => p.set('fact-span', '지난달 신청자는 420명이었고'),
    opinion:() => p.set('opinion-span', '의회는 무책임하다'),
  };
  for (const [name, act] of Object.entries(change)) {
    reset(); if (!p.el('record-checked').checked) p.click('record-checked');
    assert.deepEqual(both_(), [true, true], name);
    act();
    assert.deepEqual(both_(), [false, false], name);
  }
  reset(); p.click('record-checked');
  p.set('reason', '접수대장과 대조했다.');
  assert.deepEqual(both_(), [true, true]);
  // The acknowledgement comes last.
  p.click('acknowledged'); p.click('reported-checked');
  assert.equal(p.el('acknowledged').checked, false);
  // A new source leaves the draft, without its ticks.
  reset();
  p.addSource(source('extra', '창구는 두 곳이다.'));
  assert.deepEqual(both_(), [false, false]);
  assert.deepEqual(p.chosen('content-sources'), ['later', 'office'].sort((a, b) => all.findIndex(s => s.id === a) - all.findIndex(s => s.id === b)));
});

test('사실과 평가가 섞인 말은 절 전체를 옮기고, 기록이 거절한 까닭을 그대로 보여 준다', async t => {
  const p = await page(t, both);
  assert.ok(p.choices().includes('mixed'));
  p.judge({status:'mixed', sources:['minutes'], contentSources:['table'], 'fact-span':'420명', 'opinion-span':'의회는 무책임하다', 'reported-checked':true});
  assert.match(p.text('decision-status'), /구절을 끝까지 옮겨 적으세요/);
  assert.equal(p.doc.activeElement, p.el('fact-span'));
  p.set('fact-span', '지난달 신청자는 420명이었고');
  p.click('reported-checked'); p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.match(p.text('review-status'), /기록했습니다/);
  // The claim is about the part that was checked, not about the opinion in the same words.
  const part = '사실 구절의 내용 · 별도 원자료로 사실 확인';
  assert.ok(p.record(1).textContent.includes(part));
  for (const button of ['export-report', 'export-share-report']) {
    const text = await p.file(button);
    assert.match(text, /원발언 · 가상 minutes[^]*내용 근거 · 가상 table/);
    assert.ok(text.includes(part) && !text.includes('발언 내용 · 별도'), button);
  }
});

test('말한 사람이 나오는 내용 자료는 기록인지 따로 확인하고, 말을 전한 자료 옆에는 주의를 적는다', async t => {
  const p = await page(t, told);
  p.set('verdict', 'fact');
  assert.equal(seen(p, 'record-checked'), false);
  const box = id => p.boxes('content-sources').find(input => input.value === id);
  const caution = id => box(id).hasAttribute('aria-describedby') ? p.text(box(id).getAttribute('aria-describedby')) : '';
  assert.match(caution('news'), /누군가의 말을 전합니다/);
  assert.match(caution('office'), /말한 사람이나 발표가 나옵니다/);
  assert.equal(caution('table'), '');
  p.tick('row-sources', 'minutes');
  p.tick('content-sources', 'office');
  assert.equal(seen(p, 'record-checked'), true);
  assert.match(p.text('record-check'), /가상 office/);
  assert.equal(p.el('record-checked').checked, false);
  p.set('reason', '결재 문서와 대조했다.');
  p.click('reported-checked'); p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.equal(p.el('record-checked').validity.valueMissing, true);
  p.click('record-checked'); p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.equal((await p.work()).receipts[0].contentRecordChecked, true);
  // Without such a source nothing is asked and nothing is sent.
  p.show('all');
  p.tick('content-sources', 'office');
  assert.equal(seen(p, 'record-checked'), false);
  // The same caution stands beside the content sources of an attribution.
  p.set('verdict', 'attribution'); p.set('content-status', 'supported');
  assert.equal(seen(p, 'content-sources'), true);
  assert.equal(seen(p, 'reported-part'), false);
  assert.match(caution('news'), /누군가의 말을 전합니다/);
});

test('내용 자료는 고르는 칸이 보일 때만 초안에 담기고, 판단을 오가도 고른 자료는 화면에 남는다', async t => {
  const p = await page(t, told);
  p.set('verdict', 'attribution'); p.set('content-status', 'supported');
  p.tick('content-sources', 'table');
  assert.deepEqual((await data(p)).contentSourceIds, ['table']);
  p.set('content-status', 'unverified');
  assert.deepEqual((await data(p)).contentSourceIds, []);
  p.set('content-status', 'contradicted');
  assert.deepEqual((await data(p)).contentSourceIds, ['table']);
  p.set('verdict', 'fact');
  assert.deepEqual([seen(p, 'content-sources'), p.chosen('content-sources')], [true, ['table']]);
  p.set('verdict', 'held');
  assert.deepEqual((await data(p)).contentSourceIds, []);
});

test('작성 중인 판단은 파일에 자료까지 남고, 다시 열면 체크는 비어 있다', async t => {
  const p = await page(t, told);
  p.set('verdict', 'fact');
  p.tick('row-sources', 'minutes'); p.tick('content-sources', 'office');
  p.set('reason', '결재 문서와 대조하는 중이다.');
  p.click('reported-checked'); p.click('record-checked');
  const saved = await p.work();
  assert.deepEqual([saved.rowDrafts[0].data.contentSourceIds, saved.rowDrafts[0].data.reportedFactChecked, saved.rowDrafts[0].data.contentRecordChecked],
    [['office'], undefined, undefined]);
  for (const file of [saved, {...saved, blindReview:{pairId:'a'.repeat(32), slot:'A'}},
    {...saved, rowDrafts:saved.rowDrafts.map(draft => ({...draft, data:{...draft.data, reportedFactChecked:true, contentRecordChecked:true}}))}]) {
    const q = open(t);
    await load(q, file);
    assert.deepEqual([q.el('verdict').value, q.chosen('content-sources'), q.el('reason').value, seen(q, 'record-checked')],
      ['fact', ['office'], '결재 문서와 대조하는 중이다.', true]);
    assert.deepEqual([q.el('reported-checked').checked, q.el('record-checked').checked, q.el('acknowledged').checked], [false, false, false]);
  }
});

test('기사를 고쳐 초안으로 옮긴 판단에는 자료가 남고 체크는 비어 있다', async t => {
  const rest = '\n행사는 공원에서 열렸다.\n날씨는 맑았다.\n다음 회의는 6월에 열린다.', p = await page(t, told + rest);
  p.judge({status:'fact', sources:['minutes'], contentSources:['office'], 'reported-checked':true, 'record-checked':true});
  assert.match(p.text('review-status'), /기록했습니다/);
  p.start(told + rest + '\n창구는 두 곳이다.');
  p.row(1);
  assert.match(p.text('prior-note'), /원문 수정 전의 판단/);
  assert.deepEqual([p.el('verdict').value, p.chosen('row-sources'), p.chosen('content-sources'), seen(p, 'record-checked')],
    ['fact', ['minutes'], ['office'], true]);
  assert.deepEqual([p.el('reported-checked').checked, p.el('record-checked').checked, p.el('acknowledged').checked], [false, false, false]);
});

test('확인할 주장 없음은 맨 끝에 있고, 고른 까닭을 적어 확인해야 기록되며 의견과 따로 센다', async t => {
  const p = await page(t, plain + '\n' + credit);
  const options = [...p.el('verdict').options];
  assert.equal(options.at(-1).value, 'no-claim');
  assert.equal(options.at(-1).textContent, '확인할 주장 없음');
  assert.equal(options.at(-1).disabled, true);
  p.judge({status:'fact', sources:['table'], reason:'명부와 대조했다.'});
  assert.match(p.text('row-heading'), /^문장 2/);
  assert.equal(p.el('verdict').value, '');
  assert.equal(p.choices().at(-1), 'no-claim');
  p.set('verdict', 'no-claim');
  assert.match(p.text('verdict-help'), /서술어를 뺀 제목/);
  assert.match(p.text('ack-text'), /없음을 확인했습니다/);
  assert.equal(p.el('reported-part').hidden, true);
  p.set('reason', '사진 출처 표시다.');
  p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.match(p.text('review-status'), /‘확인할 주장 없음’/);
  assert.match(p.text('result-tag'), /문장 검토 완료/);
  assert.match(p.text('result-counts'), /사실 확인 1개.*확인할 주장 없음 1개/s);
  assert.match(p.text('article-rubric'), /의견·평가 0 · 확인할 주장 없음 1/);
  // The panel, its guide and the text file have the same names for the two rates.
  for (const name of ['근거 지지율', '판정 완료율']) {
    assert.ok(p.text('article-rubric').includes(name + '100%') && p.text('rubric-guide').includes(name), name);
    assert.ok((await p.file('export-report')).includes(name + ' 100% (1/1)'), name);
  }
  assert.match(p.text('article-rubric'), /100%/);
  const text = await p.file('export-report');
  assert.match(text, /2\. 확인할 주장 없음/);
  assert.match(text, /의견·평가 0 · 확인할 주장 없음 1/);
  assert.match(p.text('rubric-guide'), /확인할 주장이 없는 줄[^.]*두 분모에서 제외/);
  const q = open(t);
  await load(q, await p.work());
  assert.match(q.text('result-tag'), /문장 검토 완료/);
});

test('시간을 재는 측정 화면에는 확인할 주장 없음을 넣지 않고, 전한 말에 필요한 확인란은 보인다', async t => {
  const frame = study(t, told + '\n' + credit, [minutes, table]);
  const field = await page(t, told + '\n' + credit, {}, '?field=1');
  for (const p of [frame, field]) {
    assert.equal(p.el('verdict').querySelector('[value=no-claim]'), null);
    p.set('verdict', 'fact');
    assert.equal(seen(p, 'reported-checked'), true);
  }
  frame.judge({status:'fact', sources:['minutes'], contentSources:['table'], 'reported-checked':true});
  assert.equal(frame.replies.at(-1).type, 'journal-study-used');
  assert.equal(frame.replies.at(-1).status, 'fact');
});

test('이제 고를 수 없는 판단이 파일에 있으면 빈칸으로 열고 무엇이었는지 적는다', async t => {
  const data = {status:'opinion', reason:'평가로 보았다.', sourceIds:[], factSpan:'', opinionSpan:''};
  const p = await page(t, plain, {rowDrafts:[{rowId:'unit-0', data}]});
  assert.ok(!p.choices().includes('opinion'));
  assert.equal(p.el('verdict').value, '');
  assert.equal(p.el('reason').value, '평가로 보았다.');
  assert.match(p.text('prior-note'), /‘의견·가치판단’.*고를 수 없/);
  p.set('verdict', 'held');
  assert.doesNotMatch(p.text('prior-note'), /고를 수 없/);

  // The same for a receipt that the present rules refuse.
  const [row] = engine.prepare(plain, all).rows;
  const old = engine.decide({...row, allowedStatuses:['opinion']}, {...data, acknowledged:true}, all);
  const q = await page(t, plain, {receipts:[old]});
  assert.equal(q.el('verdict').value, '');
  assert.equal(q.el('reason').value, '평가로 보았다.');
  assert.match(q.text('prior-note'), /판정 기준이 바뀌어 .*‘의견·가치판단’.*고를 수 없/);
  assert.equal(q.el('acknowledged').checked, false);
});

test('사실일 수 있는 말이 든 의견은 그 말을 알려 주며 의견으로 기록하게 하고, 측정 화면은 예전 그대로 둔다', async t => {
  const article = '요금 인상은 너무 성급했다.', p = await page(t, article);
  assert.match(p.text('row-hints'), /확인할 사실일 수 있는 말: ‘인상’\. 문장 전체가 의견일 때만 ‘의견·가치판단’을 고르세요\./);
  p.judge({status:'opinion', reason:'인상 시기를 평가한 말이다.'});
  assert.equal((await p.work()).receipts[0].status, 'opinion');
  const spoken = '위원장은 “지난달 신청자는 420명이었다”고 비판했다.';
  const verdict = {status:'attribution', sourceIds:['minutes'], reason:'속기록과 대조했다.', acknowledged:true,
    contentStatus:'contradicted', contentSourceIds:['later'], contentReason:'접수대장과 다르다.', contentChecked:true};
  const old = /부인·질문·약속이거나 범위가 모호하면 발언 내용 미확인으로 남겨 주세요/;
  for (const suffix of ['?field=1', '?study=1']) {
    const q = suffix === '?study=1' ? study(t, article, all) : await page(t, article, {}, suffix);
    assert.ok(!q.choices().includes('opinion'), suffix);
    assert.doesNotMatch(q.text('row-hints'), /확인할 사실일 수 있는 말/);
    const measured = q.w.JournalFactcheck, [row] = measured.prepare(spoken, all).rows;
    assert.throws(() => measured.decide(row, verdict, all), old, suffix);
  }
  assert.equal(engine.decide(engine.prepare(spoken, all).rows[0], verdict, all).contentStatus, 'contradicted');
});

test('지금 기준에 맞지 않는 판단이 든 파일을 열면 그 수와, 그대로 기록할 수 없는 까닭을 적는다', async t => {
  const article = '시장은 “창고가 불에 탔는데 정말 무책임하다”고 말했다.\n' + plain, [row] = engine.prepare(article, all).rows;
  const verdict = {status:'attribution', sourceIds:['minutes'], reason:'속기록과 대조했다.', acknowledged:true,
    contentStatus:'opinion', contentReason:'평가다.', contentChecked:true};
  let refused = '';
  try { engine.decide(row, verdict, all); } catch (err) { refused = err.message; }
  assert.match(refused, /사실/);
  // An earlier rule took this verdict. Words without a fact give the same record.
  const old = engine.decide({...row, text:'시장은 “무책임하다”고 말했다.'}, verdict, all);
  const p = await page(t, article, {receipts:[old]});
  assert.match(p.text('file-status'), /판정 기준이 바뀌어 다시 기록할 판단이 1개 있습니다/);
  assert.ok(p.text('prior-note').includes(refused), p.text('prior-note'));
  assert.doesNotMatch((await page(t, plain)).text('file-status'), /판정 기준/);
});

test('보관소에 저장된 사본을 내용 근거로 쓴 예전 기록은 적은 내용과 함께 이전 판단으로 돌아온다', async t => {
  const copy = {...table, url:'https://web.archive.org/web/20250101/' + minutes.url}, list = [minutes, copy];
  const verdict = {status:'attribution', sourceIds:['minutes'], reason:'속기록과 대조했다.', acknowledged:true,
    contentStatus:'supported', contentSourceIds:['table'], contentReason:'접수대장과 같다.', contentChecked:true};
  // The page of a study keeps the rules from before the one on archives.
  const earlier = (await page(t, told, {}, '?field=1')).w.JournalFactcheck;
  const old = JSON.parse(JSON.stringify(earlier.decide(earlier.prepare(told, list).rows[0], verdict, list)));
  assert.throws(() => engine.decide(engine.prepare(told, list).rows[0], verdict, list), /발언과 다른 원자료/);
  const p = open(t);
  await load(p, work(told, list, {receipts:[old]}));
  assert.match(p.text('file-status'), /판정 기준이 바뀌어 다시 기록할 판단이 1개 있습니다/);
  assert.match(p.text('prior-note'), /^판정 기준이 바뀌어 .*발언과 다른 원자료가 필요합니다/);
  assert.deepEqual([p.el('verdict').value, p.el('reason').value, p.el('content-reason').value, p.el('acknowledged').checked],
    ['attribution', verdict.reason, verdict.contentReason, false]);
  assert.deepEqual((await p.work()).receipts, [old]);
});

// A file of an earlier version. Its first verdict rests on an archived copy, which a later rule takes back.
async function refusedFile(t, editing = null) {
  const copy = {...table, url:'https://web.archive.org/web/20250101/' + minutes.url}, list = [minutes, copy], article = told + '\n' + plain;
  const verdict = {status:'attribution', sourceIds:['minutes'], reason:'속기록과 대조했다.', acknowledged:true,
    contentStatus:'supported', contentSourceIds:['table'], contentReason:'접수대장과 같다.', contentChecked:true};
  const {JournalFactcheck:earlier, JournalArticleRubric:rubric} = (await page(t, told, {}, '?field=1')).w;
  const verdicts = [verdict, {status:'held', sourceIds:['minutes'], reason:'자료를 기다린다.', acknowledged:true}];
  const receipts = earlier.prepare(article, list).rows.map((row, i) => JSON.parse(JSON.stringify(earlier.decide(row, verdicts[i], list))));
  const report = earlier.prepare(article, list, receipts), [row] = report.rows;
  assert.equal(report.rows.map(({status}) => status).join(), 'attribution,held');
  const rating = {level:2, rowId:row.id, quote:row.text, sourceId:'minutes', sourceQuote:minutes.excerpt, reason:'기준 기간이 빠졌다.', impact:'많다고 읽는다.'};
  const {reason, ...rest} = verdicts[editing] || {}, unit = report.rows[editing];
  return {article, rating, row, file:JSON.parse(JSON.stringify(work(article, list, {receipts,
    ...(unit && {rowDrafts:[{rowId:unit.id, articleBinding:unit.articleBinding,
      data:{...rest, reason:'고쳐 쓰는 중이다.', acknowledged:false, contentChecked:false, factSpan:'', opinionSpan:''}}]}),
    articleAssessment:rubric.save(report, list, {coreRowIds:[row.id], ratings:{omission:rating, wording:{...rating, level:1}}}),
    articleAssessmentDraft:{binding:rubric.bind(report), activeId:'framing', entries:{framing:{...rubric.copyFields(rating), reason:'쓰다 만 이유'}}}})))};
}
const openRatings = async page => Object.fromEntries(Object.entries((await page.work()).articleAssessmentDraft?.entries || {}).map(([id, entry]) => [id, [entry.level, entry.reason]]));

test('기준이 바뀌어 판단이 돌아온 예전 파일의 기사 평가는 확인 전 초안으로 옮기고, 문장을 다시 기록해도 남긴다', async t => {
  const {article, rating, row, file} = await refusedFile(t);
  // The study page holds them as before.
  const field = open(t, '?field=1');
  await load(field, file);
  assert.deepEqual(Object.keys((await field.work()).articleAssessment.ratings), ['wording', 'omission']);
  const p = open(t);
  await load(p, file);
  assert.match(p.text('file-status'), /다시 기록할 판단이 1개.*기사 평가 ‘표현과 발언 귀속’, ‘[^’]+’, ‘근거 선택과 맥락 누락’도 확인 전 초안으로 옮겼습니다/);
  assert.doesNotMatch(p.text('file-status'), /제외했습니다/);
  const all = {wording:['1', rating.reason], framing:['2', '쓰다 만 이유'], omission:['2', rating.reason]};
  assert.deepEqual(await openRatings(p), all);
  assert.deepEqual((await p.work()).articleAssessment.coreRowIds, [row.id]);
  // The same after another save, a new source and the verdict that is recorded again.
  const q = open(t);
  await load(q, await p.work());
  q.addSource({...later, locator:'2쪽'});
  q.row(1);
  q.set('content-status', 'unverified');
  q.click('acknowledged');
  q.el('decision-form').requestSubmit();
  assert.match(q.text('review-status'), /1번 문장에/);
  assert.deepEqual(await openRatings(q), all);
  const section = q.el('article-rubric').querySelector('[data-section="dim-omission"]');
  assert.match(section.textContent, /작성 중 · 집계 제외/);
  section.querySelector('form').requestSubmit();
  assert.equal((await q.work()).articleAssessment.ratings.omission.reason, rating.reason);
  // Another article is not what they were about.
  q.start(article + '\n신청은 끝났다.');
  assert.match(q.el('article-rubric').querySelector('[data-section="dim-wording"]').textContent, /미평가/);
});

test('저장할 때 어느 문장을 고쳐 쓰는 중이었어도 그 기사 평가는 확인 전 초안으로 옮긴다', async t => {
  for (const editing of [0, 1]) {
    const {rating, row, file} = await refusedFile(t, editing), p = open(t);
    await load(p, file);
    assert.match(p.text('file-status'), /기사 평가 ‘표현과 발언 귀속’, ‘[^’]+’, ‘근거 선택과 맥락 누락’도 확인 전 초안으로 옮겼습니다/);
    assert.doesNotMatch(p.text('file-status'), /제외했습니다/);
    assert.deepEqual(await openRatings(p), {wording:['1', rating.reason], framing:['2', '쓰다 만 이유'], omission:['2', rating.reason]});
    assert.deepEqual((await p.work()).articleAssessment.coreRowIds, [row.id]);
    assert.equal((await p.work()).rowDrafts[0].data.reason, '고쳐 쓰는 중이다.');
  }
});

test('이어 붙일 수 없는 기사 평가는 이름을 적고 원래 파일에 남아 있다고 알린다', async t => {
  const saved = await oldFile(t), p = open(t);
  await load(p, {...saved, receipts:saved.receipts.slice(0, 1)});
  assert.match(p.text('file-status'), /대조되지 않는 기사 평가 또는 초안은 현재 결과에서 제외했습니다\. 뺀 항목은 ‘표현과 발언 귀속’이고, 그 내용은 원래 파일에 남아 있습니다\./);
});

test('기록한 판단을 고쳤다가 되돌리면 작업 파일에서도 기록한 판단이 남는다', async t => {
  const p = await page(t, told);
  p.judge({status:'fact', sources:['minutes'], contentSources:['table'], 'reported-checked':true});
  p.show('all');
  p.set('reason', '다시 적는 중이다.');
  assert.match(p.text('row-heading'), /판단 작성 중/);
  p.set('reason', '자료와 대조했다.');
  // The tick is part of the verdict, so the draft equals the record only with it.
  assert.match(p.text('row-heading'), /판단 작성 중/);
  p.click('reported-checked');
  assert.match(p.text('row-heading'), /사실 확인/);
  const q = open(t);
  await load(q, await p.work());
  assert.equal(q.text('result-tag'), '문장 검토 완료');
  p.addSource(source('extra', '창구는 두 곳이다.'));
  assert.match(p.text('result-tag'), /문장 검토 완료/);
});

// A receipt of the same place in another article stands for one of a sentence that was cut elsewhere.
async function oldFile(t) {
  const p = await page(t, plain + '\n' + credit);
  p.judge({status:'fact', sources:['table'], reason:'명부와 대조했다.'});
  p.judge({status:'opinion', reason:'출처 표시다.'});
  const saved = await p.work(), report = workspace.read(saved).rows;
  const rubric = p.w.JournalArticleRubric, [row] = report;
  saved.articleAssessment = rubric.save({rows:report}, saved.sources, {coreRowIds:[], ratings:{
    wording:{level:0, rowId:row.id, quote:row.text, sourceId:'table', sourceQuote:table.excerpt, reason:'그대로 옮겼다.'}}});
  return saved;
}
test('문장을 다르게 나눈 예전 파일을 열면 맞지 않는 판단·초안·기사 평가의 수를 알린다', async t => {
  const saved = await oldFile(t), article = '참여자는 50명이다. 신청은 끝났다.\n' + credit;
  const draft = {status:'held', reason:'다른 문장에 적은 메모다.', sourceIds:[], factSpan:'', opinionSpan:''};
  const p = open(t);
  await load(p, {...saved, article, articleDraft:article, currentId:null,
    rowDrafts:[{rowId:'unit-0', data:draft}, {rowId:'unit-99', data:draft}]});
  const told = p.text('file-status');
  assert.match(told, /문장을 나누는 방식이 바뀌/);
  assert.match(told, /이전 판단 2개, 작성 중이던 판단 2개, 기사 평가 1개/);
  assert.match(told, /편향 평가도 다시/);
  assert.match(p.text('prior-note'), /^문장을 나누는 방식이 바뀌어 이전 판단을 연결하지 못했습니다/);
  assert.equal(p.el('reason').value, '');
  assert.match(p.text('result-tag'), /추가 확인 필요/);
});

test('기사를 고친 뒤 저장한 파일은 문장을 나누는 방식이 바뀌었다고 하지 않는다', async t => {
  const saved = await oldFile(t), p = open(t);
  await load(p, saved);
  p.start(plain + '\n' + credit + '\n신청은 끝났다.');
  p.row(3);
  p.set('reason', '공지를 찾는 중이다.');
  const file = await p.work();
  // The page keeps the ratings of the earlier article in the file, where they no longer count.
  assert.ok(Object.keys(file.articleAssessment.ratings).length);
  const q = open(t);
  await load(q, file);
  assert.match(q.text('file-status'), /대조되지 않는 기사 평가 또는 초안은 현재 결과에서 제외했습니다/);
  assert.doesNotMatch(q.text('file-status') + q.text('result-summary'), /나누는 방식|연결하지 못/);
  q.row(3);
  assert.equal(q.el('reason').value, '공지를 찾는 중이다.');
  // An older file does not say which sentence a draft belongs to. The old ratings do not say it either.
  const r = open(t);
  await load(r, {...file, rowDrafts:file.rowDrafts.map(({articleBinding, ...bare}) => bare)});
  r.row(3);
  assert.equal(r.el('reason').value, '공지를 찾는 중이다.');
  assert.match(r.text('prior-note'), /예전 파일/);
});

test('초안은 같은 문장에만 붙고, 어느 문장에 쓴 것인지 모르면 확인하라고 적는다', async t => {
  const p = await page(t, plain + '\n' + credit);
  p.set('reason', '명부를 찾는 중이다.');
  const saved = await p.work();
  assert.equal(saved.rowDrafts[0].articleBinding, workspace.read(saved).rows[0].articleBinding);
  const same = open(t);
  await load(same, saved);
  assert.equal(same.el('reason').value, '명부를 찾는 중이다.');
  assert.doesNotMatch(same.text('prior-note'), /예전 파일/);
  assert.doesNotMatch(same.text('file-status'), /나누는 방식/);
  // Another binding: the sentence at this place was another one.
  const moved = open(t);
  await load(moved, {...saved, rowDrafts:[{...saved.rowDrafts[0], articleBinding:'0'.repeat(64)}]});
  assert.equal(moved.el('reason').value, '');
  assert.match(moved.text('file-status'), /작성 중이던 판단 1개/);
  // An old file does not say it.
  const [{articleBinding, ...old}] = saved.rowDrafts, unsure = open(t);
  await load(unsure, {...saved, rowDrafts:[old]});
  assert.equal(unsure.el('reason').value, '명부를 찾는 중이다.');
  assert.match(unsure.text('prior-note'), /예전 파일.*지금 문장에 대해 적은 내용인지/);
  const again = open(t);
  await load(again, await unsure.work());
  assert.match(again.text('prior-note'), /예전 파일/);
  unsure.set('reason', '명부를 찾았다.');
  assert.doesNotMatch(unsure.text('prior-note'), /예전 파일/);
});

test('평가가 든 예전 파일은 평가에 적힌 문장 위치로 초안의 주인을 가린다', async t => {
  const saved = await oldFile(t), draft = {status:'held', reason:'메모다.', sourceIds:[], factSpan:'', opinionSpan:''};
  const p = open(t), file = {...saved, receipts:[], rowDrafts:[{rowId:'unit-0', data:draft}], currentId:null};
  await load(p, file);
  assert.equal(p.el('reason').value, '메모다.');
  assert.doesNotMatch(p.text('prior-note'), /예전 파일/);
  const core = JSON.parse(file.articleAssessment.coreBinding);
  core[1][0][1] = '0'.repeat(64);
  await load(p, {...file, articleAssessment:{...file.articleAssessment, coreBinding:JSON.stringify(core)}});
  assert.equal(p.el('reason').value, '');
  assert.match(p.text('file-status'), /작성 중이던 판단 1개/);
});
