// The page modules ask Rust, whose strings cannot hold half of a surrogate pair.
// Such text must still get the answer of the JavaScript originals.
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const {modules, fileOf} = require('./rust_parity/codec.cjs');
const load = folder => Object.fromEntries(modules.map(name => [name, require(`${folder}/${fileOf(name)}`)]));
const original = load('./rust_parity/reference'), page = load('../docs/reader');

const same = (module, name, ...args) => {
  const answer = page[module][name](...args);
  assert.deepEqual(answer, original[module][name](...args), JSON.stringify(args));
  return answer;
};

test('half surrogate pairs and private characters come back unchanged', () => {
  const [clause] = same('fiscal', 'clauses', '\ud83d 2024년 도로 사업 결산액은 10억 원 \ude00\ue000');
  assert.equal(clause.text, '\ud83d 2024년 도로 사업 결산액은 10억 원 \ude00\ue000');
  for (const odd of ['\ud83d', '\ude00', '\ud83d \ude00', '\ude00\ud83d', '\ud83d\ue000\ue001', '\\ud83d', '\\\ud83d', '😀']) {
    same('fiscal', 'clauses', `2024년 ${odd} 사업 예산은 10억 원, 결산은${odd}9억 원이다.`);
    same('columns', 'parseYearMatrix', `구분${odd}\t2023년\t2024년\n${odd}항목\t10\t12`);
    same('period', 'dateCell', `2024년 3월 1일${odd}\t5`);
    same('transcript', 'lookup', `○김도현 장관  ${odd}청년수당을 전면 중단하겠습니다.`,
      `김도현 장관은 “청년수당을 전면 중단하겠습니다${odd}”라고 말했다.`);
  }
});

test('checksums cover half surrogate pairs like the originals', t => {
  t.mock.timers.enable({apis:['Date'], now:Date.UTC(2026, 0, 2)});
  for (const odd of ['\ud83d', '\ude00', '\ude00\ud83d', '\ud83d\ue000', '\\ud83d', '😀']) {
    const sources = [{id:'a', title:'회의록' + odd, url:'https://council.example/a.pdf', locator:'2쪽',
      excerpt:'사업비는 10억 원이다.' + odd, version:'확정본'}];
    const article = '사업비는 10억 원이다. 참여자는 50명이다.' + odd;
    same('factcheck-engine', 'sha256Text', odd);
    same('factcheck-engine', 'digestValue', {text:odd, list:[odd, 1]});
    const [row] = same('factcheck-engine', 'prepare', article, sources).rows;
    const receipt = same('factcheck-engine', 'decide', row,
      {status:'fact', sourceIds:['a'], acknowledged:true, reason:'회의록과 대조했다.' + odd}, sources);
    assert.equal(same('factcheck-engine', 'report', article, sources, [receipt]).rows[0].status, 'fact');
    same('workspace-snapshot', 'sourceIdentities', sources);
  }
});

test('an answer does not depend on the calls before it', () => {
  const questions = ['2024년 도로 정비 예산은?', '2023년 하천 정비 결산액은?', '', '도로'];
  const labels = ['도로 정비', '하천 정비', '정비'];
  for (const query of [...questions, ...questions.toReversed()]) {
    const [asked, expected] = [page, original].map(api => api['fiscal-table'].rowQuestion(query));
    assert.equal(asked?.year, expected?.year);
    for (const label of asked ? labels : []) for (const project of [false, true])
      assert.equal(asked.matches(label, project), expected.matches(label, project), query + label);
  }
});
