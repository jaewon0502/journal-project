// 서울 and 서울특별시 are one name in the document search and in the suggested sources.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work} = require('./factcheck_page.cjs');

function find(p, document, query, phrase = '') {
  p.set('document-text', document); p.set('document-query', query); p.set('source-phrase', phrase);
  p.click('find-passages');
  return {status:p.text('finder-status'), rows:[...p.el('finder-results').querySelectorAll('blockquote')].map(row => row.textContent)};
}

test('다른 이름으로 찾은 줄을 보이고, 검색 결과 위에 그 이름을 적는다', t => {
  const p = open(t);
  const cases = [
    ['서울의 고령인구 비율은 19.4%다', '서울특별시 고령인구 비율 19.4%', '‘서울’을 ‘서울특별시’로도 찾았습니다.'],
    ['복지부의 돌봄 조사', '보건복지부 돌봄 조사 결과', '‘복지부’를 ‘보건복지부’로도 찾았습니다.'],
    ['한은은 물가 전망을 낮췄다', '한국은행 물가 전망', '‘한은’을 ‘한국은행’으로도 찾았습니다.'],
    ['LH는 매입임대 물량을 늘렸다', '한국토지주택공사 매입임대 물량', '‘LH’를 ‘한국토지주택공사’로도 찾았습니다.'],
    ['한국토지주택공사는 매입임대 물량을 늘렸다', 'LH 매입임대 물량', '‘한국토지주택공사’를 ‘LH’로도 찾았습니다.'],
    ['전라북도 고령인구', '전북특별자치도 고령인구', '‘전라북도’를 ‘전북특별자치도’로도 찾았습니다.'],
    ['전남도는 고령인구를 조사했다', '전라남도 고령인구', '‘전남도’를 ‘전라남도’로도 찾았습니다.'],
    ['경상북도 고령인구', '경북 고령인구', '‘경상북도’를 ‘경북’으로도 찾았습니다.'],
    ['금융위원회 가계대출 대책', '금융위 가계대출 대책', '‘금융위원회’를 ‘금융위’로도 찾았습니다.'],
    ['한국전력공사 전기요금', '한전 전기요금', '‘한국전력공사’를 ‘한전’으로도 찾았습니다.'],
    ['국토교통부 고용노동부 점검', '국토부 점검\n노동부 점검', '‘국토교통부’를 ‘국토부’로도 찾았습니다. ‘고용노동부’를 ‘노동부’로도 찾았습니다.']
  ];
  for (const [query, document, notice] of cases) {
    const count = document.split('\n').length, {status, rows} = find(p, document, query);
    assert.equal(status, '확인할 원문 후보 ' + count + '개 ' + notice, query);
    assert.deepEqual(rows, document.split('\n'), query);
  }
});

test('한 이름을 여러 표기로 찾으면 한 문장에 모으고, 적은 그대로 찾은 줄이 먼저 나온다', t => {
  const p = open(t);
  const found = find(p, '서울시 고령인구\n서울특별시 고령인구\n서울 고령인구', '서울 고령인구');
  assert.deepEqual(found, {status:'확인할 원문 후보 3개 ‘서울’을 ‘서울시’, ‘서울특별시’로도 찾았습니다.',
    rows:['서울 고령인구', '서울시 고령인구', '서울특별시 고령인구']});
  const several = find(p, '한국은행 조사\n보건복지부 조사\n전북특별자치도 조사', '한은과 복지부의 전북 조사');
  assert.equal(several.status, '확인할 원문 후보 3개 ‘한은’을 ‘한국은행’으로도 찾았습니다. ' +
    '‘복지부’를 ‘보건복지부’로도 찾았습니다. ‘전북’을 ‘전북특별자치도’로도 찾았습니다.');
});

test('적은 그대로 찾았거나 여러 곳을 가리키는 이름이면 아무 말도 덧붙이지 않는다', t => {
  const p = open(t);
  assert.equal(find(p, '서울특별시 고령인구', '서울특별시 고령인구').status, '확인할 원문 후보 1개');
  assert.equal(find(p, '강원도 고성군 고령인구\n고성 고령인구', '고성 고령인구').status, '확인할 원문 후보 2개');
  assert.equal(find(p, '광주광역시 고령인구', '경기 광주시 고령인구').status, '확인할 원문 후보 1개');
  assert.deepEqual(find(p, '서울특별시', '부산'), {status:'해당 표현을 찾지 못했습니다. 다른 표현이나 원문의 표와 주석을 확인하세요.', rows:[]});
});

test('표 머리글이 다른 이름이어도 묻는 해의 행이 먼저 나온다', t => {
  const p = open(t);
  const table = name => `${name} 인구 현황\n연도 | ${name} | 부산광역시\n2022 | 943 | 332\n2023 | 939 | 329\n자료: ${name} 인구 통계\n그림 1. ${name} 인구 추이`;
  for (const name of ['서울', '서울특별시']) {
    const {status, rows} = find(p, table(name), '2023년 서울의 인구는 939만 명이다');
    assert.equal(rows[0], '2023 | 939 | 329', name);
    assert.equal(status.includes('‘서울’을 ‘서울특별시’로도 찾았습니다.'), name !== '서울', name);
  }
});

test('예산 사업의 부처를 다른 이름으로 적어도 근거를 찾고, 찾지 못했다는 안내를 붙이지 않는다', t => {
  const p = open(t);
  const {status, rows} = find(p, '보건복지부 돌봄 사업의 2024년 결산 집행액은 7억 원이다.', '복지부 돌봄 사업의 2024년 결산 집행액은 7억 원이다');
  assert.equal(status, '확인할 원문 후보 1개 ‘복지부’를 ‘보건복지부’로도 찾았습니다.');
  assert.equal(rows.length, 1);
});

test('이름이 다른 대상을 가리키면 다른 이름으로 찾았다고 적지 않는다', t => {
  const p = open(t);
  for (const [query, document, phrase] of [
    ['미국 노동부 장관이 고용 통계를 냈다', '고용노동부 고용 통계'],
    ['국민의힘 선관위가 후보 등록을 받았다', '중앙선거관리위원회 후보 등록'],
    ['유통업계 할인 대전에 기업이 참가했다', '대전광역시 참가 기업'],
    ['사망자가 7천만 명에 이른다', '대전광역시 사망자', '제2차 대전 사망자'],
    ['경기 광주시 등록 자동차가 늘었다', '광주광역시 등록 자동차', '광주 자동차 등록']
  ]) assert.doesNotMatch(find(p, document, query, phrase).status, /로도 찾았습니다/, query);
  assert.match(find(p, '광주광역시 프로야구 관중', '광주에서 열린 프로야구 경기 관중').status, /‘광주’를 ‘광주광역시’로도/);
});

test('두 낱말로 띄어 쓴 기관 이름도 찾는다', t => {
  const p = open(t);
  assert.equal(find(p, '개인정보 보호위원회 과징금', '개인정보위 과징금').status, '확인할 원문 후보 1개 ‘개인정보위’를 ‘개인정보 보호위원회’로도 찾았습니다.');
  assert.equal(find(p, '인권위 권고', '국가인권위 권고').status, '확인할 원문 후보 1개 ‘국가인권위’를 ‘인권위’로도 찾았습니다.');
});

test('입력한 원자료 표현도 다른 이름으로 찾고, 이름 안내가 표현 안내보다 먼저 나온다', t => {
  const p = open(t);
  const {status, rows} = find(p, 'Seoul population\n서울특별시 고령인구', 'Seoul population', '서울 고령인구');
  assert.match(status, /^확인할 원문 후보 2개 ‘서울’을 ‘서울특별시’로도 찾았습니다\. 입력한 원자료 표현의 후보를 먼저/);
  assert.deepEqual(rows, ['서울특별시 고령인구', 'Seoul population']);
});

test('대조 후보의 이유에 기사와 자료의 이름을 함께 적는다', async t => {
  const source = (id, excerpt) => ({id, title:'가상 ' + id, url:'https://city.example/' + id, version:'확정본', locator:'1쪽', excerpt});
  const p = open(t);
  await load(p, work('서울의 고령인구 비율은 19.4%다.', [source('full', '서울특별시 고령인구 비율 19.4%'), source('other', '부산광역시 청년인구')]));
  const reasons = () => [...p.el('row-sources').querySelectorAll('small')].map(line => line.textContent);
  assert.deepEqual(reasons(), ['함께 나온 표현 · 서울(자료에는 서울특별시), 고령인구, 비율, 19.4%']);
  const q = open(t);
  await load(q, work('LH 매입임대 물량이 늘었다.', [source('housing', '한국토지주택공사 매입임대 현황')]));
  assert.match(q.el('row-sources').querySelector('small').textContent, /^함께 나온 표현 · LH\(자료에는 한국토지주택공사\), 매입임대/);
});
