// What happens to a recorded verdict when the article or its sources change.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {prepare, decide, report} = require('../docs/reader/factcheck-engine.js');

const article = '의회는 심의안을 의결했다.';
const source = {id: 'minutes', title: '가상 회의록', url: 'https://council.example/minutes',
  version: '회의일 기준 확정본', locator: '안건 2', excerpt: '심의안 의결.'};
const sources = [source];
const decision = {status: 'fact', sourceIds: ['minutes'], acknowledged: true,
  reason: '안건 2의 의결 결과와 기사의 행위자·행위를 대조했다.'};

test('검토한 문장만 재사용하고 원문·시점·위치·발췌·추가 반증이 바뀌면 다시 연다', () => {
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
  assert.equal(report(article, [source, {...source, id: 'update', excerpt: '의결이 취소됐다.'}], saved).confirmedCount, 0);
});

test('근거 목록만 확대하면 다시 확인할 초안을 유지하고 정정·문맥·참조 변경에는 자동 승인하지 않는다', () => {
  const [row] = prepare(article, sources).rows;
  const receipt = decide(row, decision, sources);
  const expanded = [...sources, {...source, id: 'correction', excerpt: '후속 회의록'}];
  const [reopened] = report(article, expanded, [receipt]).rows;
  assert.equal(reopened.status, 'pending');
  assert.equal(reopened.priorDecision.reason, receipt.reason);
  assert.equal(report(article, [{...source, version: '다른 판본'}], [receipt]).rows[0].priorDecision, null);
  const change = {...decision, status: 'contradicted', correction: '의회는 심의안을 보류했다.'};
  assert.throws(() => decide(row, change, sources));
  const corrected = decide(row, {...change, correctionChecked: true}, sources);
  assert.equal(report(article, sources, [corrected]).rows[0].receipt.correction, change.correction);
  assert.equal(report(article, sources, [corrected]).complete, false);
});
