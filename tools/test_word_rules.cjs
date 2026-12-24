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
