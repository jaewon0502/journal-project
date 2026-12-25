// Text that an editor pastes: broken lines, invisible characters and tables with merged cells.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load} = require('./factcheck_page.cjs');
const engine = require('../docs/reader/factcheck-engine.js');

const wrapped = '해솔시 돌봄 예산 늘린다\n\n해솔시의회는 19일 본회의를 열어 내년도 예산안 1조 2,034억\n원을 의결했다. 돌봄 예산은 올해보다 58억 원 늘었고 청소년\n예산은 9억 원 줄었다. 의회는 폐회했다.';
const whole = '해솔시 돌봄 예산 늘린다\n\n해솔시의회는 19일 본회의를 열어 내년도 예산안 1조 2,034억 원을 의결했다. 돌봄 예산은 올해보다 58억 원 늘었고 청소년 예산은 9억 원 줄었다. 의회는 폐회했다.';
const joinButton = p => p.el('join-lines')?.querySelector('button');

test('줄마다 끊긴 글을 붙여 넣으면 이어 붙일지 묻고, 누를 때만 바꾼다', t => {
  const p = open(t);
  p.set('article', wrapped);
  assert.match(p.text('join-lines'), /줄이 바뀐 곳이 2곳 있습니다/);
  assert.equal(p.el('joined-article').value, whole);
  assert.equal(p.el('article').value, wrapped);
  // The list can be made from the text as it is. The notice stays reachable.
  p.start(wrapped);
  assert.ok(engine.prepare(wrapped).rows.some(row => row.text === '원을 의결했다.'));
  const cut = p.listed().length;
  assert.match(p.text('review-status'), /줄이 바뀐 곳이 2곳 있습니다/);
  // A correction in the preview goes into the article.
  p.el('joined-article').value = whole.replace('폐회했다', '회의를 마쳤다');
  joinButton(p).click();
  assert.equal(p.el('article').value, whole.replace('폐회했다', '회의를 마쳤다'));
  assert.equal(p.el('join-lines'), null);
  p.el('article-form').requestSubmit();
  assert.equal(p.listed().length, engine.prepare(whole).rows.length);
  assert.ok(p.listed().length < cut);
});

// An editor corrects the preview, as the page asks.
function correct(p, text) {
  p.el('joined-article').value = text;
  p.el('joined-article').dispatchEvent(new p.w.Event('input', {bubbles:true}));
}

test('미리 보기에서 고친 글은 말없이 사라지지 않는다', t => {
  const p = open(t), mended = whole.replace('폐회했다', '회의를 마쳤다');
  const asked = [];
  let answer = false;
  p.w.confirm = question => { asked.push(question); return answer; };
  p.set('article', wrapped);
  correct(p, mended);
  // The main button asks which text to use. After a no the correction stays.
  p.el('article-form').requestSubmit();
  assert.match(asked.at(-1), /고친 글로 검토 목록을 만들까요/);
  assert.equal(p.el('article').value, wrapped);
  assert.equal(p.el('joined-article').value, mended);
  // Another letter in the article keeps it too, and says that the two differ.
  p.set('article', wrapped + ' 끝.');
  const warned = () => !p.el('join-lines').lastChild.hidden && /본문이 바뀌었습니다/.test(p.text('join-lines'));
  assert.deepEqual([p.el('joined-article').value, warned()], [mended, true]);
  p.set('article', wrapped);
  assert.deepEqual([p.el('joined-article').value, warned()], [mended, false]);
  p.set('article', wrapped + ' 끝.');
  asked.length = 0;
  p.el('article-form').requestSubmit();
  assert.deepEqual(asked, []);
  assert.match(p.text('review-status'), /고친 글은 쓰지 않았습니다/);
  assert.equal(p.el('joined-article').value, mended);
  [...p.el('join-lines').querySelectorAll('button')].at(-1).click();
  assert.equal(p.el('joined-article').value, whole + ' 끝.');
  assert.equal(warned(), false);
  // A yes makes the list from the corrected text.
  correct(p, mended);
  answer = true;
  p.el('article-form').requestSubmit();
  assert.equal(p.el('article').value, mended);
  assert.equal(p.el('join-lines'), null);
  assert.equal(p.listed().length, engine.prepare(mended).rows.length);
});

// A list made from the broken text, one recorded verdict and a correction in the preview.
function reviewed(t) {
  const p = open(t), mended = whole.replace('폐회했다', '회의를 마쳤다'), asked = [];
  p.start(wrapped);
  p.row(3);
  p.judge({status:'held', reason:'조각이다.'});
  p.w.confirm = question => { asked.push(question); return !!p.answers.shift(); };
  p.answers = [];
  correct(p, mended);
  return {p, mended, asked};
}

test('미리 보기에서 고친 글은 작업 파일에 담을지 묻고, 빠지면 그렇게 알린다', async t => {
  const {p, mended, asked} = reviewed(t);
  p.answers = [true];
  const kept = await p.work();
  assert.match(asked[0], /고친 글도 작업 파일에 담을까요/);
  assert.deepEqual([kept.article, kept.articleDraft], [wrapped, mended]);
  assert.equal(kept.receipts.length, 1);
  assert.match(p.text('file-status'), /고친 글은 파일을 다시 열면 ‘검토할 기사’에 나옵니다/);
  // The page stays as it is, and the answer holds until the next correction.
  assert.deepEqual([p.el('article').value, p.el('joined-article').value, p.el('workspace').hidden], [wrapped, mended, false]);
  assert.equal((await p.work()).articleDraft, mended);
  assert.equal(asked.length, 1);
  correct(p, mended + ' 끝.');
  assert.equal((await p.work()).articleDraft, wrapped);
  assert.equal(asked.length, 2);
  assert.match(p.text('file-status'), /고친 글은 파일에 없습니다/);
  // A preview of another text never replaces the article in the file.
  p.set('article', wrapped + ' 새 글.');
  assert.equal((await p.work()).articleDraft, wrapped + ' 새 글.');
  assert.equal(asked.length, 2);
  assert.match(p.text('file-status'), /고친 글은 파일에 없습니다/);
  const next = open(t);
  await load(next, kept);
  assert.equal(next.el('article').value, mended);
});

test('기존 기사를 유지하면 고친 미리 보기도 돌아온다', t => {
  const {p, mended, asked} = reviewed(t);
  p.answers = [true, false];
  p.el('article-form').requestSubmit();
  assert.match(asked[0], /고친 글로 검토 목록을 만들까요/);
  assert.match(asked[1], /계속할까요/);
  assert.deepEqual([p.el('article').value, p.el('joined-article').value], [wrapped, mended]);
  assert.match(p.text('article-status'), /기존 기사와 판단을 유지했습니다.*고친 글도 그대로 있습니다/);
  // The same with a no to the first question and another text in the box.
  p.set('article', '다른 글이다.');
  p.answers = [false];
  p.el('article-form').requestSubmit();
  assert.match(asked.at(-1), /계속할까요/);
  assert.deepEqual([p.el('article').value, p.el('joined-article').value], [wrapped, mended]);
  assert.equal(p.el('join-lines').lastChild.hidden, true);
});

test('비운 미리 보기는 고친 글이 아니라서 붙여 넣은 기사가 그대로 남는다', async t => {
  const p = open(t), asked = [];
  p.set('article', wrapped);
  p.w.confirm = question => { asked.push(question); return true; };
  for (const blank of ['', ' \n']) {
    correct(p, blank);
    joinButton(p).click();
    assert.equal(p.el('article').value, wrapped);
    assert.match(p.text('article-status'), /본문을 그대로/);
    p.el('article-form').requestSubmit();
    assert.deepEqual([asked, p.el('article').value], [[], wrapped]);
    assert.equal(p.listed().length, engine.prepare(wrapped).rows.length);
    const work = await p.work();
    assert.deepEqual([asked, work.article, work.articleDraft], [[], wrapped, wrapped]);
    assert.doesNotMatch(p.text('file-status'), /고친 글/);
  }
  // The offer is still there for another try.
  correct(p, whole);
  joinButton(p).click();
  assert.equal(p.el('article').value, whole);
});

test('직전 기사로 되돌려도 고친 미리 보기가 남는다', t => {
  const p = open(t), mended = whole.replace('폐회했다', '회의를 마쳤다');
  p.start('첫 기사다.');
  p.set('article', wrapped);
  p.el('article-form').requestSubmit();
  correct(p, mended);
  p.click('undo-article');
  assert.equal(p.el('article').value, '첫 기사다.');
  assert.equal(p.el('joined-article').value, mended);
  assert.equal(p.el('join-lines').lastChild.hidden, false);
  assert.match(p.text('review-status'), /고친 글은 쓰지 않았습니다/);
  p.click('undo-article');
  assert.deepEqual([p.el('article').value, p.el('joined-article').value], [wrapped, mended]);
  assert.equal(p.el('join-lines').lastChild.hidden, true);
});

test('다른 작업을 열면 고친 미리 보기를 남기지 않고, 그 전에 묻는다', async t => {
  const {p} = reviewed(t), other = open(t);
  other.start('다른 기사다.');
  const work = await other.work();
  p.set('article', '');
  assert.match((await load(p, work))[0], /현재 화면의 작업을 교체할까요/);
  assert.deepEqual([p.el('article').value, p.el('join-lines')], ['다른 기사다.', null]);
});

test('첫 줄까지 이으면 제목일 수 있다고 알린다', t => {
  const p = open(t), body = wrapped.split('\n\n')[1], hint = /첫 줄이 제목이면/;
  p.set('article', '시 재정 적자 3년째 확대… 시의회 “구조조정 필요” 지적\n' + body);
  assert.match(p.el('joined-article').value, /지적 해솔시의회는/);
  assert.match(p.text('join-lines'), hint);
  // The headline is apart.
  p.set('article', wrapped);
  assert.doesNotMatch(p.text('join-lines'), hint);
});

test('이어 붙일 때 문장 중간에서 끊긴 줄을 모두 잇고 남긴 줄은 알린다', t => {
  const p = open(t);
  // Cut at 32 letters by their width in print, where digits, dots and spaces are narrow.
  const text = '고용노동부는 올해 3분기 산재 사망자가 127명으로 지난해 같은 기간보\n다 14명 줄었다고 24일 밝혔다. 건설업이 61명으로 가장 많았고 제조업\n38명, 기타 업종 28명이었다. 사고 유형별로는 떨어짐이 52명으로 41%를\n차지했다.\n\n' +
    '이번 조사는 한국갤럽이 10월 20일부터 22일까지 전국 만 18세 이상 1,0\n02명을 대상으로 휴대전화 가상번호 면접 방식으로 진행했다. 표본오차\n는 95% 신뢰수준에서 ±3.1%포인트이고 응답률은 11.6%다.';
  p.set('article', text);
  assert.match(p.text('join-lines'), /줄이 바뀐 곳이 5곳 있습니다/);
  assert.equal(p.el('joined-article').value.split('\n').length, 3);
  assert.match(p.el('joined-article').value, /만 18세 이상 1,002명을/);
  joinButton(p).click();
  assert.match(p.text('article-status'), /줄바꿈 5곳을 이어 붙였습니다/);
  // A headline is shorter than the lines of the text.
  p.set('article', '산재 사망 줄었다\n' + text);
  assert.match(p.text('join-lines'), /줄이 바뀐 곳이 6곳 있습니다/);
  assert.match(p.text('join-lines'), /짧은 줄 1곳은 제목일 수 있어 그대로 두었습니다/);
  assert.equal(p.el('joined-article').value.split('\n')[0], '산재 사망 줄었다');
});

test('이어 붙일 때 줄 끝의 빈칸과 갈라진 숫자를 살핀다', t => {
  const p = open(t);
  const joined = text => { p.set('article', text); return p.el('joined-article')?.value; };
  // This copy keeps the space at the end of a line, so the other line is cut inside a word.
  assert.equal(joined('시는 내년 3월부터 돌봄버스 스무 대를 굴린다. 야간 교실은 \n열두 곳에서 열여덟 곳으로 늘린다. 시장은 “아이들이 안\n전하게 귀가하도록 돕겠다”고 말했다.'),
    '시는 내년 3월부터 돌봄버스 스무 대를 굴린다. 야간 교실은 열두 곳에서 열여덟 곳으로 늘린다. 시장은 “아이들이 안전하게 귀가하도록 돕겠다”고 말했다.');
  assert.equal(joined('해솔시의회는 19일 본회의를 열어 내년도 예산안 1조 2,\r\n034억 원을 의결했다. 돌봄 예산은 올해보다 58억 원 늘고\r\n청소년 예산은 9억 원 줄었다. 의회는 폐회했다.')
    .includes('1조 2,034억 원'), true);
});

test('보통 기사, 제목 목록, 표에는 줄바꿈 안내가 나오지 않는다', t => {
  const p = open(t);
  for (const text of [
    '미르시 예산 1조 원 확정\n미르시의회는 12월 2일 예산안을 의결했다. 돌봄 예산은 58억 원 늘었다.\n시장은 “환영한다”고 말했다.\n김하늘 기자',
    '해솔시 돌봄 예산 58억 원 늘린다\n청소년 예산은 9억 원 줄어들어 논란\n시의회는 19일 의결했다. 시장은 환영했다.\n김하늘 기자 sky@example.com',
    '해솔시 돌봄 예산 58억 원 늘린다\n가람군 산불 사흘 만에 진화 완료\n미르시 버스 요금 200원 인상 확정\n나래구 도서관 세 곳 새로 짓는다',
    '분야 2026년 2027년\n돌봄 320 378\n청소년 50 41\n합계 370 419', '분야\t2026년\t2027년\n돌봄\t320\t378\n청소년\t50\t41',
    '첫 문단은 이렇다. 시는 예산을 늘렸다.\n둘째 문단은 짧다.\n셋째 문단도 있다. 의회는 받아들였다.\n넷째 문단으로 끝난다.',
    '해솔시 청사 전경. 해솔시 제공\n가람군 산불 현장. 가람소방서 제공\n미르시 버스 차고지. 미르시 제공', '한 줄뿐인 글이다. 다음 문장', ''
  ]) {
    p.set('article', text);
    assert.equal(p.el('join-lines'), null, text);
  }
});

const blank = '첫 줄이다.\n\u200b\n둘째 줄이다.\n\u200b\n셋째 줄이다.';

test('보이지 않는 글자만 있는 줄은 문장이 되지 않고 다른 문장의 자리는 그대로다', async t => {
  const p = open(t);
  p.start(blank);
  assert.equal(p.listed().length, 3);
  const {rows} = engine.prepare(blank);
  assert.deepEqual(rows.map(row => row.text), ['첫 줄이다.', '둘째 줄이다.', '셋째 줄이다.']);
  assert.deepEqual(rows.map(({positions:[{start, end}]}) => blank.slice(start, end)), rows.map(row => row.text));
  // The article keeps the characters, also in its work file.
  assert.equal((await p.work()).article, blank);
});

test('예전 파일에 든 빈 문장의 판단은 이어지지 않았다고 알린다', async t => {
  // The field study still cuts such a line, as every page did.
  const old = open(t, '?field=1');
  old.start(blank);
  assert.equal(old.listed().length, 5);
  for (const n of [2, 3]) { old.row(n); old.judge({status:'held', reason:n + '번 줄이다.'}); }
  const p = open(t);
  await load(p, await old.work());
  assert.equal(p.listed().length, 3);
  assert.match(p.text('file-status'), /이전 판단 1개를 연결하지 못했습니다/);
  // The verdict on a real line stays on it.
  assert.match(p.record(2).textContent, /3번 줄이다/);
});

const people = '위원 현황\n지역\t성별\t2023년\t2024년\n가람\t남성\t50\t56\n\t여성\t60\t54\n나래\t남성\t41\t33\n\t여성\t29\t27';
function search(p, claim, table = people) {
  p.start(claim);
  p.click('go-find');
  p.set('document-text', table);
  p.set('document-query', claim);
  p.click('find-passages');
  return [...p.el('finder-results').querySelectorAll('.source')];
}

test('합친 칸 아래의 행은 위쪽 이름을 보여 주고 머리글과 함께 발췌한다', t => {
  const p = open(t), [first, second] = search(p, '가람 여성 위원은 2024년 27명이다.');
  assert.match(first.textContent, /위쪽 행의 지역 · 가람, 원표에서 확인/);
  assert.match(second.textContent, /위쪽 행의 지역 · 나래, 원표에서 확인/);
  assert.equal(first.querySelector('blockquote').textContent, '\t여성\t60\t54');
  [...second.querySelectorAll('button')].find(button => button.textContent === '표 머리글과 위쪽 행을 함께 발췌').click();
  assert.equal(p.el('source-excerpt').value, '지역\t성별\t2023년\t2024년\n[…]\n나래\t남성\t41\t33\n\t여성\t29\t27');
});

test('웹에서 복사한 표의 짧은 행은 어느 이름에 딸렸는지 확인하라고 한다', t => {
  const p = open(t), claim = '가람 여성 위원은 2024년 27명이다.';
  const [first, second] = search(p, claim, people.replaceAll('\n\t여성', '\n여성'));
  assert.equal(first.querySelector('blockquote').textContent, '여성\t60\t54');
  assert.match(first.textContent, /머리글보다 칸이 적은 행입니다. 위쪽 행의 지역 · 가람에 딸린 행인지 원표에서 확인하세요/);
  assert.match(second.textContent, /위쪽 행의 지역 · 나래에 딸린 행인지/);
});

test('기간·단위 안내는 날짜만 있는 문장에 나오지 않고 잰 값이 있는 문장에 나온다', t => {
  const texts = ['원로 가수가 3일 별세했다.', '연구진은 쥐 24마리를 관찰했다.'], shown = suffix => {
    const p = open(t, suffix);
    p.start(texts.join('\n'));
    return texts.map((_, i) => { p.row(i + 1); return /기간, 단위, 분모/.test(p.text('row-hints')); });
  };
  assert.deepEqual(shown(''), [false, true]);
  // The studies had the line beside dates.
  assert.deepEqual(shown('?field=1'), [true, false]);
});

test('측정 중인 화면은 줄바꿈과 합친 칸을 처음 잴 때처럼 다룬다', t => {
  const p = open(t, '?field=1');
  p.start(wrapped);
  assert.equal(p.el('join-lines'), null);
  assert.doesNotMatch(p.text('review-status'), /줄이 바뀐/);
  assert.equal(p.el('document-file').accept, '.html,.htm,.txt,.json');
  const [first] = search(p, '가람 여성 위원은 2024년 27명이다.');
  assert.equal(first.querySelector('blockquote').textContent, '\t여성\t29\t27');
  assert.doesNotMatch(first.textContent, /위쪽 행/);
});
