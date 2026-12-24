// Which verdicts the wording of a passage allows.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {prepare, decide} = require('../docs/reader/factcheck-engine.js');

const transcript = [{id: 'minutes', title: '가상 회의록', url: 'https://council.example/minutes', version: '확정본', locator: '발언 1', excerpt: '무책임하다.'}];
const decision = {status: 'fact', sourceIds: ['minutes'], acknowledged: true,
  reason: '안건 2의 의결 결과와 기사의 행위자·행위를 대조했다.'};

test('간접 인용 속 두 절은 나누지 않아 화자의 주장을 발언 기록만으로 사실 처리할 수 없다', () => {
  for (const text of ['김 의원은 시장이 예산을 은폐했고 의회가 이를 묵인했다고 주장했다.',
    "김 의원은 '시장이 예산을 은폐했고 의회가 이를 묵인했다'고 주장했다.",
    '야당은 시장이 3억 원을 횡령했고 측근이 이를 도왔다고 주장했다.']) {
    const rows = prepare(text, transcript).rows;
    assert.equal(rows.length, 1, text);
    assert.deepEqual(rows[0].allowedStatuses, ['attribution', 'partial', 'held', 'contradicted']);
    assert.throws(() => decide(rows[0], {...decision, sourceIds: ['minutes']}, transcript));
  }
});

test('반박 인용이 붙어도 간접 인용 속 의혹은 사실 행으로 떨어지지 않는다', () => {
  for (const text of ['야당은 시장이 3억 원을 횡령했고 측근이 이를 도왔다고 주장했지만 시장은 “사실무근”이라고 반박했다.',
    '김 의원은 시장이 예산을 은폐했고 의회가 이를 묵인했다고 주장했고, 시장은 “사실무근”이라고 반박했다.',
    '김 의원은 시장은 예산을 은폐했고 의회는 이를 묵인했다고 주장했다.']) {
    const rows = prepare(text, transcript).rows;
    assert.ok(rows.every(row => !row.allowedStatuses.includes('fact')), text);
  }
});

test('수사기관 발표로 전하는 문장은 통째로 남아 뒤쪽 절도 사실로 닫을 수 없다', () => {
  for (const text of ['검찰에 따르면 시장은 업자에게 3억 원을 받았는데 측근이 이를 전달했다.', '공소장에 따르면 시장은 업자에게 3억 원을 요구한 뒤 측근이 이를 전달받았다.',
    '시장은 업자에게 3억 원을 받았고, 측근은 이를 차명계좌로 옮겼다고 검찰은 밝혔다.', '김씨는 3일 오후 시청에 침입했고, 직원들이 이를 제지하자 흉기를 휘둘렀다고 경찰은 밝혔다.',
    '시장은 “사과하겠다”고 말한 뒤 의원들이 반발하자 “오해”라고 해명했다.']) {
    const rows = prepare(text, transcript).rows;
    assert.equal(rows.length, 1, text);
    assert.ok(!rows[0].allowedStatuses.includes('fact'), text);
  }
});

test('날짜·목록 번호·머리글자의 점에서는 문장을 끊지 않고, 띄어쓰기가 빠진 문장 끝에서는 끊는다', () => {
  const units = text => prepare(text, transcript).rows.map(row => row.text);
  for (const text of ['구는 2026. 3. 5. 공고를 냈다.', '1. 신청 대상', '가. 주민 10명을 뽑는다.', 'J. K. 박은 U.S. 대사를 만났다.',
    '“예산이 늦게 나왔다.” 구청 회계과 담당자는 말했다.']) assert.deepEqual(units(text), [text]);
  assert.deepEqual(units('조례안이 통과됐다.주민들은 환영했다.'), ['조례안이 통과됐다.', '주민들은 환영했다.']);
  assert.deepEqual(units('사업은 2026. 접수는 끝났다.'), ['사업은 2026.', '접수는 끝났다.']);
});

const sources = [...transcript, {id: 'table', title: '가상 통계표', url: 'https://statistics.example/table', version: '확정본', locator: '표 1', excerpt: '1월 합계'}];
const row = text => {
  const {rows} = prepare(text, sources);
  assert.equal(rows.length, 1, text);
  return rows[0];
};

test('다른 낱말이나 법률 용어에 든 글자는 사실 확인을 막지 않는다', () => {
  for (const text of ['노동위는 부당노동행위 신고 12건을 접수했다.', '학교는 지역 실정에 맞게 시간표를 고쳤다.',
    '보건소는 의심 증상을 보인 학생 28명을 검사했다.', '감사관은 배임 혐의로 전 이사를 고발했다.']) {
    assert.equal(row(text).allowedStatuses[0], 'fact', text);
    assert.ok(row(text).hints.every(hint => !hint.startsWith('평가')), text);
  }
  assert.equal(row('독선적인 예산안이 통과됐다.').allowedStatuses.includes('fact'), false);
  assert.deepEqual(row('조합장의 배임 의혹이 나왔다.').allowedStatuses, ['attribution', 'partial', 'held', 'contradicted']);
  assert.ok(row('신청자는 서류를 모두 제출해야 한다.').allowedStatuses.includes('fact'));
});

test('사실을 전하는 발언은 사실로, 사실과 평가를 함께 전하는 발언은 혼합으로도 닫을 수 있다', () => {
  const base = ['attribution', 'partial', 'held', 'contradicted'];
  for (const text of ['구는 새 주차장이 지난달 문을 열었다고 밝혔다.', '센터장은 “상담이 420건이었다”고 말했다.',
    '소방서에 따르면 화재로 창고 두 동이 탔다.', '구는 새 청사의 위치를 밝혔다.']) {
    assert.deepEqual(row(text).allowedStatuses, [...base, 'fact'], text);
    // The offer never goes further than what the engine accepts as a supported content.
    const receipt = decide(row(text), {status: 'attribution', sourceIds: ['minutes'], acknowledged: true, reason: '원발언을 대조했다.',
      contentStatus: 'supported', contentChecked: true, contentReason: '통계표와 대조했다.', contentSourceIds: ['table']}, sources);
    assert.equal(receipt.contentStatus, 'supported', text);
  }
  for (const text of ['구청장은 “방문객이 120만 명을 넘었다. 내년에도 늘어날 것”이라고 말했다.',
    '위원회는 심사를 마쳤고 “결과가 실망스럽다”고 평가했다.', '의회가 예산을 줄이자 시장은 “무책임하다”고 했다.'])
    assert.deepEqual(row(text).allowedStatuses, [...base, 'mixed'], text);
  for (const text of ['야당은 구청장이 규정을 어겼다고 주장했다.', '여당은 구청장이 규정을 어겼다고 주장했다.',
    '시장은 “돈을 받은 적이 없다”고 말했다.', '교수는 “금리가 내리면 집값이 오른다”고 말했다.', '구는 피해액이 5억 원으로 추산된다고 밝혔다.'])
    assert.deepEqual(row(text).allowedStatuses, base, text);
});

test('조사·추산·입장을 전하는 문장은 출처를 밝힌 말로도 닫을 수 있다', () => {
  for (const text of ['연구원은 올해 성장률을 2.1%로 전망했다.', '회사는 매출 30억 원을 공시했다.', '협회는 합의안 2건에 지지 입장을 냈다.']) {
    assert.equal(row(text).allowedStatuses[0], 'fact', text);
    assert.ok(row(text).allowedStatuses.includes('attribution'), text);
  }
  assert.equal(row('법원은 해고 3건이 무효라고 판결했다.').allowedStatuses.includes('attribution'), false);
});

test('확인할 주장이 없다는 판단은 서명·사진 출처·연락처에만 마지막으로 권한다', () => {
  for (const text of ['윤서리 기자 desk@press.example', '사진=해솔구 제공', '무단 전재 및 재배포 금지'])
    assert.equal(row(text).allowedStatuses.at(-1), 'no-claim', text);
  for (const text of ['회의가 열렸다.', '해솔구 인구 3만 명 감소', '윤서리 구청장 사퇴', '윤서리 기자는 회의에 참석했다.'])
    assert.equal(row(text).allowedStatuses.includes('no-claim'), false, text);
});

test('다른 사람이 한 일을 전하는 발언은 어느 쪽이 말해도 발언으로만 닫는다', () => {
  const base = ['attribution', 'partial', 'held', 'contradicted'];
  for (const text of ['그는 “삼촌이 이웃을 밀쳤다”고 말했다.', '검사는 피고인이 가게를 털었다고 말했다.',
    '가족은 요양원이 투약 일지를 바꿔 썼다고 주장했다.', '군의원은 “군수가 동창 회사에 공사를 줬다. 물러나야 한다”고 말했다.',
    '노조는 점장이 수당 200만 원을 깎았다며 “부당하다”고 말했다.', '유족은 “투약 일지를 바꿔 썼다”고 말했다.'])
    assert.deepEqual(row(text).allowedStatuses, base, text);
  for (const [one, other] of [['야당', '여당'], ['여당', '야당']])
    for (const act of ['표결에 불참했다', '예산안을 붙잡았다'])
      assert.deepEqual(row(`${one} 대표는 ${other}이 ${act}고 말했다.`).allowedStatuses, base, act);
  for (const text of ['구는 헌책 2,000권을 나눠 줬다고 밝혔다.', '야당은 의회가 조례를 폐지했다고 말했다.', '주민은 “저는 민원을 세 번 냈다”고 말했다.'])
    assert.deepEqual(row(text).allowedStatuses, [...base, 'fact'], text);
});

test('심정·입장만 밝힌 문장과 가능성·추정·부인·계획을 전하는 발언에는 사실을 권하지 않는다', () => {
  for (const text of ['감독은 벅찬 심경을 밝혔다.', '이사는 결백을 주장했다.', '학회는 개정안의 허점을 지적했다.', '군은 상인 주장을 반박했다.',
    '소방당국은 이재민이 최대 80명에 이를 수 있다고 밝혔다.', '축제 측은 손님이 2만 명쯤으로 짐작된다고 말했다.',
    '공장은 하마터면 작업자 5명이 다칠 뻔했다고 밝혔다.', '병원은 오류를 몰랐다고 밝혔다.', '교육부는 2031년까지 교실 4천 개를 짓는다고 밝혔다.'])
    assert.equal(row(text).allowedStatuses.includes('fact'), false, text);
});

test('사진 설명과 직함만 적은 줄에는 확인할 주장이 없다고 권하지 않는다', () => {
  for (const text of ['사진: 군수가 업자와 악수하는 모습', '영상: 제방 붕괴 장면', '자료=박물관 관람객 급증', '글: 군수는 왜 물러났나', '허위 영상 캡처',
    '파면 대통령', '뺑소니 의원', '채권 시장', '해직 기자'])
    assert.equal(row(text).allowedStatuses.includes('no-claim'), false, text);
});

test('의혹을 받는 사람이 한 일은 의혹 그대로 다루고, 다른 어미가 붙은 평가 낱말도 알아본다', () => {
  for (const text of ['배임 의혹 이사장이 기금을 옮겼다.', '사기 혐의 일당이 노인 20명에게서 3억 원을 가로챘다.', '절도 의심 남성이 자전거를 끌고 갔다.'])
    assert.equal(row(text).allowedStatuses.includes('fact'), false, text);
  for (const text of ['훌륭치 않은 결과가 나왔다.', '치적용 행사에 9억 원이 들었다.', '선동꾼 20명이 도로를 막았다.']) {
    assert.notEqual(row(text).allowedStatuses[0], 'fact', text);
    assert.ok(row(text).hints.some(hint => hint.startsWith('평가')), text);
  }
});

test('기간·요일이 붙은 날짜와 작은따옴표 안에서는 끊지 않고, 머리글자가 아닌 대문자 뒤에서는 끊는다', () => {
  const units = text => prepare(text, transcript).rows.map(row => row.text);
  for (const text of ['접수는 2027. 4. 9.부터 5. 12.까지 한다.', '접수는 2027. 4. 9.(금) ~ 5. 12.(수) 구청에서 한다.', '공연은 2027. 4. 9. 및 5. 12. 두 번 열린다.',
    "상인은 '다리가 개통됐다.반갑다'고 했다.", '상인은 다리가 개통됐다.고 적었다.']) assert.deepEqual(units(text), [text]);
  assert.deepEqual(units('평가 등급은 C. 전망은 그대로다.'), ['평가 등급은 C.', '전망은 그대로다.']);
  assert.deepEqual(units('“안전하다.” 경찰은 붕괴 원인도 설명했다.'), ['“안전하다.”', '경찰은 붕괴 원인도 설명했다.']);
});

test('예전 경계로 저장한 판단은 글이 그대로인 행에만 다시 붙고, 경계가 바뀐 행은 다시 검토하게 한다', () => {
  // Made with the splitter that cut the speaker off: “도로를 넓혔다.” | 구 관계자는 말했다.
  const article = '예산은 3억 원이다.\n“도로를 넓혔다.” 구 관계자는 말했다.\n도서관은 문을 닫았다.';
  const sources = [{id: 'doc', url: 'https://a.example/1', title: '결산서', locator: '3쪽', version: '확정본',
    excerpt: '예산은 3억 원이다. 도서관은 문을 닫았다. 구 관계자는 “도로를 넓혔다.”라고 말했다.'}];
  const saved = [
    ['unit-0', '705Z', '97256077a61bebad43558b66190d956e6cc9d7cc25dd5f31d1791685bd7ad2a2', '03d975b1f4358b5a5621bdd069689b6777ade1bd5ff58c53f0760fa2b154b6cd', 'd9e6b72744a6c71e79ca321e9acd9a96be43dab9bb1232467267cb10df96ecee'],
    ['unit-12', '707Z', '175c867a88bb6cc5a966047bb002de93500f60007589638dcb5fe8f452cfcf8a', '0e53fb3c4f8d358da7fa96397f4823627c553d06a611ba67f1cc523a659466ab', 'fb6fc756455f68f5fca8daa3e5c39386a459aa0ba71cb48a543210355c6ba3fd'],
    ['unit-35', '707Z', '7cf38619bae9760def68ff9cf8068232adc2e2a8a36d8f6b8022167e710b36ce', 'f0a2b7e554da2747140c79264298e3f7bab343f4bb132ef59c990361a27537f3', '859474c2f3c2f7695775b6cd9f4d1c608e9a0c0ff1dd904c5b1bb5e54ffb9a06'],
  ].map(([rowId, time, articleBinding, binding, checksum]) => ({protocol: 'journal-review/1', rowId, articleBinding, binding,
    references: 'c4ba08ce1b5623ab119eef38d75ae601633dfc4dcd0baac3ee54de67c0e1b833', recordedAt: `2026-12-24T11:15:42.${time}`,
    status: 'held', sourceIds: ['doc'], reason: '자료를 더 찾는다.', acknowledged: true, checksum}));
  const rows = prepare(article, sources, saved).rows;
  assert.deepEqual(rows.map(row => [row.text, row.status]), [['예산은 3억 원이다.', 'held'],
    ['“도로를 넓혔다.” 구 관계자는 말했다.', 'pending'], ['도서관은 문을 닫았다.', 'held']]);
  assert.match(rows[1].reviewNote, /달라졌습니다/);
});

test('단정한 말은 어떤 전달 동사가 와도 확인과 충돌을 똑같이 기록할 수 있다', () => {
  const said = '청년 실업률이 7%까지 올랐다';
  const verdict = (text, contentStatus) => {
    try {
      return decide(row(text), {...decision, status: 'attribution', contentStatus, contentSourceIds: ['table'], contentChecked: true,
        contentReason: '통계표와 대조했다.'}, sources).contentStatus;
    } catch (error) { return error.message; }
  };
  const verbs = ['말했다', '밝혔다', '주장했다', '강조했다', '설명했다', '반박했다', '답했다', '전했다', '덧붙였다', '발표했다',
    '했다', '비판했다', '지적했다', '썼다', '적었다', '꼬집었다', '우려했다', '호소했다', '토로했다', '일갈했다', '폭로했다', '날을 세웠다',
    '경고했다', '몰아붙였다', '정부를 비판했다'];
  for (const text of [...verbs.map(verb => `박 의원은 “${said}”고 ${verb}.`), ...verbs.map(verb => `박 의원은 ${said}고 ${verb}.`),
    `“${said}”고 박 의원은 비판했다.`, '장관은 “우리 수출은 세계 6위”라고 말했다.', '박 의원은 “우리 시 재정자립도는 전국 최고”라고 했다.',
    '박 의원은 “주민 90%가 찬성”이라고 썼다.', '박 의원은 “돈을 받지 않았다”고 적었다.']) {
    for (const status of ['supported', 'contradicted']) assert.equal(verdict(text, status), status, text);
  }
  // No record contradicts a request, a question, a promise or a feeling. The refusal names the words.
  for (const [text, words] of [[`박 의원은 “${said}”고 촉구했다.`, '촉구했다'], ['박 의원은 “예산을 늘려야 한다”고 호소했다.', '늘려야 한다'],
    ['박 의원은 “왜 요금만 오르나”라고 비판했다.', '오르나'], ['박 의원은 “마음이 아프다”고 했다.', '아프다'],
    ['박 의원은 “실업률은 7%이고 물가도 올랐다”고 지적했다.', '7%이고'], ['박 의원은 “무능한 정부다”라고 썼다.', '무능'],
    ['박 의원은 “사랑한다”고 적었다.', '사랑한다'], ['박 의원은 “꼭 우승한다”고 했다.', '꼭 우승한다'],
    ['박 의원은 “출마할 뜻이 있다”고 했다.', '출마할 뜻이'], ['박 의원은 “지방이 사라질지 모른다”고 우려했다.', '사라질지 모른다'],
    [`박 의원은 “${said}”고 말한 장관을 비판했다.`, '말한 장관을 비판했다']]) {
    assert.match(verdict(text, 'contradicted'), new RegExp(`이 문장은 ‘${words}’ 때문에`), text);
  }
  // The words before the speech take nothing from it, and no refusal blames them.
  for (const speaker of ['하지만 그는', '또한 그는', '그러면서 박 의원은', '아울러 그는', '익명을 요구한 간부는', '회의에 참석한 위원은']) {
    for (const text of [`${speaker} “${said}”고 비판했다.`, `${speaker} ${said}고 지적했다.`]) assert.equal(verdict(text, 'contradicted'), 'contradicted', text);
  }
  for (const text of ['노조는 “회사가 먼저 사과할 일”이라고 했다.', '박 의원은 “이제는 국회가 나설 때”라고 했다.', '박 의원은 “상대 공약은 헛소리”라고 했다.',
    `시장은 창고가 무너진 자리에서 “${said}”고 비판했다.`]) assert.match(verdict(text, 'contradicted'), /부인·질문·약속/, text);
  for (const text of [`박 의원은 “${said}”고 되물었다.`, '박 의원은 “예산을 늘리겠다”고 약속했다.', `박 의원은 “${said}”고 말하지 않았다.`]) {
    assert.match(verdict(text, 'contradicted'), /부인·질문·약속/, text);
  }
});

test('정책이나 금액을 평가한 짧은 문장은 수치가 있어도 의견으로 고를 수 있고, 행위나 규정이 든 문장은 그럴 수 없다', () => {
  const line = '확인할 사실일 수 있는 말: ';
  for (const [text, word] of [['요금 인상은 너무 성급했다.', '인상'], ['이번 감액은 납득하기 어렵다.', '감액'], ['예산 삭감은 어리석은 선택이다.', '삭감'],
    ['예산 300억 원은 지나치다.', '300억'], ['정부는 요금 인상을 철회해야 한다.', '인상']]) {
    const {allowedStatuses, hints} = row(text);
    assert.ok(allowedStatuses.includes('opinion'), text);
    assert.equal(hints.at(-1), `${line}‘${word}’. 문장 전체가 의견일 때만 ‘의견·가치판단’을 고르세요.`);
    assert.equal(decide(row(text), {...decision, status: 'opinion', reason: '필자의 평가다.'}, sources).status, 'opinion');
  }
  for (const text of ['이사장은 기금 2억 원을 빼돌렸다.', '김 의원은 표결에 불참했다.', '회식비 300만 원을 업체에 떠넘겼다.', '시장의 횡령 의혹이 있다.',
    '체포된 김 씨는 상습범이다.', '교육청은 폭력 신고 5건을 덮었다.', '요금을 5% 인상했다.',
    '구조 요청 3건을 무시한 해경은 무능하다.', '성금 6억 원의 행방이 묘연하다.', '협회가 심판 2명을 매수한 것은 스포츠에 대한 모독이다.',
    '측근에게 준 보조금 3억 원은 부당하다.', '법안 통과에는 180석이 필요하다.', '이 시설은 2년마다 점검을 받아야 한다.', '출산율 감소는 농촌에서 더 심각하다.']) {
    const {allowedStatuses, hints} = row(text);
    assert.ok(!allowedStatuses.includes('opinion') && !hints.some(hint => hint.startsWith(line)), text);
    assert.throws(() => decide(row(text), {...decision, status: 'opinion', reason: '필자의 평가다.'}, sources), text);
  }
  assert.equal(row('요금을 5% 인상했다.').allowedStatuses[0], 'fact');
});

test('숫자 1만 6천 자가 이어져도 금방 읽는다', () => {
  const start = performance.now();
  assert.ok(row(`예산 ${'1'.repeat(16000)}억 원은 너무 크다.`).hints.at(-1).endsWith('고르세요.'));
  assert.ok(performance.now() - start < 1500, `${performance.now() - start} ms`);
});
