const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const path = require('node:path');
const {JSDOM, VirtualConsole} = require('jsdom');
const blind = require('../docs/reader/blind-revision.js');
const folder = path.join(__dirname, '../docs/reader');

const article = '구청은 상담 창구를 두 곳으로 줄였다.\n이번 결정은 성급했다.';
const answers = {affected:'창구를 찾던 세입자', absent:'상담을 기다리던 세입자 모임', source:'구 임대차 상담 기록'};
const questions = ['이 기사로 누가 영향을 받나요?', '그중 누구의 입장이 기사에 없나요?', '그 입장을 확인할 자료는 무엇인가요?'];
const source = {id:'notice', title:'창구 운영 공고', url:'https://office.example/notice', locator:'1쪽', version:'확정본',
  excerpt:'상담 창구를 세 곳에서 두 곳으로 줄인다.'};

function open(t, suffix = '', configureWindow) {
  const errors = [], blobs = [], filenames = [], log = new VirtualConsole();
  log.on('jsdomError', error => errors.push(error.message));
  const w = new JSDOM(readFileSync(path.join(folder, 'factcheck.html'), 'utf8'), {
    url:'https://journal.example/factcheck.html' + suffix, runScripts:'outside-only', virtualConsole:log
  }).window, doc = w.document;
  configureWindow?.(w);
  w.TextEncoder = TextEncoder;
  w.confirm = () => true;
  w.URL.createObjectURL = blob => { blobs.push(blob); return 'blob:journal'; };
  w.URL.revokeObjectURL = () => {};
  doc.addEventListener('click', event => {
    const link = event.target.closest('a[download]');
    if (link) { event.preventDefault(); filenames.push(link.download); }
  });
  for (const script of doc.querySelectorAll('script[src]')) w.eval(readFileSync(path.join(folder, script.getAttribute('src')), 'utf8'));
  t.after(() => { w.close(); assert.deepEqual(errors, []); });
  const el = id => doc.getElementById(id);
  const click = id => el(id).click();
  const set = (id, value) => {
    el(id).value = value;
    el(id).dispatchEvent(new w.Event('input', {bubbles:true}));
  };
  // The text of the file that a button downloads.
  const file = button => {
    const count = blobs.length;
    click(button);
    assert.equal(blobs.length, count + 1, button);
    return new Promise((resolve, reject) => {
      const reader = new w.FileReader();
      reader.onload = () => resolve(reader.result);
      reader.onerror = reject;
      reader.readAsText(blobs.at(-1));
    });
  };
  return {
    w, doc, el, click, set, file, filename:() => filenames.at(-1),
    start(text = article) { set('article', text); el('article-form').requestSubmit(); },
    answer(values = answers) { for (const [key, value] of Object.entries(values)) set('views-' + key, value); },
    fields:() => Object.fromEntries(Object.keys(answers).map(key => [key, el('views-' + key).value])),
    shown:() => [...el('result-views').children].map(line => line.textContent),
    work:async () => JSON.parse(await file('save-work'))
  };
}
async function load(page, data, accept = true) {
  const {w, el} = page, asked = [];
  w.confirm = text => { asked.push(text); return typeof accept === 'function' ? accept(text) : accept; };
  Object.defineProperty(el('import-file'), 'files', {configurable:true, value:[new w.File([JSON.stringify(data)], 'work.json')]});
  el('file-status').textContent = '';
  el('import-file').dispatchEvent(new w.Event('change'));
  for (let i = 0; i < 300 && !el('file-status').textContent; i++) await new Promise(resolve => setTimeout(resolve, 10));
  assert.match(el('file-status').textContent, /열었습니다/);
  return asked;
}
function savedWork(extra = {}) {
  return {format:'journal-local-factcheck-v1', article, articleDraft:article, demo:false, sources:[source], receipts:[], rowDrafts:[],
    sourceDraft:{id:null, fields:{title:'', url:'', version:'', locator:'', excerpt:''}}, ...extra};
}
const printed = [questions[0] + ' ' + answers.affected, questions[1] + ' ' + answers.absent, questions[2] + ' ' + answers.source];

test('기사를 넣으면 자료를 찾기 전에 세 가지를 묻고, 답은 작업 파일과 결과 화면·두 TXT에 남는다', async t => {
  const p = open(t);
  p.start();
  const section = p.el('missing-views'), after = p.w.Node.DOCUMENT_POSITION_FOLLOWING;
  assert.ok(p.el('article-panel').compareDocumentPosition(section) & after);
  assert.ok(section.compareDocumentPosition(p.el('sources-panel')) & after);
  assert.deepEqual([...section.querySelectorAll('label')].map(label => label.textContent), questions);
  assert.deepEqual([...section.querySelectorAll('textarea')].map(field => [field.labels.length, field.required, field.value, field.placeholder]),
    Array(3).fill([1, false, '', '']));
  // One line asks. The first sentence is what the editor came for.
  assert.equal(section.open, false);
  assert.match(section.querySelector('summary').textContent, /빠진 관점 \(선택\)/);
  assert.equal(p.doc.activeElement, p.el('row-heading'));
  assert.deepEqual(p.shown(), ['빠진 관점 · 답하지 않음']);
  p.click('answer-views');
  assert.ok(section.open);
  assert.equal(p.doc.activeElement, section.querySelector('summary'));
  p.answer();
  assert.deepEqual(p.shown(), ['빠진 관점', ...printed]);
  const work = await p.work();
  assert.deepEqual(work.missingViews, {...answers, skipped:false});

  const restored = open(t);
  await load(restored, work);
  assert.deepEqual(restored.fields(), answers);
  assert.ok(restored.el('missing-views').open);
  assert.deepEqual(restored.shown(), ['빠진 관점', ...printed]);
  const full = await restored.file('export-report'), shared = await restored.file('export-share-report');
  for (const text of [full, shared]) assert.ok(text.includes(['빠진 관점', ...printed, ''].join('\n')), text);
  assert.ok(full.includes(article));
  assert.ok(!shared.includes('성급했다'));
  assert.match(shared.split('\n').find(line => line.startsWith('공유본')), /빠진 관점에 적은 답/);
  assert.match(restored.el('share-report').textContent, /빠진 관점에 적은 답/);
});

test('한 번에 건너뛰면 접힌 채로 저장되고, 다시 열면 적어 둔 답이 돌아온다', async t => {
  const p = open(t);
  p.start();
  p.click('skip-views');
  const summary = p.el('missing-views').querySelector('summary');
  assert.equal(p.el('missing-views').open, false);
  assert.match(summary.textContent, /건너뜀/);
  // The sentences are next.
  assert.equal(p.doc.activeElement, p.el('row-heading'));
  assert.deepEqual(p.shown(), ['빠진 관점 · 건너뜀']);

  const restored = open(t);
  await load(restored, await p.work());
  assert.equal(restored.el('missing-views').open, false);
  for (const button of ['export-report', 'export-share-report']) assert.match(await restored.file(button), /^빠진 관점 · 건너뜀$/mu);

  summary.click();
  p.answer();
  assert.ok(p.el('missing-views').open);
  assert.doesNotMatch(summary.textContent, /건너뜀/);
  p.click('skip-views');
  assert.deepEqual(p.shown(), ['빠진 관점 · 건너뜀']);
  assert.deepEqual((await p.work()).missingViews, {...answers, skipped:true});
  summary.click();
  await new Promise(resolve => setTimeout(resolve, 20));
  assert.deepEqual(p.shown(), ['빠진 관점', ...printed]);
  assert.equal((await p.work()).missingViews.skipped, false);
});

test('답하지 않은 질문은 그렇게 적히고, 답이 없는 예전 파일은 그대로 열린다', async t => {
  const p = open(t);
  assert.deepEqual(await load(p, savedWork()), []);
  assert.deepEqual(p.shown(), ['빠진 관점 · 답하지 않음']);
  for (const button of ['export-report', 'export-share-report']) assert.match(await p.file(button), /^빠진 관점 · 답하지 않음$/mu);
  p.set('views-absent', '   ');
  assert.ok(!Object.hasOwn(await p.work(), 'missingViews'));
  p.set('views-absent', answers.absent);
  assert.deepEqual(p.shown(), ['빠진 관점', questions[0] + ' 답하지 않음', printed[1], questions[2] + ' 답하지 않음']);
});

test('형식이 다른 답은 무시하고 글로 적힌 답은 자르지 않은 채 파일을 연다', async t => {
  const p = open(t), long = '첫째 줄\n' + '세입자 '.repeat(4000) + '끝';
  const empty = {affected:'', absent:'', source:''};
  for (const [value, expected] of [[7, empty], [null, empty], ['세입자', empty], [[1], empty],
    [{affected:3, absent:long, source:{text:'기록'}, skipped:'예'}, {...empty, absent:long}]]) {
    await load(p, savedWork({missingViews:value}));
    assert.deepEqual(p.fields(), expected);
    assert.equal(p.el('missing-views').open, !!expected.absent);
  }
});

test('독립 평가용 파일과 수정본, 블라인드 배포본에는 답이 들어가지 않는다', async t => {
  const p = open(t);
  const row = p.w.JournalFactcheck.report(article, [source]).rows[0];
  const receipt = p.w.JournalFactcheck.decide(row, {status:'contradicted', sourceIds:['notice'], reason:'공고의 창구 수와 대조했다.',
    acknowledged:true, correction:'구청은 상담 창구를 세 곳에서 두 곳으로 줄였다.', correctionChecked:true}, [source]);
  await load(p, savedWork({receipts:[receipt], missingViews:{...answers, skipped:false}}));
  assert.deepEqual(p.fields(), answers);
  const clean = text => {
    assert.ok(!text.includes('missingViews'));
    for (const answer of Object.values(answers)) assert.ok(!text.includes(answer));
  };
  clean(await p.file('save-review-input'));
  assert.match(p.filename(), /_독립평가용\.json$/);
  p.el('revision-choices').querySelector('input').click();
  const revision = await p.file('download-revision');
  assert.match(p.filename(), /_수정본\.json$/);
  clean(revision);
  const work = await p.work();
  assert.ok(work.missingViews);
  const after = {...JSON.parse(revision), missingViews:work.missingViews};
  clean(JSON.stringify(await blind.prepare(work, after)));
});

test('남의 판단을 이어받지 않거나 블라인드 파일이면 파일에 든 답을 버린다', async t => {
  const p = open(t);
  for (const missingViews of [{...answers, skipped:false}, {skipped:true}]) {
    const asked = await load(p, savedWork({missingViews}), text => !text.includes('이어갈까요'));
    assert.match(asked.at(-1), /이어갈까요/);
    assert.deepEqual(p.fields(), {affected:'', absent:'', source:''});
    assert.deepEqual(p.shown(), ['빠진 관점 · 답하지 않음']);
  }
  const blindReview = {pairId:'0123456789abcdef0123456789abcdef', slot:'A'};
  await load(p, savedWork({missingViews:{...answers, skipped:false}, blindReview}));
  assert.deepEqual(p.fields(), {affected:'', absent:'', source:''});
  assert.ok(p.el('missing-views').hidden);
  assert.deepEqual(p.shown(), []);
  assert.doesNotMatch(await p.file('export-report'), /^빠진 관점/mu);
  assert.ok(!Object.hasOwn(await p.work(), 'missingViews'));
  // A changed article ends the blind review, and the page asks again.
  p.start(article + '\n구청은 다음 달에 다시 논의한다.');
  assert.equal(p.el('missing-views').hidden, false);
  assert.deepEqual(p.shown(), ['빠진 관점 · 답하지 않음']);
});

test('측정 화면에서는 묻지 않고, 앞선 답이 과제 응답에 섞이지 않는다', t => {
  const replies = [], host = {postMessage:message => replies.push(message)};
  const p = open(t, '?study=1', w => Object.defineProperty(w, 'parent', {value:host}));
  p.start();
  p.answer();
  const event = new p.w.Event('message');
  Object.assign(event, {data:{type:'journal-study-task', nonce:'task-1', article, sources:[source]}, source:host, origin:p.w.location.origin});
  p.w.dispatchEvent(event);
  assert.equal(replies.at(-1).type, 'journal-study-loaded');
  assert.equal(p.w.getComputedStyle(p.el('missing-views')).display, 'none');
  assert.deepEqual(p.fields(), {affected:'', absent:'', source:''});
  p.set('verdict', 'held');
  p.set('reason', '공고의 날짜를 더 확인해야 한다.');
  p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.equal(replies.at(-1).type, 'journal-study-used');
  for (const answer of Object.values(answers)) assert.ok(!JSON.stringify(replies).includes(answer));
});

test('기사를 고쳐도 같은 작업의 답은 남고 다른 작업을 열면 지워진다', t => {
  const p = open(t);
  p.start();
  p.answer();
  p.start(article + '\n구청은 다음 달에 다시 논의한다.');
  assert.deepEqual(p.fields(), answers);
  assert.equal(p.doc.activeElement, p.el('row-heading'));
  p.click('load-demo');
  assert.deepEqual(p.fields(), {affected:'', absent:'', source:''});
  assert.deepEqual(p.shown(), ['빠진 관점 · 답하지 않음']);
});

test('세 질문에 답하지 않아도 모든 문장을 판단하고 검토를 마칠 수 있다', async t => {
  const p = open(t);
  p.start('이번 결정은 성급했다.\n새 창구는 불편하다.');
  for (let i = 0; i < 2; i++) {
    p.set('verdict', 'opinion');
    p.set('reason', '글쓴이의 평가를 담은 문장이다.');
    p.click('acknowledged');
    p.el('decision-form').requestSubmit();
  }
  assert.equal(p.el('result-tag').textContent, '문장 검토 완료');
  assert.match(await p.file('export-report'), /^빠진 관점 · 답하지 않음$/mu);
});

test('시간을 재는 현장 측정에서는 묻지 않고 첫 문장으로 간다', t => {
  const page = open(t, '?field=1');
  page.start();
  assert.equal(page.el('missing-views').hidden, true);
  assert.equal(page.doc.activeElement.id, 'row-heading');
  assert.deepEqual(page.shown(), []);
});
