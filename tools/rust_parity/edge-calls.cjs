// Print hand-written calls for refusals and branches that tests and sessions rarely reach.
'use strict';
const path = require('node:path');
const {encode, review, clockAt, setClock} = require('./codec.cjs');
setClock(() => clockAt(0));
const [engine, , snapshot, rubric] = review.map(name => require(path.join(__dirname, 'reference', name + '.js')));
const call = (module, fn, ...args) => process.stdout.write(JSON.stringify({module, fn, args: args.map(encode)}) + '\n');
const E = 'factcheck-engine', W = 'workspace-snapshot', R = 'article-rubric', C = 'field-citation', V = 'revision-draft';
const source = (id, excerpt, more) => ({id, title: '시의회 회의록', url: `https://${id}.example/record.pdf`, locator: '2쪽', excerpt, version: '확정본', ...more});
const base = source('a', '사업비는 10억 원이다.');

// Catalogue checks and their order.
const catalogs = [undefined, null, {}, 'x', [null], [3], [[]], [{}], [{...base, id: ''}], [{...base, id: 7}], [{...base, url: ' '}], [{...base, locator: null}], [{...base, excerpt: '\u3000'}],
  [{...base, version: '\ufeff'}], [{...base, originUrl: 4}], [{...base, originUrl: null}], [{...base, originUrl: ''}], [{...base, originUrl: ' '}], [{...base, originUrl: 'x'}], [{...base, url: 'record.pdf'}],
  [{...base, url: 'ftp://a.example/x'}], [{...base, url: 'https://user@a.example/x'}], [{...base, url: 'https://:pw@a.example/x'}], [{...base, url: 'file:///x.pdf'}], [{...base, url: 'https://x.invalid/'}],
  [{...base, originUrl: 'mailto:x@a.example'}], [{...base, title: null}], [{...base, title: 3}], [{...base, title: ''}], [base, base], [base, {...base, url: 'x'}], [base, {...base, title: 3}],
  [{...base, pdfPage: '3'}], [{...base, pdfPage: ''}], [{...base, pdfPage: null}], [{...base, pdfPage: 3}], [{...base, pdfPage: '0'}], [{...base, pdfPage: '03'}], [{...base, pdfPage: '9007199254740991'}], [{...base, pdfPage: '9007199254740992'}],
  [{...base, pdfSha256: null}], [{...base, pdfSha256: ''}], [{...base, pdfSha256: 'a'.repeat(64)}], [{...base, pdfSha256: 'A'.repeat(64), pdfPage: '3'}], [{...base, pdfSha256: 'a'.repeat(64), pdfPage: '3'}],
  [{...base, pdfSha256: 'a'.repeat(64), pdfPage: 3}], [{...base, pdfSha256: 'a'.repeat(64), pdfPage: 'x'}], [{...base, pdfSha256: 'a'.repeat(64), pdfPage: ''}], [{...base, url: 'https://a.example/x.xlsx', pdfPage: '3'}],
  [{...base, url: 'https://a.example/x.html', pdfPage: '3'}], [{...base, url: 'https://a.example/x.html#/file/3', pdfPage: '3'}], [{...base, extra: 1}], [{...base, id: ' a'}], [{...base, id: '가'}, {...base, id: 'Z'}, {...base, id: '😀'}, {...base, id: '\uffee'}]];
for (const sources of catalogs) call(E, 'prepare', '사업비는 10억 원이다. 위원장은 “사업비는 10억 원이다”고 말했다.', sources, []);
for (const [article, receipts] of [[null, []], [3, []], ['', []], [' \n', []], ['가.', null], ['가.', {}], [undefined, undefined], ['가.', undefined], [null, null]]) call(E, 'prepare', article, [], receipts);
call(E, 'prepare', null, 'x', []);
for (const [hash, page] of [[undefined, undefined], [undefined, 3], [null, '3'], ['', ''], ['a'.repeat(64), undefined], ['a'.repeat(64), '3'], ['a'.repeat(64), '3 '], ['a'.repeat(63), '3'], ['a'.repeat(64), 3]]) call(E, 'validatePdfBinding', hash, page);
// Zero and false are not text, and JavaScript also takes them for a missing value.
for (const value of [0, false, true, [], {}]) {
  call(E, 'validatePdfBinding', 'a'.repeat(64), value); call(E, 'prepare', '가.', [{...base, pdfPage: value, pdfSha256: 'a'.repeat(64)}], []);
  for (const pdfPage of [undefined, '3']) { call(E, 'sourceTarget', {...base, originUrl: value, pdfPage}); call(C, 'fromSource', {...base, originUrl: value, pdfPage}); }
}
for (const page of ['', '0', '3', ' 3 ', '0x3', '3.0', '3e0', '+3', 'inf', 'Infinity', 'nan', '３']) for (const locator of ['3쪽', 'PDF 0쪽', 'PDF 3쪽', 'PDF 1~5쪽', 'ＰＤＦ ３페이지', `PDF 1~${'9'.repeat(400)}쪽`]) call(E, 'pdfPageInLocator', locator, page);
// Long runs. A pattern that starts over at every character takes minutes here.
for (const run of ['가', '1', '1,', '가 ', '1 ', '다. ', '했고 ', '“가”']) for (const text of [run.repeat(20000 / run.length), `위원장은 “${run.repeat(2000)}”고 말했다.`]) {
  call(E, 'prepare', text, [base], []); call(E, 'prepare', '2024년 사업비는 10억 원으로 확정됐다.', [{...base, excerpt: text}], []);
}

// A vote without an amount, and a rate that an excerpt states in a sentence.
const minutes = source('m', '예산안은 원안대로 가결되었음을 선포합니다.', {title: '시의회 회의록'}), rate = source('r', '도서관 사업 집행률 88.2%', {title: '결산 설명'});
for (const article of ['시의회는 2일 예산안을 의결했다.', '시의회는 예산안 300억 원을 의결했다.', '도서관 사업의 집행률은 88.2%였다.', '체육관 사업의 집행률은 88.2%였다.'])
  for (const sources of [[minutes], [rate], [minutes, rate, source('u', '도서관 사업 이용자 3만 명')]]) call(E, 'prepare', article, sources, []);

// Passages.
const articles = ['가”나.” 다.', '“가나다.”', '의회가 예산을 삭감했고 시장이 반발했다고 밝혔다.', '“가. 나” 다. 라.', '“가\n나.” 다.', '가.나. 다', '가。 나！ 다？ 라', '“가나다.” 김 의원은 이같이 말했다. 다음.', '“가나다.” 의회는 예산을 의결했다. 끝.', '"가나다.” 다음 문장이다.', '「가나다.」 다음 문장이다.',
  '“가나다.”고 말했다. 다음.', '“가나다.” 고 말했다. 다음.', '“가나다.” 하는 수 없이 물러났다.', '“가나다.” 하는 발언이다.', '“가.” 그가 물었다. “나.” 그는 답했다.', '“가.” 김 의원의 말이다. 끝.', '“가.” 등의 발언이 이어졌다.', '“가.”\n말했다.', '‘가.’ “나.” 다.',
  '의회가 예산을 삭감했고 시장은 “부당하다”고 반박했다.', '의회가 예산을 삭감했고 시장은 반발했다.', '시장은 예산을 삭감했고 의회는 “부당하다”고 했다.', '의회 의장이 예산을 삭감했고 의회 사무처가 “맞다”고 말했다.', '의회가 시장이 예산을 삭감했고 의회는 “부당하다”고 밝혔다.',
  '의회가 예산을 삭감했고 바로 물러났다고 말했다.', '검찰에 따르면 시장이 예산을 썼고 의회는 몰랐다.', '예산이 통과됐지만 의회는 부당하다고 밝혔다.', '회의가 열린 가운데 시장이 “찬성한다”고 말했다.', '김 의원은 시장과 면담한 뒤 취재진이 묻자 “모른다”고 답했다.', '“가고, 나” 했고 시장은 “다”고 말했다.',
  '사업비는 10억 원이다. 사업비는 10억 원이다.', '사업비는 10억 원이다.\n\n사업비는 10억 원이다.', '사업비는 10억 원이다.\r\n사업비는 10억 원이다.\r\r끝.', '😀 사업비는 10억 원이다. 😀 사업비는 10억 원이다.', '\u2028가나다.\u2029라마바.\u0085사아자. \u00a0차카타.\ufeff', 'e\u0301. é. ｶﾞ.'];
for (const article of articles) call(E, 'prepare', article, [base], []);

// Verdicts.
const speech = source('talk', '위원장: 참여자는 50명이었다.'), roll = source('roll', '참여자 명부에는 30명이 적혀 있다.', {title: '참여자 명부'});
const sources = [base, speech, roll, source('copy', '위원장은 “참여자는 50명이었다”고 밝혔다.'), source('reprint', '다른 문장이다.', {originUrl: speech.url}), source('viewer', '세 번째 문장이다.', {url: 'https://v.example/view?file=https%3A%2F%2Ftalk.example%2Frecord.pdf'})];
const attempts = {
  '사업비는 10억 원이고 참여자는 50명이다.': [{status: 'partial', factSpan: '사업비는 10억 원이고'}, {status: 'partial', factSpan: '참여자는 50명이다.'}, {status: 'partial', factSpan: '참여자는 50명'}, {status: 'partial', factSpan: ''}, {status: 'partial', factSpan: null}, {status: 'partial', factSpan: '사업비는 10억 원이고 참여자는 50명이다.'}],
  '예산이 삭감됐고, 예산이 삭감됐고, 결산이 통과됐다.': [{status: 'partial', factSpan: '예산이 삭감됐고'}, {status: 'partial', factSpan: '결산이 통과됐다.'}, {status: 'partial', factSpan: '예산이 삭감됐고, 예산이 삭감됐고, 결산이 통과됐다'}],
  '의회가 예산을 삭감했고 이는 무책임한 결정이다.': [{status: 'mixed', factSpan: '의회가 예산을 삭감했고', opinionSpan: '이는 무책임한 결정이다'}, {status: 'mixed', factSpan: '의회가 예산을 삭감했고', opinionSpan: '삭감했고 이는 무책임한 결정이다'}, {status: 'mixed', factSpan: '의회가 예산을 삭감했고', opinionSpan: '무책임한 결정이다'},
    {status: 'mixed', factSpan: '이는 무책임한 결정이다.', opinionSpan: '의회가 예산을 삭감했고'}, {status: 'mixed', factSpan: '의회가 예산을 삭감했고', opinionSpan: ' 이는'}, {status: 'mixed', factSpan: '의회가 예산을 삭감했고', opinionSpan: '없는 말'}],
  '사업비가 10억 원으로 확정되는 경우 이용자가 늘었고 무능하다.': [{status: 'partial', factSpan: '이용자가 늘었고'}],
  '의회가 예산을 삭감했다면 이용자는 줄었고, 이는 무능하다.': [{status: 'partial', factSpan: '이용자는 줄었고'}, {status: 'partial', factSpan: '이용자는 줄었고, 이는 무능하다.'}],
  '예산은 3억 원으로 확정됐고, 부당하다고 시장은 밝혔다.': [{status: 'partial', factSpan: '예산은 3억 원으로 확정됐고'}],
  '부당하다고 시장은 밝혔다, 예산은 3억 원으로 확정됐다.': [{status: 'partial', factSpan: '예산은 3억 원으로 확정됐다.'}],
  '사업비는 10억 원이고,': [{status: 'partial', factSpan: '사업비는 10억 원이고'}],
  '의회에 따르면, 예산을 3억 원 삭감했고, 결산이 통과됐다.': [{status: 'partial', factSpan: '예산을 3억 원 삭감했고'}, {status: 'partial', factSpan: '결산이 통과됐다.'}],
  '위원장은 “참여자는 50명이었다”고 말했다.': [{status: 'attribution', sourceIds: ['talk']}, ...['unverified', 'opinion', 'supported', 'contradicted', 'x', 3, null].map(contentStatus => ({status: 'attribution', sourceIds: ['talk'], contentStatus, contentChecked: true, contentReason: '대조했다.', contentSourceIds: ['roll']})),
    ...[['talk'], ['copy'], ['reprint'], ['viewer'], [], ['roll', 'roll'], ['none'], null, 'roll', [3]].map(contentSourceIds => ({status: 'attribution', sourceIds: ['talk'], contentStatus: 'contradicted', contentChecked: true, contentReason: '대조했다.', contentSourceIds})),
    {status: 'attribution', sourceIds: ['talk'], contentStatus: 'supported', contentChecked: false, contentReason: '대조했다.', contentSourceIds: ['roll']}, {status: 'attribution', sourceIds: ['talk'], contentStatus: 'supported', contentChecked: true, contentReason: ' ', contentSourceIds: ['roll']},
    {status: 'fact'}, {status: 'contradicted'}, {status: 'contradicted', correction: ''}, {status: 'contradicted', correction: ' ', correctionChecked: true}, {status: 'contradicted', correction: '참여자는 30명이다.'}, {status: 'contradicted', correction: '참여자는 30명이다.', correctionChecked: true}, {status: 'contradicted', correction: 3, correctionChecked: true}],
};
const claims = ['참여자는 50명이었다', '참여자는 50명', '참여자는 50명이었나', '참여자는 50명이 아니라', '참여자는 50명이었고 예산은 3억 원이었다', '참여자는 50명, 예산은 3억 원이다', '예산은 1,200만 원이다', '무책임하다', '그 결정은 부당하다', '치적이다', '내년 예산은 3억 원이다', '내년 예산이 3억 원으로 확정됐다',
  '참여자는 50명으로 추정된다', '참여자가 늘 것으로 예상된다', '참여자는 50명일 것이다', '예산을 늘리겠다', '예산을 늘렸습니까', '참여자는 50명이에요', '참여자는 1.5배였다', '참여자는 50명이다. 예산은 3억 원이다', '횡령 의혹이 있다', '참여자는 50명이라면 좋다', 'A사는 ‘50명’이라고 했다', '참여자는 50명 예산은 3억 원이었다'];
const frames = [c => `위원장은 “${c}”고 말했다.`, c => `위원장은 ${c}고 말했다.`, c => `위원장은 ‘${c}’고 밝혔다.`, c => `위원장은 '${c}'고 밝혔다.`, c => `위원장은 “${c}”고 말한 적이 없다고 밝혔다.`, c => `위원장은 “${c}”고 물었다.`, c => `의회가 3억 원을 삭감하자 위원장은 “${c}”고 말했다.`, c => `“${c}”고 위원장은 말했다.`,
  c => `위원장은 “${c}”며 “맞다”고 말했다.`, c => `위원장은 7월 3일 ${c}고 밝혔다.`, c => `위원장은 3일 만에 ${c}고 밝혔다.`, c => `위원장은 "${c}"고 말했다`, c => `위원장은 절반이 떠난 뒤 “${c}”고 말했다.`, c => `위원장은 “${c}”는 말이 사실이 아니라고 말했다.`,
  c => `위원장은 ” “${c}”고 말했다.`, c => `위원장은 “${c.replace(/\d[\d,.]*[가-힣]?/, '‘$&’')}”고 말했다.`];
for (const claim of claims) for (const frame of frames) attempts[frame(claim)] ??= ['opinion', 'supported', 'contradicted'].map(contentStatus => ({status: 'attribution', sourceIds: ['talk'], contentStatus, contentChecked: true, contentReason: '대조했다.', contentSourceIds: ['roll']}));
for (const [article, decisions] of Object.entries(attempts)) for (const row of engine.prepare(article, sources).rows)
  for (const decision of decisions) call(E, 'decide', row, {sourceIds: ['a'], reason: '대조했다.', acknowledged: true, ...decision}, sources);
const [row] = engine.prepare('사업비는 10억 원이다.', sources).rows, fact = {status: 'fact', sourceIds: ['a'], reason: '대조했다.', acknowledged: true};
for (const decision of [fact, {}, {...fact, acknowledged: 1}, {...fact, status: 'attribution'}, {...fact, status: null}, {...fact, reason: ''}, {...fact, reason: 3}, {...fact, sourceIds: null}, {...fact, sourceIds: 'a'}, {...fact, sourceIds: []}, {...fact, sourceIds: ['a', 'a']}, {...fact, sourceIds: ['x']},
  {...fact, status: 'held', sourceIds: []}, {...fact, sourceIds: ['talk', 'a', 'roll']}, {...fact, reason: ' 앞뒤 공백 '}]) call(E, 'decide', row, decision, sources);
call(E, 'decide', row, fact, [base]); call(E, 'decide', row, fact, null); call(E, 'decide', row, fact, [{}]);
call(E, 'decide', {...row, sourceKey: 'x'}, fact, sources);

// Transcripts that repeat a speech.
const talk = '위원장: 참여자는 50명이었다.', [spoken] = engine.prepare('위원장은 “참여자는 50명이었다”고 말했다.', sources).rows;
const repeats = ['위원장: “참여자는 50명이었다”', '위원장： 참여자는  50명이었다。', '시의회 속기록\n위원장: 참여자는 50명', '속기록\n위원장: 참여자는 50명', '위원장: 참여자는 50명', '위원장은 "참여자는 50명이었다"라고 밝혔다', '위원장은 참여자는 50명이었다고 밝혔다', '김 의원: 참여자는 50명이었다.', '위원장: 참여자는 50명이었다.\n김 의원: 아니다.',
  '위원장: 참여자는 50명이었다.\n\n위원장: 참여자는 50명이었다.', '위원장  :  “참여자는, 50명이었다.”', '위원장: “참여자는 50명이었다” “맞다”', '위원장: \u201850명이었다\u2019', '집계표\n위원장: 참여자는 50명이었다.', 'ｘ: 참여자는 50명이었다.', '참여자 명부\n가: 1\n나: 2', '위원장: “.”\n위원장: 참여자는 50명이었다.', '위원장: .'];
for (const title of ['시의회 회의록', '참여자 명부', '속기록']) for (const excerpt of repeats) {
  const list = [source('talk', talk), source('other', excerpt, {title})], now = engine.prepare(spoken.text, list).rows[0];
  call(E, 'decide', now, {status: 'attribution', sourceIds: ['talk'], reason: '대조했다.', acknowledged: true, contentStatus: 'supported', contentChecked: true, contentReason: '대조했다.', contentSourceIds: ['other']}, list);
}

// Suggestions.
const budget = source('budget', '2024년 도로 정비 예산은 20억 원으로 확정됐다. 2023년 결산액은 18억 원이다.', {title: '2024년 도로 정비 사업 결산서'});
const catalogue = [budget, source('north', '북부 도서관 이용자는 300명이다.', {title: '북부 도서관 이용 통계'}), source('south', '남부 도서관 이용자는 200명이다.', {title: '남부 도서관 이용 통계'}), source('draft', '도로 정비 예산 요구액 25억 원', {title: '2024년 예산안', version: '초안'}),
  source('table', '구분 | 본예산 | 결산\n도로 정비 | 20 | 18', {title: '2024년 결산', locator: '표 1 (단위: 억원)'}), source('river', '하천 정비 사업 결산액 7억 원', {title: '하천 정비 사업', locator: '2021년 결산 표'}), source('quarter', '2024년 1분기 참여자는 40명이다. 3월 참여자는 10명이다.', {locator: '2024년 1분기 표'})];
for (const text of ['북부 도서관 이용자는 300명이다.', '도서관 이용자는 300명이다.', '2024년 도로 정비 사업 예산은 20억 원으로 확정됐다.', '2023년 도로 정비 사업 결산액은 얼마인가?', '2024년 도로 정비 사업 요구액은 25억 원이다.', '도로 정비 예산을 집행했다.', '2022년 도로 정비 사업 결산액은 18억 원이다.', '2024년 2분기 참여자는 40명이다.', '2024년 1분기 참여자는 40명이다.',
  '2024년 3월 참여자는 10명이다.', '2023~2024년 참여자는 40명이다.', '시행 이후 이용률이 이전보다 10% 줄었다.', '시행 뒤 도서관 이용자가 이전보다 절반 줄었다.', '시행 이후 이용률이 참여율이 이전보다 줄었다.', '시행 이후 결과가 이전보다 줄었다.', '시행 이후 결과가 도서관 이용자 수보다 줄었다.', '시행 이후 줄었다.', '시행 이후 도서관 이용자가 크게 줄었다.', '시행 이후 도서관은 이용자가 이전보다 10% 줄었다.', '2021년 하천 정비 사업 결산액은 얼마인가?', '도서관 이용자 수의 기준 시점은 불분명하다.', '도서관 이용자가 언제인지 알 수 없다.', '잠정 예산은 20억 원이다.', '도로 정비 예산은 삭감됐고 결산은 통과됐다.',
  '2024년 도로 정비 예산의 집행률은 90%이다.', '위원장은 “북부 도서관 이용자는 300명이다”고 말했다.', '도로정비 예산은 20억 원으로 확정됐다.', '2024년 도로 정비 본예산은 20억 원이다.', '2024년 도로 정비 결산은 18억 원이다.']) {
  call(E, 'prepare', text, catalogue, []); call(E, 'prepare', text, [...catalogue].reverse(), []);
}
const polls = ['A 후보 지지율은 45%, B 후보 지지율은 41%였다.', '두 후보의 지지율 격차는 4%포인트다.', '여론조사에서 여당 45%, 야당 41%로 나타났다.', '지지율은 45%와 41%로 오차범위 밖이다.', '여론조사 결과 45%가 찬성했다.', '후보 A의 지지율은 45%, 후보 B는 41%다.'];
for (const first of polls) for (const second of ['격차는 오차범위 안이다.', '두 후보의 격차는 통계적으로 유의하다.', '오차범위 안이다.', '참여자는 50명이다.']) for (const gap of [' ', '\n', '\n\n']) call(E, 'prepare', first + gap + second, [], []);
for (const text of ['최종 보고서를 7월 3일 제출했다.', '보고서를 제출했다.', '최종 보고서를 제출했다고 밝혔다.', '최종 보고서를 7월 3일 냈다.', '최종 자료를 기한 뒤 냈다.', ' ', '정식 서류를 접수했다'])
  for (const excerpt of ['사전 검토용 접수 7월 1일', '최종본 접수일 7월 3일, 사전 검토용 접수 7월 1일', '자료 공개 예정 7월 5일', '접수일 7월 3일, 초안 제출', '최종 접수 예정', '사전 검토용 접수가 아님', '사전 검토용 접수. 최종본을 제출했다.', ''])
    for (const title of ['접수 대장', '최종 접수 대장', '초안', undefined]) call(E, 'filingSourceCaution', text, {title, locator: '1쪽', version: '확정본', excerpt});

for (const word of ['예정', '계획', '예고', '여부', '확인 중', '미접수', '미제출', '아직', '않음', '주장', '부인', '사실무근', '오류', '취소', '접수 전', '제출 전', '접수', '완료'])
  for (const marker of ['최종', '실제', '정식', '본접수', '']) call(E, 'filingSourceCaution', '최종 보고서를 7월 3일 제출했다.', {title: '접수 대장', excerpt: `가접수 7월 1일, ${marker} 접수일 7월 3일 ${word}`});

// Thresholds: one input on each side of every limit in the engine.
const nouns = ['도서관', '이용자', '주차장', '체육관', '박물관', '미술관'], place = nouns.join(' ');
for (const quote of ['참여자 쉰', '참여자 오십', '참여자 오십명']) for (let n = 1; n <= nouns.length; n++) for (const more of ['', ' 300명']) for (const title of ['회의록', '자료집']) {
  const rivals = [source('z', `${quote} ${nouns[0]}`, {title}), source('b', nouns.slice(0, n).join(' ') + more, {title: '자료집'})];
  call(E, 'prepare', `위원장은 ${place} 300명을 두고 “${quote}”이라고 말했다.`, rivals, []);
  call(E, 'prepare', `${place} 300명은 ${quote}이다.`, [source('z', quote, {title}), rivals[1]], []);
  call(E, 'prepare', `${place} 300명은 ${quote}이다.`, [source('z', nouns[1], {title: nouns[1]}), rivals[1]], []);
}
for (const subject of ['비율', '용량', '온도', '이용률', '이용도', '도서관', '공공시설', '공공도서관', '대출이용률']) for (const excerpt of ['시행 비품', '시행 용지', '시행 온실', '시행 이용', '시행 시설', '시행 서관', '시행 도서관', '시행 용률', '시행 율'])
  call(E, 'prepare', `제도 시행 이후 ${subject}이 이전보다 줄었다.`, [source('a', excerpt, {title: '제도', locator: '1쪽'})], []);
for (let n = 1; n <= 14; n++) for (const other of ['남부', '북부']) {
  const rest = Array.from({length: n - 1}, (_, i) => `항목${'가나다라마바사아자차카타파하'[i]}`).join(' ');
  call(E, 'prepare', `북부 ${rest} ${place} 수는 300명이다.`, [source('a', `${other} ${place} 300명`, {title: `남부 ${rest}`.trim()}), source('b', '이용자', {title: `북부 ${rest}`.trim()})], []);
}
for (let depth = 0; depth <= 7; depth++) {
  let url = 'https://files.example/a.pdf?utm_source=x';
  for (let i = 0; i < depth; i++) url = `https://v${i}.example/view?file=${encodeURIComponent(url)}`;
  for (const other of ['https://files.example/a.pdf', url.replace('utm_source%', 'utm_medium%').replace('utm_source=', 'utm_medium='), 'https://v0.example/view']) {
    const two = [source('a', '가.', {url}), source('b', '나.', {url: other})];
    call(E, 'sameSourceDocument', two, ...two);
  }
}
for (const speaker of ['그는', '김 의원은', '김 모 의원은', '또 김 모 의원은']) for (const verb of ['말했다.', '덧붙였다.', '이같이 말했다.', '물었다.', '웃었다.']) for (const gap of [' ', '\n', '\n\n']) call(E, 'prepare', `“회의는 끝났다.”${gap}${speaker} ${verb} 참여자는 50명이다.`, [], []);
for (const n of [1e-5, 1e-6, 1.5e-6, 9.99e-7, 1e-7, 1.25e-7, 1e19, 1e20, 123456789012345680000, 1e21, 1.5e21, 1e22, 2 ** 53, 2 ** 53 + 2, 2 ** 63, 2 ** 64, 0.1 + 0.2, 5e-324, 1.7976931348623157e308, 100, 1.5, 0]) for (const value of [n, -n]) call(E, 'digestValue', {value: [value]});

// Receipts: every accepted form of a time, and records without a field.
// The Rust port refuses two records that the tool cannot write: a time that only the browser's
// lenient parser accepts (2026-01-02T03:04:05+0900), and a signed record whose binding is not text.
const receipt = engine.decide(row, fact, sources), signed = ({checksum, ...body}) => ({...body, checksum: engine.digestValue(body)});
for (const recordedAt of ['2026-01-02T03:04:05.006Z', '2026-01-02T03:04:05Z', '2026-01-02T03:04Z', '2026-01-02T03:04:05.1Z', '2026-01-02T03:04:05.123456789Z', '2026-01-02T03:04:05', '2026-01-02', '2026-01', '2026', '2026-02-30', '2026-02-31T00:00:00Z', '2026-04-31', '2026-01-32', '2026-00-01', '2026-13-01',
  '2026-01-02T24:00:00Z', '2026-01-02T24:00:01Z', '2026-01-02T25:00Z', '2026-01-02T03:60Z', '2026-01-02T03:04:60Z', '2026-01-02T03:04:05+09:00', '2026-01-02T03:04:05-23:59', '+012026-01-02', '-000001-01-02', '+275759-12-31', '+275761-01-01', '-271820-01-01', '-271822-12-31', '+999999-01-01', '2026-01-02T03:04:05.Z', '2026-01-02T03Z', '', ' ', '어제', null, 5])
  call(E, 'prepare', row.text, sources, [signed({...receipt, recordedAt})]);
for (const key of Object.keys(receipt)) { const {[key]: _, ...rest} = receipt; call(E, 'prepare', row.text, sources, [rest]); call(E, 'prepare', row.text, sources, [signed(rest)]); if (key !== 'binding') call(E, 'prepare', row.text, sources, [signed({...receipt, [key]: null})]); }
call(E, 'prepare', row.text, sources, [receipt, receipt]); call(E, 'prepare', row.text, [base, ...sources.slice(1), source('new', '새 자료다.')], [receipt]);

// Citations.
for (const from of [null, {}, {url: 'x', locator: '2쪽'}, {url: 'https://a.example', locator: ' '}, {url: 3, locator: '2쪽'}, {url: 'https://a.invalid', locator: '2쪽'}, {url: 'https://a.example/x.pdf#page=3', locator: 'PDF 3쪽'}, {url: 'https://a.example/x.pdf#page=3', locator: 'PDF 4쪽'}, {url: 'https://a.example/x.pdf#page=3', locator: 'PDF 2~4쪽 '},
  {url: 'https://a.example/x.pdf#page=3', locator: '3면'}, {url: 'https://a.example/x', pdfPage: '7', locator: '3면'}, {url: 'https://a.example/x', pdfPage: 'x', locator: '3면'}, {url: 'https://a.example/x.html#/doc/1', pdfPage: '7', locator: '표 1'}, {url: 'https://a.example/x.docx', pdfPage: '7', locator: '표 1'}]) call(C, 'fromSource', from);
for (const text of ['', 'Journal 근거 위치', 'Journal 근거 위치\nhttps://a.example/x', 'Journal 근거 위치\nhttps://a.example/x\n2쪽', ' Journal 근거 위치\r\nhttps://a.example/x\r2쪽\n표 1 ', 'Journal 근거 위치\n\n2쪽', 'Journal 근거 위치\nx\n2쪽', '다른 말\nhttps://a.example/x\n2쪽', 'Journal 근거 위치\nhttps://a.example/x\n ']) call(C, 'decode', text);

// Work files.
const empty = Object.fromEntries(snapshot.sourceFields.map(key => [key, '']));
const work = {format: snapshot.schema, article: row.text, articleDraft: row.text, demo: false, sources, receipts: [receipt], rowDrafts: [], articleAssessment: null, articleAssessmentDraft: null, currentId: null, sourceDraft: {id: null, fields: empty}};
const draft = {status: 'held', reason: '', sourceIds: [], factSpan: '', opinionSpan: ''};
const files = [null, 3, [], {}, work, {...work, format: 'x'}, {...work, article: ' ', articleDraft: ''}, {...work, article: ' ', articleDraft: '가.'}, {...work, article: '가.', articleDraft: '나.'}, {...work, article: '…', articleDraft: '…'}, {...work, demo: 'x'}, {...work, sources: null}, {...work, sources: [{}]}, {...work, receipts: null}, {...work, receipts: [null, 3, receipt]}, {...work, blindReview: 1},
  {...work, sources: [{...base, title: null}]}, {...work, sources: [{...base, originUrl: null, pdfPage: null}]}, {...work, sources: [{...base, extra: 1}]}, {...work, sources: [source('m', '가.', {url: 'https://m.invalid/'})]}, {...work, sources: []},
  ...[draft, {...draft, status: 'x'}, {...draft, status: null}, {...draft, status: ''}, {...draft, sourceIds: [3]}, {...draft, contentStatus: 'x'}, {...draft, contentStatus: null}, {...draft, contentSourceIds: null}, {...draft, contentSourceIds: 'x'}, {...draft, contentReason: 3}, {...draft, correction: null}, {...draft, afterEdit: 1}, {...draft, afterEdit: true}, {...receipt}, {...receipt, factSpan: '', opinionSpan: ''}, null, 'x']
    .map(data => ({...work, rowDrafts: [{rowId: row.id, data}]})), {...work, rowDrafts: [null]}, {...work, rowDrafts: [{rowId: 3, data: draft}]}, {...work, rowDrafts: [{rowId: 'none', data: draft}, {rowId: row.id, data: draft}, {rowId: row.id, data: {...draft, status: 'fact'}}]},
  ...[undefined, null, {}, {fields: null}, {fields: {}}, {id: 'a', fields: {...empty, ...base}}, {id: 'a', fields: empty}, {id: 'none', prefillId: 'a', fields: {...empty, title: base.title, url: base.url, version: base.version}}, {id: null, fields: {...empty, originUrl: null, pdfPage: null}}, {id: null, fields: {...empty, title: 3}}, {id: null, fields: {...empty, pdfPage: 3}}, {id: null, fields: Object.values(empty)}, {id: null, fields: ['', '', '', '', '', '', '', '', '']}, {id: 3, prefillId: 3, fields: empty},
    {id: null, fields: empty, pdfSha256: null}, {id: null, fields: empty, pdfSha256: 'a'.repeat(64)}, {id: null, fields: {...empty, pdfPage: '3'}, pdfSha256: 'a'.repeat(64)}, {id: null, fields: empty, locationReview: 'pending'}, {id: null, fields: empty, locationReview: 'confirmed'}, {id: null, fields: empty, locationReview: 'x'}].map(sourceDraft => ({...work, sourceDraft}))];
for (const file of files) {
  for (const fn of ['read', 'validateWork', 'independentInput']) call(W, fn, file);
  call(C, 'registered', file);
  try { snapshot.validateWork(file); call(W, 'hasSourceDraft', file); } catch { /* The page never asks. */ }
}
for (const afterEdit of [true, false, 1, 0, 'x', '', [], null]) call(W, 'read', {...work, receipts: [], rowDrafts: [{rowId: row.id, data: {...draft, status: '', afterEdit}}]});
for (const [status, more] of [['mixed', {opinionSpan: '무책임하다'}], ['mixed', {}], ['partial', {factSpan: '가'}], ['partial', {opinionSpan: '가'}], ['held', {factSpan: '가'}], ['', {}], ['', {reason: '가'}]])
  for (const previous of [undefined, {...receipt, status: 'mixed', reason: '', sourceIds: [], factSpan: '', opinionSpan: ''}]) call(W, 'draftChangesRecord', {...draft, status, ...more}, previous);
call(W, 'draftChangesRecord', undefined, receipt); call(W, 'draftChangesRecord', null); call(W, 'draftChangesRecord', receipt, receipt);
for (const tag of [null, 'x', [], {}, {pairId: 'a'.repeat(32), slot: 'A'}, {pairId: 'a'.repeat(32), slot: 'C'}, {pairId: 'a'.repeat(31), slot: 'A'}, {pairId: 'a'.repeat(32) + '\n', slot: 'A'}, {pairId: 'a'.repeat(32), slot: 'B', x: 1}, {pairId: 3, slot: 'B'}, {slot: 'B', pairId: '0'.repeat(32)}, {pairId: 'A'.repeat(32), slot: 'A'}]) call(W, 'blindTag', tag);

// Ratings.
const pair = [source('left', '가나당 | 인쇄비 3억 원\n다라당 | 인쇄비 5억 원', {locator: '1쪽'}), source('right', '다라당은 결산 자료를 냈다.', {title: '회계 자료'}), source('clip1', '예산 심사 결과 도로 정비 사업비 이십억 원을', {url: 'https://c.example/x.pdf', locator: '3쪽'}), source('clip2', '도로 정비 사업비 이십억 원을 삭감했다', {url: 'https://c.example/x.pdf', locator: '3쪽'}), source('clip3', '가가가나 가가가나 가가가다 결산', {url: 'https://c.example/x.pdf', locator: '3쪽'}), source('clip4', '가가가나 가가가다 결산 승인', {url: 'https://c.example/x.pdf', locator: '3쪽'})];
const report = engine.prepare('가나당은 인쇄비로 3억 원을 썼다. 다라당은 결산 자료를 늦게 냈다. 가나당은 인쇄비로 3억 원을 썼다. 여당은 반대했다.', pair), [one, two, three, four] = report.rows;
const rating = {level: 1, rowId: one.id, quote: one.text, sourceId: 'left', sourceQuote: '가나당 | 인쇄비 3억 원', reason: '이유', impact: '영향', direction: '방향', compareRowId: two.id, compareQuote: two.text, compareSourceId: 'right', compareSourceQuote: '다라당은 결산 자료를 냈다.'};
const ratings = [rating, {...rating, sourceQuote: '다라당 | 인쇄비 5억 원'}, {...rating, sourceQuote: '인쇄비 5억'}, {...rating, sourceQuote: '인쇄비'}, {...rating, compareSourceId: 'left', compareSourceQuote: '다라당 | 인쇄비 5억 원'}, {...rating, compareSourceId: 'left', compareSourceQuote: '인쇄비 3억 원'}, {...rating, compareSourceId: 'left', compareSourceQuote: '인쇄비 5억'},
  {...rating, sourceId: 'right', sourceQuote: '다라당은 결산 자료를 냈다', compareSourceId: 'left', compareSourceQuote: '인쇄비 3억 원'}, {...rating, compareQuote: '가나당은'}, {...rating, compareRowId: three.id, compareQuote: three.text}, {...rating, compareRowId: undefined}, {...rating, compareRowId: undefined, compareQuote: '가나당은'}, {...rating, compareRowId: ''}, {...rating, compareRowId: 3}, {...rating, compareRowId: 'x'},
  {...rating, compareRowId: one.id, compareQuote: '썼다'}, {...rating, quote: '가나당은', compareRowId: one.id, compareQuote: '썼다'}, {...rating, quote: '!', compareRowId: two.id}, {...rating, compareRowId: four.id, compareQuote: four.text}, {...rating, compareSourceId: undefined}, {...rating, compareSourceQuote: ' '}, {...rating, compareSourceId: 'x'}, {...rating, sourceQuote: '|'}, {...rating, level: 0}, {...rating, level: 'na'}, {...rating, level: '1'}, {...rating, level: 4}, {...rating, level: 1.5}, {...rating, impact: ''}, {...rating, reason: 3},
  {...rating, rowId: 'x'}, {...rating, quote: '없는 말'}, {...rating, sourceId: 'x'}, {...rating, sourceQuote: '없는 말'}, null, 'x', [],
  ...[['clip1', 'clip2'], ['clip2', 'clip1'], ['clip3', 'clip4'], ['clip4', 'clip3']].flatMap(([a, b]) => [['도로 정비 사업비', '정비 사업비 이십억'], ['정비 사업비 이십억 원을', '도로 정비 사업비 이십억 원을'], ['가가가나 가가가다', '가가가다 결산'], ['가가가다 결산', '가가가나 가가가다 결산'], ['결산', '가가가나'], ['예산 심사', '삭감했다'], ['가가가나 가가가나', '결산 승인'], ['예산 심사 결과 도로 정비 사업비 이십억 원을', '도로 정비 사업비 이십억 원을 삭감했다'], ['삭감했다', '예산 심사']].map(([x, y]) => ({...rating, sourceId: a, sourceQuote: x, compareSourceId: b, compareSourceQuote: y})))];
// A quote can end inside a character that normalization composes, or before the final form of a sigma.
for (const shared of ['도로 정비 사업비 이십억 원가', '도로 정비 사업비 ΑΣ']) for (const tail of ['', '\u11a8', '\u0301', 'Β', ' 삭감']) for (const form of ['NFC', 'NFD']) {
  const said = shared.normalize(form), clips = [`심사 결과 ${said}${tail}`, `${said}${tail} 결산했다`].map((excerpt, i) => source('part' + i, excerpt, {url: 'https://c.example/x.pdf', locator: '3쪽'}));
  for (const [first, second] of [[said, said], [said.slice(1), said], [said, said.slice(0, -1)], [said.slice(1), said.slice(0, -1)]]) for (const [a, b] of [[0, 1], [1, 0]])
    call(R, 'save', report, clips, {coreRowIds: [], ratings: {standards: {...rating, sourceId: 'part' + a, sourceQuote: first, compareSourceId: 'part' + b, compareSourceQuote: second}}});
}
// Two clips of one page share 7, 8 or 9 characters.
for (const shared of ['도로정비사업비', '도로정비사업비를', '도로정비 사업비를', '1234567원', '12345678', '3억 원 4억 원', '3억 원 4억 원을', '😀도로정비사업', '😀도로 정비 사업']) {
  const clips = [`심사 결과 ${shared}`, `${shared} 삭감했다`].map((excerpt, i) => source('part' + i, excerpt, {url: 'https://c.example/x.pdf', locator: '3쪽'}));
  for (const [a, b] of [[0, 1], [1, 0]]) for (const cut of [0, 1]) call(R, 'save', report, clips, {coreRowIds: [], ratings: {standards: {...rating, sourceId: 'part' + a, sourceQuote: clips[a].excerpt, compareSourceId: 'part' + b, compareSourceQuote: clips[b].excerpt.slice(cut ? shared.length - 3 : 0)}}});
}
for (const entry of ratings) for (const id of ['wording', 'framing', 'omission', 'standards']) call(R, 'save', report, pair, {coreRowIds: [], ratings: {[id]: entry}});
for (const input of [undefined, null, 3, {}, {coreRowIds: []}, {coreRowIds: [], ratings: []}, {coreRowIds: null, ratings: {}}, {coreRowIds: [one.id, one.id], ratings: {}}, {coreRowIds: ['x'], ratings: {}}, {coreRowIds: [3], ratings: {}}, {coreRowIds: [one.id], ratings: {}}, {coreRowIds: [], ratings: {tone: rating}}, {coreRowIds: [], ratings: {standards: rating, wording: rating}}]) call(R, 'save', report, pair, input);
call(R, 'save', engine.prepare(''), pair, {coreRowIds: [], ratings: {}});
const saved = rubric.save(report, pair, {coreRowIds: [one.id, two.id], ratings: {standards: rating, wording: rating, framing: {level: 'na', reason: '없음'}}});
const {compareSourceId, compareSourceQuote, ...single} = saved.ratings.standards, fields = rubric.copyFields(rating);
const stored = [undefined, null, 3, {}, saved, {...saved, version: 'x'}, {...saved, binding: 'x'}, {...saved, coreBinding: 'x'}, {...saved, coreRowIds: null}, {...saved, coreRowIds: [one.id, one.id, 'x', 3]}, {...saved, ratings: null}, {...saved, ratings: []}, {...saved, ratings: {}}, {...saved, ratings: {tone: rating, wording: rating}}, {...saved, ratings: {wording: null}},
  {...saved, ratings: {standards: single}}, {...saved, ratings: {standards: {...rating, sourceQuote: '인쇄비 5억'}}}, {...saved, ratings: {standards: {...single, sourceQuote: '인쇄비 5억'}}}, {...saved, ratings: {standards: {...rating, sourceId: 'clip1', sourceQuote: '도로 정비 사업비', compareSourceId: 'clip2', compareSourceQuote: '정비 사업비 이십억', level: 0}}}, ...[0, 2].map(level => ({...saved, ratings: {standards: {...rating, sourceId: 'clip1', sourceQuote: '예산 심사 결과 도로 정비 사업비 이십억 원을', compareSourceId: 'clip2', compareSourceQuote: '도로 정비 사업비 이십억 원을 삭감했다', level}}})), {...saved, ratings: {omission: rating, standards: rating, framing: rating}}];
const binding = rubric.bind(report), entry = (id, more, on = binding) => ({binding: on, activeId: id, entries: {[id]: {...fields, ...more}}});
const drafts = [undefined, null, 3, {}, {binding}, {binding, entries: []}, {binding, entries: {}}, entry('wording'), entry('standards'), entry('wording', {}, 'x'), entry('standards', {}, 'x'), entry('standards', {addedSourceBinding: binding}, 'x'), entry('standards', {addedSourceBinding: binding, previous: rating}, 'x'), entry('wording', {addedSourceBinding: binding}, 'x'),
  ...[{level: ''}, {level: 'na'}, {level: '4'}, {level: 1}, {rowId: 'x'}, {rowId: ''}, {sourceId: 'x'}, {sourceId: ''}, {compareSourceId: 'x'}, {compareRowId: 'x'}, {quote: null}, {quote: 3}, {extra: 1}, {previous: rating}, {previous: {}}, {previous: 'x'}, {previous: single}, {previous: {...rating, sourceQuote: '인쇄비 5억'}}, {legacyPrevious: null}, {legacyPrevious: {}}, {legacyPrevious: 'x'}, {legacyPrevious: single},
    {legacyPrevious: {...single, level: '1'}}, {legacyPrevious: {...single, level: ''}}, {legacyPrevious: {...single, level: null}}, ...[' 2 ', '0x1', '0X2', '0b10', '0o3', '0x', '0x+1', '0b3', '1e0', '+1', '1.', '.0', '-0', '１', '1_0', 'Infinity', 'NaN', true, false, 1.5, -0].map(level => ({legacyPrevious: {...single, level}})), {legacyPrevious: {...single, level: 'na'}}, {legacyPrevious: rubric.copyFields(single)}, {legacyPrevious: {...single, compareSourceId: 'right'}}, {previous: rating, legacyPrevious: single}, {previous: {}, legacyPrevious: single}].flatMap(more => [entry('standards', more), entry('framing', more), entry('omission', more)]),
  {binding, activeId: 'x', entries: {wording: fields}}, {binding, activeId: 'wording', entries: {standards: fields, framing: null, omission: []}}, {binding, activeId: 'omission', entries: {omission: []}}];
for (const item of stored) { call(R, 'evaluate', report, pair, item); call(R, 'restoreDraft', report, pair, entry('standards'), item); call(R, 'restoreDraft', report, pair, null, item); call(W, 'review', report, pair, item, entry('wording')); call(R, 'evaluate', engine.prepare(''), pair, item); }
for (const item of drafts) for (const kept of [null, saved, {...saved, ratings: {standards: single}}]) { call(R, 'restoreDraft', report, pair, item, kept); call(W, 'review', report, pair, kept, item); }
for (const raw of [{}, rating, {level: null, quote: 3, reason: true, impact: 1.5, direction: -0, sourceId: 1e21, rowId: 1e-7}, 'x', {level: [1], quote: ['가', null, ['나', 1]], reason: {}, impact: []}]) call(R, 'copyFields', raw);
for (const change of [{level: [2]}, {level: ['1']}, {level: []}, {level: [1, 2]}, {level: {}}, ...[0, false, 5, true, [], 'x'].flatMap(value => [{compareSourceId: value}, {compareSourceQuote: value}])])
  call(R, 'restoreDraft', report, pair, entry('standards', {legacyPrevious: {...single, ...change}}), null);
for (const name of ['version', 'severityLabels', 'dimensions', 'draftFields']) call(R, name);
for (const name of ['schema', 'sourceFields']) call(W, name);

// A list is not a verdict, whatever its order.
for (const decision of [undefined, null, 'fact', 3, [], ['fact', ['a'], '대조', true], Object.values(fact)]) call(E, 'decide', row, decision, sources);

// Corrections.
const wrong = engine.prepare('사업비는 20억 원이다. 사업비는 20억 원이다. 😀 참여자는 50명이다.', sources);
const corrected = {...wrong, rows: wrong.rows.map(item => { const r = engine.decide(item, {...fact, status: 'contradicted', correction: item.text.replace(/\d+/, '10'), correctionChecked: true}, sources); return {...item, status: 'contradicted', receipt: r}; })};
const items = require('./reference/revision-draft.js').proposals(corrected);
for (const list of [undefined, null, {}, [], [null], [3], [[]], items, [items[0]], [items[1], items[0]], [items[0], items[0]], [{...items[0], end: 99}], [{...items[0], binding: 'x'}], [{...items[0], extra: 1}], [{...items[0], start: String(items[0].start)}], [{...items[0], original: 'x'}], [{...items[0], replacement: 'x'}], [Object.values(items[0])]]) call(V, 'apply', corrected, list);
const at = (i, change) => ({...corrected, rows: corrected.rows.map((item, j) => i === j ? {...item, ...change} : item)}), first = corrected.rows[0];
for (const other of [corrected, wrong, at(0, {draftPending: true}), at(0, {draftPending: false}), at(0, {status: 'held'}), at(0, {id: 'x'}), at(0, {binding: 'x'}), at(0, {articleBinding: ''}), at(0, {receipt: null}), at(0, {text: 'x'}), at(0, {positions: [{start: 0, end: 0}]}), at(0, {positions: [{start: 5, end: 3}]}), at(0, {positions: [{start: 0, end: 999}]}), at(0, {positions: []}),
  at(0, {receipt: {...first.receipt, correction: first.text}}), at(0, {receipt: {...first.receipt, correction: ' '}}), at(0, {receipt: {...first.receipt, correctionChecked: false}}), at(0, {receipt: {...first.receipt, checksum: ''}}), {...corrected, article: corrected.article.slice(1)}]) { call(V, 'proposals', other); call(V, 'apply', other, items); }
// An empty place, places around an emoji, and two rows at one place, where the last one counts.
const emoji = corrected.article.indexOf('😀');
for (const start of [0, emoji, emoji + 1, corrected.article.length]) for (const end of [start, start + 1, start + 2]) for (const text of ['', '😀']) call(V, 'proposals', at(0, {text, positions: [{start, end}]}));
const twice = {...corrected, rows: [...corrected.rows, {...first, id: 'copy', receipt: {...first.receipt, rowId: 'copy'}}]};
call(V, 'proposals', twice);
for (const item of require('./reference/revision-draft.js').proposals(twice)) call(V, 'apply', twice, [item]);

// Half of a surrogate pair in an address, or in a source id, which decides an order.
// check-page.sh asks these calls, because a Rust string cannot hold them.
const [high, low] = ['\ud83d', '\ude00'], broken = part => source('half', '사업비는 10억 원이다.', {url: `https://council.example/${part}.pdf#page=2`, originUrl: `https://origin.example/?id=${part}`});
for (const part of [high, low, `가${high}나`, `😀${low}`]) {
  for (const [module, fn] of [[E, 'sourceTarget'], [E, 'isMock'], [W, 'sourceDefaults'], [W, 'sourceIdentity'], [C, 'fromSource']]) call(module, fn, broken(part));
  call(E, 'sameSourceDocument', [broken(high), broken(part)], broken(high), broken(part));
}
// A quote that starts or ends inside an emoji, in a rating to save, a saved one and one in a draft.
const smiling = '😀 사업비는 10억 원이다.', smile = [source('smile', '결산 사업비 10억 원 😀')], shown = engine.prepare(smiling, smile);
const whole = {level: 0, rowId: shown.rows[0].id, quote: smiling, sourceId: 'smile', sourceQuote: smile[0].excerpt, reason: '두 구절을 비교했다.', impact: '', direction: ''};
for (const part of [{quote: smiling.slice(1)}, {sourceQuote: smile[0].excerpt.slice(0, -1)}]) {
  const ratings = {wording: {...whole, ...part}, omission: whole}, kept = rubric.save(shown, smile, {coreRowIds: [], ratings});
  const typed = {binding: rubric.bind(shown), activeId: 'wording', entries: {wording: {...rubric.copyFields(ratings.wording), previous: kept.ratings.wording}}};
  call(R, 'save', shown, smile, {coreRowIds: [], ratings});
  call(R, 'evaluate', shown, smile, kept);
  call(R, 'restoreDraft', shown, smile, typed, kept);
  call(W, 'review', shown, smile, kept, typed);
  call(W, 'read', {...work, article: smiling, articleDraft: smiling, sources: smile, receipts: [], rowDrafts: [], articleAssessment: kept, articleAssessmentDraft: typed});
}
const facts = '사업비는 10억 원이다.';
for (const ids of [[low, high], [high, low], ['😀', high], [low, '\ue000', high]]) for (const excerpt of [facts, '무관한 문장이다.']) {
  const listed = ids.map((id, i) => source(`b${id}`, excerpt, {url: `https://a.example/${i}.pdf`})), {rows: [row]} = engine.prepare(facts, listed, []);
  const decision = {status: 'fact', sourceIds: listed.map(s => s.id).reverse(), reason: '원자료와 대조했다.', acknowledged: true};
  call(E, 'prepare', facts, listed, []);
  call(E, 'decide', row, decision, listed);
}
