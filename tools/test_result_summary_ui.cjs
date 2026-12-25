// The summary that opens the result panel and both text files.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work, study} = require('./factcheck_page.cjs');
const engine = require('../docs/reader/factcheck-engine.js');
const blind = require('../docs/reader/blind-revision.js');

const source = (id, title, excerpt) => ({id, title, url:'https://club.example/' + id, version:'확정본', locator:'1쪽', excerpt});
const roll = source('roll', '개장식 명부', '개장식 참여자 51명.');
const accounts = source('accounts', '결산표', '조성 예산 3억 원. 공사는 5월에 시작했다. 관리 인력 4명.');
const briefing = source('briefing', '브리핑 속기록',
  '대변인: 산책로를 더 늘리겠습니다. 이용자는 지난달 420명이었습니다. 벤치는 30개입니다. 관리 인력은 6명입니다.');
const register = source('register', '시설 대장', '벤치 30개. 관리 인력 4명.');
const notice = source('notice', '누리집 공지', '다음 회의는 6월에 열린다.');
const sources = [roll, accounts, briefing, register, notice];
const verified = {sourceIds:['briefing'], contentSourceIds:['register'], contentReason:'대장과 대조했다.', contentChecked:true};

// One sentence for each way in which a sentence can end, and the count that it belongs to.
const cases = [
  ['가람시, 강변 산책로 열어', null, '남은 문장'],
  ['개장식 참여자는 50명이었다.', {status:'contradicted', sourceIds:['roll'], correction:'개장식 참여자는 51명이었다.', correctionChecked:true}, '정정'],
  ['조성 예산은 3억 원이다.', {status:'fact', sourceIds:['accounts']}, '사실 확인'],
  ['대변인은 “산책로를 더 늘리겠다”고 말했다.',
    {status:'attribution', sourceIds:['briefing'], contentStatus:'opinion', contentReason:'계획이다.', contentChecked:true}, '발언만 확인'],
  ['대변인은 이용자가 지난달 420명이었다고 말했다.', {status:'attribution', sourceIds:['briefing'], contentStatus:'unverified'}, '남은 문장'],
  ['시가 3억 원을 쓴 것은 지나친 결정이다.',
    {status:'mixed', sourceIds:['accounts'], factSpan:'시가 3억 원을 쓴 것은', opinionSpan:'지나친 결정이다'}, '일부만 확인'],
  ['새 산책로는 아름답다.', {status:'opinion'}, '의견'],
  ['산책로 만족도는 전국에서 가장 높다.', {status:'held', reason:'다른 도시의 조사가 필요하다.'}, '남은 문장'],
  ['공사는 5월에 시작했고, 관리 인력은 여섯 명이다.', {status:'partial', sourceIds:['accounts'], factSpan:'공사는 5월에 시작했고'}, '남은 문장'],
  ['관리 인력은 6명이다.', {status:'contradicted', sourceIds:['accounts']}, '원자료와 충돌'],
  ['다음 구간은 내년에 문을 연다.', null, '남은 문장'],
  ['사진=가람시청 제공', {status:'no-claim'}, '확인할 주장 없음'],
  ['대변인은 “벤치는 30개”라고 말했다.', {status:'attribution', contentStatus:'supported', ...verified}, '발언과 내용 확인'],
  ['대변인은 “관리 인력은 6명이다”라고 말했다.', {status:'attribution', contentStatus:'contradicted', ...verified}, '발언 내용 충돌']
];
const article = cases.map(([text]) => text).join('\n');
const answers = {affected:'강변에 사는 주민', absent:'', source:'주민 설명회 기록', skipped:false};
// Sentence 3 was judged before the notice came in.
function receipts() {
  const early = engine.prepare(article, sources.slice(0, -1)).rows, now = engine.prepare(article, sources).rows;
  return cases.flatMap(([, decision], i) => decision ? [engine.decide((i === 2 ? early : now)[i],
    {sourceIds:[], reason:'자료와 대조했다.', acknowledged:true, ...decision}, i === 2 ? sources.slice(0, -1) : sources)] : []);
}
const full = () => work(article, sources, {receipts:receipts(), missingViews:answers, articleDate:'2026-05-03'});

// What stands in the summary on the page, line by line.
const shown = p => [...p.el('result-summary').querySelectorAll('h4, p, .status-group')].map(line =>
  line.className === 'status-group' ? [...line.children].map(count => count.textContent).join(' · ') : line.textContent);
// The same part of a text file, and the part after it.
function split(text) {
  const lines = text.split('\n'), start = lines.indexOf('요약'), end = lines.indexOf('자세한 기록');
  assert.ok(start > 0 && end > start, text);
  return {head:lines.slice(0, start), summary:lines.slice(start + 1, end).filter(Boolean), rest:lines.slice(end + 1)};
}
const summaryOf = async (p, button = 'export-report') => split(await p.file(button)).summary;
const counts = lines => Object.fromEntries(lines.find(line => /남은 문장 \d+$/u.test(line)).split(' · ')
  .map(part => [part.replace(/(\(.+\))? \d+$/u, ''), Number(part.match(/\d+$/u)[0])]));

test('결과 화면과 TXT는 같은 요약으로 시작하고, 정해진 순서대로 적는다', async t => {
  const p = open(t);
  await load(p, full());
  const expected = [
    '첫 줄 · 가람시, 강변 산책로 열어', '기사 날짜 · 2026-05-03',
    '문장 14개',
    '사실 확인 1 · 발언과 내용 확인 1 · 발언만 확인 1 · 발언 내용 충돌 1 · 일부만 확인(사실과 평가 분리) 1 · 정정 1 · 원자료와 충돌 1 · 의견 1 · 확인할 주장 없음 1 · 남은 문장 5',
    '발언과 내용 확인 (13번) · 그렇게 말했다는 것과 말한 내용을 서로 다른 자료로 확인했습니다.',
    '발언만 확인 (4번) · 그렇게 말했다는 것만 확인했습니다. 말한 내용은 의견이나 전망입니다.',
    '발언 내용 충돌 (14번) · 말은 그대로 옮겼지만 말한 내용이 원자료와 어긋납니다.',
    '일부만 확인 (6번) · 사실을 적은 부분만 확인했습니다. 나머지는 의견이나 평가입니다.',
    '정정 1개', '바꿀 문구까지 원자료와 대조한 문장입니다. 기사에 반영했다는 뜻은 아니어서 아래 ‘추가 확인’ 개수에도 들어 있습니다.',
    '2번', '원문 · 개장식 참여자는 50명이었다.', '수정 문구 · 개장식 참여자는 51명이었다.', '근거 · 개장식 명부 · 확정본 · 1쪽',
    '원자료와 충돌 1개', '원자료와 어긋난다고 판단했고, 바꿀 문구는 적지 않은 문장입니다. 판단은 끝났지만 기사를 고쳐야 하므로 아래 ‘추가 확인’ 개수에도 들어 있습니다.',
    '10번', '원문 · ' + cases[9][0], '판단 이유 · 자료와 대조했다.', '근거 · 결산표 · 확정본 · 1쪽',
    '남은 문장 5개', '아직 확인이 끝나지 않았습니다.',
    '5번 · 발언 귀속 확인 · 내용 미확인', cases[4][0], '8번 · 판단 보류', cases[7][0],
    '9번 · 일부 확인 · 나머지 보류', cases[8][0], '남은 구절 · , 관리 인력은 여섯 명이다.',
    '미검토 · 1, 11번',
    '빠진 관점', '이 기사로 누가 영향을 받나요? 강변에 사는 주민', '그중 누구의 입장이 기사에 없나요? 답하지 않음',
    '그 입장을 확인할 자료는 무엇인가요? 주민 설명회 기록',
    '다시 볼 판단 1개 · 3번', '위 개수에 이미 들어 있는 문장입니다. 판단한 뒤에 자료가 추가되거나 바뀌었는데 아직 다시 보지 않았습니다.',
    '발췌에서 찾지 못한 수치가 있는 문장 4개 · 2, 9, 10, 14번',
    '다른 항목·연도 옆에 있거나 다르게 적힌 수치도 셉니다. 이것만으로 틀렸다고 할 수는 없습니다. 어떤 수치인지는 아래 자세한 기록에 적었습니다.'
  ];
  assert.deepEqual(shown(p), expected);
  const text = split(await p.file('export-report'));
  assert.deepEqual(text.head, ['기사 팩트체크 검토 결과', '검토자가 입력한 판단 기록', '화면 버전 ' + p.text('version'), '']);
  assert.deepEqual(text.summary, expected);
  // On the page the summary stands before everything else of the result.
  const panel = [...p.el('result-panel').children].filter(part => !part.hidden);
  assert.deepEqual(panel.slice(0, 2).map(part => part.id || part.className), ['mast', 'result-summary']);
});

test('나눠 센 수를 모두 더하면 문장 수와 같고, 각 문장은 한 곳에만 들어간다', async t => {
  const p = open(t), all = receipts();
  await load(p, full());
  const total = counts(shown(p));
  assert.equal(Object.values(total).reduce((a, b) => a + b), cases.length);
  for (const name of Object.keys(total)) assert.equal(total[name], cases.filter(([, , count]) => count === name).length, name);
  // Each verdict alone adds to its own count and takes one from the open sentences.
  const judged = cases.map((entry, i) => [i, entry]).filter(([, [, decision]]) => decision);
  for (const [n, [i, [text, , name]]] of judged.entries()) {
    await load(p, work(article, sources, {receipts:[all[n]]}));
    const now = counts(shown(p));
    assert.equal(Object.values(now).reduce((a, b) => a + b), cases.length, text);
    assert.deepEqual(Object.keys(now).filter(key => now[key] && key !== '남은 문장'), name === '남은 문장' ? [] : [name], String(i + 1));
  }
});

test('요약 뒤의 기록은 전과 같은 글이고, 수치 안내는 화면의 문장별 기록에도 있다', async t => {
  const p = open(t);
  await load(p, full());
  const {rest} = split(await p.file('export-report'));
  assert.deepEqual(rest.slice(0, 5), [p.text('result-scope'), p.text('coverage-limit'), p.text('counts'),
    [...p.el('result-counts').children].slice(0, -1).map(count => count.textContent).join(' · '), '']);
  assert.match(rest[5], /^기사 평가 · /);
  const record = rest.join('\n').split('\n2. ')[1].split('\n\n3. ')[0].split('\n');
  assert.deepEqual(record.filter(line => !line.startsWith('기록 시각')), ['원자료와 충돌', cases[1][0],
    '근거와 대조한 수정 문구 · 개장식 참여자는 51명이었다.', '판단 이유 · 자료와 대조했다.',
    '근거 · 개장식 명부 · 확정본 · 1쪽', roll.url, '> ' + roll.excerpt,
    '선택한 발췌에서 찾지 못한 수치 · 50명', '이것만으로 틀렸다고 할 수는 없습니다. 같은 항목의 수치와 증감 방향을 원자료에서 확인하세요.']);
  assert.match(p.record(2).textContent, /선택한 발췌에서 찾지 못한 수치 · 50명이것만으로 틀렸다고/);
  assert.match(p.record(14).textContent, /내용 근거 · 선택한 발췌에서 찾지 못한 수치 · 6명/);
  assert.doesNotMatch(p.record(3).textContent, /찾지 못한 수치/);
  // The page and the file name the same sentences.
  const noted = cases.flatMap((_, i) => /찾지 못한 수치/.test(p.record(i + 1).textContent) ? [i + 1] : []);
  assert.deepEqual(noted, [2, 9, 10, 14]);
});

test('공유본의 요약에는 첫 줄과 기사 문장 대신 위치를 적는다', async t => {
  const p = open(t);
  await load(p, full());
  const text = await p.file('export-share-report'), {head, summary} = split(text);
  assert.match(head[3], /^공유본 · /);
  assert.match(p.text('share-report'), /기사 날짜는 그대로 실립니다/);
  for (const [sentence] of cases) assert.ok(!text.includes(sentence), sentence);
  assert.ok(!summary.some(line => line.startsWith('첫 줄')));
  assert.equal(summary[0], '기사 날짜 · 2026-05-03');
  const at = article.indexOf(cases[1][0]) + 1, place = '원문 글자 위치 · ' + at + '~' + (at + cases[1][0].length - 1);
  assert.deepEqual(summary.slice(summary.indexOf('2번'), summary.indexOf('2번') + 4),
    ['2번', place, '수정 문구 · 개장식 참여자는 51명이었다.', '근거 · 개장식 명부 · 확정본 · 1쪽']);
  // The same place stands in the record of the sentence.
  assert.match(text, new RegExp('\\n2\\. 원자료와 충돌\\n' + place + '\\n'));
  assert.ok(summary.includes('남은 구절 · 구간 안 13번째~28번째 글자'));
  assert.deepEqual(counts(summary), counts(shown(p)));
});

test('원자료와 충돌한 문장과 2단계 이상으로 평가한 기준을 요약에 적고, 완료율과 같은 뜻으로 센다', async t => {
  const p = open(t), text = '개장식 참여자는 60명이었다.\n조성 예산은 3억 원이다.', reason = '참여자를 부풀린 제목이다.';
  await load(p, work(text, sources));
  p.judge({status:'contradicted', sources:['roll'], reason:'명부에는 51명이다.'});
  p.judge({status:'fact', sources:['accounts']});
  assert.deepEqual(counts(shown(p)), {'사실 확인':1, '발언만 확인':0, '일부만 확인':0, 정정:0, '원자료와 충돌':1, 의견:0, '확인할 주장 없음':0, '남은 문장':0});
  assert.match(await p.file('export-report'), /판정 완료율 100% \(2\/2\)/);
  assert.ok(!shown(p).some(line => /^남은 문장 \d+개|끝나지 않았습니다|단계/u.test(line)));
  const {rows} = engine.prepare(text, sources);
  const rate = (id, level) => {
    const form = p.el('article-rubric').querySelector('[data-section="dim-' + id + '"] form');
    const field = name => [...form.querySelectorAll('label')].find(label => label.textContent.startsWith(name)).querySelector('select, textarea, input');
    for (const [name, value] of [['판정 단계', level], ['대조할 기사 구간', rows[0].id], ['평가에 사용한 기사 구절', '참여자는 60명'],
      ['원자료와 확인 위치', 'roll'], ['대조한 원자료 구절', '참여자 51명'], ['판단 이유', reason], ['이 차이가 독자의', '행사 규모를 크게 받아들인다.']]) {
      field(name).value = value;
      field(name).dispatchEvent(new p.w.Event('input', {bubbles:true}));
      field(name).dispatchEvent(new p.w.Event('change', {bubbles:true}));
    }
    form.requestSubmit();
    assert.match(p.text('article-rubric'), new RegExp(level + '단계 · '));
  };
  const severe = () => shown(p).filter(line => /단계/u.test(line)), ending = ' · 기사 구절 1번 · 판단 이유 · ' + reason;
  rate('omission', '1');
  assert.deepEqual(severe(), []);
  [...p.el('article-rubric').querySelectorAll('[data-section="dim-omission"] button')].find(button => button.textContent === '이 판단 수정').click();
  rate('omission', '3');
  const line = '근거 선택과 맥락 누락 · 3단계 · 핵심 결론 왜곡' + ending;
  assert.deepEqual(severe(), ['기사 평가에서 2단계 이상 1개', line]);
  rate('wording', '2');
  assert.deepEqual(severe(), ['기사 평가에서 2단계 이상 2개', '표현과 발언 귀속 · 2단계 · 중요한 왜곡' + ending, line]);
  for (const button of ['export-report', 'export-share-report']) {
    const summary = await summaryOf(p, button);
    assert.ok(summary.includes(line) && summary.includes('원자료와 충돌 1개') && summary.includes('판단 이유 · 명부에는 51명이다.'), button);
    assert.deepEqual(counts(summary), counts(shown(p)));
  }
  assert.ok(!(await summaryOf(p, 'export-share-report')).join('\n').includes('60명'));
  // A rating that no longer fits the verdicts is not in the result, so not in the summary either.
  p.row(2);
  p.set('reason', '결산표를 다시 보는 중이다.');
  assert.ok(!shown(p).some(text => /단계/u.test(text)));
});

test('아무 문장도 판단하지 않았으면 확인한 문장이 없다고 적고 완료라고 하지 않는다', async t => {
  const p = open(t);
  p.start('참여자는 50명이다.\n예산은 3억 원이다.\n회의는 다음 달에 열린다.');
  const lines = shown(p);
  assert.deepEqual(lines, ['첫 줄 · 참여자는 50명이다.', '기사 날짜 · 적지 않음', '문장 3개',
    '사실 확인 0 · 발언만 확인 0 · 일부만 확인(사실과 평가 분리) 0 · 정정 0 · 의견 0 · 확인할 주장 없음 0 · 남은 문장 3', '아직 확인한 문장이 없습니다.',
    '남은 문장 3개', '미검토 · 1~3번', '빠진 관점 · 답하지 않음']);
  assert.deepEqual(await summaryOf(p), lines);
  assert.doesNotMatch(lines.join('\n') + p.text('result-tag'), /완료/);
});

test('판단을 고치는 동안에는 그 문장을 남은 문장에 세고, 다 끝나도 다시 볼 판단은 요약에 남는다', async t => {
  const p = open(t);
  await load(p, work('참여자는 51명이다.\n새 산책로는 아름답다.', [roll]));
  p.judge({status:'fact', sources:['roll']});
  p.judge({status:'opinion'});
  assert.equal(p.text('result-tag'), '문장 검토 완료');
  assert.ok(!shown(p).some(line => /^남은 문장|^다시 볼|아직 확인한/u.test(line)));
  p.addSource(notice);
  assert.ok(shown(p).includes('다시 볼 판단 2개 · 1, 2번'));
  p.row(1);
  p.set('reason', '명부를 다시 보았다.');
  assert.ok(shown(p).includes('판단 작성 중 · 1번'));
  assert.ok(shown(p).includes('다시 볼 판단 1개 · 2번'));
  assert.equal(counts(shown(p))['남은 문장'], 1);
  assert.deepEqual(await summaryOf(p), shown(p));
  p.row(2);
  p.click('sign-again');
  assert.ok(!shown(p).some(line => line.startsWith('다시 볼')));
});

test('쓰다 만 판단과 손대지 않은 문장을 나누어 적는다', async t => {
  const p = open(t);
  p.start('참여자는 51명이다.\n예산은 3억 원이다.\n회의는 6월에 열린다.');
  p.row(2);
  p.set('reason', '결산표를 찾는 중이다.');
  assert.deepEqual(shown(p).slice(-4, -1), ['남은 문장 3개', '판단 작성 중 · 2번', '미검토 · 1, 3번']);
  assert.deepEqual(await summaryOf(p), shown(p));
});

test('기사 날짜는 적은 그대로 저장되고, 본문에서 날짜를 가져오지 않는다', async t => {
  const p = open(t);
  assert.deepEqual([p.el('article-date').labels[0].textContent, p.el('article-date').required, p.el('article-date').value], ['기사 날짜 (선택)', false, '']);
  p.start('2026년 5월 3일 산책로가 열렸다.');
  assert.equal(p.el('article-date').value, '');
  assert.equal(shown(p)[1], '기사 날짜 · 적지 않음');
  assert.ok(!Object.hasOwn(await p.work(), 'articleDate'));
  p.set('article-date', '2026-05-04 지면 12면');
  assert.equal(shown(p)[1], '기사 날짜 · 2026-05-04 지면 12면');
  const saved = await p.work();
  assert.equal(saved.articleDate, '2026-05-04 지면 12면');
  const q = open(t);
  await load(q, saved);
  assert.equal(q.el('article-date').value, '2026-05-04 지면 12면');
  assert.equal((await summaryOf(q))[1], '기사 날짜 · 2026-05-04 지면 12면');
  // A corrected article is still the same work. Another work starts without the date.
  q.start('2026년 5월 3일 산책로가 문을 열었다.');
  assert.equal(q.el('article-date').value, '2026-05-04 지면 12면');
  q.click('load-demo');
  assert.equal(q.el('article-date').value, '');
});

test('아주 다른 기사로 바꾸면 날짜와 답이 남아 있다고 알린다', t => {
  const p = open(t), told = /이전 기사의 문장이 없습니다/;
  p.start('도서관이 문을 열었다.\n좌석은 120석이다.');
  p.set('article-date', '2026-04-20');
  p.start('도서관이 문을 열었다.\n좌석은 130석이다.');
  assert.doesNotMatch(p.text('review-status'), told);
  p.start('올겨울 첫 한파주의보가 내려졌다.');
  assert.match(p.text('review-status'), /남아 있는 기사 날짜도 고치세요/);
  assert.equal(p.el('article-date').value, '2026-04-20');
  p.set('article-date', '');
  p.set('views-affected', '도서관 이용자');
  p.start('시장이 문을 닫았다.');
  assert.match(p.text('review-status'), /남아 있는 빠진 관점의 답도 고치세요/);
  p.set('article-date', '2026-04-21');
  p.start('다리가 놓였다.');
  assert.match(p.text('review-status'), /기사 날짜와 빠진 관점의 답도 고치세요/);
  const q = open(t);
  q.start('도서관이 문을 열었다.');
  q.start('시장이 문을 닫았다.');
  assert.doesNotMatch(q.text('review-status'), told);
});

test('날짜만 적힌 파일도 이어받을지 묻고, 거절하면 날짜를 비운다', async t => {
  const saved = work('참여자는 50명이다.', [roll], {articleDate:'2026-04-20'});
  const p = open(t);
  assert.equal((await load(p, saved, false)).length, 1);
  assert.equal(p.el('article-date').value, '');
  const q = open(t);
  assert.match((await load(q, saved))[0], /기사 날짜를 복원합니다/);
  assert.equal(q.el('article-date').value, '2026-04-20');
});

test('일부 확인에서 남은 구절은 앞뒤 빈칸 없이 적는다', async t => {
  const p = open(t);
  p.start('예산은 3억 원으로 늘었고 관리 인력은 여섯 명이다.');
  p.addSource(accounts);
  p.judge({status:'partial', sources:[p.boxes('row-sources')[0].value], 'fact-span':'예산은 3억 원으로 늘었고'});
  assert.ok(shown(p).includes('남은 구절 · 관리 인력은 여섯 명이다.'), shown(p).join('\n') + p.text('review-status'));
  assert.ok((await summaryOf(p, 'export-share-report')).includes('남은 구절 · 구간 안 16번째~29번째 글자'));
});

test('말의 내용을 센 줄은 어느 판단에 대한 것인지 적는다', async t => {
  const p = open(t);
  await load(p, full());
  assert.match(p.text('result-counts'), /‘발언 귀속 확인’ 가운데 내용 미확인 1개 · 의견\/전망 1개 · 별도 근거 지지 1개 · 내용 충돌 1개/);
});

test('날짜만 적은 창도 작업으로 다루어 묻지 않고 지우지 않는다', async t => {
  const p = open(t), asked = [];
  p.set('article-date', '2026-05-03');
  const saved = await p.work();
  assert.equal(saved.articleDate, '2026-05-03');
  p.w.confirm = text => { asked.push(text); return false; };
  p.click('load-demo');
  assert.equal(asked.length, 1);
  assert.equal(p.el('article-date').value, '2026-05-03');
});

test('날짜와 빠진 관점이 없던 예전 파일과 날짜 형식이 다른 파일도 열린다', async t => {
  const p = open(t);
  for (const extra of [{}, {articleDate:7}, {articleDate:null}, {articleDate:['2026']}, {articleDate:'  '}]) {
    await load(p, work('참여자는 50명이다.', [roll], extra));
    const lines = await summaryOf(p);
    assert.deepEqual(lines, shown(p));
    assert.equal(lines[1], '기사 날짜 · 적지 않음');
    assert.equal(lines.at(-1), '빠진 관점 · 답하지 않음');
    assert.ok(!Object.hasOwn(await p.work(), 'articleDate'));
  }
});

test('독립 평가용 파일, 수정본과 블라인드 배포본에는 날짜가 없고, 블라인드 평가에서는 묻지 않는다', async t => {
  const p = open(t);
  await load(p, full());
  assert.ok(!(await p.file('save-review-input')).includes('2026-05-03'));
  p.el('revision-choices').querySelector('input').click();
  const revision = await p.file('download-revision');
  assert.ok(!revision.includes('2026-05-03'));
  const packs = JSON.stringify(await blind.prepare(await p.work(), {...JSON.parse(revision), articleDate:'2026-05-03'}));
  assert.ok(packs.includes('pairId') && !packs.includes('2026-05-03'));
  const blindReview = {pairId:'0123456789abcdef0123456789abcdef', slot:'A'};
  await load(p, {...full(), blindReview});
  assert.equal(p.el('article-date').value, '');
  assert.ok(p.el('article-date').closest('[hidden]'));
  assert.ok(!shown(p).some(line => /^기사 날짜|^빠진 관점/u.test(line)));
  assert.equal(shown(p)[0], '첫 줄 · 가람시, 강변 산책로 열어');
  assert.ok(!Object.hasOwn(await p.work(), 'articleDate'));
  // The other person's work without the judgments brings no date either.
  const q = open(t);
  q.w.confirm = () => false;
  await load(q, full(), false);
  assert.equal(q.el('article-date').value, '');
  assert.equal(counts(shown(q))['남은 문장'], cases.length);
});

test('예전 파일에서 연결하지 못한 판단의 수를 요약에 남긴다', async t => {
  const p = open(t), old = full(), at = old.receipts.findIndex(receipt => receipt.status === 'opinion');
  old.receipts[at] = {...old.receipts[at], articleBinding:'0'.repeat(64)};
  await load(p, old);
  assert.match(p.text('file-status'), /이전 판단 1개/);
  const line = '연결하지 못한 예전 기록 · 이전 판단 1개';
  assert.ok(shown(p).includes(line));
  assert.equal(counts(shown(p)).의견, 0);
  assert.equal(Object.values(counts(shown(p))).reduce((a, b) => a + b), cases.length);
  for (const button of ['export-report', 'export-share-report']) assert.ok((await summaryOf(p, button)).includes(line), button);
  // The count belongs to the file that was opened, not to the next text or the next file.
  p.start(article + '\n끝맺는 문장은 새로 썼다.');
  assert.ok(!shown(p).some(text => text.startsWith('연결하지 못한')));
  await load(p, full());
  assert.ok(!shown(p).some(text => text.startsWith('연결하지 못한')));
});

test('긴 첫 줄은 줄이고 줄였다는 표시를 남긴다', t => {
  const p = open(t), long = '😀' + '산책로 '.repeat(60) + '열렸다.';
  p.start('\n  \n' + long + '\n둘째 줄이다.');
  const [first] = shown(p);
  assert.equal(first, '첫 줄 · ' + Array.from(long).slice(0, 100).join('').trimEnd() + '…');
});

test('인쇄하면 요약이 먼저 나온다', t => {
  const p = open(t);
  const print = [...p.doc.styleSheets].flatMap(sheet => [...sheet.cssRules]).filter(rule => rule.media?.mediaText === 'print')
    .flatMap(rule => [...rule.cssRules]);
  const style = selector => print.filter(rule => rule.selectorText?.split(',').some(part => part.trim() === selector));
  assert.ok(style('#workspace').some(rule => rule.style.display === 'flex'));
  assert.ok(style('#result-panel').some(rule => Number(rule.style.order) < 0));
  for (const id of ['#result-summary', '#result-views', '#result-demo']) {
    assert.ok(!style(id).some(rule => rule.style.display === 'none'), id);
  }
});

test('시간을 재는 측정 화면에는 요약도 날짜 칸도 없고, 결과는 전과 같다', async t => {
  const frame = study(t, article, sources), field = open(t, '?field=1');
  assert.ok(field.el('article-date').closest('[hidden]'));
  assert.deepEqual([open(t), frame, field].map(p => p.el('licenses').hidden), [false, true, true]);
  await load(field, work(article, sources));
  for (const p of [frame, field]) {
    assert.ok(p.el('article-date').closest('[hidden]'));
    assert.ok(p.el('result-summary').hidden);
    assert.deepEqual(shown(p), []);
  }
  const lines = (await field.file('export-report')).split('\n');
  assert.deepEqual(lines.slice(0, 3), ['기사 팩트체크 검토 결과', '검토자가 입력한 판단 기록', field.text('result-scope')]);
  assert.ok(!lines.includes('요약') && !lines.includes('자세한 기록'));
});
