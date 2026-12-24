// What happens to recorded verdicts and article ratings when the article or its sources change.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {prepare, decide, report, signAgain, markedSources, reportsSpeech, retoldSpeechCaution, needsRecordCheck, digestValue} = require('../docs/reader/factcheck-engine.js');
const workspace = require('../docs/reader/workspace-snapshot.js');
const rubric = require('../docs/reader/article-rubric.js');
const revision = require('../docs/reader/revision-draft.js');

const article = '의회는 심의안을 의결했다.';
const source = {id: 'minutes', title: '가상 회의록', url: 'https://council.example/minutes',
  version: '회의일 기준 확정본', locator: '안건 2', excerpt: '심의안 의결.'};
const sources = [source];
const decision = {status: 'fact', sourceIds: ['minutes'], acknowledged: true,
  reason: '안건 2의 의결 결과와 기사의 행위자·행위를 대조했다.'};

const note = '자료가 추가되거나 바뀌었습니다. 이 판단에 영향을 주는지 다시 보세요.';
const copy = value => JSON.parse(JSON.stringify(value));

test('검토한 문장만 재사용하고 원문·시점·위치·발췌가 바뀌면 다시 열며, 자료를 더하면 표시만 남긴다', () => {
  const [row] = prepare(article, sources, []).rows;
  const receipt = decide(row, decision, sources);
  const saved = JSON.parse(JSON.stringify([receipt]));
  assert.equal(report(article, sources, saved).confirmedCount, 1);
  assert.equal(report(article, sources, saved).pendingCount, 0);
  assert.equal(report('기사의 정정 전 내용이다.\n' + article, sources, saved).confirmedCount, 0);
  for (const key of ['url', 'version', 'locator', 'excerpt']) {
    const edited = {...source, [key]: key === 'url' ? 'https://council.example/revision' : '정정 내용'};
    assert.equal(report(article, [edited], saved).confirmedCount, 0, key);
  }
  const added = report(article, [source, {...source, id: 'update', excerpt: '의결이 취소됐다.'}], saved);
  assert.deepEqual([added.confirmedCount, added.sourcesChangedCount], [1, 1]);
});

test('근거 목록만 확대하면 판단을 유지하고 표시하며 정정·문맥·참조 변경에는 자동 승인하지 않는다', () => {
  const [row] = prepare(article, sources).rows;
  const receipt = decide(row, decision, sources);
  const expanded = [...sources, {...source, id: 'correction', excerpt: '후속 회의록'}];
  const [reopened] = report(article, expanded, [receipt]).rows;
  assert.deepEqual([reopened.status, reopened.sourcesChanged, reopened.reviewNote], ['fact', true, note]);
  assert.equal(reopened.priorDecision, null);
  assert.deepEqual(reopened.receipt, receipt);
  assert.equal(report(article, [{...source, version: '다른 판본'}], [receipt]).rows[0].priorDecision, null);
  const change = {...decision, status: 'contradicted', correction: '의회는 심의안을 보류했다.'};
  assert.throws(() => decide(row, change, sources));
  const corrected = decide(row, {...change, correctionChecked: true}, sources);
  assert.equal(report(article, sources, [corrected]).rows[0].receipt.correction, change.correction);
  assert.equal(report(article, sources, [corrected]).complete, false);
});

const count = '참여자는 50명이다.';
const roll = {id: 'roll', title: '가상 명부', url: 'https://club.example/roll', version: '3월 확정본', locator: '1쪽', excerpt: '참여자 50명.', pdfPage: '1', pdfSha256: 'a'.repeat(64)};
const plan = {id: 'plan', title: '가상 일정표', url: 'https://club.example/plan', version: '3월 확정본', locator: '2쪽', excerpt: '다음 회의는 6월에 열린다.'};
const table = {id: 'table', title: '가상 집계표', url: 'https://club.example/table', version: '3월 확정본', locator: '3쪽', excerpt: '참여자 51명.'};
const fact = {status: 'fact', sourceIds: ['roll'], reason: '명부의 인원과 같다.', acknowledged: true};
const recorded = (text, catalog, input) => decide(prepare(text, catalog).rows[0], input, catalog);

test('인용하지 않은 자료를 더하거나 고치거나 빼면 판단이 남고, 인용한 자료를 고치면 풀린다', () => {
  const receipt = recorded(count, [roll], fact), pair = recorded(count, [roll, plan], fact);
  const marked = value => [value.rows[0].status, value.rows[0].sourcesChanged, value.confirmedCount, value.sourcesChangedCount, value.pendingCount, value.complete];
  const kept = ['fact', true, 1, 1, 0, true];
  assert.deepEqual(marked(report(count, [roll, plan], [receipt])), kept);
  assert.deepEqual(marked(report(count, [roll, {...plan, excerpt: '회의는 7월에 열린다.'}], [pair])), kept);
  assert.deepEqual(marked(report(count, [roll], [pair])), kept);
  // The signed list is back. The page cannot remove a source, so only a file gets here.
  assert.deepEqual(marked(report(count, [plan, roll], [pair])), ['fact', undefined, 1, undefined, 0, true]);
  for (const change of [{excerpt: '참여자 50명'}, {version: '4월 확정본'}, {url: 'https://club.example/roll-2'}, {locator: '4쪽'}, {pdfPage: '2'}, {pdfSha256: 'b'.repeat(64)}]) {
    const changed = report(count, [{...roll, ...change}, plan], [pair]);
    assert.deepEqual(marked(changed), ['pending', undefined, 0, undefined, 1, false], JSON.stringify(change));
    assert.equal(changed.rows[0].receipt, null);
  }
  // Saving and opening a file does not clear the mark.
  const work = {format: workspace.schema, article: count, articleDraft: count, demo: false, sources: [roll, plan], receipts: [receipt], rowDrafts: [], sourceDraft: {id: null, fields: workspace.sourceDefaults()}};
  work.sourceDraft.fields = Object.fromEntries(workspace.sourceFields.map(field => [field, '']));
  for (const opened of [work, copy(work)]) assert.deepEqual([workspace.read(opened).rows[0].status, workspace.read(opened).rows[0].sourcesChanged], ['fact', true]);
});

test('표시된 문장을 다시 서명하면 판단은 그대로이고 표시만 사라진다', () => {
  const said = '회장은 “참여자는 50명이다.”라고 말했다.';
  const speech = {id: 'speech', title: '가상 회의록', url: 'https://club.example/minutes', version: '확정본', locator: '4쪽', excerpt: '회장: 참여자는 50명이다.'};
  const spoken = {status: 'attribution', sourceIds: ['speech'], reason: '회의록과 대조했다.', acknowledged: true, contentStatus: 'contradicted', contentChecked: true, contentReason: '집계표와 다르다.', contentSourceIds: ['table']};
  const cases = [
    [count, [roll], fact],
    [count, [table], {...fact, sourceIds: ['table'], status: 'contradicted', correction: '참여자는 51명이다.', correctionChecked: true}],
    [count, [], {...fact, sourceIds: [], status: 'held'}],
    [said, [speech, table], spoken],
    [said, [speech, table], {...spoken, contentStatus: 'supported'}],
    [said, [speech], {status: 'attribution', sourceIds: ['speech'], reason: '회의록과 대조했다.', acknowledged: true}],
    ['예산은 3억 원이고 의회는 무책임하다.', [roll], {...fact, status: 'mixed', factSpan: '예산은 3억 원이고', opinionSpan: '의회는 무책임하다.'}],
    ['예산은 3억 원이고 회의는 끝났다.', [roll], {...fact, status: 'partial', factSpan: '예산은 3억 원이고'}],
    ['무책임한 태도다.', [], {...fact, sourceIds: [], status: 'opinion'}],
  ];
  for (const [text, catalog, input] of cases) {
    const receipt = {...recorded(text, catalog, input), recordedAt: '2026-01-02T03:04:05.006Z'};
    const {checksum, ...body} = receipt;
    receipt.checksum = digestValue(body);
    const more = [...catalog, plan], [row] = report(text, more, [copy(receipt)]).rows;
    assert.equal(row.sourcesChanged, true, input.status);
    const signed = signAgain(row, more), {recordedAt, binding, checksum: seal, ...rest} = signed;
    assert.notEqual(recordedAt, receipt.recordedAt);
    assert.notEqual(seal, receipt.checksum);
    assert.equal(binding, row.binding);
    assert.deepEqual({...rest, recordedAt: receipt.recordedAt, binding: receipt.binding, checksum: receipt.checksum}, receipt);
    const [clear] = report(text, more, [copy(signed)]).rows;
    assert.deepEqual([clear.status, clear.sourcesChanged, clear.reviewNote], [input.status, undefined, '']);
    // One more source brings the mark back.
    assert.equal(report(text, [...more, {...plan, id: 'later'}], [signed]).rows[0].sourcesChanged, true);
    // Another editor who only signs again gives no verdict of their own.
    assert.equal(workspace.sameRecord(receipt, signed), true);
    assert.equal(workspace.sameRecord(receipt, {...signed, reason: '따로 확인했다.'}), false);
    assert.equal(workspace.sameRecord(receipt, {...signed, references: '0'}), false);
  }
  assert.equal(workspace.sameRecord(null, null), false);
  assert.throws(() => signAgain(prepare(count, [roll]).rows[0], [roll]));
});

test('표시된 문장의 정정안도 정정본과 정확성 집계에 남는다', () => {
  const receipt = recorded(count, [table], {...fact, sourceIds: ['table'], status: 'contradicted', correction: '참여자는 51명이다.', correctionChecked: true});
  const marked = report(count, [table, plan], [receipt]), [proposal] = revision.proposals(marked);
  assert.equal(proposal.replacement, '참여자는 51명이다.');
  assert.equal(revision.apply(marked, [proposal]), '참여자는 51명이다.');
  assert.equal(rubric.evaluate(marked, [table, plan]).accuracy.contradicted, 1);
});

test('표시가 붙은 이유가 된 자료를 가려 준다', () => {
  const receipt = recorded(count, [roll], fact), open = (list, saved = receipt) => markedSources(count, list, report(count, list, [saved]).rows[0]);
  assert.deepEqual(open([roll, plan, table]), {cited: ['roll'], uncited: ['plan', 'table'], added: ['plan', 'table']});
  assert.equal(open([roll]), null);
  const later = recorded(count, [roll, plan], fact);
  assert.deepEqual(open([roll, plan, table], later).added, ['table']);
  // An edit or a removal cannot be told from the checksum.
  assert.deepEqual(open([roll, {...plan, version: '4월 확정본'}, table], later), {cited: ['roll'], uncited: ['plan', 'table'], added: []});
});

test('더한 자료로 원발언과 내용 근거가 한 문서임이 드러나면 판단을 푼다', () => {
  const said = '회장은 “참여자는 50명이다.”라고 말했다.';
  const speech = {id: 'speech', url: 'https://club.example/minutes', version: '확정본', locator: '4쪽', excerpt: '회장: 참여자는 50명이다.'};
  const list = {id: 'list', url: 'https://club.example/list', version: '확정본', locator: '5쪽', excerpt: '참여자 50명'};
  const link = {id: 'link', url: 'https://club.example/list', originUrl: 'https://club.example/minutes', version: '확정본', locator: '6쪽', excerpt: '붙임 자료'};
  const receipt = recorded(said, [speech, list], {status: 'attribution', sourceIds: ['speech'], reason: '대조했다.', acknowledged: true, contentStatus: 'supported', contentChecked: true, contentReason: '명부와 같다.', contentSourceIds: ['list']});
  const [row] = report(said, [speech, list, link], [receipt]).rows;
  assert.deepEqual([row.status, row.receipt, row.priorDecision, row.sourcesChanged], ['pending', null, null, undefined]);
  assert.match(row.reviewNote, /원발언과 내용 근거가 같은 문서임이 드러났습니다/);
  // An altered record gets no such note.
  const [altered] = report(said, [speech, list, link], [{...receipt, reason: '다르다.'}]).rows;
  assert.deepEqual([altered.status, altered.reviewNote], ['pending', '기록의 문구·근거·판단을 대조할 수 없습니다. 다시 확인하세요.']);
});

test('작성 중인 판단이 가린 문장은 표시로 세지 않는다', () => {
  const receipt = recorded(count, [roll], fact), draft = {status: 'held', reason: '다시 본다.', sourceIds: [], factSpan: '', opinionSpan: ''};
  const hidden = workspace.activeReport(count, [roll, plan], [receipt], new Map([['unit-0', draft]]));
  assert.deepEqual([hidden.rows[0].status, hidden.rows[0].sourcesChanged, hidden.sourcesChangedCount], ['pending', undefined, undefined]);
  assert.deepEqual(hidden.rows[0].draftRecord, receipt);
});

test('바뀐 문장 규칙이 거절하는 이전 판단은 새 확인을 위한 초안으로만 돌아온다', () => {
  // A row that an earlier rule could have offered.
  const [row] = prepare(count, [roll]).rows;
  const old = decide({...row, allowedStatuses: ['opinion']}, {...fact, status: 'opinion', reason: '평가로 보았다.'}, [roll]);
  const [open] = report(count, [roll], [old]).rows;
  assert.deepEqual([open.status, open.receipt, open.priorDecision], ['pending', null, old]);
  assert.equal(open.reviewNote, '판정 기준이 바뀌어 전에 고른 판단을 그대로 기록할 수 없습니다. 이전 판단을 확인하고 다시 기록하세요.');
  // The note also tells that the list of sources changed.
  const [more] = report(count, [roll, plan], [old]).rows;
  assert.deepEqual([more.status, more.priorDecision], ['pending', old]);
  assert.equal(more.reviewNote, open.reviewNote + ' 자료 목록도 달라졌습니다. 추가·변경된 자료를 확인하세요.');
  assert.equal(report(count, [roll], [{...old, reason: '다르다.'}]).rows[0].priorDecision, null);
  assert.equal(report(count, [{...roll, excerpt: '참여자 51명.'}], [old]).rows[0].priorDecision, null);
});

test('발언 속 사실은 다른 자료로 확인했다는 표시와 그 자료가 있어야 기록된다', () => {
  const said = '회장은 참여자가 50명이었다고 말했다.', minutes = {...plan, id: 'minutes', url: 'https://club.example/minutes', excerpt: '회장: 참여자는 50명이었다.'};
  const news = {...plan, id: 'news', title: '가상 신문', url: 'https://news.example/1', excerpt: '회장은 참여자가 50명이었다고 전했다.'};
  const catalog = [minutes, roll, news], [offered] = prepare(said, catalog).rows, row = {...offered, allowedStatuses: ['fact']};
  const input = {status: 'fact', sourceIds: ['minutes'], contentSourceIds: ['roll'], reportedFactChecked: true, reason: '명부와 같다.', acknowledged: true};
  const receipt = decide(row, input, catalog);
  assert.deepEqual([receipt.status, receipt.contentSourceIds, receipt.reportedFactChecked], ['fact', ['roll'], true]);
  const other = /원발언이 아닌 별도 자료로 내용을 확인하세요/, none = /‘말한 내용을 확인한 자료’에서 자료를 하나 이상 고르세요/;
  for (const [change, refusal] of [[{reportedFactChecked: false}, other], [{reportedFactChecked: undefined}, other], [{contentSourceIds: ['news']}, other],
    [{contentSourceIds: []}, none], [{contentSourceIds: [], reportedFactChecked: false}, none]]) {
    assert.throws(() => decide(row, {...input, ...change}, catalog), refusal, JSON.stringify(change));
  }
  // Taking the other source away is a change of the verdict.
  const record = {factSpan: '', opinionSpan: '', ...receipt};
  assert.equal(workspace.draftChangesRecord(record, receipt), false);
  assert.equal(workspace.draftChangesRecord({...record, contentSourceIds: []}, receipt), true);
  assert.equal(workspace.draftChangesRecord({...record, reportedFactChecked: false}, receipt), true);
  assert.deepEqual([said, count].map(reportsSpeech), [true, false]);
  assert.deepEqual([retoldSpeechCaution(roll), retoldSpeechCaution(news) === null], [null, false]);
  // Nobody speaks here, so that such a source is a mistake.
  assert.throws(() => decide(prepare(count, catalog).rows[0], {...fact, contentSourceIds: ['news']}, catalog), /발언을 전하는 문장이 아닙니다/);
});

const speech = '대변인은 신청자가 지난달 420명이었다고 말했다.';
const statement = {status: 'fact', sourceIds: ['minutes'], contentSourceIds: ['other'], reportedFactChecked: true, reason: '원자료와 대조했다.', acknowledged: true};
const spoken = (text, excerpt = '접수 420건', more = {}) => {
  const paper = (id, excerpt) => ({id, title: id, url: `https://${id}.example/`, version: '확정', locator: '1쪽', excerpt});
  const catalog = [paper('minutes', '회의록 원문'), paper('other', excerpt)], [row] = prepare(text, catalog).rows;
  return decide({...row, allowedStatuses: ['fact', 'mixed']}, {...statement, ...more}, catalog);
};

test('발언을 다시 전하는 글은 어떤 꼴이든 발언 속 사실의 별도 자료가 되지 못한다', () => {
  for (const excerpt of ['대변인은 신청자가 지난달 420명이었다고 했다.', '지난달 신청자는 420명이라는 게 대변인의 설명이다.', '신청자가 지난달 420명이었다는 대변인의 말',
    '신청자 420명, 대변인 주장', '대변인 ‘신청자 420명’', '대변인이 밝힌 지난달 신청자는 420명이다.', '대변인 말대로 신청자는 420명이다.', '신청자 420명[대변인 설명]', '신청자 420명 - 대변인']) {
    assert.throws(() => spoken(speech, excerpt, {contentRecordChecked: true}), /발언을 다시 전한 내용입니다/, excerpt);
    assert.deepEqual([needsRecordCheck({excerpt}), typeof retoldSpeechCaution({excerpt})], [false, 'string'], excerpt);
  }
});

test('사람이나 발표가 나오는 기록은 사실을 직접 적은 기록이라고 확인해야 별도 자료가 된다', () => {
  for (const excerpt of ['접수 대장에 따르면 지난달 신청자는 420명이다.', '“청년수당” 신청자 420명', '2월 말 기준 신청자 420명. 통계청이 3월 5일 발표했다.', '표 3. "신규" 420명 "기존" 80명', '구분: 신청자 수는 420명이다.']) {
    assert.throws(() => spoken(speech, excerpt), /‘other 1쪽’ 자료.*확인했다고 표시하세요/, excerpt);
    assert.equal(spoken(speech, excerpt, {contentRecordChecked: true}).contentRecordChecked, true, excerpt);
    assert.deepEqual([needsRecordCheck({excerpt}), typeof retoldSpeechCaution({excerpt})], [true, 'string'], excerpt);
  }
  const plain = spoken(speech);
  assert.equal('contentRecordChecked' in plain, false);
  assert.deepEqual([needsRecordCheck({excerpt: '접수 420건'}), retoldSpeechCaution({excerpt: '접수 420건'})], [false, null]);
  // The tick is part of the verdict, and nothing without the first tick.
  const ticked = spoken(speech, undefined, {contentRecordChecked: true}), record = {factSpan: '', opinionSpan: '', ...ticked};
  assert.equal(workspace.draftChangesRecord(record, ticked), false);
  assert.equal(workspace.draftChangesRecord({...record, contentRecordChecked: false}, ticked), true);
  const [row] = prepare(count, [roll]).rows, fact = decide(row, {status: 'fact', sourceIds: ['roll'], reason: '명부와 같다.', acknowledged: true}, [roll]);
  assert.equal(workspace.draftChangesRecord({factSpan: '', opinionSpan: '', ...fact, contentRecordChecked: true}, fact), false);
});

test('말을 거두거나 기사 스스로 사건을 전하는 문장은 발언 속 사실로 닫지 못한다', () => {
  for (const text of ['대변인은 “신청자가 420명이다”라고 말한 바 없다.', '기자는 신청자가 420명이냐고 질의했다고 전했다.', '대변인은 신청자가 420명으로 보인다고 말했다.', '대변인은 센터가 5월 개관 예정이라고 말했다.'])
    assert.throws(() => spoken(text), /내용 미확인으로 남/, text);
  assert.throws(() => spoken('시장은 “신청자가 420명이었다”며 국장을 해임했다.'), /발언 밖에도 확인할 말이 있습니다: ‘며 국장을 해임했다’/);
  const said = '시장은 “이용자는 300명이었고 의회는 무책임하다”', spans = {status: 'mixed', factSpan: '이용자는 300명이었고', opinionSpan: '의회는 무책임하다'};
  assert.equal(spoken(said + '고 말했다.', undefined, spans).status, 'mixed');
  assert.throws(() => spoken(said + '며 국장을 해임했다.', undefined, spans), /포함되지 않은 말이 있습니다: ‘며 국장을 해임했다’/);
  assert.throws(() => spoken('시장은 “이용자는 300명이었고 국장은 사임했다”고 말했다.', undefined, {...spans, opinionSpan: '국장은 사임했다'}), /다시 볼 구절: ‘국장은 사임했다’/);
});

test('첫 엔진이 공시·전망·집계·조사·추산 문장에 남긴 사실 판단은 그대로 열린다', () => {
  const cases = require('./fixtures/fact-receipts-of-the-first-engine.json');
  assert.equal(cases.length, 5);
  for (const {article, sources, receipt} of cases) {
    const [row] = report(article, sources, [receipt]).rows;
    assert.deepEqual([row.status, row.receipt, row.sourcesChanged], ['fact', receipt, undefined], article);
    assert.equal(row.allowedStatuses.includes('fact'), true, article);
  }
});

test('자료 목록의 체크섬이 아닌 값을 적은 기록은 판단으로 열리지 않는다', () => {
  const [row] = prepare(count, [roll]).rows, {checksum, ...body} = decide(row, fact, [roll]);
  const open = binding => {
    const changed = {...body, binding}, [opened] = report(count, [roll], [{...changed, checksum: digestValue(changed)}]).rows;
    return [opened.status, opened.sourcesChanged, opened.priorDecision ?? null];
  };
  assert.deepEqual(open(body.binding), ['fact', undefined, null]);
  assert.deepEqual(open('f'.repeat(64)), ['fact', true, null]);
  for (const binding of ['x', '', 'F'.repeat(64)]) assert.deepEqual(open(binding), ['pending', undefined, null], binding);
});

test('마침표를 빼고 고른 사실 구절 뒤에 마침표가 남은 구절로 보이지 않는다', () => {
  const text = '참여자는 50명이고 예산은 3억 원이다.', [row] = prepare(text, [roll]).rows;
  for (const factSpan of ['예산은 3억 원이다', '예산은 3억 원이다.'])
    assert.deepEqual(decide(row, {...fact, status: 'partial', factSpan}, [roll]).remainingSpans, ['참여자는 50명이고 ']);
});

test('확인할 주장이 없는 구간은 자료 없이 닫고, 주장이 있는 문장은 그렇게 닫지 못한다', () => {
  const credit = '사진=가상 도서관 제공';
  const offer = text => ({...prepare(text, []).rows[0], allowedStatuses: ['no-claim']});
  const input = {status: 'no-claim', sourceIds: [], reason: '사진 출처 표시다.', acknowledged: true};
  assert.equal(decide(offer(credit), input, []).status, 'no-claim');
  assert.throws(() => decide(offer(credit), {...input, reason: ''}, []));
  assert.throws(() => decide(offer(credit), {...input, acknowledged: false}, []));
  for (const text of [count, '참여자 50명', '회장은 “고맙다”고 말했다.', '회장 횡령 의혹', '회의가 열렸다.', '국장 해임', '해솔구, 청사 이전 확정', '차량 7대 파손', '기온 31도', '의회는 무책임하다.', '시장, 뒷돈 받아']) assert.throws(() => decide(offer(text), input, []), /확인할 주장이 있습니다/, text);
  // A work file keeps such a draft.
  const fields = Object.fromEntries(workspace.sourceFields.map(field => [field, '']));
  const data = {status: 'no-claim', reason: '출처 표시', sourceIds: [], factSpan: '', opinionSpan: ''};
  const work = {format: workspace.schema, article: credit, articleDraft: credit, demo: false, sources: [], receipts: [], rowDrafts: [{rowId: 'unit-0', data}], sourceDraft: {id: null, fields}};
  assert.equal(workspace.read(work).rows.length, 1);
});

// Ratings of the whole article.
const news = '의회는 심의안을 의결했다. 참여자는 50명이다.';
const state = (catalog, receipts = [], drafts = []) => ({report: workspace.activeReport(news, catalog, receipts, new Map(drafts)), sources: catalog});
const rating = (row, cited, more = {}) => ({level: 1, rowId: row.id, quote: row.text.slice(0, 5), sourceId: cited.id, sourceQuote: cited.excerpt.slice(0, 5), reason: '자료와 대조했다.', impact: '규모를 다르게 읽는다.', ...more});
const na = {level: 'na', reason: '견줄 주장이 없다.'};
const rate = ({report, sources}, ratings, more = {}) => rubric.save(report, sources, {coreRowIds: [report.rows[0].id], ratings, ...more});
const held = {status: 'held', reason: '원자료를 기다린다.', sourceIds: [], factSpan: '', opinionSpan: ''};

test('관계없는 자료를 더해도 기사 평가가 표시와 함께 남고, 인용한 자료를 고치면 그 평가만 빠진다', () => {
  const [first] = prepare(news, [source, roll]).rows, receipt = decide(first, decision, [source, roll]);
  const before = state([source, roll], [receipt]), [one, two] = before.report.rows;
  const saved = rate(before, {wording: rating(one, source), omission: rating(two, roll), standards: na});
  const after = state([source, roll, table], [receipt]);
  const carried = rubric.carry(before, after, saved, null), open = rubric.evaluate(after.report, after.sources, carried.assessment);
  assert.deepEqual([carried.dropped, carried.draft, open.stale], [[], null, false]);
  assert.deepEqual(open.saved.ratings, saved.ratings);
  assert.deepEqual(open.saved.sourcesChanged, ['wording', 'omission', 'standards']);
  assert.deepEqual(open.saved.coreRowIds, saved.coreRowIds);
  // The mark is saved with the work file.
  assert.deepEqual(rubric.evaluate(after.report, after.sources, copy(open.saved)).saved, open.saved);
  // Without carry() the ratings go stale, as before.
  assert.equal(rubric.evaluate(after.report, after.sources, saved).stale, true);

  // Rating one of them again removes only its mark. So does removing it.
  const again = rate(after, open.saved.ratings, {sourcesChanged: ['omission', 'standards']});
  assert.deepEqual(again.sourcesChanged, ['omission', 'standards']);
  const {omission, ...others} = open.saved.ratings;
  assert.deepEqual(rate(after, others, {sourcesChanged: ['omission', 'standards', 'unknown']}).sourcesChanged, ['standards']);
  assert.equal('sourcesChanged' in rate(after, {omission}, {sourcesChanged: ['wording']}), false);

  // The minutes were cited by a verdict too, so that every rating goes stale.
  const minutes = state([{...source, version: '정정본'}, roll], [receipt]);
  assert.deepEqual(rubric.carry(before, minutes, saved, null), {assessment: saved, draft: null, dropped: []});
  // Only a rating cites the roll.
  const edited = state([source, {...roll, version: '4월 확정본'}], [receipt]), rest = rubric.carry(before, edited, saved, null);
  assert.deepEqual([rest.dropped, Object.keys(rest.assessment.ratings)], [['omission'], ['wording', 'standards']]);
  assert.deepEqual(rest.assessment.sourcesChanged, ['wording', 'standards']);
});

test('판단이 바뀌면 기사 평가가 풀리고, 다시 서명하면 표시를 늘리지 않고 남는다', () => {
  const [first, second] = prepare(news, [source, roll]).rows, receipt = decide(first, decision, [source, roll]);
  const before = state([source, roll], [receipt]), saved = rate(before, {wording: rating(before.report.rows[0], source)});
  const after = state([source, roll, table], [receipt]), {assessment} = rubric.carry(before, after, saved, null);
  const signed = state(after.sources, [signAgain(after.report.rows[0], after.sources)]);
  const clean = {...assessment, sourcesChanged: undefined}, kept = rubric.carry(after, signed, clean, null).assessment;
  assert.equal('sourcesChanged' in kept, false);
  assert.deepEqual(kept.ratings, saved.ratings);
  assert.deepEqual(rubric.carry(after, signed, assessment, null).assessment.sourcesChanged, ['wording']);
  const other = decide(after.report.rows[0], {...decision, reason: '다른 이유다.'}, after.sources), more = decide(second, held && {...held, acknowledged: true}, [source, roll]);
  for (const receipts of [[], [other], [receipt, more]]) {
    const changed = state(after.sources, receipts), unchanged = rubric.carry(after, changed, assessment, null);
    assert.deepEqual(unchanged, {assessment, draft: null, dropped: []});
    assert.equal(rubric.evaluate(changed.report, changed.sources, unchanged.assessment).stale, true);
  }
});

test('현재 문장에 자료를 이어 붙인 초안이 생겨도, 판단이 없던 문장이면 기사 평가가 남는다', () => {
  const [first] = prepare(news, [source, roll]).rows, receipt = decide(first, decision, [source, roll]);
  const before = state([source, roll], [receipt]), [one, two] = before.report.rows, saved = rate(before, {wording: rating(one, source)});
  const linked = {...held, status: '', reason: '', sourceIds: ['table']};
  const never = state([source, roll, table], [receipt], [[two.id, linked]]);
  assert.equal(never.report.rows[1].draftPending, true);
  assert.deepEqual(Object.keys(rubric.carry(before, never, saved, null).assessment.ratings), ['wording']);
  // The draft hides a recorded verdict here.
  const hidden = state([source, roll, table], [receipt], [[one.id, {...linked, sourceIds: ['minutes', 'table']}]]);
  assert.deepEqual(rubric.carry(before, hidden, saved, null).assessment, saved);
  assert.equal(rubric.evaluate(hidden.report, hidden.sources, saved).stale, true);
});

test('작성 중인 기사 평가도 인용한 자료가 그대로면 남고, 고치기 전 평가에는 표시가 남는다', () => {
  const before = state([source, roll]), [one, two] = before.report.rows, saved = rate(before, {wording: rating(one, source)});
  const fields = rubric.copyFields({...rating(two, roll), level: '2'}), previous = saved.ratings.wording;
  const draft = {binding: rubric.bind(before.report), activeId: 'omission', entries: {
    omission: fields, wording: {...rubric.copyFields({...previous, level: '2'}), previous}, framing: {...rubric.copyFields({}), level: '1'}}};
  const after = state([source, roll, table]), carried = rubric.carry(before, after, null, draft);
  assert.deepEqual([carried.assessment, carried.dropped, carried.draft.activeId], [null, [], 'omission']);
  assert.deepEqual(carried.draft.entries.omission, fields);
  assert.deepEqual(carried.draft.entries.wording, {...draft.entries.wording, sourcesChanged: true});
  assert.deepEqual(rubric.restoreDraft(after.report, after.sources, copy(carried.draft)), carried.draft);
  const edited = state([source, {...roll, excerpt: '참여자 50명. 정정'}]), rest = rubric.carry(before, edited, null, draft);
  assert.deepEqual([rest.dropped, Object.keys(rest.draft.entries).sort()], [['omission'], ['framing', 'wording']]);
  const alone = rubric.carry(before, edited, null, {...draft, entries: {omission: fields}});
  assert.deepEqual([alone.draft, alone.dropped], [null, ['omission']]);
  // An open edit is lost with its source, and the saved rating stays.
  const both = rubric.carry(before, edited, saved, {...draft, entries: {wording: fields}});
  assert.deepEqual([both.draft, both.dropped, Object.keys(both.assessment.ratings)], [null, ['wording'], ['wording']]);
  // The edit and the rating that it replaces cite different sources.
  const mixed = {...draft, entries: {wording: {...fields, previous}}}, core = rate(before, {});
  for (const held of [null, core]) {
    // Only the edit is lost. The rating comes back, with the mark.
    for (const changed of [edited, state([source])]) {
      const back = rubric.carry(before, changed, held, mixed);
      assert.deepEqual([back.draft, back.dropped, back.assessment.ratings, back.assessment.sourcesChanged], [null, ['wording'], {wording: previous}, ['wording']]);
      assert.deepEqual(back.assessment.coreRowIds, held ? core.coreRowIds : []);
      assert.equal(rubric.evaluate(changed.report, changed.sources, back.assessment).stale, false);
    }
    // Only the earlier rating is lost. The edit stays, and the dimension is named.
    const open = rubric.carry(before, state([{...source, version: '정정본'}, roll]), held, mixed);
    assert.deepEqual([open.dropped, open.draft.entries, open.assessment?.ratings ?? {}], [['wording'], {wording: fields}, {}]);
    const none = rubric.carry(before, state([]), held, mixed);
    assert.deepEqual([none.dropped, none.draft, none.assessment?.ratings ?? {}], [['wording'], null, {}]);
  }
  // A draft for another state of the article waits, as before.
  const other = {...draft, binding: 'other'};
  assert.deepEqual(rubric.carry(before, after, null, other), {assessment: null, draft: other, dropped: []});
});

test('자료를 더한 뒤 평가한 예전 작업 파일은 평가와 초안을 잃지 않고 열린다', () => {
  const work = require('./fixtures/rated-after-added-source-work.json'), opened = workspace.read(work);
  assert.deepEqual([opened.rows[1].status, opened.rows[1].sourcesChanged, opened.stale], ['fact', true, false]);
  assert.deepEqual(opened.assessment.saved.ratings, work.articleAssessment.ratings);
  assert.deepEqual(opened.assessment.saved.coreRowIds, work.articleAssessment.coreRowIds);
  assert.equal(opened.assessment.saved.sourcesChanged, undefined);
  assert.equal(opened.assessment.saved.binding, rubric.bind({rows: opened.rows}));
  const open = (rowDrafts, change = {}) => {
    const file = {...work, rowDrafts, ...change}, drafts = new Map(rowDrafts.map(({rowId, data}) => [rowId, data]));
    return workspace.review(workspace.activeReport(file.article, file.sources, file.receipts, drafts), file.sources, file.articleAssessment, file.articleAssessmentDraft);
  };
  assert.deepEqual(open([]).draft.entries.omission, work.articleAssessmentDraft.entries.omission);
  // The old build also showed the row as open while the editor was writing on it.
  const writing = open([{rowId: opened.rows[1].id, data: held}]);
  assert.deepEqual([writing.dropped, Object.keys(writing.draft.entries)], [false, ['omission']]);
  // Files from before the content binding hold the checksum of each receipt.
  const legacy = JSON.stringify(['journal-article-rubric-v1', opened.rows.map(row => [row.id, row.binding, 'pending', null, false])]);
  const {articleAssessment, articleAssessmentDraft} = work;
  assert.equal(open([], {articleAssessment: {...articleAssessment, binding: legacy}, articleAssessmentDraft: {...articleAssessmentDraft, binding: legacy}}).dropped, false);
  // A later change of the verdict still counts.
  assert.equal(open([], {receipts: []}).dropped, false);
  assert.equal(open([], {articleAssessment: {...articleAssessment, binding: legacy.replace('pending', 'fact')}}).dropped, true);
});
