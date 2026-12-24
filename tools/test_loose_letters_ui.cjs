// Text from a Mac file can hold each Hangul syllable as loose letters (NFD). It looks the same.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work} = require('./factcheck_page.cjs');
const engine = require('../docs/reader/factcheck-engine.js');

const article = '새별시는 신청자가 310명이었다고 밝혔다.\n돌봄 예산은 47억 원으로 확정됐다.\n사진=새별시 제공';
const loose = text => text.normalize('NFD');
const speech = {id:'speech', title:'대변인 발언', url:'https://sb.example/s', version:'확정본', locator:'본문', excerpt:'대변인은 신청자가 300명이었다고 밝혔다.'};
const joined = /풀어진 한글/;
function rows(p) {
  p.show('all');
  return p.listed().map((_, i) => {
    p.row(i + 1);
    p.set('verdict', 'held');
    if (!p.chosen('row-sources').length) p.boxes('row-sources')[0]?.click();
    return [p.text('row-text'), p.text('row-hints'), p.choices(), p.text('number-notes')];
  });
}

test('자모가 풀어진 기사와 발췌를 붙여 넣어도 문장, 안내, 고를 수 있는 판단이 같다', async t => {
  const seen = {};
  for (const [name, form] of [['plain', text => text], ['loose', loose]]) {
    const p = open(t);
    p.start(form(article));
    assert.equal(joined.test(p.text('review-status')), name === 'loose');
    const {id, ...fields} = speech;
    for (const [key, value] of Object.entries(fields)) p.set('source-' + key, form(value));
    p.click('source-save');
    assert.equal(joined.test(p.text('source-status')), name === 'loose');
    const {article:text, sources} = await p.work();
    seen[name] = [text, sources, rows(p)];
  }
  assert.deepEqual(seen.loose, seen.plain);
  assert.equal(seen.loose[0], article);
  assert.match(seen.loose[2][0][3], /310명/);
  assert.ok(!seen.loose[2][1][2].includes('opinion') && seen.loose[2][2][2].includes('no-claim'));
});

test('자모가 풀어진 본문이나 찾을 말로도 근거 구간을 찾는다', t => {
  const p = open(t), text = '회의 순서\n돌봄 예산은 47억 원으로 의결했다.\n산회', query = '돌봄 예산 47억 원';
  p.start(article);
  const find = (body, words) => {
    p.set('document-text', body); p.set('document-query', words);
    p.click('find-passages');
    return [p.el('finder-results').querySelector('blockquote')?.textContent, joined.test(p.text('finder-status'))];
  };
  const [found] = find(text, query);
  assert.equal(found, '돌봄 예산은 47억 원으로 의결했다.');
  assert.deepEqual([find(text, query), find(loose(text), query), find(text, loose(query))], [[found, false], [found, true], [found, true]]);
  p.set('document-text', loose(text));
  p.click('find-passages');
  [...p.el('finder-results').querySelectorAll('button')].find(button => button.textContent.includes('발췌')).click();
  assert.equal(p.el('source-excerpt').value, found);
  for (const [key, value] of Object.entries({title:'의결서', url:'https://sb.example/v', version:'확정본', locator:'1쪽'})) p.set('source-' + key, value);
  p.click('source-save');
  // The next line of the same loose text is still the same document.
  p.set('source-locator', '2쪽');
  p.set('source-excerpt', '회의 순서');
  assert.ok(p.el('source-location-review').hidden);
});

// A file that an older page saved with loose letters, with one recorded verdict.
function oldFile(extra) {
  const text = loose(article), sources = [{...speech, excerpt:loose(speech.excerpt)}];
  const row = engine.prepare(text, sources).rows[1];
  const receipt = engine.decide(row, {status:'opinion', sourceIds:[], reason:'예전 판단', acknowledged:true}, sources);
  return work(text, sources, {receipts:[receipt], ...extra});
}

test('예전 파일은 저장된 글자와 판단 그대로 열리고, 글자를 합칠지는 편집자가 정한다', async t => {
  const p = open(t), file = oldFile();
  await load(p, file);
  assert.match(p.text('file-status'), joined);
  let now = await p.work();
  assert.deepEqual([now.article, now.sources, now.receipts], [file.article, file.sources, file.receipts]);
  const asked = [];
  p.w.confirm = question => { asked.push(question); return false; };
  p.el('article-form').requestSubmit();
  assert.match(asked[0], joined);
  now = await p.work();
  assert.deepEqual([now.article, now.sources, now.receipts], [file.article, file.sources, file.receipts]);
  p.w.confirm = question => { asked.push(question); return true; };
  p.el('article-form').requestSubmit();
  // One question. No input is lost, so the change itself needs no second one.
  assert.equal(asked.length, 2);
  now = await p.work();
  assert.deepEqual([now.article, now.sources, now.receipts], [article, [speech], []]);
  assert.equal(now.rowDrafts[0].data.reason, '예전 판단');
  p.show('all'); p.row(2);
  p.set('verdict', 'fact');
  p.tick('row-sources', 'speech');
  p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  const {receipts} = await p.work();
  assert.equal(receipts[0]?.status, 'fact', p.text('review-status'));
  p.click('undo-article');
  now = await p.work();
  assert.deepEqual([now.article, now.sources, now.receipts], [file.article, file.sources, file.receipts]);
  // Forward again: nobody edited a source, so the verdict that cites it stands.
  p.click('undo-article');
  now = await p.work();
  assert.deepEqual([now.article, now.sources, now.receipts, now.rowDrafts], [article, [speech], receipts, []]);
  assert.doesNotMatch(p.text('review-status'), /자료가 바뀌어/);
});

test('자료에만 풀어진 글자가 있어도 알리고, 합치면 안내가 맞게 나오며 한 번 되돌릴 수 있다', async t => {
  const p = open(t), sources = [{...speech, excerpt:loose(speech.excerpt)}, {id:'budget', title:loose('결산표'), url:'https://sb.example/b', version:'확정본', locator:'1쪽', excerpt:loose('돌봄 예산 47억원')}];
  const plain = [speech, {...sources[1], title:'결산표', excerpt:'돌봄 예산 47억원'}];
  const receipts = [engine.decide(engine.prepare(article, sources).rows[1], {status:'fact', sourceIds:['budget'], reason:'결산표와 같다.', acknowledged:true}, sources)];
  await load(p, work(article, sources, {receipts}));
  assert.match(p.text('file-status'), /이 작업의 원자료는 풀어진 한글 자모로/);
  const note = () => { p.show('all'); p.row(2); return p.text('number-notes'); };
  assert.match(note(), /찾지 못한 수치 · 47억 원/);
  const asked = [];
  p.w.confirm = question => { asked.push(question); return asked.length > 1; };
  p.el('article-form').requestSubmit();
  assert.match(asked[0], /이 작업의 원자료가 풀어진/);
  assert.deepEqual((await p.work()).sources, sources);
  p.el('article-form').requestSubmit();
  let now = await p.work();
  assert.equal(asked.length, 2);
  assert.deepEqual([now.article, now.sources, now.receipts, now.rowDrafts[0].data.reason], [article, plain, [], '결산표와 같다.']);
  assert.match(p.text('review-status'), joined);
  assert.equal(note(), '');
  p.el('article-form').requestSubmit();
  assert.equal(asked.length, 2);
  p.click('undo-article');
  now = await p.work();
  assert.deepEqual([now.sources, now.receipts], [sources, receipts]);
  p.click('undo-article');
  assert.deepEqual((await p.work()).sources, plain);
  assert.equal(asked.length, 2);
});

test('풀어진 글에서 옮긴 정정 문구와 평가 구절, 자료 찾기 말도 합쳐서 쓴다', async t => {
  const p = open(t), text = '관리 인력은 6명이다.\n조성 예산은 3억 원이다.';
  p.start(loose(text));
  for (const [key, value] of Object.entries({title:'결산표', url:'https://sb.example/b', version:'확정본', locator:'1쪽', excerpt:'관리 인력은 7명이다.'})) p.set('source-' + key, loose(value));
  p.click('source-save');
  p.set('source-search', loose('결산표'));
  assert.equal(p.el('row-sources').querySelector('.source').hidden, false);
  p.judge({status:'contradicted', sources:['source-1'], correction:loose('관리 인력은 7명이다.'), 'correction-checked':true});
  assert.equal((await p.work()).receipts[0]?.correction, '관리 인력은 7명이다.', p.text('review-status'));
  p.show('all'); p.row(2);
  p.judge({status:'held'});
  const form = p.el('article-rubric').querySelector('[data-section="dim-omission"] form');
  const field = name => [...form.querySelectorAll('label')].find(label => label.textContent.startsWith(name)).querySelector('select, textarea, input');
  for (const [name, value] of [['판정 단계', '2'], ['대조할 기사 구간', 'unit-0'], ['평가에 사용한 기사 구절', loose('인력은 6명')], ['원자료와 확인 위치', 'source-1'],
    ['대조한 원자료 구절', loose('인력은 7명')], ['판단 이유', '이유다.'], ['이 차이가 독자의', '적게 본다.']]) {
    field(name).value = value;
    field(name).dispatchEvent(new p.w.Event('input', {bubbles:true}));
    field(name).dispatchEvent(new p.w.Event('change', {bubbles:true}));
  }
  form.requestSubmit();
  const rating = (await p.work()).articleAssessment?.ratings.omission;
  assert.deepEqual([rating?.quote, rating?.sourceQuote], ['인력은 6명', '인력은 7명'], p.text('article-rubric'));
});

test('예전 파일의 정정 문구는 확인란만 건드려도 고친 것이 되지 않는다', async t => {
  const p = open(t), text = '관리 인력은 6명이다.', sources = [{...speech, excerpt:'관리 인력은 7명이다.'}];
  const receipts = [engine.decide(engine.prepare(text, sources).rows[0], {status:'contradicted', sourceIds:['speech'], reason:'다르다.',
    correction:loose('관리 인력은 7명이다.'), correctionChecked:true, acknowledged:true}, sources)];
  await load(p, work(text, sources, {receipts}));
  p.show('all'); p.row(1);
  p.click('acknowledged');
  assert.match(p.listed()[0], /원자료와 충돌/);
  assert.deepEqual((await p.work()).receipts, receipts);
});

test('풀어진 글에서 옮긴 구절도 지금 문장에서 찾고, 합친 뒤의 초안에도 맞는다', async t => {
  const text = '예산은 3억 원으로 늘었고 관리 인력은 여섯 명이다.', part = '예산은 3억 원으로 늘었고', sources = [{...speech, excerpt:'예산 3억 원'}];
  const p = open(t);
  await load(p, work(text, sources));
  p.judge({status:'partial', sources:['speech'], 'fact-span':loose(part)});
  assert.equal((await p.work()).receipts[0]?.factSpan, part, p.text('review-status'));
  // A sentence that stays in loose letters keeps the phrase as it stands on the page.
  const q = open(t);
  await load(q, work(loose(text), [{...sources[0], excerpt:loose('예산 3억 원')}]));
  q.set('verdict', 'partial');
  q.tick('row-sources', 'speech');
  q.set('fact-span', loose(part));
  assert.equal((await q.work()).rowDrafts[0].data.factSpan, loose(part));
  q.start(text + '\n새 문장이다.');
  assert.match(q.text('review-status'), joined);
  q.row(1);
  q.set('reason', '다시 대조했다.');
  q.click('acknowledged');
  q.el('decision-form').requestSubmit();
  const saved = await q.work();
  assert.deepEqual([saved.receipts[0]?.factSpan, saved.sources], [part, sources], q.text('review-status'));
});

test('자료를 고칠 때 손대지 않은 칸의 글자는 그대로 둔다', async t => {
  const p = open(t), file = oldFile();
  await load(p, file);
  p.editSource(1, {locator:loose('둘째 쪽')});
  const [source] = (await p.work()).sources;
  assert.equal(source.excerpt, file.sources[0].excerpt);
  assert.equal(source.locator, '둘째 쪽');
});

test('나눠 받은 A/B 원문과 현장 측정에서는 글자를 바꾸지 않는다', async t => {
  const p = open(t), blindReview = {pairId:'a'.repeat(32), slot:'A'}, asked = [];
  await load(p, oldFile({blindReview}));
  assert.doesNotMatch(p.text('file-status'), joined);
  p.w.confirm = question => { asked.push(question); return true; };
  p.el('article-form').requestSubmit();
  assert.deepEqual(asked, []);
  assert.deepEqual((await p.work()).blindReview, blindReview);
  const field = open(t, '?field=1');
  field.start(loose(article));
  assert.equal(field.text('review-status'), '');
  assert.equal((await field.work()).article, loose(article));
});

test('자모로 풀리지 않은 글자는 건드리지 않는다', async t => {
  // A Hanja of the older Korean code set has a composed form that is another character.
  const p = open(t), text = '\uf9e1 대표는 “ㅋㅋ”라고 적었다. 넓이는 85㎡다.';
  p.start(text);
  assert.equal((await p.work()).article, text);
  assert.doesNotMatch(p.text('review-status'), joined);
});
