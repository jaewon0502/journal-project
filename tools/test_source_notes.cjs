// Notes beside the sources of a sentence: editions, dates, copies and changed excerpts.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const notes = require('../docs/reader/source-notes.js');
const source = (id, version, more = {}) => ({id, title:'흡연율 조사', url:'https://stat.example/view?id=7', version, locator:'1쪽', excerpt:'흡연율 ' + id, ...more});

test('같은 주소의 새 판본만 알리고, 다른 문서일 수 있으면 말하지 않는다', () => {
  const old = source('a', '2026-03-02 잠정치'), later = source('b', '2026-09-15 확정치(정정)');
  const of = (one, list, cited = [one.id]) => notes.laterEdition(one, list, cited);
  assert.equal(of(old, [old, later]), later.version);
  assert.equal(of(later, [old, later]), null);
  assert.equal(of(old, [old]), null);
  // An editor who cites both knows both.
  assert.equal(of(old, [old, later], ['a', 'b']), null);
  assert.equal(of(old, [old, later, source('c', '2026-10-01 정정')]), '2026-10-01 정정');
  const pair = (one, other, [first, second] = ['흡연율 31.2%', '흡연율 28.4%'], title = '흡연율 조사') => {
    const list = [source('a', one, {excerpt:first, title}), source('b', other, {excerpt:second, title})];
    return of(list[0], list);
  };
  for (const [one, other] of [
    ['2026년 3월 2일 발표', '2026. 9. 15. 정정'], ['게시 2026-03-02', '게시 2026-03-02 · 수정 2026-09-15'], ['2026-04-10 확정', '2026-05-10 정정'],
    ['게시 2026-03-02 · 수정 2026-03-04', '수정 2026-09-15'], ['2026.3.2(월) 보도자료', '2026/09/15 최종본'], ['2026-03-02 공고', '2026-09-15 수정 공고'],
    ['2026-03-02 임시', '2026-09-15 확정'], ['2026-03-02 임시본', '2026-09-15 확정본'], ['2026-03-02 제출본', '2026-09-15 수정안'],
    ['2026-03-02 속보치', '2026-09-15 확정치'], ['2026-03-02(초안)', '2026-09-15 최종안'], ['2026-03-02 원안', '2026-09-15 수정안'],
  ]) assert.equal(pair(one, other), other, other);
  for (const [one, other] of [
    ['잠정치', '확정치'], ['2026-03-02', '확정본'], ['2026년 3월', '2026년 9월 정정'], ['2026-03-02', '2026-03-02 정정'],
    ['2026-02-30', '2026-09-15 정정'], ['2026-03-02 확인', '2026-09-15 정정'], ['2025-06-04 시행', '2027-03-01 시행'], ['2026-03-02', '2026-09-15 수정 예정'],
    // The day of the figures, or a word that the page does not know.
    ...['기준', '현재', '집계', '마감', '시점', '말', '까지', '24시', '임시회', '제출', '원안 가결', '가판'].flatMap(word => ['', ' '].map(space => ['2026-10-31' + space + word, '2026-11-30 확정'])),
    // Each of these can be another document at the address of a list.
    ['2026-03-02', '2026-09-15'], ['2026-11-05 발표', '2026-12-03 발표'], ['2026-04-10 확정', '2026-05-10 확정'], ['게시 2026-03-02', '게시 2026-09-15 · 수정 2026-09-16'], ['2026-01-31 기준', '2026-06-30 기준'],
  ]) assert.equal(pair(one, other), null, one + ' / ' + other);
  // Another month or another passage.
  for (const excerpts of [['10월 고용률은 60.8%다.', '11월 고용률은 61.3%다.'], ['3분기 매출 12억 원', '4분기 매출 13억 원'], ['축제 예산 3억 원', '도로를 새로 놓는다.']])
    assert.equal(pair('2026-11-05 발표', '2026-12-03 정정', excerpts), null, excerpts[1]);
  // A mark in both names is a part of the name.
  assert.equal(pair('2026-04-10', '2026-05-10', undefined, '수정구 주차 현황'), null);
  assert.equal(pair('게시 2026-05-03', '게시 2026-05-03 · 수정 2026-05-07', ['5월에 착공한다.', '6월에 착공한다.']), '게시 2026-05-03 · 수정 2026-05-07');
  for (const [name, more] of [
    ['another address', {url:'https://stat.example/view?id=8'}], ['another month', {title:'9월 흡연율 조사'}],
    ['another name', {title:'의회 회의록'}], ['the same words', {excerpt:old.excerpt}],
  ]) assert.equal(of(old, [old, {...later, ...more}]), null, name);
  // The front page of a site names no document.
  const front = {url:'https://stat.example/'};
  assert.equal(of({...old, ...front}, [{...old, ...front}, {...later, ...front}]), null);
  // A copy in an archive is the same page.
  assert.equal(of(old, [old, {...later, url:'https://web.archive.org/web/20260915/https://stat.example/view?id=7'}]), later.version);
});

test('기사보다 나중에 나온 자료는 두 날짜가 모두 있을 때만 알린다', () => {
  const of = (version, article) => notes.laterThanArticle(source('a', version), article);
  assert.deepEqual(of('2026-08-30', '2026-01-20'), {article:'2026-01-20', source:'2026-08-30'});
  assert.deepEqual(of('2026. 8. 30. 확정', '2026년 1월 20일 지면 3면'), {article:'2026-01-20', source:'2026-08-30'});
  for (const [version, article] of [
    ['2026-01-19', '2026-01-20'], ['2026-01-20', '2026-01-20'], ['확정본', '2026-01-20'], ['2026-08-30', ''], ['2026-08-30', '2026년 1월'],
    ['2026-08-30', '1월 20일'], ['게시 2026-01-10 · 수정 2026-08-30', '2026-01-20'], ['수정 2026-08-30', '2026-01-20'],
    ['2026-08-30 시행', '2026-01-20'], ['2026-08-30 확인', '2026-01-20'], ['2026-08-30 접속', '2026-01-20'], ['법률 제1호 2026-08-30', '2026-01-20'],
    // The word is only the beginning of another one, or the day belongs to what the document tells of.
    ['2026-08-31 기준 전망치', '2026-01-20'], ['2026-08-30 개정안 시행', '2026-01-20'], ['2026-08-30 공개 행사 안내', '2026-01-20'], ['2026-08-30 게시물 확인', '2026-01-20'],
    ['2026-08-30 본투표', '2026-01-20'], ['2026-08-30 본회의 안건 (7월 30일 공고)', '2026-01-20'], ['2026-08-30 공개 모집 마감 안내', '2026-01-20'], ['2026-08-30 발표회', '2026-01-20'],
    // A day that is still to come.
    ['2199-01-01', '2026-01-20'], ['2199-01-01 개정', '2026-01-20'],
  ]) assert.equal(of(version, article), null, version + ' / ' + article);
  for (const version of ['2026-08-30 공고문', '2026-08-30 개정판', '2026-08-30 보도자료(정정)', '2026-08-30 발표, 표 3', '2026-08-30 정정 보도문', '2026-08-30 수정 공고']) assert.equal(of(version, '2026-01-20')?.source, '2026-08-30', version);
});

const release = '가람시는 지난달 도서관 이용자가 3만 1,200명으로 한 해 전보다 12% 늘었다고 밝혔다.';
const press = (id, more = {}) => source(id, '확정본', {title:id + '신문', url:'https://' + id + '.press.example/1', excerpt:'기사 ' + id, ...more});
const shown = groups => groups.map(({sources, by, original}) => [by, sources.map(({id}) => id).join(''), original]);

test('최초 원문이 같거나 글이 거의 같은 자료만 옮긴 자료로 묶는다', () => {
  const origin = {originUrl:'https://garam.example/release/9'}, all = ['a', 'b', 'c'].map(id => press(id, origin));
  const of = (cited, sources = cited) => shown(notes.copies(cited, sources));
  assert.deepEqual(of(all), [['origin', 'abc', false]]);
  const original = source('o', '확정본', {url:origin.originUrl});
  assert.deepEqual(of([all[0], original]), [['origin', 'ao', true]]);
  // A source that is not cited can link two others.
  assert.deepEqual(of([press('x', {originUrl:'https://a.press.example/1'}), all[1]], [...all, press('x', {originUrl:'https://a.press.example/1'})]), [['origin', 'xb', false]]);
  assert.deepEqual(of([press('a', {originUrl:'https://garam.example/1'}), press('b', {originUrl:'https://garam.example/2'})]), []);
  assert.deepEqual(of([press('a', {originUrl:'https://garam.example/'}), press('b', {originUrl:'https://garam.example/'})]), []);
  // Two passages of one document, or one source.
  assert.deepEqual(of([all[0], {...all[0], id:'d', excerpt:'다른 대목'}]), []);
  assert.deepEqual(of([all[0]]), []);

  assert.deepEqual(of([press('a', {excerpt:release}), press('b', {excerpt:'“' + release.replace(/ /gu, '  ') + '”'})]), [['text', 'ab', false]]);
  assert.deepEqual(of([press('a', {excerpt:release}), press('b', {excerpt:'도서관 소식이다. ' + release + ' 시장은 고맙다고 했다.'})]), [['text', 'ab', false]]);
  assert.deepEqual(of([press('a', {excerpt:release}), press('b', {excerpt:release.replace('밝혔다', '알렸다')})]), [['text', 'ab', false]]);
  // Two reports of one series have the same words and other figures.
  assert.deepEqual(of([press('a', {excerpt:release}), press('b', {excerpt:release.replace('1,200', '1,900').replace('12%', '9%')})]), []);
  assert.deepEqual(of([press('a', {excerpt:'참가자 50명.'}), press('b', {excerpt:'참가자 50명.'})]), []);
  // Two decisions in one set wording. Their names differ only in a figure or a date.
  const decided = (...titles) => of(titles.map((title, i) => press('ab'[i], {title, excerpt:'위원회는 다음 회의까지 기준 요금을 현 수준(1,250원)에서 유지하여 운용하기로 하였다.'})));
  for (const titles of [['10월 요금 결정문', '11월 요금 결정문'], ['요금 결정문(2026.10.23)', '요금 결정문(2026.11.27)'], ['요금 결정문 2026-10-23', '요금 결정문 2026-11-27'],
    ['요금 결정문(10.23)', '요금 결정문(11.27)'], ['제3차 요금위원회 회의록', '제4차 요금위원회 회의록'], ['요금 결정문(2026.10.23.(금))', '요금 결정문(2026.11.26.(목))'],
    ['2026년 10월 23일 요금 결정문', '요금 결정문 (2026. 11. 27.)'], ['제12호 고시', '제13호 고시']]) assert.deepEqual(decided(...titles), [], titles.join());
  // Two papers with one text, whatever their names or headlines hold, and one document named twice.
  for (const titles of [['가람일보 12월 3일 자', '나루신문 12월 4일 자'], ['요금 5년 뒤 다시 정한다', '요금위, 2031년에 요금 재논의'], ['“10년 숙원 풀렸다” 요금 동결', '요금 동결, 2027년 상반기까지'],
    ['10월 요금 결정문', '요금 결정, 10월에도 유지'], ['요금 결정문', '요금 결정문'], ['요금 결정문(2026.10.23)', '요금 결정문 2026년 10월 23일']]) assert.deepEqual(decided(...titles), [['text', 'ab', false]], titles.join());
  assert.deepEqual(of([press('a', {excerpt:release}), press('b', {excerpt:'가람시 도서관을 찾은 사람은 지난달 3만 1,200명이다. 1년 전에는 2만 7,860명이었다.'})]), []);
});

const text = ['□ 고용 동향', '취업률은 51%였다. 실업률은 3.0%로 지난해 같은 달보다 0.2%p 낮았다.', '○ 청년층 실업률은', '  7.1%로 전년과 동일',
  '취업자는 2억 3,000만 명이다.', '수익률은 -3.2%였다.', '시장은 “예산을 늘리지 않겠다”고 말했다.', '[표 3] 지역별 현황', '서울\t51.2\t49.3'].join('\n');
const changed = (excerpt, taken = true) => notes.changedLines(excerpt, text, taken).map(({line}) => line);

test('본문에서 가져온 뒤 고친 줄만 가장 가까운 줄과 함께 알린다', () => {
  assert.deepEqual(notes.changedLines('취업률은 71%였다.', text, true), [{line:'취업률은 71%였다.', closest:'취업률은 51%였다.'}]);
  for (const excerpt of ['취업률은 71%였다.', '취업률은 151%였다.', '실업률은 3.0%로 지난해 같은 달보다 0.2%p 높았다.', '취업자는 3,000만 명이다.',
    '수익률은 3.2%였다.', '시장은 “예산을 늘리겠다”고 말했다.', '청년층 실업률은 7.7%로 전년과 동일']) assert.deepEqual(changed(excerpt), [excerpt]);
  // A short sentence with a long figure, and a cell of a table.
  for (const [line, from, taken] of [['흡연율은 32.1%였다.', '흡연율은 31.2%였다. 음주율은 52.1%였다.', false], ['흡연율은 1,234.5명이다.', '흡연율은 1,243.5명이다.', false], ['실업률 3.9%', '실업률 3.0%', true]])
    assert.equal(notes.changedLines(line, from, taken).length, 1, line);
  // Only the changed line of a longer excerpt.
  assert.deepEqual(changed('취업률은 51%였다. 실업률은 3.9%로 지난해 같은 달보다 0.2%p 낮았다.\n취업자는 2억 3,000만 명이다.'),
    ['실업률은 3.9%로 지난해 같은 달보다 0.2%p 낮았다.']);
});

test('그대로 옮겼거나 줄인 발췌, 다른 문서의 글에는 말하지 않는다', () => {
  for (const excerpt of [text, '취업률은 51%였다.', ' 취업률은  51% 였다', '실업률은 3.0%로 […] 0.2%p 낮았다.', '취업률은 51%였다. (중략) 취업자는 2억 3,000만 명이다.',
    '실업률은 3.0%로 0.2%p 낮았다.', '실업률은 지난해 같은 달보다 0.2%p 낮았다', '청년층 실업률은 7.1%로 전년과 동일', "시장은 '예산을 늘리지 않겠다'고 말했다.",
    '[2026년] 취업률은 51%였다.', '표 3 지역별 현황\n서울 51.2 49.3', '예산안은 어제 본회의를 통과했다.', '', ' \n']) assert.deepEqual(changed(excerpt), [], excerpt);
  assert.deepEqual(notes.changedLines('취업률은 71%였다.', '', true), []);
  // An editor who shortens a sentence also moves its endings and leaves out brackets.
  const minutes = '○한도윤 의원  재석 19명 중 찬성 13명, 반대 4명, 기권 2명으로 가결했고, 총사업비(국비 포함)는 187억 6천만 원입니다.\n저는 이 안에 반대하지 않습니다. 과장은 “노선은 줄이지 않는다”며 “간격도 지키겠다”고 말했다.';
  const of = excerpt => notes.changedLines(excerpt, minutes, true).length;
  for (const excerpt of ['찬성 13명, 반대 4명으로 가결했다.', '총사업비는 187억 6천만 원이다.', '한도윤 의원: 저는 이 안에 반대하지 않습니다.', '○한도윤 의원 저는 이 안에 반대하지 않습니다.',
    '과장은 “노선은 줄이지 않는다”고 말했다.']) assert.equal(of(excerpt), 0, excerpt);
  for (const excerpt of ['찬성 13명, 반대 2명, 기권 4명으로 가결했다.', '총사업비는 187억 원이다.', '저는 이 안에 반대합니다.', '저는 이 안에 찬성합니다.', '과장은 “노선은 줄인다”고 말했다.', '서가람 의원: 저는 이 안에 찬성합니다.'])
    assert.equal(of(excerpt), 1, excerpt);
  // An excerpt that was typed by hand can be from another document, so one changed word is the limit.
  assert.deepEqual(changed('취업률은 71%였다.', false), ['취업률은 71%였다.']);
  assert.deepEqual(changed('실업률은 3.4%로 지난해 같은 달보다 0.1%p 낮았다.', false), []);
  assert.deepEqual(changed('실업률은 3.4%로 지난해 같은 달보다 0.1%p 낮았다.'), ['실업률은 3.4%로 지난해 같은 달보다 0.1%p 낮았다.']);
});

test('본문에 이어서 나오는 낱말만 옮긴 발췌에는 말하지 않는다', () => {
  const texts = [text, '가람시 주차장 조례\n제정 2019. 3. 5. 조례 제812호, 개정 2026. 7. 1. 조례 제1204호\n제12조 100분의 50을 감면한다. 만 65세 이상은 3만 원, 만 18세 미만은 1만 2천 원이다.',
    '조사 기간은 2026. 9. 1.부터 2026. 9. 14. 만 18세 이상 1,204 조사 방법 면접\n등록일 2026.09.08 조회 1,204 전화 031-000-1234 백운구청',
    '구분 2024 2025 천안시 12,410 11,732 조치원읍 870 981 백분율 33.1 36.6 억새 축제 1 3\n코로나19 백신 접종률은 71.2%였다. 천 명 가운데 7³대를 뺀 △3.2%다.'];
  let runs = 0;
  for (const document of texts) for (const line of document.split('\n')) {
    const words = line.trim().split(/\s+/);
    for (let from = 0; from < words.length; from++) for (let to = from + 2; to <= words.length; to++) {
      // 2억 is another amount than 2억 3,000만.
      if ([from, to].some(cut => /\d[조억만천백]$/u.test(words[cut - 1] || '') && /^\d/u.test(words[cut] || ''))) continue;
      const run = words.slice(from, to).join(' ');
      for (const taken of [true, false]) assert.deepEqual(notes.changedLines(run, document, taken), [], run);
      runs++;
    }
  }
  assert.ok(runs > 400, String(runs));
  assert.deepEqual(notes.changedLines('코로나19 접종률은 71.2%였다.', texts[3], true), []);
});

test('바뀐 어미와 같은 수를 달리 적은 발췌에는 말하지 않고, 바뀐 수와 낱말은 알린다', () => {
  const minutes = ['보행로 정비는 두 단계로 나누어 합니다. 1단계 구간은 860m이고 올해 안에 끝납니다.', '2단계는 예산이 아직 없습니다. 대신 역 앞에 52면을 새로 만듭니다.',
    '공사비는 19억 4,000만 원이 듭니다. 관내 1,200가구를 대상으로 했습니다.', '적당하다는 답이 51.0%로 더 많았다. 접수는 2026년 9월 8일에 됐습니다. 주차장 7³대를 늘렸다.', '수익률은 ▼3.2%다. ’25년 면적은 3천5백만㎡다.', '지난달 이용자는 줄지 않았습니다. 피해가 회복되지는 않았지만 공사는 끝났다.'].join('\n');
  for (const taken of [true, false]) for (const excerpt of ['보행로 정비는 두 단계로 나누어 한다.', '1단계 구간은 860m이고 올해 안에 끝난다.', '2단계는 예산이 아직 없다.', '대신 역 앞에 52면을 새로 만든다.',
    '공사비는 19억 4,000만 원이 든다.', '공사비는 19억 4천만 원이 든다.', '공사비는 1,940,000,000원이 듭니다.', '관내 1200가구를 대상으로 했다.', '적당하다는 답이 51%로 더 많았다.',
    '접수는 2026-09-08에 되었다.', '주차장 7대를 늘렸다.', '수익률은 -3.2%다.', '2025년 면적은 3,500만 제곱미터다.', '보행로를 새로 만드는 일은 두 단계다.']) assert.deepEqual(notes.changedLines(excerpt, minutes, taken), [], excerpt);
  for (const excerpt of ['1단계 구간은 680m이고 올해 안에 끝난다.', '2단계는 예산이 아직 있다.', '공사비는 19억 원이 든다.', '공사비는 14억 9천만 원이 든다.', '관내 1,200명을 대상으로 했다.', '적당하다는 답이 51%로 더 적었다.', '주차장 73대를 늘렸다.', '지난달 이용자는 줄었습니다.', '피해가 회복됐지만 공사는 끝났다.'])
    assert.equal(notes.changedLines(excerpt, minutes, true).length, 1, excerpt);
});

test('마지막 낱말이 반대말로 바뀐 줄은 다음 줄에 그 낱말이 있어도 알린다', () => {
  const pages = [
    ['□ 소비자물가지수는 전년동월대비 2.4% 상승', '□ 생활물가지수는 전년동월대비 1.1% 하락', '상승', '하락'],
    ['수출은 610억 달러로 한 해 전보다 8.4% 증가', '수입은 513억 달러로 한 해 전보다 1.2% 감소', '증가', '감소'],
    ['영업이익은 121억 원으로 한 해 전보다 늘었다.', '순이익은 92억 원으로 한 해 전보다 줄었다.', '늘었다', '줄었다'],
    ['○의장 서가람 도로 조례안은 원안대로 가결되었음을 선포합니다.', '○의장 서가람 다음 주차 조례안은 부결되었음을 선포합니다.', '가결', '부결'],
  ];
  for (const [first, second, word, opposite] of pages) for (const taken of [true, false]) for (const from of [first, first + '\n' + second, second + '\n' + first]) {
    const wrong = first.replace(word, opposite);
    assert.deepEqual(notes.changedLines(wrong, from, taken).map(({closest}) => closest), [first], wrong);
    assert.deepEqual(notes.changedLines(first, from, taken), []);
  }
  // Another word for the same direction, and a line that takes its subject from the one before.
  const from = pages.slice(0, 2).flatMap(([first, second]) => [first, second]).join('\n');
  for (const taken of [true, false]) for (const excerpt of ['소비자물가지수는 전년동월대비 2.4% 오름', '수출은 610억 달러로 한 해 전보다 8.4% 늘었다', '소비자물가지수는 2.4% 상승, 생활물가지수는 1.1% 하락', '지난달 수입은 1.2% 감소'])
    assert.deepEqual(notes.changedLines(excerpt, from, taken), [], excerpt);
});

test('아주 긴 줄은 견주지 않아 화면이 멈추지 않는다', () => {
  const words = Array.from({length:40000}, (_, i) => '낱말' + i * 7919 % 40000), long = words.join(' ');
  const excerpt = words.slice(100, 3600).map((word, i) => i % 9 ? word : '다른말').join(' '), start = Date.now();
  assert.deepEqual(notes.changedLines(excerpt, long, true), []);
  assert.ok(Date.now() - start < 3000);
});
