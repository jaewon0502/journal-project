// Hints beside kinds of claims, records named with 에 따르면, open quotations, credits and budget evidence.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {execFileSync} = require('node:child_process');
const {open, load, work} = require('./factcheck_page.cjs');
const {prepare, decide, report} = require('../docs/reader/factcheck-engine.js');

const source = (id, excerpt, title = '가상 ' + id) => ({id, title, url:'https://' + id + '.example/', version:'확정본', locator:'1쪽', excerpt});
const rows = (article, sources = []) => prepare(article, sources).rows;
const row = (text, sources = []) => {
  const all = rows(text, sources);
  assert.equal(all.length, 1, text);
  return all[0];
};
const hinted = (text, start) => row(text).hints.some(hint => hint.startsWith(start));

const kinds = {
  '의혹 제기': [
    ['코치는 제자를 성추행했다.', '이웃을 살해한 남성이 붙잡혔다.', '가수는 마약을 투약했다.', '군의원은 업자에게 돈봉투를 받았다.',
      '대표는 투자자를 속여 20억 원을 가로챘다.', '이사장이 기금을 빼돌린 것으로 알려졌다.', '그는 빼돌린 돈으로 집을 샀다.',
      '직원은 빼돌린 공금으로 차를 샀다.', '업체는 빼돌린 공사비로 별장을 지었다.', '그는 빼돌린 공적자금으로 땅을 샀다.', '공을 세운 임원이 회삿돈 5억 원을 빼돌렸다.'],
    ['구는 성폭력 상담소를 열었다.', '학교는 폭행 예방 교육을 했다.', '환자에게 항생제를 투약했다.', '수비수가 공을 가로챘다.',
      '새만금 방조제가 완공됐다.', '주민들은 마약류관리법 개정안을 읽었다.', '협회는 시장에게 성금 1억 원을 전달했다.', '신도들은 사찰을 찾았다.',
      '하늬군은 설을 맞아 복지시설에 위문금품을 건넸다.', '적십자사는 이웃돕기 기부금품을 받는다.', '군은 기부금품을 받은 단체 명단을 공개했다.', '회사는 경조금품을 받지 않기로 했다.', '공직자는 금품을 받을 수 없다.',
      '청탁금지법은 금품을 받은 공직자를 처벌한다.', '학대를 한 번이라도 겪은 노인은 12%였다.', '성희롱을 한 차례 이상 겪은 직원은 9명이었다.', '음주운전을 한 번도 하지 않은 택시 기사에게 상을 준다.',
      '시는 음주운전을 한 직원을 승진 대상에서 뺀다.', '군은 학대한 부모를 위한 상담을 연다.',
      '선수는 감각적인 터치로 공을 빼돌린 뒤 골을 넣었다.', '가드는 볼을 등 뒤로 빼돌렸다.', '그가 빼돌린 공이 골문으로 들어갔다.', '대통령은 관세 25%를 물리겠다고 협박했다.', '그 나라는 핵무기로 이웃 나라를 협박했다.']
  ],
  '전해 들은 말': [
    ['두 회사는 합병을 논의한 것으로 알려졌다.', '감독은 사의를 밝힌 것으로 전해졌다.', '대표가 출마를 접었다는 소문이 돈다.'],
    ['이 마을은 단풍 명소로 알려졌다.', '합격 소식이 알려지자 주민들이 모였다.', '성금은 유족에게 전해졌다.', '구에 따르면 공사는 끝난 것으로 알려졌다.']
  ],
  '원인': [
    ['새 제도 덕분에 취업률이 12%포인트 올랐다.', '폭우 영향으로 배추값이 두 배로 뛰며 물가가 상승했다.', '사고가 줄어든 것은 단속 때문이다.'],
    ['비 때문에 경기가 취소됐다.', '취업률이 12%포인트 올랐다.', '여러분 덕분에 행사를 마쳤다.']
  ],
  '비교': [
    ['이 도시의 출산율은 전국에서 가장 높다.', '지난달 거래량은 10년 사이 가장 적었다.', '구는 전국 최초로 무료 버스를 도입했다.', '역대 최대 규모의 축제가 열렸다.',
      '이 공장은 세계 최대 규모다.', '아파트값이 역대 최고를 기록했다.', '역대 최저 투표율을 기록했다.', '이 다리는 국내에서 유일한 목조 다리다.', '광역시 가운데 최초로 조례를 만들었다.', '하늬군은 도내에서 유일하게 분만실이 없다.', '이 산은 도내에서 가장 높은 산이다.'],
    ['가장 중요한 것은 안전이다.', '가장 큰 문제는 예산이다.', '어제 최고 기온은 31도였다.', '지원금은 최대 300만 원이다.', '최초 신고자는 이웃이었다.',
      '우리나라 최저임금은 1만320원이다.', '한국 최저임금위원회는 9일 회의를 열었다.', '전국 최고기온은 대구의 37.2도였다.', '전국 최고 기온은 37도였다.', '국내 최대주주는 하늬홀딩스다.', '세계 최고경영자들이 서울에 모였다.',
      '국내 최소 주문량은 100개다.', '한국 최저생계비 기준이 바뀌었다.', '세계 최소주의 미술전이 열렸다.', '국내 최고 전문가들이 자문에 참여했다.', '불을 최초로 신고한 주민은 이웃에 산다.', '시행 후 최초로 맺는 계약부터 적용된다.',
      '이 법 시행 후 최초로 설치되는 화장실부터 적용한다.', '집에서 가장 넓은 방을 아이에게 내줬다.', '그는 시상식에서 가장 높은 단상에 섰다.']
  ],
  '하나도 없': [
    ['지난해 사고는 한 건도 없었다.', '회의에는 한 명도 오지 않았다.', '올해 이 구간에서 사고는 한 건도 발생하지 않았다.', '신고는 단 한 건도 접수되지 않았다.', '신청한 곳은 한 곳도 없다.'],
    ['한 번도 본 적 없는 풍경이 펼쳐졌다.', '사고는 한 건 있었다.', '한 명도 빠짐없이 모였다.',
      '그는 재판 내내 한 번도 고개를 들지 않았다.', '우리 학교는 한 명도 포기하지 않는다.', '직원은 신고를 한 건도 가볍게 넘기지 않는다.', '센터는 민원을 한 건도 소홀히 하지 않는다.', '두 사람은 그날 한 번도 눈을 마주치지 않았다.',
      '구급대는 신고를 한 건도 놓치지 않았다.', '선수는 한 번도 결석한 적이 없다.', '명태는 버릴 게 하나도 없다.', '걱정할 것이 하나도 없다.', '그 영화는 재미가 하나도 없었다.']
  ]
};
test('혐의·전언·원인·최상급·전무를 말하는 문장에만 그에 맞는 안내를 붙인다', () => {
  for (const [start, [claims, others]] of Object.entries(kinds)) {
    for (const text of claims) assert.ok(hinted(text, start), start + ' · ' + text);
    for (const text of others) assert.ok(!hinted(text, start), start + ' · ' + text);
  }
  // A speech row sends the editor to the words of the speaker already.
  for (const start of ['원인', '비교', '하나도 없'])
    assert.ok(!hinted('시장은 “새 제도 덕분에 취업률이 전국에서 가장 많이 올랐고 사고는 한 건도 없었다”고 말했다.', start), start);
});

test('안내가 늘어도 고를 수 있는 판단은 그대로다', () => {
  const all = ['fact', 'attribution', 'opinion', 'mixed', 'partial', 'held', 'contradicted'];
  for (const text of ['코치는 제자를 성추행했다.', '이 도시의 출산율은 전국에서 가장 높다.', '지난해 사고는 한 건도 없었다.'])
    assert.deepEqual(row(text).allowedStatuses, all, text);
});

const table = source('table', '음식점 폐업 9월 231건', '가상 군 통계'), other = source('other', '폐업 신고 9월 231건');
const fact = {status:'fact', acknowledged:true, reason:'표와 같다.', sourceIds:['table']};
test('통계·법령·판결문을 든 문장은 그 자료 하나로 사실을 확인한다', () => {
  for (const text of ['군 통계에 따르면 지난 9월 음식점 폐업은 231건으로 집계됐다.', '통계청이 발표한 고용동향에 따르면 취업자는 27만 명 늘었다.',
    '하늬시 여론조사에 따르면 응답자의 45%가 찬성했다.', '「지방재정법」 제36조에 따르면 예산안에는 모든 세입이 들어간다.', '판결문에 따르면 이 회사는 2023년 문을 닫았다.',
    '회의록에 의하면 조례안은 4월 2일 의결됐다.', '회사 공시에 따르면 매출은 30억 원이다.',
    '통계청 가계동향조사에 따르면 지난해 가구 소득은 월평균 535만원이었다.', '통계청 경제활동인구조사에 따르면 9월 취업자는 2914만명이다.', '가계금융복지조사에 따르면 가구 평균 자산은 5억2727만원이다.',
    '고용노동부 사업체노동력조사에 의하면 9월 빈 일자리는 17만개다.', '국민건강영양조사에 따르면 성인 비만율은 37%다.', '한국부동산원 주간 아파트가격 동향에 따르면 하늬시 아파트값은 0.03% 올랐다.',
    '2025년 하늬시 주민 만족도 조사에 따르면 주민 81%가 만족했다.', '하늬군 청년 기본 조례에 따르면 청년은 39세까지다.', '하늬군의회 본회의 회의록에 따르면 안건은 2일 가결됐다.',
    '금융감독원 전자공시시스템에 따르면 지난해 매출은 30억 원이다.', '금융감독원 전자공시시스템(DART)에 따르면 지난해 매출은 30억 원이다.', '통계청 국가통계포털(KOSIS)에 따르면 지난해 출생아는 23만8300명이다.',
    '금융감독원 전자공시시스템(다트)에 따르면 지난해 매출은 30억 원이다.', '금융감독원 전자공시 시스템에 따르면 지난해 매출은 30억 원이다.', '통계청 국가통계포털(코시스)에 따르면 지난해 출생아는 23만8300명이다.',
    '금융감독원 저축은행 통계에 따르면 연체율은 8.7%다.', '한국은행 예금은행 통계에 따르면 대출 잔액은 1300조 원이다.']) {
    const cited = row(text, [table]);
    assert.equal(cited.allowedStatuses[0], 'fact', text);
    assert.ok(cited.allowedStatuses.includes('attribution'), text);
    const receipt = decide(cited, fact, [table]);
    assert.equal(receipt.reportedFactChecked, undefined);
    assert.equal(report(text, [table], [receipt]).rows[0].status, 'fact');
    assert.ok(cited.hints.every(hint => !hint.startsWith('누가')), text);
  }
  // A rule is a fact, too.
  const rule = row('지방재정법에 따르면 지방의회는 예산안을 회계연도 시작 10일 전까지 의결해야 한다.', [table]);
  assert.ok(rule.allowedStatuses.includes('fact'));
  assert.equal(decide(rule, fact, [table]).status, 'fact');
});

test('사람·대변인·기관을 든 문장은 여전히 별도 자료가 있어야 사실로 확인한다', () => {
  for (const text of ['대변인에 따르면 폐업은 231건이다.', '구에 따르면 폐업은 231건이다.', '통계청에 따르면 폐업은 231건이다.', '서울중앙지법에 따르면 신청은 231건이다.',
    '김 의원이 낸 통계에 따르면 폐업은 231건이다.', '경찰 조사에 따르면 피해자는 231명이다.', '검찰 조사에 따르면 피해자는 231명이다.', '자체 조사에 따르면 폐업은 231건이다.', '하늬군 진상조사에 따르면 피해자는 231명이다.',
    '시장 측 통계에 따르면 공약 이행률은 91%다.', '박 의원실 통계에 따르면 사고는 231건이다.', '한서진 군수 캠프 여론조사에 따르면 찬성은 61%다.', '더미당 자체 여론조사에 따르면 지지율은 54%다.', '상인회 통계에 따르면 손님은 30% 줄었다.',
    '회사 통계에 따르면 불량품은 231건이다.', '업체 만족도 조사에 따르면 이용자 98%가 만족했다.', '노조 설문조사에 따르면 직원 70%가 이직을 생각한다.', '하늬포럼 설문조사에 따르면 주민 60%가 찬성한다.', '하늬시 상인회 통계에 따르면 폐업은 231건이다.',
    '최근 여론조사에 따르면 응답자의 45%가 찬성했다.', '설문조사에 따르면 직장인 60%가 이직을 고민한다.', '하늬연구원 여론조사에 따르면 지지율은 38%다.', '하늬은행 주택가격동향에 따르면 아파트값은 0.3% 올랐다.', '하늬의사협회 설문조사에 따르면 의사 90%가 반대했다.', '군 통계에 따르면 폐업이 231건이라고 군수가 말했다.']) {
    const told = row(text, [table, other]);
    assert.equal(told.allowedStatuses[0], 'attribution', text);
    assert.throws(() => decide(told, fact, [table, other]), text);
  }
});

test('두 자료로 기록해 둔 옛 판단은 그대로 열린다', () => {
  const text = '군 통계에 따르면 폐업은 231건이다.', sources = [table, other];
  const receipt = decide(row(text, sources), {...fact, contentSourceIds:['other'], reportedFactChecked:true}, sources);
  assert.deepEqual(receipt.contentSourceIds, ['other']);
  const [back] = report(text, sources, [receipt]).rows;
  assert.deepEqual([back.status, back.receipt], ['fact', receipt]);
});

test('화면에서도 통계를 든 문장은 자료 하나로 기록하고, 두 자료로 기록한 옛 판단은 두 자료를 그대로 보여 준다', async t => {
  const text = '군 통계에 따르면 폐업은 231건이다.', sources = [table, other];
  const p = open(t);
  await load(p, work(text, sources));
  p.judge({status:'fact', sources:['table'], reason:'표와 같다.'});
  assert.match(p.text('review-status'), /기록했습니다/);
  assert.equal(p.el('reported-part').hidden, true);
  assert.deepEqual((await p.work()).receipts[0].sourceIds, ['table']);
  const old = decide(row(text, sources), {...fact, contentSourceIds:['other'], reportedFactChecked:true}, sources);
  const q = open(t);
  await load(q, {...work(text, sources), receipts:[old]});
  q.show('all');
  q.row(1);
  assert.equal(q.el('reported-part').hidden, false);
  assert.deepEqual([q.chosen('row-sources'), q.chosen('content-sources')], [['table'], ['other']]);
});

test('두 자료로 기록한 옛 판단은 고치거나 기사를 바꿔도 둘째 자료를 잃지 않는다', async t => {
  const text = '군 통계에 따르면 폐업은 231건이다.', sources = [table, other], shown = p => [p.el('reported-part').hidden, p.chosen('content-sources')];
  const old = decide(row(text, sources), {...fact, contentSourceIds:['other'], reportedFactChecked:true}, sources);
  const start = async data => {
    const p = open(t);
    await load(p, data);
    p.show('all');
    p.row(1);
    return p;
  };
  const p = await start({...work(text, sources), receipts:[old]});
  p.set('reason', '두 자료를 다시 보았다.');
  // Edit, save and open again. The draft of the file has no ticks.
  const q = await start(await p.work());
  assert.deepEqual(shown(q), [false, ['other']]);
  q.click('reported-checked');
  q.click('acknowledged');
  q.el('decision-form').requestSubmit();
  assert.match(q.text('review-status'), /기록했습니다/);
  assert.deepEqual((await q.work()).receipts[0].contentSourceIds, ['other']);
  // Another sentence of the article changes.
  q.start(text + ' 회의는 끝났다.');
  q.row(1);
  assert.deepEqual(shown(q), [false, ['other']]);
  // The words of the sentence change. The editor chooses the verdict again.
  q.start(text.replace('폐업은', '음식점 폐업은'));
  q.row(1);
  q.set('verdict', 'fact');
  assert.deepEqual(shown(q), [false, ['other']]);
  // Without the second source the statistic alone is enough.
  const box = q.boxes('content-sources').find(each => each.value === 'other');
  box.focus();
  box.click();
  // The part stays under the keyboard, but asks for nothing.
  assert.deepEqual([shown(q), q.el('reported-checked').required, q.doc.activeElement === box], [[false, []], false, true]);
  q.click('acknowledged');
  q.el('decision-form').requestSubmit();
  assert.match(q.text('review-status'), /기록했습니다/);
  assert.equal((await q.work()).receipts[0].contentSourceIds, undefined);
});

test('내용 근거를 골라 두었어도 말을 전하지 않는 문장에는 둘째 자료를 묻지 않는다', async t => {
  const p = open(t);
  await load(p, work('폐업은 231건이다.', [table, other]));
  p.set('verdict', 'attribution');
  p.set('content-status', 'supported');
  p.tick('content-sources', 'other');
  p.set('verdict', 'fact');
  assert.equal(p.el('reported-part').hidden, true);
});

const inside = '앞에서 열린 인용문';
test('여러 단락에 걸친 인용문 안의 문장에는 발언자를 확인하라고 적는다', () => {
  const marked = article => rows(article).map(each => each.hints.some(hint => hint.startsWith(inside)));
  const article = '박 의원은 “예산이 줄었다.\n시장이 업자를 만났다. 사업비는 3억 원 늘었다.\n다시는 이런 일이 없어야 한다”고 말했다.\n회의는 끝났다.';
  assert.deepEqual(marked(article), [false, true, true, false, false]);
  assert.ok(rows(article).slice(1, 3).every(each => each.allowedStatuses.includes('attribution')));
  assert.deepEqual(marked('박 의원은 "예산이 줄었다.\n\n시장이 업자를 만났다.\n\n다시는 안 된다"고 말했다.'), [false, true, false]);
  assert.deepEqual(marked("그는 '예산이 없다. 직원도 없다. 시장이 돈을 썼다'고 했다."), [false, true, true]);
  for (const article of ['시장은 “예산이 줄었다고 말했다.\n의회는 반발했다.\n끝났다.', '시장은 “예산이 줄었다고 말했다.\n의회는 반발했다.\n의장은 “문제없다”고 말했다.',
    '시장은 "예산이 줄었다고 말했다.\n의회는 반발했다.\n의장은 "문제없다"고 말했다.', "O'Neil이 왔다. 상인들은 반겼다. '27년 행사는 끝났다.", '그는 “예산이 없다. 직원도 없다”고 했다.\n의회는 반발했다.',
    "군은 '행복버스' 사업을 시작했다. 주민 40명이 탄다. 주민들은 이 버스를 '100원 버스'라고 부른다.", "교육청은 '늘봄학교' 운영 지침을 냈다. 학교 12곳이 참여한다. 교육감은 '3월부터 시작한다'고 밝혔다.",
    "박 의원은 '재난지원금' 지급 시기를 물었다. 시는 11월에 지급한다. 시장은 '12월은 너무 늦다'고 답했다.", "시는 '청년수당' 제도를 넓혔다. 올해 예산은 40억원이다. 시장은 이를 '1호 공약'이라고 했다.",
    "군은 '하늬페이'를 만들었다. 시민은 앱으로 쓴다. 시장은 이를 '2기'라고 부른다.", "대회 이름은 '바람의 날', 상금은 없다. 선수 3000명이 달렸다. 주최 측은 '2027년에도 연다'고 했다."])
    assert.ok(marked(article).every(mark => !mark), article);
});

test('금액을 말하지 않은 의결 문장에는 예산 근거가 없다는 주의를 달지 않는다', () => {
  for (const [text, excerpt] of [['시의회는 2일 내년도 예산안을 의결했다.', '2027년도 예산안은 원안대로 가결되었음을 선포합니다.'], ['시의회는 2일 예산안을 의결했다.', '예산안을 의결하였습니다.']]) {
    const voted = row(text, [source('minutes', excerpt, '시의회 회의록')]);
    assert.deepEqual([voted.sourceIds, voted.sourceCaution], [['minutes'], null], excerpt);
  }
  // The minutes of the vote come before a source that only shares words.
  const vote = [source('a', '시의회 예산안 예산안 심사 일정', '시의회 예산안 안내'), source('b', '예산안을 의결하였습니다.', '시의회 회의록')];
  assert.match(row('시의회는 2일 예산안을 의결했다.', vote).sourceMatches[0].reason, /의결·확정 예산/);
  const minutes = source('minutes', '2027년도 예산안은 원안대로 가결되었음을 선포합니다.', '시의회 회의록');
  assert.match(row('시의회는 내년도 예산안 300억 원을 의결했다.', [minutes]).sourceCaution, /의결·확정 예산/);
  // Minutes that reject or only table the budget do not show the vote.
  for (const [excerpt, text = '시의회는 15일 내년도 예산안을 가결했다.', caution = true] of [['2027년도 예산안은 부결되었음을 선포합니다.'], ['의사일정 제3항 2027년도 예산안을 상정합니다.'],
    ['수정안은 부결되고 2027년도 예산안은 원안대로 가결되었습니다.', undefined, false], ['2027년도 예산안은 부결되었음을 선포합니다.', '시의회는 15일 내년도 예산안을 부결했다.', false]])
    assert.equal(!!row(text, [source('minutes', excerpt, '시의회 회의록')]).sourceCaution, caution, text + excerpt);
});

test('집행률이 적힌 발췌를 후보 맨 앞에 놓고, 다른 해나 다른 사업이면 주의를 남긴다', () => {
  const text = '2026년 도서관 사업의 집행률은 88.2%였다.';
  const readers = source('readers', '2026년 도서관 사업 이용자 3만 명, 도서관 사업 만족도'), rate = source('rate', '2026년 도서관 사업 집행률 88.2%');
  const found = row(text, [readers, rate]);
  assert.deepEqual([found.sourceIds[0], found.sourceCaution], ['rate', null]);
  assert.equal(row('지난해 집행률은 88.2%였다.', [source('plain', '집행률 88.2%')]).sourceCaution, null);
  for (const excerpt of ['2025년 도서관 사업 집행률 88.2%', '2026년 체육관 사업 집행률 88.2%'])
    assert.match(row(text, [source('wrong', excerpt)]).sourceCaution, /집행률/, excerpt);
  const settled = '2025년 집행률은 88.2%였다.', caution = (sentence, excerpt, title) => row(sentence, [source('s', excerpt, title)]).sourceCaution;
  for (const [excerpt, title] of [['2023회계연도 집행률 88.2%'], ['2023 회계연도 집행률 88.2%'], ["'23년 집행률 88.2%"], ['23년 집행률 88.2%'], ['FY2023 집행률 88.2%'], ['’23년도 집행률 88.2%'], ['전년도 집행률 88.2%'], ['집행률 88.2%', '2023회계연도 결산서'],
    ['2025년 집행률 목표는 88.2%입니다'], ['2025년 하반기 집행률 계획 88.2%'], ['2023회계연도 하늬시 예산 집행률은 88.2%입니다.']])
    assert.match(caution(settled, excerpt, title), /집행률/, excerpt);
  assert.match(caution('하늬시의 2025회계연도 예산 집행률은 88.2%였다.', '2023회계연도 하늬시 예산 집행률은 88.2%입니다.'), /집행률/);
  assert.match(caution('2025년 상반기 집행률은 61%였다.', '2025년 하반기 집행률 61%'), /집행률/);
  for (const [excerpt, title] of [['2025회계연도 집행률 88.2%'], ["'25년 집행률 88.2%"], ['FY25 집행률 88.2%'], ['집행률 88.2%', '2025회계연도 결산서'], ['집행률은 88.2%로 전년보다 2%포인트 높다', '2025회계연도 결산서'], ['집행률 88.2%']])
    assert.equal(caution(settled, excerpt, title), null, excerpt);
  assert.equal(caution('2025년 집행률 목표는 88.2%다.', '2025년 집행률 목표는 88.2%입니다'), null);
  // What follows the figure names no budget, unless it has a subject of its own.
  for (const end of ['였다', '로 집계됐다', '를 기록했다', '에 불과했다', '로 저조했다', '로 도내 1위를 차지했다', '로 도내 평균 85%를 웃돌았다']) {
    const sentence = `2025년 하늬시의 예산 집행률은 88.2%${end}.`;
    assert.equal(caution(sentence, '2025회계연도 하늬시 예산 집행률 88.2%'), null, sentence);
    assert.match(caution(sentence, '2025회계연도 해솔시 예산 집행률 88.2%'), /집행률/, sentence);
    assert.match(caution(sentence, '2023회계연도 하늬시 예산 집행률 88.2%'), /집행률/, sentence);
  }
  assert.match(caution('2025년 집행률은 88.2%로 해솔시가 가장 높았다.', '2025회계연도 하늬시 예산 집행률 88.2%'), /집행률/);
});

test('통신사·디자이너·자료 출처·저작권 줄은 확인할 주장 없음으로 닫는다', () => {
  const closes = line => rows(line).every(each => each.allowedStatuses.includes('no-claim'));
  for (const line of ['/연합뉴스', '연합뉴스', 'AP 연합뉴스', 'AP=연합뉴스', '로이터/뉴스1', '그래픽=김모 디자이너', '게티이미지뱅크', '사진=게티이미지코리아', '자료: 통계청',
    '자료=통계청·한국은행', '2023.12.4/뉴스1', '2023.12.4/뉴스1 ⓒ News1 김하나 기자', 'ⓒ 연합뉴스, 무단전재 및 재배포 금지', '<저작권자(c) 연합뉴스, 무단 전재-재배포, AI 학습 및 활용 금지>',
    'Copyright ⓒ 하늬신문. All rights reserved. 무단 전재 및 재배포 금지.', '무단전재 및 재배포 금지.', '하늬=뉴스1', '워싱턴=AP/뉴시스', '사진공동취재단',
    '<저작권자 ⓒ 하늬1코리아, 무단전재 및 재배포 금지>', '<저작권자ⓒ 믿음직한 하늬통신사. 무단전재-재배포 금지.>', '저작권자 © 하늬신문사, 무단 전재 및 재배포 금지', 'ⓒ 하늬경제, 무단전재 및 재배포 금지',
    '<저작권자 ⓒ 하늬데일리. 무단전재 및 재배포 금지>', '[ⓒ 하늬경제 & hanui.example, 무단 전재, 재배포 및 AI학습 이용 금지]'])
    assert.ok(closes(line), line);
  for (const line of ['연합뉴스 매각 확정', '자료: 통계청 발표 실업률 3%', '자료: 도로 침수', '2023.12.4', '김하나 디자이너 해임', '연합뉴스가 문을 닫았다.', '뉴스1 파업', '게티이미지뱅크 해킹',
    'ⓒ 연합뉴스 대표 구속', 'ⓒ 하늬신문 폐간', 'ⓒ 하늬경제', 'ⓒ 하늬경제가 무단 전재 금지 소송에서 이겼다.', '무단전재한 신문사', '하늬구청',
    '시장 사퇴=뉴스1', 'All rights 침해', '무단 전재 및 재배포 금지 위반.', '사진공동취재단 철수'])
    assert.ok(!closes(line), line);
});

test('측정 화면은 그때의 안내와 판단을 그대로 쓴다', () => {
  const texts = [...Object.values(kinds).flatMap(([claims]) => claims), '군 통계에 따르면 폐업은 231건이다.', '연합뉴스', '박 의원은 “예산이 줄었다.\n시장이 업자를 만났다.\n끝이다”고 말했다.'];
  const code = `const e = require(${JSON.stringify(require.resolve('../docs/reader/factcheck-engine.js'))}); e.keepMeasuredRules();
    const source = {id:'m', title:'회의록', url:'https://m.example/', version:'1', locator:'1쪽', excerpt:'예산안을 의결하였습니다. 집행률 88.2%'};
    const view = text => e.prepare(text, [source]).rows.map(row => [row.hints.length, row.allowedStatuses.length, row.sourceCaution]);
    console.log(JSON.stringify([${JSON.stringify(texts)}.map(view), view('시의회는 예산안을 의결했다.'), view('지난해 집행률은 88.2%였다.')]));`;
  const [plain, voted, rate] = JSON.parse(execFileSync(process.execPath, ['-e', code], {encoding:'utf8'}));
  assert.ok(plain.flat().every(([hints]) => hints <= 2));
  assert.deepEqual(plain.at(-2), [[0, 7, null]]);
  assert.deepEqual(plain.at(-1)[1], [0, 7, null]);
  assert.match(voted[0][2], /의결·확정 예산/);
  assert.match(rate[0][2], /집행률/);
});
