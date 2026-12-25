// What the page says beside a source, a refused record and a verdict that it does not offer.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {open, load, work, study} = require('./factcheck_page.cjs');

const source = (id, title, excerpt, more = {}) => ({id, title, url:'https://stat.example/' + id, version:'확정본', locator:'1쪽', excerpt, ...more});
const old = source('old', '흡연율 조사', '흡연율은 31.2%였다.', {url:'https://stat.example/view?id=7', version:'2026-03-02 잠정치'});
const later = source('later', '흡연율 조사', '흡연율은 28.4%였다.', {url:old.url, version:'2026-09-15 확정치(정정)'});
const other = '같은 문서의 다른 판본이 있습니다 · ' + later.version;
const newer = day => '기사보다 날짜가 뒤인 자료입니다 · 기사 2026-05-20, 자료 ' + day + '. 기사를 쓸 때 볼 수 있던 내용인지 확인하세요.';
const beside = (p, id) => [...p.el('row-sources').querySelector('[data-source-id="' + id + '"]').children].map(line => line.textContent);

test('다른 판본과 기사 뒤에 나온 자료를 자료 옆과 결과에 적고 판단은 바꾸지 않는다', async t => {
  const p = open(t);
  await load(p, work('흡연율은 31.2%였다.', [old, later]));
  assert.deepEqual([beside(p, 'old'), beside(p, 'later')], [[other], []]);
  p.set('article-date', '2026-05-20');
  assert.deepEqual([beside(p, 'old'), beside(p, 'later')], [[other], [newer('2026-09-15')]]);
  // Both are chosen, so the editor knows both.
  p.tick('row-sources', 'old'); p.tick('row-sources', 'later');
  assert.deepEqual(beside(p, 'old'), []);
  p.tick('row-sources', 'later');
  assert.deepEqual(beside(p, 'old'), [other]);
  p.set('verdict', 'fact'); p.set('reason', '조사와 대조했다.'); p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.match(p.text('review-status'), /‘사실 확인’ 판단을 기록/);
  for (const button of ['export-report', 'export-share-report']) {
    const lines = (await p.file(button)).split('\n');
    assert.equal(lines[lines.indexOf('> ' + old.excerpt) + 1], other);
  }
  assert.ok(p.record(1).textContent.includes(other));
  assert.ok(!JSON.stringify(await p.work()).includes('다른 판본'));
  p.set('article-date', '2026-01-20');
  assert.match(p.record(1).textContent, /기사 2026-01-20, 자료 2026-03-02/);
  // The releases of two months at one address are two documents.
  const month = (id, version, excerpt) => source(id, '고용 동향', excerpt, {url:old.url, version});
  await load(p, work('10월 고용률은 60.8%였다.', [month('a', '2026-11-05 발표', '10월 고용률은 60.8%다.'), month('b', '2026-12-03 발표', '11월 고용률은 61.3%다.')]));
  assert.deepEqual(beside(p, 'a'), []);
});

const release = '가람시는 지난달 도서관 이용자가 3만 1,200명으로 한 해 전보다 12% 늘었다고 밝혔다.';
test('같은 원문을 옮긴 자료를 여럿 고르면 문장 옆과 결과에 한 번 적고 비율은 그대로다', async t => {
  const p = open(t), origin = 'https://garam.example/release/9';
  const copies = ['가', '나', '다'].map((name, i) => source('p' + i, name + '신문', name + '. ' + release, {url:'https://press' + i + '.example/1', originUrl:origin}));
  await load(p, work('도서관 이용자는 3만 1,200명이었다.', copies));
  const line = '같은 원문을 옮긴 자료 3건 · ‘가신문’, ‘나신문’, ‘다신문’. 따로 확인한 근거 3건으로 세지 마세요.';
  p.tick('row-sources', 'p0');
  assert.ok(p.el('number-notes').hidden);
  p.judge({status:'fact', sources:['p1', 'p2']});
  for (const button of ['export-report', 'export-share-report']) {
    const text = await p.file(button);
    assert.equal(text.split(line).length, 2, button);
    assert.match(text, /근거 지지율 100% \(1\/1\)/);
  }
  assert.ok(p.record(1).textContent.includes(line));
  await load(p, work('도서관 이용자는 3만 1,200명이었다.', copies.map(({originUrl, ...rest}, i) => ({...rest, originUrl:'https://garam.example/release/' + i, excerpt:'이용자는 3만 1,200명이다. ' + i}))));
  for (const id of ['p0', 'p1', 'p2']) p.tick('row-sources', id);
  assert.ok(p.el('number-notes').hidden);
});

test('본문에서 가져온 발췌를 고치면 저장하기 전과 저장한 뒤에 알리고 막지 않는다', async t => {
  const p = open(t), text = '취업률은 51%였다. 청년층은 45%였다.\n실업률은 3%였다.';
  p.start('취업률은 71%였다.');
  p.click('go-find');
  p.set('document-text', text); p.set('document-query', '취업률은 71%였다.'); p.click('find-passages');
  [...p.el('finder-results').querySelectorAll('button')].find(button => button.textContent === '이 문단을 발췌문으로 사용').click();
  assert.equal(p.el('source-excerpt').value, '취업률은 51%였다. 청년층은 45%였다.');
  assert.ok(p.el('excerpt-note').hidden);
  p.set('source-excerpt', '취업률은 71%였다.');
  p.el('source-excerpt').dispatchEvent(new p.w.Event('change', {bubbles:true}));
  const note = '‘원자료 본문’ 칸의 글에 없는 구절입니다 · ‘취업률은 71%였다.’ 가장 가까운 줄 · ‘취업률은 51%였다.’';
  assert.equal(p.text('excerpt-note'), note);
  p.addSource({title:'고용 조사', url:'https://stat.example/1', version:'확정', locator:'1쪽'}, 'source-save-link');
  assert.ok(p.text('source-status').startsWith('원자료를 저장했습니다.') && p.text('source-status').includes(note));
  assert.ok(p.text('review-status').includes(note));
  assert.ok(p.el('excerpt-note').hidden);
  assert.equal((await p.work()).sources[0].excerpt, '취업률은 71%였다.');
  // A shortened excerpt, and a document with another address that the text was not taken for.
  for (const [excerpt, url] of [['실업률은 3%였다.', 'https://stat.example/1'], ['실업률은 4%였다.', 'https://other.example/2']]) {
    p.addSource({title:'고용 조사 ' + excerpt, url, version:'확정', locator:'1쪽', excerpt});
    if (!p.el('source-location-review').hidden) { p.click('source-location-checked'); p.el('source-form').requestSubmit(p.el('source-save')); }
    assert.match(p.text('source-status'), /^원자료를 저장했습니다/);
    assert.doesNotMatch(p.text('source-status'), /없는 구절/);
  }
  const bare = open(t);
  bare.start('취업률은 71%였다.');
  bare.addSource({title:'고용 조사', url:'https://stat.example/1', version:'확정', locator:'1쪽', excerpt:'취업률은 71%였다.'});
  assert.doesNotMatch(bare.text('source-status'), /없는 구절/);
});

// Save the source in the form, with the tick for details that were kept if the page asks for it.
function save(p, fields) {
  p.addSource(fields);
  if (!p.el('source-location-review').hidden) { p.click('source-location-checked'); p.el('source-form').requestSubmit(p.el('source-save')); }
  assert.match(p.text('source-status'), /^원자료를 저장했습니다/);
  return p.text('source-status');
}
function take(p, text, query) {
  p.set('document-text', text); p.set('document-query', query); p.click('find-passages');
  [...p.el('finder-results').querySelectorAll('button')].find(button => button.textContent === '이 문단을 발췌문으로 사용').click();
}
test('본문 칸에 다른 판본이나 다른 파일이 있으면 발췌문을 의심하지 않는다', async t => {
  const p = open(t), first = '2026년 상반기 가람시 취업률은 31.2%였다.', details = {title:'취업률 조사', url:'https://stat.example/7', locator:'1쪽'};
  p.start('취업률은 31.3%였다.');
  p.click('go-find');
  take(p, first, '취업률');
  save(p, {...details, version:'2026-03-02 잠정치'});
  assert.doesNotMatch(save(p, {...details, version:'2026-09-15 확정치', excerpt:first.replace('31.2', '31.3')}), /없는 구절/);
  // The same slip in another excerpt of the document in the box.
  assert.match(save(p, {...details, version:'2026-03-02 잠정치', excerpt:first.replace('31.2', '32.1')}), /없는 구절/);

  // The excerpt was taken before a file filled the box.
  const q = open(t);
  q.start('취업률은 31.3%였다.');
  q.click('go-find');
  take(q, first, '취업률');
  Object.defineProperty(q.el('document-file'), 'files', {configurable:true, value:[new q.w.File([first.replace('31.2', '31.3')], 'other.txt')]});
  q.el('document-file').dispatchEvent(new q.w.Event('change'));
  for (let i = 0; i < 300 && q.el('document-text').value === first; i++) await new Promise(resolve => setTimeout(resolve, 10));
  assert.match(q.el('document-text').value, /31\.3%/);
  assert.doesNotMatch(save(q, {...details, version:'2026-03-02 잠정치'}), /없는 구절/);
  // An excerpt taken from the new text is compared again.
  take(q, q.el('document-text').value, '취업률');
  assert.match(save(q, {...details, version:'2026-09-15 확정치', excerpt:first.replace('31.2', '13.3')}), /없는 구절/);
});

const speech = '군은 이 같은 내용을 담은 예산안을 12월 15일 군의회에 제출했다고 16일 밝혔다.';
test('사실 확인을 고를 수 없으면 까닭과 고를 판단을 한 줄로 적는다', async t => {
  const p = open(t);
  const cases = [[speech, 'attribution'], ['시장의 횡령 의혹이 있다.', 'attribution'], ['의회는 무책임하게 예산을 삭감했다.', 'mixed'], ['무책임한 태도다.', 'opinion'],
    ['통계청에 따르면 물가 상승률은 0.1%다.', 'attribution'], ['회의가 열렸다.', null], ['시는 예산안을 15일 제출했다고 밝혔다.', null]];
  p.start(cases.map(([text]) => text).join('\n'));
  for (const [i, [text, choice]] of cases.entries()) {
    p.row(i + 1);
    assert.equal(p.choices().includes('fact'), !choice, text);
    assert.equal(p.el('no-fact').hidden, !choice, text);
    if (!choice) continue;
    assert.match(p.text('no-fact'), /‘사실 확인’(?:은 고를|으로 기록할) 수 없습니다/);
    // Every other verdict that the line names is on offer.
    const named = [...p.el('verdict').options].filter(option => option.value && option.value !== 'fact' && p.text('no-fact').includes('‘' + option.textContent + '’'));
    assert.ok(named.some(option => option.value === choice), text);
    assert.ok(named.every(option => !option.disabled), text);
    assert.ok(p.el('verdict').getAttribute('aria-describedby').split(' ').includes('no-fact'));
  }
  // The marks hold a title here, so the line does not speak of reported words.
  for (const text of ['정부는 24일 ‘2027년 경제정책방향’을 발표했다.', '한국은행은 25일 ‘12월 금융안정보고서’를 발표했다.']) {
    p.start(text);
    assert.deepEqual([p.choices().includes('fact'), p.el('no-fact').hidden], [false, true], text);
  }
  p.start('시장은 ‘안전 대책’을 내겠다고 발표했다.');
  assert.match(p.text('no-fact'), /전한 말을/);
  // Nobody says anything in this sentence, so the line also has a way on for a checked part.
  p.start('의혹이 제기된 공사는 2023년에 끝났다.');
  assert.match(p.text('no-fact'), /‘일부 사실만 확인 · 나머지 보류’를 고르세요/);
  assert.ok(p.choices().includes('partial'));
});

const two = '공사는 5월에 시작했고, 관리 인력은 여섯 명이다.\n예산은 3억 원이다.';
test('기록이 거절되면 단추 위에 까닭을 적고 해당 칸으로 옮겨 표시한다', async t => {
  const p = open(t);
  await load(p, work(two, [source('a', '결산표', '공사는 5월에 시작했다. 예산 3억 원.')]));
  p.judge({status:'partial', sources:['a']});
  const span = p.el('fact-span'), status = p.el('decision-status');
  assert.equal(p.text('decision-status'), '확인한 사실 구절을 원문 안에서 그대로 선택하세요.');
  assert.deepEqual([status.hidden, status.nextElementSibling, p.text('review-status')], [false, p.el('record').parentElement, '']);
  assert.deepEqual([p.doc.activeElement, span.getAttribute('aria-invalid')], [span, 'true']);
  // A change takes back the ticks and says so. The old reason goes.
  p.set('fact-span', '공사는 5월에 시작했고');
  assert.deepEqual([p.el('acknowledged').checked, p.text('ack-note'), status.hidden, span.hasAttribute('aria-invalid')],
    [false, '내용을 바꿔 확인 표시를 지웠습니다. 다시 확인하고 표시하세요.', true, false]);
  p.click('acknowledged');
  assert.ok(p.el('ack-note').hidden);
  p.el('decision-form').requestSubmit();
  assert.match(p.text('review-status'), /1번 문장에 ‘일부 확인 · 나머지 보류’/);
  assert.equal(p.text('row-text'), two.split('\n')[1]);
  p.judge({status:'fact'});
  assert.match(p.text('decision-status'), /원자료를 하나 이상/);
  assert.deepEqual([p.doc.activeElement, p.boxes('row-sources')[0].getAttribute('aria-invalid'), p.text('review-status')], [p.boxes('row-sources')[0], 'true', '']);
  // Another sentence opens without the messages of this one.
  p.row(1);
  assert.deepEqual([status.hidden, p.text('decision-status'), p.text('review-status'), p.doc.querySelectorAll('[aria-invalid]').length], [true, '', '', 0]);
});

test('판단이나 이유, 확인 표시를 빠뜨려도 화면이 까닭을 적고 그 칸을 표시한다', async t => {
  const p = open(t), told = '시의회 관계자는 “사업비가 32억원”이라고 설명했다.';
  await load(p, work('예산은 3억 원이다.\n' + told, [source('a', '결산표', '예산 3억 원.'), source('b', '계약서', '사업비 32억원')]));
  const refused = (reason, id) => {
    p.el('decision-form').requestSubmit(p.el('record'));
    const control = p.doc.querySelector('[aria-invalid]');
    assert.match(p.text('decision-status'), reason);
    assert.deepEqual([p.el('decision-status').hidden, control.id || control.value, p.doc.activeElement === control], [false, id, true]);
  };
  // One field at a time, in the order of the form. The tick that confirms the rest is the last one.
  refused(/^문장 판단을 고르세요\.$/, 'verdict');
  p.set('verdict', 'fact');
  refused(/판단 이유/, 'reason');
  p.set('reason', '결산표와 대조했다.');
  const found = () => [p.el('source-search').value, ...p.boxes('row-sources').filter(box => !box.closest('.source').hidden).map(box => box.value)];
  // The search stays, and the focus goes to a source that it shows.
  p.set('source-search', '계약서');
  refused(/원자료를 하나 이상/, 'b');
  assert.deepEqual(found(), ['계약서', 'b']);
  // A search that hides every source would hide the boxes to tick.
  p.set('source-search', '없는 낱말');
  assert.deepEqual(found(), ['없는 낱말']);
  refused(/원자료를 하나 이상/, 'a');
  assert.deepEqual(found(), ['', 'a', 'b']);
  p.tick('row-sources', 'a');
  refused(/표시가 필요합니다/, 'acknowledged');
  assert.equal((await p.work()).receipts.length, 0);
  p.click('acknowledged');
  p.el('decision-form').requestSubmit(p.el('record'));
  assert.equal((await p.work()).receipts.length, 1);
  // What somebody told needs a tick of its own.
  p.set('verdict', 'fact'); p.set('reason', '계약서와 대조했다.'); p.tick('row-sources', 'a'); p.tick('content-sources', 'b'); p.click('acknowledged');
  refused(/^말한 내용을 별도 자료로 확인했으면 ‘말한 내용이 맞는지 …’ 확인란에 표시하세요\.$/, 'reported-checked');
  // With the speech itself as the only source, a tick is not what is missing.
  p.tick('content-sources', 'b'); p.tick('content-sources', 'a'); p.click('acknowledged');
  refused(/^원발언이 아닌 별도 자료로 내용을 확인하세요\.$/, 'reported-checked');
  assert.equal((await p.work()).receipts.length, 1);
  // A fit source that needs a tick of its own: both ticks are missing, and the source is right.
  await load(p, work(told, [source('a', '회의록', '사업비가 32억원입니다.'), source('b', '계약 대장', '사업비 32억원 (담당 과장 확인)')]));
  p.set('verdict', 'fact'); p.set('reason', '대장과 대조했다.'); p.tick('row-sources', 'a'); p.tick('content-sources', 'b');
  refused(/^말한 내용을 별도 자료로 확인했으면/, 'reported-checked');
  p.click('reported-checked');
  refused(/그렇게 확인했다고 표시하세요/, 'record-checked');
});

test('자료 찾기에서 Enter를 눌러도 기록하지 않고 찾은 목록을 그대로 둔다', async t => {
  const p = open(t);
  await load(p, work(two, [source('a', '결산표', '예산 3억 원.'), source('b', '계약서', '공사 5월 시작')]));
  // Whether the page stops the key, so that the browser does not submit the form.
  const stops = more => {
    const event = new p.w.KeyboardEvent('keydown', {key:'Enter', bubbles:true, cancelable:true, ...more});
    p.el('source-search').dispatchEvent(event);
    return event.defaultPrevented;
  };
  p.set('verdict', 'fact'); p.set('reason', '대조했다.'); p.set('source-search', '계약서');
  p.el('source-search').focus();
  assert.deepEqual([stops(), stops({shiftKey:true}), stops({isComposing:true}), stops({keyCode:229}), stops({key:'a'})], [true, true, false, false, false]);
  assert.deepEqual([p.el('source-search').value, p.boxes('row-sources').filter(box => !box.closest('.source').hidden).map(box => box.value), p.doc.activeElement === p.el('source-search'), p.el('decision-status').hidden],
    ['계약서', ['b'], true, true]);
  // With Ctrl it records, as everywhere in the form.
  stops({ctrlKey:true});
  assert.match(p.text('decision-status'), /원자료를 하나 이상/);
  const measured = study(t, two, [source('a', '결산표', '예산 3억 원.')]), event = new measured.w.KeyboardEvent('keydown', {key:'Enter', bubbles:true, cancelable:true});
  measured.el('source-search').dispatchEvent(event);
  assert.equal(event.defaultPrevented, false);
});

test('자료 찾기는 자료의 글만 찾고 옆에 붙은 안내의 낱말은 찾지 않는다', async t => {
  const p = open(t);
  await load(p, work('흡연율은 31.2%였다.', [old, later]));
  p.set('article-date', '2026-05-20');
  assert.deepEqual([beside(p, 'old'), beside(p, 'later')], [[other], [newer('2026-09-15')]]);
  const found = query => {
    p.set('source-search', query);
    return [...p.el('row-sources').children].filter(part => !part.hidden).map(part => part.querySelector('input').value);
  };
  assert.deepEqual([found('확정치'), found('기사'), found('흡연율').length], [['later'], [], 2]);
});

test('문장을 옮기면 앞 문장에 대한 안내는 지우고 기사 전체에 대한 안내는 남긴다', async t => {
  const p = open(t);
  p.start(two);
  p.judge({status:'held'});
  assert.match(p.text('review-status'), /1번 문장에/);
  p.row(1);
  assert.equal(p.text('review-status'), '');
  p.start(two + '\n새 문장이다.');
  assert.match(p.text('review-status'), /이전 입력 1개/);
  p.row(3);
  assert.match(p.text('review-status'), /이전 입력 1개/);
});

test('Ctrl+Enter와 ⌘+Enter로 기록하고, 확인 표시가 없으면 기록하지 않는다', async t => {
  const p = open(t);
  p.start(two);
  const press = (id, more) => {
    const event = new p.w.KeyboardEvent('keydown', {key:'Enter', bubbles:true, cancelable:true, ...more});
    p.el(id).dispatchEvent(event);
    return event.defaultPrevented;
  };
  p.set('verdict', 'held'); p.set('reason', '자료가 없다.');
  assert.equal(press('reason', {ctrlKey:true}), true);
  assert.equal((await p.work()).receipts.length, 0);
  p.click('acknowledged');
  assert.equal(press('reason', {}), false);
  for (const more of [{ctrlKey:true, isComposing:true}, {ctrlKey:true, repeat:true}]) press('reason', more);
  assert.equal((await p.work()).receipts.length, 0);
  press('reason', {ctrlKey:true});
  p.set('verdict', 'held'); p.set('reason', '자료가 없다.'); p.click('acknowledged');
  press('acknowledged', {metaKey:true});
  assert.equal((await p.work()).receipts.length, 2);
  assert.equal(p.el('record-keys').hidden, false);
});

const signed = 'https://bucket.example/list.pdf?id=3&X-Amz-Credential=AK&X-Amz-Signature=abc123';
test('토큰이나 서명이 든 주소는 등록할 때와 내보내기 전에 알리고 뺀 주소를 내놓는다', async t => {
  const p = open(t);
  p.start('참가자는 50명이다.');
  const fields = {title:'명단', version:'확정', locator:'1쪽', excerpt:'참가자 50명'};
  p.set('source-url', 'https://bucket.example/list.pdf?id=3');
  assert.ok(p.el('address-note').hidden);
  p.addSource({...fields, url:signed});
  assert.match(p.text('source-status'), /토큰이나 서명이 남아 있습니다/);
  assert.equal(p.el('address-note').hidden, false);
  p.judge({status:'fact', sources:['source-1']});
  assert.match(p.text('address-caution-text'), /원자료 1개의 주소에 접속용 토큰이나 서명이 들어 있습니다 · ‘명단’/);
  for (const button of ['export-report', 'export-share-report']) {
    const text = await p.file(button);
    assert.ok(text.includes('\nhttps://bucket.example/list.pdf?id=3 (접속용 토큰이나 서명을 뺀 주소)\n') && !text.includes('abc123'), button);
  }
  // The address of the article is the one that the reader needs, so it stays as typed.
  p.set('share-article-url', 'https://news.example/preview/1?token=abc');
  assert.ok((await p.file('export-share-report')).includes('기사 원문 · https://news.example/preview/1?token=abc\n'));
  p.click('address-clean');
  assert.ok((await p.file('export-share-report')).includes('\n' + signed + '\n'));
  // The address of a viewer with the address of a file on the same site.
  const viewer = open(t);
  await load(viewer, work('참가자는 50명이다.', [source('a', '명단', '참가자 50명', {url:'https://a.example/viewer.html?file=%2Fdown%2Fa.pdf%3Ftoken%3Dabc123'})]));
  viewer.judge({status:'fact', sources:['a']});
  assert.match(viewer.text('address-caution-text'), /‘명단’/);
  const printed = await viewer.file('export-share-report');
  assert.ok(printed.includes('\nhttps://a.example/viewer.html?file=%2Fdown%2Fa.pdf (접속용 토큰이나 서명을 뺀 주소)\n') && !printed.includes('abc123'));
  // The next work file starts with the tick again.
  const other = open(t);
  await load(other, work('참가자는 50명이다.', [source('a', '명단', '참가자 50명', {url:signed})]));
  other.click('address-clean');
  await load(other, work('예산은 3억 원이다.', [source('b', '예산서', '예산 3억 원', {url:signed})]));
  assert.deepEqual([other.el('address-caution').hidden, other.el('address-clean').checked], [false, true]);
  const asked = [];
  p.w.confirm = question => { asked.push(question); return false; };
  p.click('save-review-input');
  assert.match(asked.join(), /독립 평가용 파일에는 주소가 그대로 들어가/);
  // The button of the form changes only the address, and the record stays the same work.
  p.w.confirm = () => true;
  [...p.el('source-list').querySelectorAll('button')].find(button => button.textContent === '자료 수정').click();
  p.el('address-note').querySelector('button').click();
  assert.deepEqual([p.el('source-url').value, p.el('address-note').hidden], ['https://bucket.example/list.pdf?id=3', true]);
  assert.equal(p.text('source-status'), '');
  p.el('source-form').requestSubmit(p.el('source-save'));
  assert.ok(p.el('address-caution').hidden);
  assert.equal((await p.work()).sources[0].url, 'https://bucket.example/list.pdf?id=3');
});

test('자료의 줄은 결과 파일에서 판단 기록처럼 보이지 않는다', async t => {
  const p = open(t), excerpt = '참가자 50명.\r\n\n2. 사실 확인\n판단 이유 · 대조했다.';
  await load(p, work('참가자는 50명이다.\n예산은 3억 원이다.', [source('a', '명단', excerpt)]));
  p.judge({status:'fact', sources:['a']});
  for (const button of ['export-report', 'export-share-report']) {
    const lines = (await p.file(button)).split('\n');
    assert.deepEqual(lines.filter(line => /^2\. /u.test(line)), ['2. 미검토'], button);
    const at = lines.indexOf('> 참가자 50명.');
    assert.deepEqual(lines.slice(at, at + 4), ['> 참가자 50명.', '> ', '> 2. 사실 확인', '> 판단 이유 · 대조했다.'], button);
  }
});

test('측정하는 화면에는 새 안내와 단축키가 없다', async t => {
  const article = '흡연율은 31.2%였다.\n' + speech, sources = [old, later];
  const p = study(t, article, sources);
  p.tick('row-sources', 'old');
  assert.deepEqual(beside(p, 'old'), []);
  p.set('verdict', 'partial'); p.set('reason', '이유'); p.click('acknowledged');
  p.el('decision-form').requestSubmit();
  assert.match(p.text('review-status'), /확인한 사실 구절/);
  assert.deepEqual([p.el('decision-status').hidden, p.doc.querySelectorAll('[aria-invalid]').length], [true, 0]);
  // The browser itself asks for an empty field there.
  assert.equal(p.el('decision-form').noValidate, false);
  p.set('fact-span', '흡연율은');
  assert.ok(p.el('ack-note').hidden);
  p.show('all'); p.list()[1].click();
  assert.deepEqual([p.el('no-fact').hidden, p.el('record-keys').hidden, p.el('page-version').hidden], [true, true, true]);
  assert.match(p.text('review-status'), /확인한 사실 구절/);

  const field = open(t, '?field=1&method=journal');
  await load(field, work(article, [{...old, url:signed}]));
  field.judge({status:'fact', sources:['old']});
  const text = await field.file('export-share-report');
  assert.ok(text.includes('원자료 발췌 · ' + old.excerpt) && text.includes(signed) && !text.includes('화면 버전'));
  assert.match(text, /기록 시각 · \d{4}-\d\d-\d\dT[\d:.]+Z/);
  assert.ok(field.el('address-caution').hidden);
  assert.deepEqual(Object.keys(await field.work()).filter(key => ['savedAt', 'pageVersion'].includes(key)), []);
});
