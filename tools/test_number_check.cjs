const {test} = require('node:test');
const assert = require('node:assert/strict');
const {articleYear, numberCheck, unsupportedNumbers} = require('../docs/reader/factcheck-engine.js');

// All sentences and excerpts here are invented.
const notes = (sentence, ...excerpts) =>
  unsupportedNumbers(sentence, excerpts).map(({text, reason}) => `${text} ${reason}`);
const how = (sentence, ...excerpts) => numberCheck(sentence, excerpts).calculated.map(({how}) => how);

test('발췌에 없는 수치만 이유와 위치를 붙여 돌려준다', () => {
  const sentence = '참여자는 50명이다.';
  assert.deepEqual(numberCheck(sentence, ['참여자 40명']),
    {unsupported: [{start: 5, end: 8, text: '50명', reason: 'missing'}], calculated: []});
  assert.deepEqual(unsupportedNumbers(sentence, ['참여자 40명']), numberCheck(sentence, ['참여자 40명']).unsupported);
  assert.deepEqual(numberCheck(sentence, ['참여자 50명']), {unsupported: [], calculated: []});
});

test('발췌가 없거나 비어 있으면 아무 말도 하지 않는다', () => {
  const none = {unsupported: [], calculated: []};
  assert.deepEqual(numberCheck('참여자는 50명이다.'), none);
  assert.deepEqual(numberCheck('참여자는 50명이다.', []), none);
  assert.deepEqual(numberCheck('참여자는 50명이다.', ['', ' \n']), none);
  assert.deepEqual(numberCheck('', ['참여자 40명']), none);
});

test('위치는 이모지와 전각 숫자가 있어도 화면의 글자 위치와 같다', () => {
  const sentence = '😀 참여자는 ５０명, 예산은 3억 원이다.';
  const found = unsupportedNumbers(sentence, ['참여자 40명, 예산 2억 원']);
  assert.deepEqual(found.map(note => note.text), ['５０명', '3억 원']);
  for (const note of found) assert.equal(sentence.slice(note.start, note.end), note.text);
});

test('작은 숫자로 적은 각주 번호와 지수는 수치에 붙이지 않는다', () => {
  const page = '상담원은 310¹⁾명이고 버스는 7³대다. 고용률은 61.4²%, 터는 10³㎡다. 옛 버스는 73대다.';
  const marked = page.replace(' 옛 버스는 73대다.', '');
  for (const right of ['상담원은 310명이다.', '버스는 7대다.', '고용률은 61.4%다.']) assert.deepEqual(notes(right, marked), [], right);
  assert.deepEqual(['상담원은 3101명이다.', '버스는 73대다.', '고용률은 61.42%다.', '터는 103㎡다.'].map(wrong => notes(wrong, marked)),
    [['3101명 missing'], ['73대 missing'], ['61.42% missing'], ['103㎡ missing']]);
  assert.deepEqual(notes('버스는 73대다.', page), []);
  // A note can also stand between a figure and 억 or 만. A raised digit behind 10 is a power.
  for (const [excerpt, right, wrong] of [['사업비는 71⁴억 원이다.', '71억 원', '71원'], ['사업비는 71¹⁾억 원이다.', '71억 원', '714억 원'],
    ['관객은 12³만 명이다.', '12만 명', '12명'], ['세포는 10⁶개다.', '10개', '106개']]) {
    const say = value => notes(excerpt.replace(/\d.*(?=[이]?다\.$)/, value), excerpt);
    assert.deepEqual(say(right), [], excerpt);
    assert.deepEqual(say(wrong), [wrong + ' missing'], excerpt);
  }
});

test('단위·표기·반올림이 달라도 같은 값이면 찾은 것으로 본다', () => {
  assert.deepEqual(notes('예산은 38억 원이다.', '(단위: 백만원)\n예산 3,800'), []);
  assert.deepEqual(notes('804만 5천여 명이 탔다.', '승객 8,045,120명'), []);
  assert.deepEqual(notes('회의는 오후 3시 30분에 열렸다.', '15:30 개회'), []);
  assert.deepEqual(notes('지원 대상은 세 곳이다.', '대상 3개소'), []);
  assert.deepEqual(notes('3∼5만 명이 찾았다.', '방문객 3만 명 ~ 5만 명'), []);
});

test('다른 단위, 다른 항목, 다른 조항, 없는 연도를 구분한다', () => {
  assert.deepEqual(notes('찬성률은 4% 올랐다.', '찬성률 57%에서 61%로 4%p 상승'), ['4% unit']);
  assert.deepEqual(notes('해솔읍 신청자는 41명이다.', '신청: 해솔읍 63명, 누리읍 41명'), ['41명 other-item']);
  assert.deepEqual(notes('조례 제12조에 있다.', '조례 제13조(지원)'), ['12조 label']);
  assert.deepEqual(notes('2025년 참여자는 40명이다.', '참여자 40명'), ['2025년 no-year']);
});

test('두 수로 계산되는 값은 식을 보여 준다', () => {
  const homes = '가동 52억 원, 나동 47억 원';
  assert.deepEqual(how('격차는 5억 원이다.', homes), ['52억 원 - 47억 원 = 5억 원']);
  assert.deepEqual(notes('격차는 5억 원이다.', homes), []);
  assert.deepEqual(notes('격차는 6억 원이다.', homes), ['6억 원 missing']);
  assert.deepEqual(how('격차는 5억 원이다.', '가동 52억 원', '나동 47억 원'), ['52억 원 - 47억 원 = 5억 원']);
});

test('방향, 기준, 부호가 맞을 때만 계산으로 확인한다', () => {
  const budget = '지원액 2024년 40억 원, 2025년 50억 원';
  assert.deepEqual(how('지원액은 25% 늘었다.', budget), ['(50억 원(2025년) - 40억 원(2024년)) ÷ 40억 원(2024년) = 25%']);
  for (const [sentence, excerpt, note] of [
    ['지원액은 10억 원 줄었다.', budget, '10억 원 missing'],
    ['지원액은 20% 늘었다.', budget, '20% missing'],
    ['성장률은 0.5%포인트 올랐다.', '성장률 1분기 -0.3%, 2분기 0.8%', '0.5%포인트 missing'],
    ['빈집은 지난해보다 7채 줄었다.', '빈집: 2023년 65채, 2024년 58채, 2025년 54채', '7채 missing'],
  ]) {
    assert.deepEqual(notes(sentence, excerpt), [note], sentence);
    assert.deepEqual(how(sentence, excerpt), [], sentence);
  }
});

test('쉼표와 날짜를 세거나 관계없는 두 수를 묶지 않는다', () => {
  for (const [sentence, excerpt, note] of [
    ['부상자는 3명이다.', '창고, 식당, 기숙사로 번져 9명 부상', '3명 missing'],
    ['부상자는 2명이다.', '4월 2일과 4월 7일 사고로 6명이 다쳤다.', '2명 missing'],
    ['해솔읍의 선정 비율은 30%다.', '읍면 | 신청 | 선정\n해솔읍 | 150명 | 60명\n누리읍 | 250명 | 75명', '30% missing'],
    ['네 구의 합계는 80명이다.', '가구 10명, 나구 20명, 다구 30명, 라구 50명', '80명 missing'],
    ['전시는 2주간 열린다.', '2026. 6. 1. ~ 6. 8.', '2주간 missing'],
  ]) {
    assert.deepEqual(notes(sentence, excerpt), [note], sentence);
    assert.deepEqual(how(sentence, excerpt), [], sentence);
  }
});

test('두 단위가 함께 적힌 표와 관공서식 날짜를 읽는다', () => {
  const table = '(단위: 백만원, %)\n구분 | 2023년 | 2024년\n지원액 | 5,200 | 6,100\n집행률 | 88.4 | 91.7';
  assert.deepEqual(notes('지원액은 61억 원이다.', table), []);
  assert.deepEqual(notes('2023년 집행률은 88.4%다.', table), []);
  assert.deepEqual(notes('축제는 4월 9일부터 11일까지 열린다.', '2026. 4. 9.(목) ~ 11.(토)'), []);
  assert.deepEqual(notes('2분기 성장률은 0.7%다.', '2025년 2/4분기 0.7%'), []);
  assert.deepEqual(notes('9월 이용률은 53%다.', '이용률(%) 9월 53, 10월 59'), []);
  assert.deepEqual(notes('요금은 만 5천 원이다.', '5,000원'), ['만 5천 원 missing']);
});

test('발췌의 순서와 길이가 답을 바꾸지 않는다', () => {
  const rows = Array.from({length: 35}, (_, i) => `읍면${i} ${100 + i * 3}명 ${20 + i}명`).join('\n');
  const homes = '가동 52억 원, 나동 47억 원';
  for (const excerpts of [[rows, homes], [homes, rows]])
    assert.deepEqual(how('격차는 5억 원이다.', ...excerpts), ['52억 원 - 47억 원 = 5억 원']);
});

test('이름에 든 숫자와 확실하지 않은 수치는 건너뛴다', () => {
  for (const sentence of ['코로나19 이후 늘었다.', '문의는 02-123-4567로 하면 된다.', 'G20 회의가 열렸다.',
    '5·18 민주화운동을 기렸다.', '한 명도 오지 않았다.', '두세 명이 남았다.'])
    assert.deepEqual(notes(sentence, '참여자 40명'), [], sentence);
});

test('아주 긴 숫자와 긴 글도 읽는다', () => {
  assert.doesNotThrow(() => numberCheck(`번호는 ${'9'.repeat(100000)}이다.`, ['참여자 40명']));
  const table = Array.from({length: 3000}, (_, i) => `읍면 ${i * 7}명`).join('\n');
  const start = Date.now();
  assert.deepEqual(notes('해솔읍 신청자는 5명이다.', table), ['5명 missing']);
  assert.ok(Date.now() - start < 5000);
});

test('300자 문장과 200 KB 글도 1초 안에 비교한다', () => {
  const line = i => `읍면 ${i}번 신청자는 ${i * 7}명이고 예산은 ${i % 97}억 원이다. `;
  let prose = '';
  for (let i = 0; Buffer.byteLength(prose) < 200000; i += 1) prose += line(i);
  const sentence = '신청자는 1,234명으로 전년보다 12.3% 늘었고 예산은 모두 38억 원으로 3억 원 줄었다. '.repeat(6).slice(0, 300);
  numberCheck(sentence, ['신청자 40명']);
  // The best of three runs, because other work can run on the same machine.
  const times = [1, 2, 3].map(() => {
    const start = process.cpuUsage();
    numberCheck(sentence, [prose]);
    const {user, system} = process.cpuUsage(start);
    return (user + system) / 1000;
  });
  assert.ok(Math.min(...times) < 1000, `${times} ms`);
});

const visitors = '구분 | 2024년 | 2025년 | 2026년\n관광객(만 명) | 150 | 181 | 200\n예산(억 원) | 47 | 52 | 61';
test('기사 날짜를 주면 문장의 지난해와 올해가 몇 년인지 따진다', () => {
  const dated = (sentence, date) => numberCheck(sentence, [visitors], date).unsupported.map(({text, reason, year}) => [text, reason, year]);
  assert.deepEqual(numberCheck('지난해 관광객은 150만 명이었다.', [visitors], '2026-05-04'),
    {unsupported: [{start: 9, end: 15, text: '150만 명', reason: 'other-year', year: '2025년', found: '2024년'}], calculated: []});
  assert.deepEqual(dated('지난해 관광객은 150만 명이었다.', '2025-05-04'), []);
  assert.deepEqual(dated('지난해 관광객은 181만 명이었다.', '2026-05-04'), []);
  // A calculation for another year is no support.
  const budget = '올해 예산은 52억 원으로 지난해보다 5억 원 늘었다.';
  assert.deepEqual(numberCheck(budget, [visitors]).calculated.map(({text}) => text), ['5억 원']);
  assert.deepEqual(dated(budget, '2026-05-04'), [['52억 원', 'other-year', '2026년'], ['5억 원', 'other-year', '2026년']]);
  assert.deepEqual(numberCheck(budget, [visitors], '2026-05-04').calculated, []);
  assert.deepEqual(numberCheck('지난해 예산은 전년보다 9억 원 늘었다.', [visitors], '2026-05-04').unsupported,
    [{start: 13, end: 17, text: '9억 원', reason: 'other-year', year: '2025년', found: '2026년', how: '61억 원(2026년) - 52억 원(2025년) = 9억 원'}]);
});

test('기사 날짜가 없거나 연월일이 아니면 날짜를 주지 않은 때와 답이 같다', () => {
  const sentence = '올해 예산은 52억 원으로 지난해보다 5억 원 늘었다.', plain = numberCheck(sentence, [visitors]);
  assert.equal(plain.calculated.length, 1);
  for (const date of [undefined, null, '', '2026', '2026-05', '5월 4일', '20260504', '26-05-04', '2026-02-30', '2026-13-01', '어제']) {
    assert.equal(articleYear(date), null, String(date));
    assert.deepEqual(numberCheck(sentence, [visitors], date), plain, String(date));
  }
  for (const date of ['2026-05-04', '2026.5.4.', '2026/5/4', '2026년 5월 4일', '2026-05-04 지면 12면']) assert.equal(articleYear(date), 2026, date);
});

test('신뢰구간과 p값은 계산에 쓰지 않고, 위험비는 1에서 뺀 값만 설명한다', () => {
  for (const excerpt of ['hazard ratio, 0.80; 95% confidence interval [CI], 0.72 to 0.90', '위험비 0.80(95% 신뢰구간 0.72~0.90)',
    'Death occurred in 412 of 3,010 patients in the drug group and in 503 of 3,005 in the placebo group (hazard ratio, 0.80; 95% confidence interval [CI], 0.72 to 0.90; P<0.001).',
    'A primary end-point event occurred in 569 of 8803 patients (6.5%) and in 701 of 8801 (8.0%) (hazard ratio, 0.80; 95% CI, 0.72 to 0.90; P<0.001).',
    'Death occurred in 40 patients (0.5%) in the drug group (hazard ratio, 0.80; 95% CI, 0.72 to 0.90).',
    '구분\t위험비\t95% 신뢰구간\n사망\t0.80\t0.72-0.90\n입원\t0.74\t0.60-0.88']) {
    assert.deepEqual(how('새 약은 사망 위험을 20% 낮췄다.', excerpt), ['1 - 0.80 = 20%'], excerpt);
    for (const wrong of ['10%', '11%', '15%', '60%']) {
      assert.deepEqual(notes(`새 약은 사망 위험을 ${wrong} 낮췄다.`, excerpt), [wrong + ' missing'], excerpt);
      assert.deepEqual(how(`새 약은 사망 위험을 ${wrong} 낮췄다.`, excerpt), []);
    }
  }
  // A rate, a share and a rise are no lower risk.
  for (const sentence of ['사망률은 20%였다.', '환자의 20%가 부작용을 겪었다.', '사망 위험이 20% 커졌다.']) {
    assert.deepEqual(notes(sentence, '위험비 0.80 (95% CI 0.72-0.90)'), ['20% missing'], sentence);
  }
  // What fell is no risk, or the ratio is that of another item.
  const two = '심혈관 사망의 위험비는 0.74(95% CI 0.60-0.88), 심부전 입원의 위험비는 0.91(95% CI 0.80-1.04)이었다.';
  for (const [sentence, excerpt] of [['통증이 26% 줄었다.', '위험비 0.74 (95% CI 0.60-0.88)'], ['LDL을 26% 낮췄다.', '위험비 0.74 (95% CI 0.60-0.88)'],
    ['심부전 입원을 26% 줄였다.', two], ['암 위험을 26% 낮췄다.', 'Stroke: HR 0.74 (95% CI 0.60-0.88). Cancer: HR 0.95 (95% CI 0.80-1.13).']]) {
    assert.deepEqual(notes(sentence, excerpt), ['26% missing'], sentence);
  }
  assert.deepEqual(how('심부전 입원을 9% 줄였다.', two), ['1 - 0.91 = 9%']);
  assert.deepEqual(how('격차는 2%포인트다.', '성장률 3~5%'), ['5% - 3% = 2%포인트']);
  assert.deepEqual(how('환자는 25% 줄었다.', '95% 신뢰구간에서 환자는 120명에서 90명으로 줄었다.'), ['(120명 - 90명) ÷ 120명 = 25%']);
});

test('신뢰구간의 끝 값이나 신뢰수준을 결과로 적으면 다른 항목의 수치라고 알린다', () => {
  const score = '평균 점수는 23.4점(95% 신뢰구간 21.8~25.0점)이었다.';
  for (const [sentence, excerpt, figure] of [['평균 점수는 25.0점이었다.', score, '25.0점'], ['평균 점수는 21.8점이었다.', score, '21.8점'],
    ['환자의 95%가 회복했다.', '환자의 61%가 회복했다(95% 신뢰구간 55~67).', '95%'],
    ['평균 점수는 25.0점이었다.', '구분\t수도권\t지방\n평균 점수\t23.4점\t22.1점\n95% 신뢰구간\t21.8~25.0점\t20.2~23.9점', '25.0점']]) {
    assert.deepEqual(notes(sentence, excerpt), [figure + ' other-item'], sentence);
  }
  for (const sentence of ['평균 점수는 23.4점이었다.', '신뢰구간은 21.8~25.0점이다.', '신뢰구간의 상한은 25.0점이다.', '평균 점수는 최대 25.0점일 수 있다.',
    '평균 점수는 21.8~25.0점으로 추정된다.']) assert.deepEqual(notes(sentence, score), [], sentence);
});
