// Marks for changed sources, verdicts on reported speech and passages without a claim
// in the pages that read work files: comparison, blind review and the article series.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {JSDOM} = require('jsdom');
const engine = require('../docs/reader/factcheck-engine.js');
const rubric = require('../docs/reader/article-rubric.js');
const blind = require('../docs/reader/blind-revision.js');
const agreement = require('../docs/reader/revision-agreement.js');
const series = require('../docs/reader/revision-series.js');
const dir = path.join(__dirname, '../docs/reader');

const table = {id:'table', title:'신청 현황표', url:'https://library.example/table', version:'9월판', locator:'표 2', excerpt:'지난달 신청자 수 420명'};
const minutes = {id:'minutes', title:'정례 브리핑 기록', url:'https://library.example/briefing', version:'확정본', locator:'2쪽', excerpt:'대변인: 지난달 신청자는 420명이었습니다.'};
const ledger = {id:'ledger', title:'접수 대장', url:'https://library.example/ledger', version:'10월판', locator:'5행', excerpt:'9월 접수 420명'};
const catalog = [table, minutes, ledger];
const spoken = '대변인은 지난달 신청자가 420명이었다고 말했다.';
const credit = '사진=해솔도서관 제공';
const view = '준비 과정은 실망스러웠다.';
const original = ['지난달 신청자 수는 420명이다.', spoken, view, credit].join('\n');
const revised = ['지난달 신청자는 모두 420명이다.', spoken, view, credit].join('\n');

const answers = (who, content = 'table') => [
  {status:'fact', sourceIds:['table'], reason:who + ' 현황표의 합계를 봤다.'},
  {status:'fact', sourceIds:['minutes'], contentSourceIds:[content], reportedFactChecked:true, reason:who + ' 기록과 현황표를 함께 봤다.'},
  {status:'opinion', sourceIds:[], reason:who + ' 평가로 봤다.'},
  {status:'no-claim', sourceIds:[], reason:who + ' 사진 출처 표기다.'}
];
const decideAll = (article, sources, decisions) => engine.prepare(article, sources).rows.map((row, i) =>
  engine.decide(row, {acknowledged:true, ...decisions[i]}, sources));
const workspace = (article, sources, receipts) => ({format:'journal-local-factcheck-v1', article, articleDraft:article, sources, receipts,
  rowDrafts:[], demo:false, sourceDraft:{fields:{title:'', url:'', locator:'', excerpt:'', version:''}}});
const file = (name, data) => ({name, text:async () => JSON.stringify(data)});
const settled = () => new Promise(resolve => setImmediate(resolve));

function open(t, name, hash = '') {
  const dom = new JSDOM(fs.readFileSync(path.join(dir, name), 'utf8'), {url:'file:///reader/' + name + hash, runScripts:'outside-only'});
  t.after(() => dom.window.close());
  const w = dom.window;
  w.TextEncoder = TextEncoder;
  Object.defineProperty(w, 'crypto', {value:require('node:crypto').webcrypto});
  for (const script of w.document.querySelectorAll('script[src]')) w.eval(fs.readFileSync(path.join(dir, script.getAttribute('src')), 'utf8'));
  const el = id => w.document.getElementById(id);
  function select(id, ...files) {
    Object.defineProperty(el(id), 'files', {configurable:true, value:files});
    el(id).dispatchEvent(new w.Event('change'));
  }
  let saved;
  w.Blob = Blob;
  w.URL.createObjectURL = value => { saved = value; return 'blob:local-file'; };
  w.URL.revokeObjectURL = () => {};
  w.HTMLAnchorElement.prototype.click = () => {};
  async function download(button) {
    saved = null;
    button.click();
    await t.waitFor(() => assert.ok(saved));
    return JSON.parse(await saved.text());
  }
  return {w, el, select, download, out:() => el('output').textContent};
}
async function compared(t, left, right, reviewers) {
  const p = open(t, 'article-compare.html');
  if (reviewers) p.w.document.querySelector('[value=reviewers]').click();
  p.select('file-left', file('가.json', left));
  p.select('file-right', file('나.json', right));
  await settled();
  if (!reviewers) p.el('ack').click();
  assert.equal(p.el('compare').disabled, false);
  p.el('compare').click();
  assert.equal(p.el('result').hidden, false, p.el('status')?.textContent);
  return p;
}
const details = (p, title) => [...p.el('output').querySelectorAll('details')].find(node => title.test(node.firstElementChild.textContent));

test('복사한 파일에 자료를 더하고 다시 봤음을 눌러도 동일한 판정 기록으로 세고 표시는 남은 쪽에만 붙인다', async t => {
  t.mock.timers.enable({apis:['Date'], now:Date.UTC(2026, 10, 24, 10)});
  const before = [table, minutes];
  const receipts = decideAll(original, before, answers('첫 확인에서'));
  t.mock.timers.tick(60000);
  const signed = engine.report(original, catalog, receipts).rows.map(row => engine.signAgain(row, catalog));
  const p = await compared(t, workspace(original, catalog, receipts), workspace(original, catalog, signed), true);
  assert.match(p.out(), /같은 범위와 판정으로 확인100%2 \/ 2개/);
  const shared = details(p, /동일한 판정 기록 · 2\/2개/);
  assert.match(shared.textContent, /구절·판정·근거·이유가 모두 같은 기록/);
  assert.match(shared.textContent, /이 가운데 2개는 기록한 때가 서로 다릅니다/);
  assert.match(p.out(), /동일 기록을 제외한 사실 판정 일치율 산출 대기 \(0\/0\)/);
  assert.match(p.el('preview-left').textContent, /자료 변경 뒤 다시 보기 · 구간 4개\. 판정과 단계는 그대로 비교합니다/);
  assert.doesNotMatch(p.el('preview-right').textContent, /자료 변경/);
  const marks = details(p, /^자료 변경 뒤 다시 볼 구간/);
  assert.equal(marks.firstElementChild.textContent, '자료 변경 뒤 다시 볼 구간 · 편집자 A 4개');
  assert.deepEqual([...marks.querySelectorAll('li')].map(item => item.textContent), ['구간 1 · 원자료 지지 · 지난달 신청자 수는 420명이다.',
    '구간 2 · 원자료 지지 · ' + spoken, '구간 3 · 의견·평가 · ' + view, '구간 4 · 확인할 주장 없음 · ' + credit]);
  // The editor's own judgment with the same sources is no copy.
  const own = await compared(t, workspace(original, catalog, receipts), workspace(original, catalog, decideAll(original, catalog, answers('따로'))), true);
  assert.match(own.out(), /양쪽에 동일한 판정 기록 · 0\/2개/);
});

test('두 판본 비교는 표시가 붙은 판정을 그대로 세고 양쪽에 자료 변경과 분모에서 뺀 까닭을 보인다', async t => {
  const left = workspace(original, catalog, decideAll(original, [table, minutes], answers('가')));
  const conflict = answers('나');
  conflict[0] = {status:'contradicted', sourceIds:['table'], reason:'표의 단위가 다르다.', correction:'지난달 신청 건수는 모두 420건이다.', correctionChecked:true};
  const right = workspace(revised, catalog, decideAll(revised, [table, minutes], conflict));
  const p = await compared(t, left, right);
  const row = [...p.el('output').querySelectorAll('th')].find(cell => /분모 제외/.test(cell.textContent)).parentElement;
  assert.deepEqual([...row.cells].map(cell => cell.textContent),
    ['의견·평가이거나 확인할 주장이 없어 분모 제외', '2개 (확인할 주장 없음 1개)', '2개 (확인할 주장 없음 1개)']);
  assert.match(p.out(), /판정 완료율100% \(2\/2\)100% \(2\/2\)/);
  assert.equal(details(p, /^자료 변경 뒤 다시 볼 구간/).firstElementChild.textContent, '자료 변경 뒤 다시 볼 구간 · 수정 전 4개 · 수정 후 4개');
  const after = [...p.el('output').querySelectorAll('.item')].find(item => /표의 단위가 다르다/.test(item.textContent) && !item.closest('details'));
  assert.match((after ?? p.el('output')).textContent, /자료 변경 뒤 다시 보기 · 판단을 기록한 뒤 원자료 목록이 달라졌습니다/);
  // A rating kept from an earlier source list says so on its own side.
  const report = engine.report(original, catalog, left.receipts), [row0] = report.rows;
  left.articleAssessment = rubric.save(report, catalog, {coreRowIds:[], sourcesChanged:['wording'], ratings:{wording:{level:1, rowId:row0.id, quote:row0.text,
    sourceId:'table', sourceQuote:table.excerpt, reason:'표현을 봤다.', impact:'규모를 다르게 읽는다.'}}});
  const rated = await compared(t, left, right);
  assert.match(rated.el('preview-left').textContent, /자료 변경 뒤 다시 보기 · 구간 4개 · 편향 기준 1개/);
  const [mine, theirs] = details(rated, /^표현과 발언 귀속/).querySelectorAll('.pair > div');
  assert.match(mine.textContent, /1단계.*자료 변경 뒤 다시 보기 · 이 단계를 저장한 뒤/);
  assert.doesNotMatch(theirs.textContent, /자료 변경/);
  // A file whose sources never changed says nothing about marks.
  const plain = await compared(t, workspace(original, catalog, decideAll(original, catalog, answers('가'))),
    workspace(revised, catalog, decideAll(revised, catalog, answers('나'))));
  assert.doesNotMatch(plain.w.document.body.textContent, /자료 변경 뒤/);
});

test('전언을 사실로 확인한 근거는 발언 기록과 내용 근거로 나눠 부르고 다른 쪽만 견준다', async t => {
  const a = decideAll(original, catalog, answers('가')), b = decideAll(original, catalog, answers('나', 'ledger'));
  b[3] = engine.decide(engine.prepare(original, catalog).rows[3], {status:'opinion', sourceIds:[], acknowledged:true, reason:'평가로 봤다.'}, catalog);
  const p = await compared(t, workspace(original, catalog, a), workspace(original, catalog, b), true);
  const evidence = details(p, /선택한 근거가 다른 구절/);
  assert.equal(evidence.firstElementChild.textContent, '선택한 근거가 다른 구절 · 1개');
  assert.match(evidence.textContent, /선택이 다른 근거 · 내용 근거(?!,)/);
  assert.doesNotMatch(evidence.textContent, /정례 브리핑 기록/);
  // Both sides leave the denominator, for different reasons.
  const disputed = details(p, /판정 또는 확인 범위가 다른 구절/);
  assert.equal(disputed.firstElementChild.textContent, '판정 또는 확인 범위가 다른 구절 · 1개');
  assert.match(disputed.textContent, /편집자 A · 확인할 주장 없음.*편집자 B · 의견·평가/s);
  assert.match(p.out(), /한쪽 이상 의견·평가 또는 확인할 주장 없음으로 분모 제외 2개/);
  // The full record of such a verdict names the two records apart too.
  const marked = await compared(t, workspace(original, catalog, decideAll(original, [table, minutes], answers('가'))),
    workspace(revised, catalog, []));
  const speech = details(marked, /^대변인은 지난달/);
  assert.match(speech.textContent, /원발언.*정례 브리핑 기록.*내용 근거.*신청 현황표/s);
  assert.doesNotMatch(speech.textContent, /원자료 · /);
});

// Each editor judged with a source of their own in the list and took it out again before returning the file.
async function bundle(extra = [ledger]) {
  const items = [];
  for (const who of ['첫 편집자가', '둘째 편집자가']) {
    const {packets, key} = await blind.prepare(workspace(original, [table, minutes], []), workspace(revised, [table, minutes], []));
    for (const role of ['before', 'after']) {
      const work = packets[key.mapping[role].slot];
      const ids = {table:'source-1', minutes:'source-2'};
      const decisions = answers(who).map(d => ({...d, sourceIds:d.sourceIds.map(id => ids[id]),
        ...(d.contentSourceIds ? {contentSourceIds:d.contentSourceIds.map(id => ids[id])} : {})}));
      const list = role === 'before' && who === '첫 편집자가' ? [...work.sources, ...extra] : work.sources;
      work.receipts = decideAll(work.article, list, decisions);
      const report = engine.report(work.article, work.sources, work.receipts);
      const row = report.rows[0];
      work.articleAssessment = rubric.save(report, work.sources, {coreRowIds:[row.id], sourcesChanged:list.length > 2 ? ['wording'] : [], ratings:{wording:{
        level:role === 'before' ? 2 : 0, rowId:row.id, quote:row.text, sourceId:'source-1', sourceQuote:table.excerpt,
        reason:who + ' 표현을 봤다.', impact:'규모를 다르게 이해한다.'}}});
      items.push({name:who + role + '.json', data:work});
    }
    items.push({name:who + 'key.json', data:key});
  }
  return items;
}
const joint = async items => {
  const reviews = await blind.resolveBundle(items);
  return {result:agreement.compare(...reviews), key:reviews[0].key};
};

test('독립 평가 묶음은 표시가 붙은 판정을 두 사람의 판정으로 세고 어느 편집자의 어느 판본인지 알린다', async t => {
  const items = await bundle();
  const p = open(t, 'article-compare.html', '#blind-revision');
  p.select('blind-bundle-files', ...items.map(item => file(item.name, item.data)));
  await t.waitFor(() => assert.equal(p.el('result').hidden, false, p.el('blind-bundle-status').textContent));
  const facts = p.el('joint-facts');
  assert.match(facts.querySelector('[data-fact-row=support]').textContent, /100% \(2\/2\)100% \(2\/2\)/);
  assert.deepEqual([...facts.querySelector('[data-fact-row=excluded]').cells].map(cell => cell.textContent),
    ['두 사람 모두 의견이거나 확인할 주장 없음', '2개', '2개']);
  const marks = [...facts.querySelectorAll('summary')].find(node => /^자료 변경 뒤 다시 볼/.test(node.textContent));
  const owner = items.findIndex(item => item.name === '첫 편집자가key.json');
  const [first] = await blind.resolveBundle(items);
  const name = first.key.pairId === items[owner].data.pairId ? '첫' : '둘째'; // The pages order editors by assignment.
  assert.equal(marks.textContent, '자료 변경 뒤 다시 볼 구간 · ' + name + ' 편집자 원본 4개');
  // A passage without a claim can be opened as the revised counterpart of a fact, and is named so.
  const target = p.el('output').querySelector('[data-retention-target]');
  target.value = '4';
  target.dispatchEvent(new p.w.Event('input'));
  const counterpart = p.el('output').querySelector('[data-retention-preview]');
  assert.match(counterpart.textContent, /두 편집자의 판정 두 사람 모두 의견이거나 확인할 주장 없음.*첫 편집자 · 확인할 주장 없음/s);
  target.value = '';
  target.dispatchEvent(new p.w.Event('input'));
  // The saved summary carries the count, and the private file opens again with it.
  const save = [...p.el('output').querySelectorAll('button')].find(button => /기사별 평가 요약 저장/.test(button.textContent));
  const record = await p.download(save);
  assert.deepEqual(record.sourcesChanged, {before:4, after:0});
  const archive = await p.download(p.el('output').querySelector('[data-retention-save]'));
  const again = open(t, 'article-compare.html', '#review=' + series.reviewId(record) + '&focus=bias-wording');
  again.select('blind-bundle-files', file('대조.json', archive));
  await t.waitFor(() => assert.equal(again.el('result').hidden, false, again.el('blind-bundle-status').textContent + again.el('review-target-status').textContent));
  assert.match(again.out(), /자료 변경 뒤 다시 보기 · 이 단계를 저장한 뒤 원자료 목록이 달라졌습니다/);
  // The series page checks the same private file against the summary.
  const group = open(t, 'revision-series.html');
  group.select('series-files', file('도서관.json', record));
  await settled();
  group.select('series-bias-archives', file('대조.json', archive));
  const notice = group.el('series-bias-audit').querySelector('[role=status]');
  await t.waitFor(() => assert.match(notice.textContent, /진행자 기록 1건을 검증했습니다/));
});

test('여러 기사 집계는 표시 수를 기사별로 보이고 표시가 없던 요약의 글자는 그대로 둔다', async t => {
  const marked = await joint(await bundle()), record = series.makeRecord(marked.result, marked.key);
  const plain = await joint(await bundle([])), clean = series.makeRecord(plain.result, plain.key);
  assert.equal(Object.hasOwn(clean, 'sourcesChanged'), false);
  assert.equal(series.reviewId(record), series.reviewId(clean));
  const {sourcesChanged, ...rest} = record;
  assert.deepEqual(rest, clean);
  const p = open(t, 'revision-series.html');
  p.select('series-files', file('도서관.json', record));
  await settled();
  const section = p.el('series-source-marks');
  assert.match(section.textContent, /도서관.*원본 4개/);
  assert.doesNotMatch(section.textContent, /수정본 \d/);
  assert.match(p.el('series-articles').textContent, /자료 변경 뒤 다시 볼 구절 · 원본 4개/);
  assert.match(p.el('series-facts').textContent, /두 사람 모두 의견이거나 확인할 주장 없음2개2개/);
  // A copy saved after the editor looked again replaces the marked one, in either order.
  for (const files of [[record, clean], [clean, record]]) {
    const report = series.summarize(files);
    assert.equal(report.duplicateCount, 1);
    assert.deepEqual(report.articles[0].sourcesChanged, {before:0, after:0});
  }
  p.select('series-files', file('도서관.json', clean));
  await settled();
  assert.equal(p.el('series-source-marks'), null);
  for (const broken of [{before:0, after:0}, {before:5, after:0}, {before:-1, after:2}, {before:1}, null, {before:1, after:0, by:'가'}]) {
    assert.throws(() => series.summarize([{...record, sourcesChanged:broken}]), /자료 변경 뒤 다시 볼 구절 수/);
  }
  assert.throws(() => series.summarize([{...record, version:8}]), /형식과 버전/);
});
