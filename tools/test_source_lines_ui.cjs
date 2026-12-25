// The finder: lines that limit a claim, an excerpt of several lines, and lines that join two columns.
const assert = require('node:assert/strict');
const {test} = require('node:test');
const {open, study} = require('./factcheck_page.cjs');

const claim = '새별시는 올해 청년 지원금 예산을 140억원으로 늘렸다고 3일 밝혔다.';
const source = ['새별시 보도자료 2026년 12월 3일', '새별시는 2026년 청년 지원금 예산을 140억원으로 편성했다고 밝혔다.',
  '2025년 예산은 120억원이었다.', '지원 대상은 만 19세부터 34세까지다.',
  '다만 140억원에는 아직 확정되지 않은 도비 20억원이 포함돼 있다.'];
const columns = [
  ['새별군의회는 11월 14일 본회의를 열어 농어촌', '푸른군의회는 같은 날 임시회를 열고 마을회관'],
  ['버스 지원 조례안을 처리했다. 재적의원 9명', '수리비 지원안을 심사했다. 재적의원 7명이 모두'],
  ['가운데 8명이 출석했고 6명이 찬성했다. 조례', '참석해 6명이 찬성했다. 지원안은 회관마다 최대'],
  ['안은 버스 한 대에 연간 4천만원까지 운영비를', '2천만원을 지급하는 내용이다. 군은 올해 34곳을'],
  ['지원하도록 했다. 의회 사무과는 내년 1월부터', '고쳤고 내년에는 41곳을 고칠 계획이다. 일부'],
  ['조례를 시행한다고 밝혔다. 군은 예산 12억원', '의원은 준공 20년이 넘은 회관부터 지원해야'],
  ['을 본예산에 반영했으며 노선은 21개로 늘린다', '한다고 주장했다. 담당 부서는 신청 순서를 본다']
].map(([left, right]) => left.padEnd(30) + right).join('\n');
const JOINED = /두 단이 한 줄로 이어졌을 수 있습니다/;

function find(t, text, query = claim) {
  const p = open(t);
  p.start(query);
  p.set('document-text', text);
  p.set('document-query', query);
  p.click('find-passages');
  const results = p.el('finder-results');
  p.cards = () => [...results.querySelectorAll('.source')];
  p.quoted = () => p.cards().map(card => card.querySelector('blockquote').textContent);
  p.limits = () => results.querySelector('#finder-qualifiers');
  p.nearby = block => {
    const details = [...block.querySelectorAll('details')].find(d => d.firstElementChild.textContent === '주변 원문 확인');
    details.open = true;
    details.dispatchEvent(new p.w.Event('toggle'));
    return details;
  };
  p.until = (details, line) => {
    details.querySelector('select').value = String(line);
    details.querySelector('select').dispatchEvent(new p.w.Event('change'));
  };
  return p;
}

test('후보 세 개는 그대로 두고 금액에 조건을 단 문단을 따로 보여 준다', t => {
  const p = find(t, source.join('\n'));
  assert.deepEqual(p.quoted(), [source[1], source[0], source[2]]);
  const limits = p.limits();
  assert.match(limits.querySelector('h3').textContent, /조건이나 반대 내용이 적힌 문단/);
  assert.match(limits.textContent, /뜻을 읽고 고른 것이 아니어서.*빠질 수 있습니다/);
  assert.deepEqual([...limits.querySelectorAll('blockquote')].map(quote => quote.textContent), [source[4]]);
  assert.match(limits.textContent, /5문단 · ‘확정되지 않은’/);
  [...limits.querySelectorAll('button')].at(-1).click();
  assert.equal(p.el('source-excerpt').value, source[4]);
  assert.equal(p.el('verdict').value, '');
});

test('조건을 단 문단이 없으면 후보만 두고, 말로만 찾았다고 알린다', t => {
  const p = find(t, source.slice(0, 4).join('\n'));
  assert.equal(p.cards().length, 3);
  assert.equal(p.limits().querySelector('blockquote'), null);
  assert.match(p.limits().textContent, /찾은 문단은 없습니다.*찾지 못하니/);
});

test('이미 후보로 나온 문단은 다시 싣지 않고 번호만 적는다', t => {
  const text = '초롱군 이용자 현황\n초롱군 쉼터 이용자는 2,300명이다. 다만 이용자 가운데 840명은 두 번 셌다.\n직원은 12명이다.';
  const p = find(t, text, '초롱군 쉼터 이용자는 2,300명이다.');
  assert.equal(p.limits().querySelector('blockquote'), null);
  assert.match(p.limits().textContent, /위 후보 중 이런 말이 있는 문단 · 2문단 ‘다만’/);
});

test('첫 행과 마지막 행을 고르면 그 사이 행을 순서대로 발췌한다', t => {
  const p = find(t, source.join('\n')), nearby = p.nearby(p.cards()[0]), use = nearby.querySelector('button');
  // One line needs no second choice.
  nearby.querySelector('input[value="3"]').click();
  use.click();
  assert.equal(p.el('source-excerpt').value, source[2]);
  assert.match(p.text('source-status'), /글의 3번째 문단을 옮겼습니다/);
  p.until(nearby, 5);
  assert.match(nearby.textContent, /3~5문단을 순서대로 옮깁니다/);
  assert.deepEqual([...nearby.querySelectorAll('.chosen')].map(item => item.value), [3, 4, 5]);
  use.click();
  assert.equal(p.el('source-excerpt').value, source.slice(2).join('\n'));
  assert.match(p.text('source-status'), /글의 3~5번째 문단을 옮겼습니다/);
  assert.equal(p.el('excerpt-note').hidden, true);
  // The end stays while it is not above the first line.
  nearby.querySelector('input[value="2"]').click();
  assert.equal(nearby.querySelector('select').value, '5');
  p.until(nearby, 3);
  nearby.querySelector('input[value="4"]').click();
  assert.equal(nearby.querySelector('select').value, '4');
  assert.equal(nearby.querySelectorAll('.chosen').length, 0);
  // Another single line above it does not become a range.
  nearby.querySelector('input[value="1"]').click();
  use.click();
  assert.equal(p.el('source-excerpt').value, source[0]);
});

test('행 범위는 쪽 경계를 넘지 않는다', t => {
  const p = find(t, source.slice(0, 3).join('\n') + '\n\f\n' + source.slice(3).join('\n'));
  const nearby = p.nearby(p.cards()[0]);
  assert.deepEqual([...nearby.querySelectorAll('option')].map(option => option.value), ['2', '3']);
});

test('두 단이 이어진 줄에는 표시하고 원문은 그대로 옮긴다', t => {
  const query = '새별군의회는 버스 지원 조례안을 처리했다.', p = find(t, '군의회 소식\n' + columns, query);
  const card = p.cards().find(found => found.querySelector('blockquote').textContent.includes('조례안을'));
  assert.match(card.textContent, JOINED);
  const nearby = p.nearby(card);
  assert.match(nearby.textContent, /2~8문단 사이의 줄은 두 단이/);
  nearby.querySelector('button').click();
  assert.ok(columns.split('\n').includes(p.el('source-excerpt').value));
});

test('숫자 칸이 나란한 표에는 두 단 표시를 하지 않는다', t => {
  const names = ['서울', '부산', '대구', '인천', '광주', '대전', '울산', '세종'];
  const rows = names.map((name, i) => name.padEnd(12) + (1200 + i * 37 + ',').padEnd(12) + (900 + i * 11) + '     ' + (i + 1) + '.4');
  const p = find(t, ['지역별 인구 이동', '지역          전입          전출    비율', ...rows].join('\n'), '부산 전입 인구는 1237명이다.');
  assert.ok(p.cards().length);
  assert.doesNotMatch(p.el('finder-results').textContent, JOINED);
});

for (const [name, start] of [['현장 검토', t => {
  const p = open(t, '?field=1');
  p.start('새별군의회는 버스 지원 조례안을 처리했다.');
  return p;
}], ['비교 연구', t => study(t, '새별군의회는 버스 지원 조례안을 처리했다.', [])]]) test(name + ' 화면에는 새 목록과 범위 선택, 두 단 표시가 없다', t => {
  const p = start(t);
  p.set('document-text', '군의회 소식\n' + columns + '\n다만 조례안은 아직 확정되지 않았다.');
  p.set('document-query', '새별군의회는 버스 지원 조례안을 처리했다.');
  p.click('find-passages');
  const results = p.el('finder-results');
  assert.ok(results.querySelector('.source'));
  assert.equal(results.querySelector('#finder-qualifiers'), null);
  const details = [...results.querySelectorAll('details')].find(d => d.firstElementChild.textContent === '주변 원문 확인');
  details.open = true;
  details.dispatchEvent(new p.w.Event('toggle'));
  assert.equal(details.querySelector('select'), null);
  assert.doesNotMatch(results.textContent, JOINED);
});
