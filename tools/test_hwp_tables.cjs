// The Rust tests of crates/journal-hwp check that an HWP and an HWPX file give exactly these texts.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {search} = require('../docs/reader/evidence-search.js');
const {forRow} = require('../docs/reader/evidence-columns.js');

const golden = name =>
  readFileSync(join(__dirname, '../crates/journal-hwp/tests/golden', name), 'utf8').trimEnd();

test('한글 파일의 연도별 표에서 물은 항목과 연도의 칸을 찾는다', () => {
  const source = golden('matrix.txt');
  for (const [query, rowParagraph, rowLabel, year, value] of [
    ['2024년 장비 대여는 1,204건인가?', 3, '장비 대여(건)', '2024', '1,204'],
    ['2023년 장비 반납은 몇 건인가?', 2, '장비 반납(건)', '2023', '87'],
    // The cited 92 is the value of another row in the same year.
    ['2023년 장비 대여는 92건인가?', 3, '장비 대여(건)', '2023', '31']
  ]) {
    const [first] = search(source, query).passages;
    assert.equal(first.paragraph, rowParagraph, query);
    const {matrixCell} = first;
    assert.deepEqual([matrixCell.rowLabel, matrixCell.year, matrixCell.value], [rowLabel, year, value], query);
  }
});

test('합친 칸이 있는 한글 표에서도 지역과 나이에 맞는 행을 먼저 찾고 연도의 값을 짚는다', () => {
  const source = golden('release.txt');
  for (const [query, row, year, value] of [
    ['2024년 새솔시 어린이 도서관 이용자는 2,341명이다', ['새솔시', '어린이'], '2024', '2,341'],
    ['2023년 한빛시 어른 도서관 이용자는 몇 명인가?', ['한빛시', '어른'], '2023', '5,007']
  ]) {
    const [first] = search(source, query).passages;
    assert.deepEqual(first.text.split('\t').slice(0, 2), row, query);
    const {cells} = forRow(source, query, first);
    assert.deepEqual(cells.map(cell => [cell.year, cell.value]), [[year, value]], query);
  }
});

test('기사 숫자가 다른 행의 값이어도 물은 행을 함께 보여 준다', () => {
  // The search ranks the row that holds the cited number first, in PDF text as well.
  const source = golden('release.txt');
  const query = '2022년 새솔시 어른 도서관 이용자는 5,120명이다';
  const asked = search(source, query).passages.find(({text}) => text.startsWith('새솔시\t어른\t'));
  assert.ok(asked);
  assert.deepEqual(forRow(source, query, asked).cells.map(cell => [cell.year, cell.value]), [['2022', '7,730']]);
});
