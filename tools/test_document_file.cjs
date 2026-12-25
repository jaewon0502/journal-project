'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {createHash, webcrypto} = require('node:crypto');
const {readFileSync} = require('node:fs');
const path = require('node:path');
const {JSDOM, VirtualConsole} = require('jsdom');

const readerDir = path.join(__dirname, '../docs/reader');
const pdfBytes = Buffer.from('%PDF-1.7\n% local file identity test\n%%EOF');
const heading = '  2021년 연간 고용동향(요약)';
const quote = ' ○ 청년층(15~29세) 실업률은 7.1%로 전년과 동일';
const query = '2021년 연간 청년층(15~29세) 실업률이 0.3%p 올랐다는 주장은 맞나?';
const pages = [' 2021년 9월 고용동향(요약)\n ○ 청년층(15~29세) 실업률은 7.1%로 전년동월대비 0.3%p 상승', '', '\n  ',
  [heading, ' □ 실업률은 3.1%로 전년대비 0.2%p 하락', quote].join('\n')];
const searchFile = JSON.stringify({format:'journal-pdf-text-v1', pdfName:'고용동향.pdf',
  pdfSha256:createHash('sha256').update(pdfBytes).digest('hex'), pages});

function editor(t, digest = (name, data) => webcrypto.subtle.digest(name, new Uint8Array(data)), suffix = '') {
  const errors = [], revoked = [], created = [];
  const virtualConsole = new VirtualConsole();
  virtualConsole.on('jsdomError', err => errors.push(err.message));
  const dom = new JSDOM(readFileSync(path.join(readerDir, 'factcheck.html'), 'utf8'), {
    runScripts:'outside-only', url:'https://journal.example/factcheck.html' + suffix, virtualConsole
  });
  const w = dom.window, doc = w.document;
  w.TextEncoder = TextEncoder;
  w.confirm = () => true;
  Object.defineProperty(w.crypto, 'subtle', {value:{digest}});
  w.URL.createObjectURL = blob => { created.push(blob); return 'blob:local-' + created.length; };
  w.URL.revokeObjectURL = url => revoked.push(url);
  for (const script of doc.querySelectorAll('script[src]')) {
    w.eval(readFileSync(path.join(readerDir, script.getAttribute('src')), 'utf8'));
  }
  t.after(() => { w.close(); assert.deepEqual(errors, []); });
  const el = id => doc.getElementById(id);
  function type(id, value) {
    el(id).value = value;
    el(id).dispatchEvent(new w.Event('input', {bubbles:true}));
  }
  function choose(id, name, contents) {
    const input = el(id);
    Object.defineProperty(input, 'files', {value:[new w.File([contents], name)], configurable:true});
    input.dispatchEvent(new w.Event('change', {bubbles:true}));
  }
  // A no-op or cancellation can leave the public status unchanged. Wait for
  // the source file read and its completion handler without a fixed sleep.
  async function selectSource(name, contents) {
    const read = Promise.withResolvers(), NativeReader = w.FileReader;
    w.FileReader = class extends NativeReader {
      readAsArrayBuffer(...args) {
        this.addEventListener('loadend', () => setImmediate(read.resolve), {once:true});
        return super.readAsArrayBuffer(...args);
      }
    };
    try {
      choose('document-file', name, contents);
      await read.promise;
    } finally { w.FileReader = NativeReader; }
  }
  async function upload(id, name, contents, expected) {
    if (id === 'document-file') {
      await selectSource(name, contents);
      await t.waitFor(() => assert.match(el('document-file-status').textContent, expected));
      return;
    }
    choose(id, name, contents);
    await t.waitFor(() => assert.match(el('document-file-status').textContent, expected));
  }
  function find(value = query) {
    type('document-query', value); el('find-passages').click();
    return el('finder-results');
  }
  type('article', query); el('article-form').requestSubmit(); el('go-find').click();
  return {w, el, type, choose, selectSource, upload, find, created, revoked};
}

test('UTF-8 TXT에서 문단을 찾되 일반 텍스트의 쪽 표지를 PDF 연결로 바꾸지 않는다', async t => {
  const p = editor(t);
  const text = ' 표 1   월간 조사\n\n\f\n  2024년 7월 참가자는 92명이다.  ';
  await p.upload('document-file', '조사.txt', Buffer.from(text, 'utf8'), /조사\.txt 본문을 불러왔습니다/);
  assert.equal(p.el('document-text').value, text);
  assert.ok(p.el('document-pdf-panel').hidden);
  const area = p.find('2024년 7월 참가자는 92명이다.');
  assert.match(area.textContent, /92명/);
  assert.equal(area.querySelector('[data-source-physical-page]'), null);
  for (const [name, contents, pattern] of [['빈.txt', ' \n\t', /본문이 있는 UTF-8/], ['다른.json', '{"format":"other"}', /PDF·한글 문서·법령에서 만든 검색 파일인지/],
    ['사진.png', pdfBytes, /PDF·한글 문서·법령에서 만든 검색 파일\(\.json\)/],
    // A file of another kind says what it is and which way works.
    ['원본.pdf', pdfBytes, /^PDF 파일은 .*python3 tools\/prepare_pdf_source\.py "원본\.pdf".*Poppler가 없으면 cargo run --release -p journal-pdf -- "원본\.pdf" --builtin/],
    ['보도자료.hwp', Uint8Array.from([0xd0, 0xcf, 0x11, 0xe0]), /^한글 문서는 .*cargo run --release -p journal-hwp -- "원본\.hwp"/],
    ['회의록.HWPX', 'PK', /^한글 문서는 .*journal-hwp/], ['통계.xlsx', 'PK', /^엑셀·CSV 파일은 .*머리글과 단위/],
    ['통계.csv', '구분,2024년\n인구,120', /^엑셀·CSV 파일은 /], ['자료.docx', 'PK', /^워드 문서는 /],
    // The name of a file never gets into a command.
    ['a$(rm -rf x).pdf', pdfBytes, /^(?!.*rm -rf)PDF 파일은 /]]) {
    await p.upload('document-file', name, contents, pattern);
    assert.equal(p.el('document-text').value, text);
    assert.match(area.textContent, /92명/);
  }
  const quoted = '원문에 인쇄된 문자 �를 보존한다.';
  await p.upload('document-file', '인용.txt', Buffer.from(quoted), /인용\.txt 본문을 불러왔습니다/);
  assert.equal(p.el('document-text').value, quoted);
  await p.upload('document-file', '손상.txt', Uint8Array.from([0xff, 0xfe, 0xfd]), /UTF-8로 저장/);
  assert.equal(p.el('document-text').value, quoted);
});

// '가격은 3만 원이다. ' in the older Korean encoding, with 똠방각하, which only its Windows form has.
const korean = Buffer.from('b0a1b0ddc0ba2033b8b820bff8c0ccb4d92e208c63b9e6b0a2c7cf', 'hex');
test('예전 한글 인코딩과 UTF-16 파일을 엄격히 읽고 어떤 인코딩으로 읽었는지 적는다', async t => {
  const p = editor(t), text = '가격은 3만 원이다. 똠방각하';
  const page = head => Buffer.concat([Buffer.from('<!doctype html><html><head>' + head + '<title>x</title></head><body><article><p>'), korean, Buffer.from('</p></article></body></html>')]);
  const swapped = Buffer.from('\uFEFF' + text, 'utf16le').swap16();
  for (const [name, contents, encoding] of [
    ['예전.txt', korean, 'EUC-KR'], ['표지.html', page('<meta charset="euc-kr">'), 'EUC-KR'], ['예전표지.htm', page('<meta http-equiv="Content-Type" content="text/html; charset=ks_c_5601-1987">'), 'EUC-KR'],
    ['없음.html', page(''), 'EUC-KR'], ['틀림.html', page('<meta charset="utf-8">'), 'EUC-KR'], ['라틴.html', page('<meta charset="iso-8859-1">'), 'EUC-KR'],
    ['모름.html', page('<meta charset="x-none">'), 'EUC-KR'], ['16.txt', Buffer.from('\uFEFF' + text, 'utf16le'), 'UTF-16LE'], ['16b.txt', swapped, 'UTF-16BE']]) {
    p.type('document-text', '');
    await p.upload('document-file', name, contents, new RegExp('UTF-8 파일이 아니어서 ' + encoding + '로 읽었습니다'));
    assert.equal(p.el('document-text').value.trim(), text, name);
  }
  p.type('document-text', '');
  await p.upload('document-file', '표시.txt', Buffer.from('\uFEFF' + text), /표시\.txt 본문을 불러왔습니다\.$/);
  assert.equal(p.el('document-text').value, text);
  // Another language, by the name in the head.
  const japanese = Buffer.concat([Buffer.from('<html><head><meta charset="shift_jis"></head><body><article><p>'), Buffer.from('93fa967b', 'hex'), Buffer.from('</p></article></body></html>')]);
  await p.upload('document-file', '일본.html', japanese, /SHIFT_JIS로 읽었습니다/);
  assert.equal(p.el('document-text').value.trim(), '日本');
  for (const [name, contents] of [['잘림.txt', korean.subarray(0, 1)], ['무작위.txt', Uint8Array.from([0x93, 0x05, 0xf1, 0x07, 0xc0, 0x80, 0xff, 0x12])], ['잘린16.txt', Uint8Array.from([0xff, 0xfe, 0x00])],
    ['검색.json', Buffer.concat([Buffer.from('{"format":"'), korean, Buffer.from('"}')])]]) {
    await p.upload('document-file', name, contents, /UTF-8로 저장/);
    assert.equal(p.el('document-text').value.trim(), '日本', name);
    p.el('document-file-status').textContent = '';
  }
});

test('현장 측정에서는 UTF-8이 아닌 파일을 예전처럼 돌려보낸다', async t => {
  const p = editor(t, undefined, '?field=1&method=journal');
  await p.upload('document-file', '예전.txt', korean, /^파일을 UTF-8로 저장한 뒤 다시 선택하세요\.$/);
  assert.equal(p.el('document-text').value, '');
});

test('빈 PDF 쪽을 세고 올바른 판본을 연결한 뒤 기존 후보에서 해당 쪽을 열고 기간과 행을 함께 발췌한다', async t => {
  const p = editor(t);
  await p.upload('document-file', '고용.journal-source.json', searchFile, /고용동향\.pdf · PDF 4쪽/);
  assert.equal(p.el('document-pdf-panel').hidden, false);
  assert.equal(p.el('document-text').value, pages.join('\n\f\n'));
  const area = p.find(), card = area.querySelector('.source'), slot = card.querySelector('[data-source-physical-page]');
  assert.equal(slot.dataset.sourcePhysicalPage, '4');
  assert.equal(slot.querySelector('a'), null);
  const local = 'blob:local-1#page=4';
  await p.upload('document-pdf', '다른이름.pdf', pdfBytes, /다른이름\.pdf 연결 완료/);
  assert.equal(slot.querySelector('a').href, local);
  assert.equal(p.created[0].type, 'application/pdf');
  await p.upload('document-pdf', '고용동향.pdf', Buffer.from('%PDF-1.7\n다른 판본'), /판본이 다릅니다/);
  assert.equal(slot.querySelector('a').href, local);
  await p.upload('document-pdf', '고용동향.pdf', '본문만 있는 파일', /원본 PDF 파일을 선택/);
  assert.equal(slot.querySelector('a').href, local);
  assert.deepEqual(p.revoked, []);
  const use = [...card.querySelectorAll('button')].find(button => button.textContent === '기간 표지와 구절을 함께 발췌');
  assert.ok(use); use.click();
  assert.equal(p.el('source-excerpt').value, [heading, '[…]', quote].join('\n'));
  assert.equal(p.el('source-pdfPage').value, '');
  assert.match(p.el('source-count').textContent, /0개/);
  assert.equal(p.el('verdict').value, '');

  const confirmation = Promise.withResolvers();
  p.w.confirm = question => { confirmation.resolve(question); return false; };
  p.choose('document-file', '교체.txt', '새 문서 내용');
  assert.match(await confirmation.promise, /바꿀까요/);
  assert.equal(p.el('document-text').value, pages.join('\n\f\n'));
  assert.equal(slot.querySelector('a').href, local);
  assert.deepEqual(p.revoked, []);
  p.type('document-text', quote);
  assert.ok(p.el('document-pdf-panel').hidden);
  assert.equal(area.querySelector('a'), null); assert.deepEqual(p.revoked, ['blob:local-1']);
  assert.equal(p.find(quote).querySelector('[data-source-physical-page]'), null);
});

test('작업을 교체하면 이전 PDF를 해제하고 진행 중이던 판본 대조가 새 작업에 링크를 만들지 않는다', async t => {
  const started = Promise.withResolvers(), release = Promise.withResolvers(), finished = Promise.withResolvers();
  let pause = false;
  const p = editor(t, async (name, bytes) => {
    const hash = await webcrypto.subtle.digest(name, new Uint8Array(bytes));
    if (pause) {
      started.resolve(); await release.promise;
      setImmediate(() => finished.resolve());
    }
    return hash;
  });
  await p.upload('document-file', '검색.json', searchFile, /PDF 4쪽을 불러왔습니다/);
  await p.upload('document-pdf', '첫번째.pdf', pdfBytes, /첫번째\.pdf 연결 완료/);
  assert.equal(p.find().querySelector('[data-source-physical-page] a').href, 'blob:local-1#page=4');
  pause = true;
  p.choose('document-pdf', '느린.pdf', pdfBytes);
  await started.promise;
  p.el('load-demo').click();
  release.resolve(); await finished.promise;
  assert.equal(p.el('document-text').value, '');
  assert.equal(p.el('document-file-status').textContent, '');
  assert.ok(p.el('document-pdf-panel').hidden);
  assert.equal(p.el('finder-results').querySelector('[data-source-physical-page]'), null);
  assert.deepEqual(p.revoked, ['blob:local-1']);
  assert.equal(p.created.length, 1);
});

test('같은 검색 파일을 다시 골라도 기존 카드와 PDF 링크를 유지하고 같은 본문의 다른 PDF 판본은 교체 전에 묻는다', async t => {
  const p = editor(t);
  await p.upload('document-file', '검색.json', searchFile, /PDF 4쪽/);
  await p.upload('document-pdf', '원본.pdf', pdfBytes, /연결 완료/);
  const card = p.find().querySelector('.source');
  const link = card.querySelector('[data-source-physical-page] a');
  assert.equal(link.href, 'blob:local-1#page=4');
  const prompts = [];
  p.w.confirm = prompt => { prompts.push(prompt); return false; };
  await p.selectSource('검색.json', searchFile);
  assert.deepEqual(prompts, []); assert.equal(card.isConnected, true); assert.ok(link.isConnected);
  assert.deepEqual(p.revoked, []);
  const revised = JSON.stringify({...JSON.parse(searchFile), pdfSha256:createHash('sha256').update('다른 PDF 판본').digest('hex')});
  await p.selectSource('검색.json', revised);
  assert.equal(prompts.length, 1); assert.ok(link.isConnected); assert.deepEqual(p.revoked, []);
  p.w.confirm = () => true;
  await p.selectSource('검색.json', revised);
  assert.equal(p.el('document-text').value, pages.join('\n\f\n'));
  assert.deepEqual(p.revoked, ['blob:local-1']);
  assert.equal(p.find().querySelector('[data-source-physical-page] a'), null);
  await p.upload('document-pdf', '원본.pdf', pdfBytes, /판본이 다릅니다/);
});

test('본문에 NUL만 있거나 페이지가 모두 비면 현재 검색 본문과 연결한 PDF를 유지한다', async t => {
  const p = editor(t);
  await p.upload('document-file', '검색.json', searchFile, /PDF 4쪽/);
  await p.upload('document-pdf', '자료.pdf', pdfBytes, /연결 완료/);
  const slot = p.find().querySelector('[data-source-physical-page]');
  for (const [invalid, reason] of [[['\u0000'], /PDF 검색 파일 형식/], [['', '  '], /읽을 수 있는 본문이 없습니다/]]) {
    const contents = JSON.stringify({...JSON.parse(searchFile), pages:invalid});
    await p.upload('document-file', '불량.json', contents, reason);
    assert.equal(p.el('document-text').value, pages.join('\n\f\n'));
    assert.equal(slot.querySelector('a').href, 'blob:local-1#page=4');
    assert.deepEqual(p.revoked, []);
  }
});

async function downloadText(p, button) {
  const stopDownload = event => { if (event.target.closest('a[download]')) event.preventDefault(); };
  p.w.document.addEventListener('click', stopDownload);
  try {
    p.el(button).click();
    return await new Promise((resolve, reject) => {
      const r = new p.w.FileReader();
      r.onerror = reject;
      r.onload = () => resolve(r.result);
      r.readAsText(p.created.at(-1));
    });
  } finally { p.w.document.removeEventListener('click', stopDownload); }
}

async function savedWork(p) {
  return JSON.parse(await downloadText(p, 'save-work'));
}

test('발췌한 PDF 쪽을 주소와 대조해 적용하면 작업 파일과 독립 평가에 판본이 남는다', async t => {
  const p = editor(t), checksum = JSON.parse(searchFile).pdfSha256;
  await p.upload('document-file','검색.json',searchFile,/PDF 4쪽/);
  const useExcerpt = () => [...p.find().querySelectorAll('button')].find(b => b.textContent === '기간 표지와 구절을 함께 발췌').click();
  useExcerpt();
  assert.ok(p.el('source-pdf-proposal').hidden);
  await p.upload('document-pdf','편집자용.pdf',pdfBytes,/연결 완료/);
  useExcerpt();
  assert.equal(p.el('source-pdf-proposal').hidden,false);
  assert.match(p.el('source-pdf-proposal-text').textContent,/PDF 4쪽/);
  p.el('use-pdf-location').click();
  assert.equal(p.el('source-pdfPage').value,'');
  p.type('source-title','연간 고용 요약'); p.type('source-version','2021년 공표본');
  p.type('source-url','https://agency.example/report.pdf#page=1&zoom=100');
  p.el('use-pdf-location').click();
  assert.equal(p.el('source-url').value,'https://agency.example/report.pdf#page=4&zoom=100');
  assert.equal(p.el('source-locator').value,'PDF 4쪽');
  assert.equal(p.el('source-pdfPage').value,'4');
  const draft = await savedWork(p);
  assert.equal(draft.sourceDraft.pdfSha256,checksum); assert.deepEqual(draft.sources,[]);
  const current = p.w.JournalWorkspaceSnapshot;
  p.type('source-locator','연간 고용 요약 · PDF 뷰어 1~2쪽');
  p.el('source-save-link').click();
  assert.match(p.el('source-status').textContent,/PDF 쪽이 다릅니다/);
  assert.deepEqual((await savedWork(p)).sources,[]);
  p.type('source-locator','인쇄 1쪽 · PDF 4쪽 · 청년층 실업률');
  p.el('source-save-link').click();
  const completed = await savedWork(p);
  assert.equal(completed.sources[0].pdfSha256,checksum);
  assert.equal(completed.sources[0].pdfPage,'4');
  assert.equal(completed.receipts.length,0);
  assert.equal(completed.sourceDraft.pdfSha256,undefined);
  assert.equal(current.independentInput(completed).sources[0].pdfSha256,checksum);
  assert.ok(!JSON.stringify(completed).includes('편집자용.pdf'));
  assert.ok(!JSON.stringify(completed).includes('blob:local'));
  assert.match(p.el('source-list').querySelector('[data-pdf-key] a').href,/^blob:local-\d+#page=4$/);
  p.type('verdict','fact'); p.type('reason','문장과 해당 연간 요약을 대조했다.');
  p.el('acknowledged').click(); p.el('decision-form').requestSubmit();
  const report = await downloadText(p,'export-report');
  assert.ok(report.includes('PDF SHA-256 · ' + checksum));
  assert.ok(report.includes('https://agency.example/report.pdf#page=4&zoom=100\nPDF 파일 4쪽 · 원문이 내려받아지면 파일을 열어 이 쪽을 확인하세요.'));
  assert.ok(!report.includes('편집자용.pdf') && !report.includes('blob:local'));
});

test('확인 쪽 적용 뒤 주소나 발췌를 변경하면 예전 파일 지문으로 새 근거를 등록하지 않는다', async t => {
  const p = editor(t);
  await p.upload('document-file','검색.json',searchFile,/PDF 4쪽/);
  await p.upload('document-pdf','공표.pdf',pdfBytes,/연결 완료/);
  const doc = p.w.JournalDocumentFile;
  assert.equal(doc.excerptLocation({startParagraph:1,paragraph:3}).first,1);
  assert.equal(doc.excerptLocation({startParagraph:1,paragraph:3}).last,4);
  p.type('source-url','https://agency.example/viewer#/documents/3');
  [...p.find().querySelectorAll('button')].find(b => b.textContent === '기간 표지와 구절을 함께 발췌').click();
  p.el('use-pdf-location').click();
  assert.equal(p.el('source-url').value,'https://agency.example/viewer#/documents/3');
  p.type('source-url','https://agency.example/viewer#/documents/4');
  assert.equal(p.el('source-pdfPage').value,''); assert.equal(p.el('source-locator').value,'');
  assert.equal((await savedWork(p)).sourceDraft.pdfSha256,undefined);
  p.el('use-pdf-location').click();
  p.type('source-locator','요약의 청년 행');
  p.type('source-excerpt','편집자가 새로 옮긴 구절');
  assert.equal(p.el('source-locator').value,'요약의 청년 행');
  assert.equal(p.el('source-location-review').hidden,false);
  assert.equal(p.el('source-location-checked').checked,false);
  assert.equal(p.el('source-pdf-proposal').hidden,true);
  assert.equal((await savedWork(p)).sourceDraft.pdfSha256,undefined);
});

test('이어진 세 행을 고르면 차례대로 옮기고 그 행이 실린 PDF 쪽을 제안한다', async t => {
  const p = editor(t);
  await p.upload('document-file','검색.json',searchFile,/PDF 4쪽/);
  await p.upload('document-pdf','공표.pdf',pdfBytes,/연결 완료/);
  const details = [...p.find().querySelectorAll('details')].find(d => d.firstElementChild.textContent === '주변 원문 확인');
  details.open = true;
  details.dispatchEvent(new p.w.Event('toggle'));
  details.querySelector('input[value="3"]').click();
  details.querySelector('select').value = '5';
  details.querySelector('select').dispatchEvent(new p.w.Event('change'));
  details.querySelector('button').click();
  assert.equal(p.el('source-excerpt').value,pages[3]);
  assert.match(p.el('source-status').textContent,/3~5번째 문단/);
  assert.match(p.el('source-pdf-proposal-text').textContent,/공표\.pdf · PDF 4쪽\./);
});

const commonFields = ['title', 'url', 'version', 'originUrl'];

function pdfEdition(key, lines) {
  const bytes = Buffer.from('%PDF-1.7\n' + key + '\n%%EOF');
  const hash = createHash('sha256').update(bytes).digest('hex');
  const json = JSON.stringify({format:'journal-pdf-text-v1', pdfName:'원자료.pdf', pdfSha256:hash, pages:lines});
  return {bytes, hash, json, lines};
}

const editionA = pdfEdition('A', ['수목원 관찰 일지에는 느티나무가 등장한다.', '온실 관리 기록에는 동백나무가 등장한다.']);
const editionB = pdfEdition('B', ['마을 축제에 풍물패가 참여했다.']);
const infoA = {title:'수목원 기록', url:'https://agency.example/trees.pdf', version:'현장 조사판', originUrl:'https://archive.example/trees'};
const infoB = {title:'축제 기록', url:'https://agency.example/music.pdf', version:'결산판', originUrl:'https://archive.example/music'};

async function openEdition(p, edition) {
  await p.upload('document-file', '원자료.json', edition.json, /쪽을 불러왔습니다/);
  await p.upload('document-pdf', '원자료.pdf', edition.bytes, /연결 완료/);
}

function choosePassage(p, text) {
  const cards = [...p.find(text).querySelectorAll('.source')];
  const card = cards.find(item => item.querySelector('blockquote')?.textContent.trim() === text);
  assert.ok(card, text);
  const button = [...card.querySelectorAll('button')].find(b => b.textContent === '이 문단을 발췌문으로 사용');
  button.click();
  assert.equal(p.el('source-excerpt').value.trim(), text);
}

function commonInput(p) {
  return Object.fromEntries(commonFields.map(k => [k, p.el('source-' + k).value]));
}

function enterCommon(p, info) {
  for (const k of commonFields) p.type('source-' + k, info[k]);
}

function availableSources(p) {
  return [...p.el('pdf-source-options').querySelectorAll('button[data-source-id]')]
    .filter(button => !button.closest('[hidden]'));
}

function commitPdfPage(p) {
  p.el('use-pdf-location').click();
  p.el('source-save').click();
}

test('A와 B를 오가며 같은 PDF의 새 구절을 등록해도 이름·주소·판본과 실제 PDF 지문이 일치한다', async t => {
  const p = editor(t);
  await openEdition(p, editionA);
  choosePassage(p, editionA.lines[0]);
  enterCommon(p, infoA);
  commitPdfPage(p);
  choosePassage(p, editionA.lines[1]);
  assert.deepEqual(commonInput(p), infoA);
  assert.equal(p.el('source-pdfPage').value, '');
  commitPdfPage(p);
  await openEdition(p, editionB);
  choosePassage(p, editionB.lines[0]);
  assert.deepEqual(Object.values(commonInput(p)), ['', '', '', '']);
  enterCommon(p, infoB);
  commitPdfPage(p);
  await openEdition(p, editionA);
  p.el('go-find').click();
  choosePassage(p, editionA.lines[1]);
  assert.deepEqual(Object.values(commonInput(p)), ['', '', '', '']);
  p.type('source-locator', '온실 관리 기록 두 번째 구절');
  const choices = availableSources(p);
  assert.equal(choices.length, 1);
  choices[0].click();
  assert.deepEqual(commonInput(p), infoA);
  assert.equal(p.el('source-locator').value, '온실 관리 기록 두 번째 구절');
  assert.equal(p.el('source-excerpt').value.trim(), editionA.lines[1]);
  assert.equal(p.el('source-pdfPage').value, '');
  assert.equal(p.el('source-save-link').hidden, false);
  p.el('use-pdf-location').click();
  p.el('source-save-link').click();
  const w = await savedWork(p);
  assert.deepEqual(w.sources.map(source => [source.title, source.url, source.version, source.originUrl, source.pdfPage, source.pdfSha256]),
    [[infoA, '1', editionA], [infoA, '2', editionA], [infoB, '1', editionB], [infoA, '2', editionA]]
      .map(([info, page, edition]) => [info.title, info.url, info.version, info.originUrl, page, edition.hash]));
  assert.equal(w.sources[3].excerpt.trim(), editionA.lines[1]);
  assert.equal(w.sources[3].locator, '온실 관리 기록 두 번째 구절');
  assert.equal(w.receipts.length, 0);
  assert.equal(p.el('verdict').value, '');
});

test('같은 PDF로 등록한 두 문서 정보를 명시적으로 고르고 직접 입력한 값을 취소하면 보존한다', async t => {
  const p = editor(t);
  const mirror = {...infoA, title:'기록관 보존본', url:'https://library.example/archive.pdf', version:'보존본'};
  await openEdition(p, editionA);
  choosePassage(p, editionA.lines[0]);
  enterCommon(p, infoA);
  commitPdfPage(p);
  choosePassage(p, editionA.lines[1]);
  enterCommon(p, mirror);
  commitPdfPage(p);
  await openEdition(p, editionB);
  choosePassage(p, editionB.lines[0]);
  enterCommon(p, infoB);
  commitPdfPage(p);
  await openEdition(p, editionA);
  // Preserve even a single field the editor entered while the other fields still
  // contain defaults from B. Selecting A explicitly may replace the group.
  p.type('source-version', '별도 확인 중');
  choosePassage(p, editionA.lines[1]);
  assert.equal(p.el('source-version').value, '별도 확인 중');
  const previous = commonInput(p);
  const choices = availableSources(p);
  assert.deepEqual(choices.map(b => b.dataset.sourceId).sort(), ['source-1', 'source-2']);
  let confirmations = 0;
  p.w.confirm = () => { confirmations++; return false; };
  choices.find(b => b.dataset.sourceId === 'source-2').click();
  assert.ok(confirmations > 0);
  assert.deepEqual(commonInput(p), previous);
  p.w.confirm = () => true;
  availableSources(p).find(b => b.dataset.sourceId === 'source-2').click();
  assert.deepEqual(commonInput(p), mirror);
  commitPdfPage(p);
  const w = await savedWork(p);
  assert.equal(w.sources[3].url, mirror.url);
  assert.equal(w.sources[3].pdfSha256, editionA.hash);
  assert.equal(w.sources[3].excerpt.trim(), editionA.lines[1]);
  assert.equal(w.receipts.length, 0);
});

test('동일 문서 주소·판본에 다른 PDF 지문을 등록할 때 재확인을 취소하면 기존 자료만 남는다', async t => {
  const p = editor(t);
  await openEdition(p, editionA);
  choosePassage(p, editionA.lines[0]);
  enterCommon(p, infoA);
  commitPdfPage(p);
  await openEdition(p, editionB);
  choosePassage(p, editionB.lines[0]);
  enterCommon(p, infoA);
  let confirmations = 0;
  p.w.confirm = () => { confirmations++; return false; };
  commitPdfPage(p);
  assert.ok(confirmations > 0);
  assert.deepEqual((await savedWork(p)).sources.map(s => s.pdfSha256), [editionA.hash]);
  assert.equal(p.el('source-excerpt').value.trim(), editionB.lines[0]);

  p.w.confirm = () => true;
  commitPdfPage(p);
  assert.deepEqual((await savedWork(p)).sources.map(s => s.pdfSha256), [editionA.hash, editionB.hash]);

  await p.upload('document-file', 'A.json', editionA.json, /쪽을 불러왔습니다/);
  await p.upload('document-pdf', '잘못 연결한 A.pdf', editionB.bytes, /판본이 다릅니다/);
  choosePassage(p, editionA.lines[0]);
  assert.equal(p.el('source-pdf-proposal').hidden, true);
  assert.deepEqual(availableSources(p), []);
});

test('다른 PDF로 돌아오면 직접 고친 문서 이름은 남고 직전의 자동 주소와 판본은 비워진다', async t => {
  const p = editor(t);
  await openEdition(p, editionA);
  choosePassage(p, editionA.lines[0]);
  enterCommon(p, infoA);
  commitPdfPage(p);
  await openEdition(p, editionB);
  choosePassage(p, editionB.lines[0]);
  enterCommon(p, infoB);
  commitPdfPage(p);
  p.type('source-title', '직접 적은 두 번째 인용');
  await openEdition(p, editionA);
  choosePassage(p, editionA.lines[1]);
  assert.equal(p.el('source-title').value, '직접 적은 두 번째 인용');
  assert.equal(p.el('source-url').value, '');
  assert.equal(p.el('source-version').value, '');
  assert.equal(p.el('source-originUrl').value, '');
  assert.equal(p.el('source-save').form.checkValidity(), false);
  p.w.confirm = () => false;
  availableSources(p)[0].click();
  assert.equal(p.el('source-url').value, '');
  p.w.confirm = () => true;
  availableSources(p)[0].click();
  commitPdfPage(p);
  const latest = (await savedWork(p)).sources.at(-1);
  assert.equal(latest.url, infoA.url);
  assert.equal(latest.pdfSha256, editionA.hash);
  assert.equal(latest.pdfPage, '2');
});

const webTitle = '관측 자료 복구 공지';
const webAddress = 'https://mission.example/reports/recovery';
const webPublished = '2024-06-13T19:48:23-04:00';
const webModified = '2024-06-14T09:38:09-04:00';
const webClaim = 'Four instruments returned usable observations.';
function webPage({title = webTitle, address = webAddress, published = webPublished, modified = webModified, extra = '', body = ''} = {}) {
  return '<!doctype html><html><head><title>' + title + '</title>' +
    '<link rel="canonical" href="' + address + '">' +
    (published ? '<meta property="article:published_time" content="' + published + '">' : '') +
    (modified ? '<meta property="article:modified_time" content="' + modified + '">' : '') + extra +
    '</head><body><nav>메뉴</nav><article><p>' + webClaim + '</p>' + body + '</article></body></html>';
}
function useWebExcerpt(p) {
  const candidate = p.find(webClaim).querySelector('.source');
  const apply = [...candidate.querySelectorAll('button')].find(button => button.textContent === '이 문단을 발췌문으로 사용');
  apply.click();
  return p.el('web-source-options').querySelector('button');
}

test('저장된 웹문서에서 발췌한 뒤에만 파일의 게시·수정 표지를 입력하고 판단은 미결로 둔다', async t => {
  const p = editor(t);
  await p.upload('document-file', '발표.html', webPage(), /게시 2024-06-13.*수정 2024-06-14/);
  assert.equal(p.el('document-text').value, webClaim);
  assert.equal(p.el('web-source-options').hidden, true);
  assert.equal(p.el('document-pdf-panel').hidden, true);
  const use = useWebExcerpt(p);
  assert.equal(p.el('source-version').value, '');
  assert.equal(p.el('source-excerpt').value, webClaim);
  use.click();
  assert.equal(p.el('source-title').value, webTitle);
  assert.equal(p.el('source-url').value, webAddress);
  assert.equal(p.el('source-version').value, '게시 ' + webPublished + ' · 수정 ' + webModified);
  assert.equal(p.el('source-locator').value, '');
  assert.equal(p.el('verdict').value, '');
  p.type('source-locator', '복구 공지 본문 첫 단락');
  p.el('source-save').click();
  assert.match(p.el('source-list').textContent, /게시 2024-06-13.*수정 2024-06-14/);
  assert.equal(p.el('web-source-options').hidden, true);
  assert.equal(p.el('source-count').textContent, '· 1개');
});

test('같은 본문이어도 판본이 바뀌면 옛 제안을 무효화하고 직접 적은 내용은 취소 시 보존한다', async t => {
  const p = editor(t);
  await p.upload('document-file', '첫판.htm', webPage(), /게시 2024-06-13/);
  const previous = useWebExcerpt(p);
  p.type('source-title', '직접 입력한 제목');
  p.w.confirm = () => false;
  previous.click();
  assert.equal(p.el('source-title').value, '직접 입력한 제목');
  assert.equal(p.el('source-version').value, '');
  await p.selectSource('수정.htm', webPage({published:'', modified:'2024-09-01'}));
  assert.equal(p.el('web-source-options').hidden, false);
  p.w.confirm = () => true;
  await p.upload('document-file', '수정.htm', webPage({published:'', modified:'2024-09-01'}), /게시 확인 필요.*수정 2024-09-01/);
  assert.equal(p.el('web-source-options').hidden, true);
  previous.click();
  assert.equal(p.el('source-version').value, '');
  useWebExcerpt(p).click();
  assert.equal(p.el('source-version').value, '수정 2024-09-01');
  const last = p.el('web-source-options').querySelector('button');
  p.type('document-text', webClaim + ' Changed.');
  assert.equal(p.el('web-source-options').hidden, true);
  last.click();
  assert.equal(p.w.JournalDocumentFile.webInfo, null);
});

test('저장 전 다른 웹 판본을 발췌하면 이전 문서 정보로 바로 등록할 수 없다', async t => {
  const p = editor(t);
  p.w.confirm = () => true;
  await p.upload('document-file', '첫판.html', webPage(), /게시 2024-06-13/);
  useWebExcerpt(p).click();
  assert.equal(p.el('source-location-review').hidden, true);
  await p.upload('document-file', '개정판.html', webPage({modified:'2024-09-01'}), /수정 2024-09-01/);
  const applyRevision = useWebExcerpt(p);
  assert.equal(p.el('source-location-review').hidden, false);
  p.type('source-locator', '첫 문단');
  p.el('source-save').click();
  assert.equal(p.el('source-location-checked').checked, false);
  assert.equal(p.el('source-count').textContent, '· 0개');
  applyRevision.click();
  p.el('source-location-checked').click();
  p.el('source-save').click();
  assert.match(p.el('source-list').textContent, /수정 2024-09-01/);
  assert.equal(p.el('source-count').textContent, '· 1개');
});

test('발표일과 사건 날짜·다른 기사의 메타데이터를 구분하고 표·본문 구조의 한계를 표시한다', async t => {
  const p = editor(t);
  const html = webPage({published:'2024-02-30', modified:'', extra:'<meta property="og:url" content="https://different.example/other">', body:
    '<p>발사일 <time datetime="2024-02-20">2월 20일</time></p>' +
    '<blockquote>원자료 요지 <p>괄호 안 조건</p> 후속 설명</blockquote><ul><li>항목 A<ul><li>하위 항목 B</li></ul></li></ul>' +
    '<article><meta itemprop="datePublished" content="1999-12-31"><p>연관 기사</p></article>' +
    '<aside><p>광고</p></aside><p hidden>숨김</p><table><tr><td>숫자 237</td></tr></table>'});
  await p.upload('document-file', '본문.html', html, /날짜 표시.*문서 주소.*표는 제외/);
  const extracted = p.el('document-text').value;
  for (const part of ['발사일','원자료 요지','괄호 안 조건','후속 설명','항목 A','하위 항목 B']) assert.ok(extracted.includes(part));
  assert.doesNotMatch(extracted, /연관 기사|광고|숨김|237/);
  useWebExcerpt(p).click();
  assert.equal(p.el('source-url').value,'');
  assert.equal(p.el('source-version').value,'');
  const parse = p.w.JournalWebDocument.parse;
  for (const address of ['file:///a', 'https://username@example.com/p', '/relative']) {
    assert.equal(parse(webPage({address})).web.url, '');
  }
  assert.equal(parse(webPage({extra:'<meta property="article:published_time" content="2024-06-12">'})).web.published, '');
  assert.equal(parse(webPage({published:'2024-02-29'})).web.published, '2024-02-29');
  assert.throws(() => parse('<article><p>가</p></article><article><p>나</p></article>'), /단일 기사/);
});

test('같은 문서의 구조화 기사와 게시 표시만 교차 대조하고 같은 날 서로 다른 시각은 날짜까지만 제안한다', t => {
  const {w} = editor(t);
  const schema = data => '<script type="application/ld+json">' + JSON.stringify(data) + '</scr' + 'ipt>';
  const same = {'@type':'NewsArticle', mainEntityOfPage:{'@id': webAddress + '#webpage'}};
  const other = {...same, url:'https://other.example/related', datePublished:'1999-12-31'};
  const parse = (published, nodes, body = '') => w.JournalWebDocument.parse(webPage({
    published, modified:'', extra:schema({'@graph':nodes}), body})).web;
  assert.equal(parse('', [other, {...same,datePublished:'2024-10-29Z'}]).published,'2024-10-29');
  const competing = parse(webPublished,[{...same,datePublished:'2024-06-13T10:00:00-04:00',dateModified:webModified}]);
  assert.deepEqual([competing.published,competing.modified,competing.dateUncertain],['2024-06-13',webModified,true]);
  assert.equal(parse(webPublished,[{...same,datePublished:'2024-06-14T23:00:00Z'}]).published,'');
  const equivalent = parse(webPublished,[{...same,datePublished:'2024-06-13T23:48:23Z'}]);
  assert.deepEqual([equivalent.published,equivalent.dateUncertain],[webPublished,false]);
  for (const metadata of [other, {'@type':'Event',startDate:'1988-03-04',datePublished:'1990-01-01',url:webAddress},
    {'@type':'NewsArticle',datePublished:'2000-02-01'}]) assert.equal(parse('',[metadata]).published,'');
  const header = '<header><h1>자료 제목</h1><time class="post-date" datetime="2024-03-20">March 20</time></header>';
  assert.equal(parse('',[],header).published,'2024-03-20');
  for (const wrong of [header.replace('post-date','event'),header.replace('post-date','post-date updated'),
    header.replace('<h1>자료 제목</h1>','')]) assert.equal(parse('',[],wrong).published,'');
});

test('다른 기사 카드에만 본문 표지가 있어도 주 기사 날짜와 섞지 않는다', t => {
  const {w} = editor(t), parse = w.JournalWebDocument.parse;
  const head = '<title>Harbor bulletin</title>';
  const nested = '<article><div class="entry-content"><p>Related museum story.</p></div></article>';
  const first = '<article><h1>Harbor bulletin</h1><p>The port is open.</p>' + nested + '</article>';
  assert.equal(parse(head + first).text, 'Harbor bulletin\nThe port is open.');
  const sibling = '<article><h1>Another story</h1><div itemprop="articleBody"><p>Related museum story.</p></div></article>';
  assert.equal(parse(head + first + sibling).text, 'Harbor bulletin\nThe port is open.');
  assert.throws(() => parse(head + first.replace('<h1>Harbor bulletin</h1>', '') + sibling), /단일 기사/);
  assert.throws(() => parse(head + '<article>' + nested + '</article>'), /단일 기사/);
  assert.throws(() => parse(head + '<main><h1>Harbor bulletin</h1><p>The port is open.</p>' + sibling + '</main>'), /단일 기사/);
});

test('article 태그가 없는 문서는 정식 본문 표지와 같은 구역의 일치하는 제목을 요구한다', t => {
  const {w} = editor(t), parse = w.JournalWebDocument.parse;
  const title = '<title>Research bulletin</title>';
  const body = '<div><header><h1>Research bulletin</h1></header><div itemprop="articleBody"><p>First observation.</p></div></div>';
  assert.equal(parse(title + body).text,'First observation.');
  assert.throws(() => parse(title + body.replace('<h1>Research','<h1>Library')), /단일 기사/);
  assert.throws(() => parse(title + body + body), /단일 기사/);
});

test('검색 파일에 적힌 추출 도구를 알리고 기록이 없는 이전 파일도 그대로 읽는다', async t => {
  const p = editor(t), made = JSON.parse(searchFile);
  await p.upload('document-file', '검색.json', searchFile, /PDF 4쪽을 불러왔습니다\. 같은 원본/);
  p.w.confirm = () => true;
  made.pages[0] += '다른 추출본';
  await p.upload('document-file', '새검색.json', JSON.stringify({...made, extractor:'journal-pdf 0.1.0'}),
    /추출 도구는 journal-pdf 0\.1\.0입니다/);
});

test('검색 파일에 적힌 주의할 점을 알리고, 주의만 달라져도 다시 읽는다', async t => {
  const p = editor(t), made = JSON.parse(searchFile);
  const note = '2쪽 ‘73대’에는 각주 번호가 섞였을 수 있습니다. 원본 PDF와 대조하세요.';
  await p.upload('document-file', '검색.json', searchFile, /후보가 있는 쪽을 열 수 있습니다\.$/);
  await p.upload('document-file', '검색.json', JSON.stringify({...made, notes:[]}), /이미 불러온 본문/);
  await p.upload('document-file', '검색.json', JSON.stringify({...made, notes:[note + '\u202E']}), /열 수 있습니다\. 2쪽 ‘73대’에는 각주 번호가 섞였을 수 있습니다\. 원본 PDF와 대조하세요\.$/);
  for (const notes of [note, [''], ['두\n줄'], [3]])
    await p.upload('document-file', '검색.json', JSON.stringify({...made, notes}), /PDF 검색 파일 형식을 확인하세요/);
});

const clause = '제7조(이용 시간) ① 자료실은 오전 9시부터 오후 6시까지 연다.';
const statement = '이용자 모임은 자료실을 밤 9시까지 열어야 한다고 밝혔다.';
function documentFile(changes = {}, source = {}) {
  return {format:'journal-document-text-v1', kind:'law', name:'가상 자료실법 제7조', sha256:'', extractor:'journal-law 0.1.0',
    source:{title:'가상 자료실법 제7조', url:'https://law.example/room', published:'', modified:'', version:'시행 2026-01-02 · 법률 제1호', ...source},
    notes:['별표는 싣지 않았습니다.'], text:'제2장 이용\n' + clause, ...changes};
}
const documentValues = p => ['title','url','version'].map(key => p.el('source-' + key).value);
function useParagraph(p, claim) {
  const area = p.find(claim);
  [...area.querySelectorAll('button')].find(button => button.textContent === '이 문단을 발췌문으로 사용').click();
  return p.el('web-source-options').querySelector('button');
}
function saveSource(p, locator = '본문') {
  p.type('source-locator', locator);
  p.el('source-save').click();
  return p.el('source-count').textContent;
}

test('법령·한글 문서에서 만든 검색 파일의 이름·추출 도구·주의를 알리고 확인한 문서 정보를 입력한다', async t => {
  const p = editor(t);
  await p.upload('document-file', '법령.json', JSON.stringify(documentFile()),
    /^가상 자료실법 제7조 본문을 불러왔습니다\. 추출 도구는 journal-law 0\.1\.0입니다\. 시행 2026-01-02 · 법률 제1호 · 별표는 싣지 않았습니다\.$/);
  assert.equal(p.el('document-text').value, '제2장 이용\n' + clause);
  assert.equal(p.el('document-pdf-panel').hidden, true);
  const use = useParagraph(p, clause);
  assert.equal(use.textContent, '확인한 문서 정보 입력');
  assert.deepEqual(documentValues(p), ['','','']);
  use.click();
  assert.deepEqual(documentValues(p), ['가상 자료실법 제7조','https://law.example/room','시행 2026-01-02 · 법률 제1호']);
  assert.equal(saveSource(p, '제1항'), '· 1개');
  const hwp = documentFile({kind:'hwpx', name:'보도자료.hwpx', sha256:'a'.repeat(64), extractor:'journal-hwp 0.1.0', notes:[]},
    {title:'이용 안내', url:'', version:'', published:'2026-03-04'});
  await p.upload('document-file', '보도자료.json', '\uFEFF' + JSON.stringify(hwp), /^보도자료\.hwpx 본문.*journal-hwp 0\.1\.0입니다\. 게시 2026-03-04 · 수정 확인 필요$/);
  useParagraph(p, clause).click();
  assert.deepEqual(documentValues(p), ['이용 안내','','게시 2026-03-04']);
  // The same words from another original are another edition.
  await p.upload('document-file', '보도자료.json', JSON.stringify(hwp), /이미 불러온 본문/);
  await p.upload('document-file', '보도자료.json', JSON.stringify({...hwp, sha256:'b'.repeat(64)}), /본문을 불러왔습니다/);
});

test('형식이 어긋난 법령·한글 문서 검색 파일은 열지 않고 현재 본문을 유지한다', async t => {
  const p = editor(t);
  p.type('document-text', statement);
  const hash = 'a'.repeat(64);
  for (const broken of [documentFile({kind:'pdf'}), documentFile({name:' '}), documentFile({sha256:hash}), documentFile({kind:'hwp'}),
    documentFile({kind:'hwp', sha256:'A'.repeat(64)}), documentFile({extractor:''}), documentFile({notes:'주의'}), documentFile({notes:['']}),
    documentFile({name:'두\n줄'}), documentFile({source:null}), documentFile({text:['본문']}), documentFile({text:'본문\u0000'}),
    documentFile({}, {title:undefined}), documentFile({}, {version:3}), documentFile({}, {url:'file:///etc/hosts'}), documentFile({}, {url:'/room'}),
    documentFile({}, {url:'https://name@law.example/'}), documentFile({}, {published:'2026-02-30'}), documentFile({}, {modified:'2026.01.02'})]) {
    p.el('document-file-status').textContent = '';
    await p.upload('document-file', '문서.json', JSON.stringify(broken), /한글 문서·법령 검색 파일의 형식이 올바르지 않습니다/);
  }
  await p.upload('document-file', '문서.json', JSON.stringify(documentFile({text:' \n'})), /읽을 수 있는 본문이 없습니다/);
  assert.equal(p.el('document-text').value, statement);
  assert.equal(p.w.JournalDocumentFile.webInfo, null);
});

test('법령을 등록한 뒤 다른 글을 붙여넣으면 남아 있는 자료 정보를 확인해야 등록한다', async t => {
  for (const paste of ['document-text', 'source-excerpt']) {
    const p = editor(t);
    await p.upload('document-file', '법령.json', JSON.stringify(documentFile()), /본문을 불러왔습니다/);
    useParagraph(p, clause).click();
    assert.equal(saveSource(p), '· 1개');
    assert.equal(p.el('source-title').value, '가상 자료실법 제7조');
    p.type(paste, statement);
    if (paste === 'document-text') useParagraph(p, statement);
    assert.equal(p.el('source-excerpt').value, statement);
    assert.equal(p.el('source-location-review').hidden, false);
    assert.equal(saveSource(p), '· 1개');
    assert.match(p.el('source-status').textContent, /자료 이름·주소·판본을 원문에서 대조/);
    p.type('source-title', '이용자 모임 성명');
    p.type('source-url', 'https://group.example/statement');
    assert.equal(saveSource(p), '· 1개');
    p.el('source-location-checked').click();
    assert.equal(saveSource(p), '· 1개');
    // Nothing of the law is left, so there is nothing to confirm.
    p.type('source-version', '2026-05-06 발표');
    assert.equal(p.el('source-location-review').hidden, true);
    assert.equal(saveSource(p), '· 2개');
    assert.equal((await savedWork(p)).sources[1].title, '이용자 모임 성명');
  }
});

test('등록하기 전에 발췌문만 다른 글로 바꿔도 파일에서 채운 자료 정보를 확인하게 한다', async t => {
  const p = editor(t);
  await p.upload('document-file', '법령.json', JSON.stringify(documentFile()), /본문을 불러왔습니다/);
  useParagraph(p, clause).click();
  p.type('source-excerpt', '자료실은 오전 9시부터 […] 연다.');
  assert.equal(p.el('source-location-review').hidden, true);
  p.type('source-excerpt', statement);
  assert.equal(p.el('source-location-review').hidden, false);
  assert.equal(saveSource(p), '· 0개');
});

test('같은 문서에서 이어서 발췌하면 자료 정보를 다시 확인하지 않는다', async t => {
  const second = '제8조(대출) ① 자료는 한 번에 다섯 권까지 빌린다.';
  const p = editor(t);
  const hwp = documentFile({kind:'hwp', sha256:'a'.repeat(64), text:clause + '\n' + second}, {url:'', version:'', published:'2026-03-04'});
  await p.upload('document-file', '문서.json', JSON.stringify(hwp), /본문을 불러왔습니다/);
  useParagraph(p, clause).click();
  p.type('source-url', 'https://office.example/notice');
  p.type('source-title', '이용 안내문');
  assert.equal(saveSource(p), '· 1개');
  useParagraph(p, second);
  assert.equal(p.el('source-location-review').hidden, true);
  assert.deepEqual(documentValues(p), ['이용 안내문','https://office.example/notice','게시 2026-03-04']);
  assert.equal(saveSource(p), '· 2개');
  // Pasted text: adding the next part of the same document keeps its details.
  p.type('document-text', statement);
  useParagraph(p, statement);
  p.type('source-title', '이용자 모임 성명');
  p.el('source-location-checked').click();
  p.type('source-locator', '첫 문단');
  p.el('source-location-checked').click();
  p.el('source-save').click();
  assert.equal(p.el('source-count').textContent, '· 3개');
  p.type('document-text', statement + '\n모임은 회원 40명의 서명도 함께 냈다.');
  useParagraph(p, '모임은 회원 40명의 서명도 함께 냈다.');
  assert.equal(p.el('source-location-review').hidden, true);
  assert.equal(saveSource(p), '· 4개');
});

test('주소와 판본이 같은 다른 조문을 열면 앞 조문의 이름을 남기지 않는다', async t => {
  const second = '제8조(대출) ① 자료는 한 번에 다섯 권까지 빌린다.';
  const p = editor(t);
  await p.upload('document-file', '제7조.json', JSON.stringify(documentFile()), /본문을 불러왔습니다/);
  useParagraph(p, clause).click();
  assert.equal(saveSource(p), '· 1개');
  await p.upload('document-file', '제8조.json', JSON.stringify(documentFile({name:'가상 자료실법 제8조', text:second}, {title:'가상 자료실법 제8조'})), /제8조 본문/);
  const use = useParagraph(p, second);
  assert.deepEqual(documentValues(p), ['','','']);
  use.click();
  assert.equal(p.el('source-title').value, '가상 자료실법 제8조');
  assert.equal(p.el('source-location-review').hidden, true);
  assert.equal(saveSource(p), '· 2개');
});

const longBody = Array.from({length:12}, (_, i) => '<p>자료실 이용 기록 ' + (i + 1) + '번 항목은 월별 방문자와 대출 권수를 함께 적었다.</p>').join('');
const newsPage = (inside, before = '<h1>자료실 이용 늘어</h1>') => '<title>자료실 이용 늘어 - 가상일보</title><meta property="og:title" content="자료실 이용 늘어">' + inside(before);

test('본문 표지가 하나인 기사는 article이 겹치거나 전체가 양식 안에 있어도 그 본문만 읽는다', t => {
  const {w} = editor(t), parse = w.JournalWebDocument.parse;
  const mark = body => '<div itemprop="articleBody">' + body + '</div>';
  const chrome = '<p>기사를 공유합니다</p><article><p>이 기자의 다른 기사</p></article>';
  const plain = parse(newsPage(h => '<article>' + h + chrome + '<article>' + mark(longBody) + '</article></article><article><p>많이 본 기사</p></article>'));
  assert.equal(plain.text.split('\n').length, 12);
  assert.doesNotMatch(plain.text, /공유|다른 기사|많이 본/);
  assert.equal(plain.web.short, false);
  assert.equal(parse(newsPage(h => '<form><div>' + h + mark(longBody) + '</div></form>')).text, plain.text);
  assert.equal(parse(newsPage(h => h + mark('<article>' + longBody + '</article>'))).text, plain.text);
  assert.equal(parse(newsPage(h => h + mark(longBody + '<button>크게</button><article><p>구독 안내</p></article>'))).text, plain.text);
  // Another story's headline, two bodies, or more text outside the mark: leave it to the page structure, which refuses.
  assert.throws(() => parse(newsPage(h => '<main>' + h + '<p>기사</p><article><h1>다른 기사 제목</h1>' + mark(longBody) + '</article></main>')), /단일 기사/);
  assert.throws(() => parse(newsPage(h => h + mark(longBody) + mark(longBody))), /단일 기사/);
  assert.throws(() => parse(newsPage(h => '<main>' + h + longBody + longBody + '<div><h3>다른 기사</h3>' + mark(longBody) + '</div></main><article><p>가</p></article><article><p>나</p></article>')), /단일 기사/);
  // Without a mark, menus left after removing the nested body are not a body.
  assert.throws(() => parse(newsPage(h => '<article>' + h + '<p>기사를 공유합니다</p><article>' + longBody + '</article></article>')), /단일 기사/);
});

test('본문에 섞인 다른 글 링크는 빼고 몇 개를 뺐는지 알린다', async t => {
  const p = editor(t), parse = p.w.JournalWebDocument.parse;
  const page = extra => newsPage(h => h + '<div itemprop="articleBody">' + longBody + extra + '</div>');
  const boxes = '<section><h4>관련기사</h4><ul><li><a href="/1">다른 기사 하나</a></li></ul></section>' +
    '<div><a href="/2"><p>다른 기사 둘</p></a></div><ul><li><a href="/3">다른 기사 셋</a></li></ul>';
  const {text, web} = parse(page(boxes));
  assert.doesNotMatch(text, /다른 기사|관련기사/);
  assert.equal(web.linkBoxes, 3);
  const kept = '<p>관련기사 목록은 <a href="/4">자료실 누리집</a>에 있다.</p><ul><li><a href="/5">지침</a> 3쪽</li></ul>';
  assert.match(parse(page(kept)).text, /관련기사 목록은 자료실 누리집에 있다\.\n지침 3쪽$/);
  assert.equal(parse(page(kept)).web.linkBoxes, 0);
  // An unclosed link around the story is not a box.
  assert.equal(parse(newsPage(h => h + '<div itemprop="articleBody"><a href="/6">' + longBody + '</a></div>')).web.linkBoxes, 0);
  await p.upload('document-file', '기사.html', page(boxes), /다른 글 링크 묶음 3개는 뺐습니다/);
});

const markedPage = newsPage(h => '<main><article>' + h + '<div class="entry-content">' + longBody +
  '<p>버스는 7<sup>3</sup>대, 상담원은 310<sup><a href="#n1">1)</a></sup>명이다. 터는 10<sup>3</sup>㎡이고 CO<sub>2</sub>를 줄인다.</p>' +
  '<p>주민은 <s>45명</s>54명이다. 대출은 1,300<sub>2025년 기준</sub>권이다.</p>' +
  '<blockquote><p>“자료를 감췄다.”</p><footer>— <cite>이도윤 의장</cite></footer></blockquote>' +
  '<aside><p>바로잡습니다. 예산은 30억 원이 아니라 13억 원입니다.</p></aside><aside><p>자료실 소식지 구독</p></aside><aside><img alt=""></aside>' +
  '<p style="display: none">인구는 900명이다.</p><p>끝<span style="color:red;visibility:hidden!important">숨은 말</span>말</p><div style="display:none"></div>' +
  '</div><aside>정정: 표결은 9표입니다.</aside></article><aside>많이 본 기사</aside></main><footer>가상일보</footer>');

test('웹문서의 각주·지운 글·정정 상자·보이지 않는 글을 본문 수치와 섞지 않고 알린다', async t => {
  const p = editor(t);
  await p.upload('document-file', '기사.html', markedPage, new RegExp('수정 확인 필요 · 정정 안내로 보이는 상자 1개는 본문에 넣었습니다\\. · 상자 2개는 본문에서 뺐습니다\\. 정정 안내인지 원문에서 확인하세요\\. · ' +
    '화면에 보이지 않는 글 2곳은 뺐습니다\\. · 취소선이 그어진 글 1곳이 본문에 남아 있습니다\\. 고치기 전 내용인지 원문에서 확인하세요\\.$'));
  assert.deepEqual(p.el('document-text').value.split('\n').slice(12), [
    '버스는 7³대, 상담원은 310¹⁾명이다. 터는 10³㎡이고 CO₂를 줄인다.', '주민은 45명 54명이다. 대출은 1,300 2025년 기준권이다.',
    '“자료를 감췄다.”', '— 이도윤 의장', '바로잡습니다. 예산은 30억 원이 아니라 13억 원입니다.', '끝말']);
  // Marks do not move the choice of the body, and a page without them has nothing to report.
  const {parse} = p.w.JournalWebDocument, plain = parse(newsPage(h => '<main><article>' + h + '<div class="entry-content">' + longBody + '</div></article></main>'));
  assert.equal(parse(markedPage).text.split('\n').slice(0, 12).join('\n'), plain.text);
  assert.deepEqual([plain.web.asides, plain.web.corrections, plain.web.unseen, plain.web.struck], [0, 0, 0, 0]);
});

test('정정 상자는 여는 말로 가려 본문에 넣고, 정정이라는 말이 든 채 빠진 상자는 뺐다고 알린다', async t => {
  const p = editor(t), {parse} = p.w.JournalWebDocument;
  const read = (inside, beside = '') => {
    const {text, web} = parse(newsPage(h => '<main><article>' + h + '<div class="entry-content">' + longBody + inside + '</div>' + beside + '</article></main><footer>© 가상일보 <a href="/fix">정정·반론보도</a></footer>'));
    return [web.corrections, web.asides, text.split('\n').slice(12).join('|')];
  };
  for (const box of ['바로잡습니다. 예산은 13억 원입니다.', '[정정] 예산은 13억 원입니다.', '<b>정정</b><p>예산은 13억 원입니다.</p>', '<b>정정</b><p>신청 기간은 13일까지입니다.</p>', '정정 및 반론보도문', '수정합니다. 예산은 13억 원입니다.',
    '※ 수정: 예산은 13억 원입니다.', '[고침] 예산은 13억 원입니다.', '알려드립니다. 예산은 13억 원입니다.', '정정 안내 예산은 13억 원입니다.', '[정정 기사] 예산은 13억 원입니다.', '정정 알림: 예산은 13억 원입니다.', '정정: 02-000-0000이 아니라 02-000-0001입니다.',
    '수정: 3월 5일자 기사의 예산은 13억 원입니다.', '수정: 3.2%→3.5%', '수정: 3월 실업률은 3.5%입니다.',
    // A date or a time may open the correction itself.
    '수정: 3월 5일 이용자 수를 450명으로 고칩니다.', '수정: 2026년 3월 5일 이용자는 540명이 아니라 450명입니다.', '수정: 2026.03.05 이용자 수 540명 → 450명',
    '수정: 오후 2시 현재 이용자는 450명입니다.', '수정: 10:30 이용자 수를 450명으로 바꿨습니다.', '[수정] 3월 5일 이용자는 450명입니다.', '수정: 10:30→11:30',
    '수정: 2024년 12월 25일 11:20 · 무단 전재 금지']) {
    const [inside, removed, text] = read('<aside>' + box + '</aside>');
    assert.deepEqual([inside, removed, text.replace('정정|', '정정')], [1, 0, box.replace(/<[^>]*>/gu, '')]);
    for (const tag of ['aside', 'footer']) assert.deepEqual(read('', '<' + tag + '>' + box + '</' + tag + '>'), [0, 1, ''], tag + box);
  }
  assert.deepEqual(read('<footer><p>수정: 3월 5일 14:20</p><p>이용자 수를 540명에서 450명으로 고쳤습니다.</p></footer>'), [1, 0, '수정: 3월 5일 14:20|이용자 수를 540명에서 450명으로 고쳤습니다.']);
  for (const box of ['<h4>용어 설명</h4><p>확장 재정정책은 지출을 늘리는 정책이다. 다른 시의 지출은 900억 원이었다.</p>', '행정정보 공개', '행정정책부', '국정정상화 촉구 집회 2만 명',
    '예산 수정안 통과… 찬성 151표', '수정안 통과', '성남 수정구 화재', '등록 2024-12-25 10:01 수정 2024-12-25 11:20', '<em>수정</em> 2024.12.25 11:20', '수정: 2024.12.25 11:20',
    '수정: 2024년 12월 25일 11:20', '수정 : 24.12.25', '수정: 12/25 11:20', '수정: 12월 25일 오후 2시', '[수정] 2024년 12월 25일', '수정: 2024. 12. 25. (수) 11:20', '수정: 오후 2:20',
    '수정: 방금 전', '수정: 3시간 전', '수정: 1분 전', '수정: 이틀 전', '수정: 11. 2. 08:41', '수정: 어제 14:20', '수정: 오늘 09:12', '수정: 14시 20분', '수정: (목) 2026.03.05', '수정: 목요일 2026-03-05', '수정: March 5, 2026', '수정: 5 Mar 2026', '수정: 2026년 3월',
    '수정: 2026-03-05T14:20:11+09:00', '수정: 20260305', '수정:',
    // What only quotes or holds the words, and how to ask for a correction.
    '“기강 바로잡겠다” 장관 취임', '<h3>“기강 바로잡겠다” 장관 취임</h3>', '중동 정정 불안에 유가가 올랐다.', '정정용 감독은 “이기겠다”고 말했다.', '90세에도 정정하다.', '이 기사의 고침 내역', '정정보도 기사를 배치하세요',
    '정정보도 신청 02-000-0000', '고충처리인 홍길동 · 정정보도 청구 02-000-0000', '기사 정정 요청은 편집국으로 보내 주세요.', '정정·반론보도 요청은 이메일로 받습니다.', '정정 및 반론보도 문의: 02-000-0000', '정정·반론보도: 02-000-0000', '정정보도 desk@example.org',
    '독자는 정정보도를 청구할 권리가 있습니다.', '사실과 다른 내용을 알려 주시면 바로잡습니다.',
    '무단 전재·수정·재배포 금지', '댓글은 등록 뒤 수정할 수 없습니다', '댓글 새로고침', '회원 계정정보 변경', '<a href="/fix">정정보도 신청</a>', '독자는 정정보도나 반론보도를 신청할 수 있습니다.']) {
    assert.deepEqual(read('<aside>' + box + '</aside>'), [0, 1, ''], box);
    for (const tag of ['aside', 'footer', 'div']) assert.deepEqual(read('', '<' + tag + '>' + box + '</' + tag + '>'), [0, 0, ''], tag + box);
    assert.deepEqual(read('<footer>' + box + '</footer>'), [0, 0, ''], box);
  }
  // Words of a correction behind another opening: the box stays out, and is told.
  for (const box of ['당초 다친 사람을 6명으로 전했으나 5명으로 확인돼 바로잡았습니다.', '[반론보도] 시공사는 부인했습니다.', '본보 4월 2일자 기사 정정: 5명입니다.',
    '이용자 수를 정정합니다. 5명입니다.', '시공사의 정정보도 청구에 따라 다친 사람 수를 바로잡습니다.', '<h3>‘자료실 이용’ 관련 정정보도문</h3><p>5명입니다.</p>', '<h3>「자료실 이용 늘어」 기사 관련 반론보도</h3><p>5명입니다.</p>',
    '<h2>5일자 3면 자료실 기사 바로잡습니다</h2><p>5명입니다.</p>', '<h4>자료실 기사 정정합니다</h4><p>5명입니다.</p>', '<h5>본보 5일자 기사 정정</h5><p>5명입니다.</p>', '<h3>오류 정정</h3><p>5명입니다.</p>', '<h3>기사 정정 알림</h3><p>5명입니다.</p>', '<h3>1. 바로잡습니다</h3><p>5명입니다.</p>'])
    for (const [inside, beside] of [['<footer>' + box + '</footer>'], ['<aside>' + box + '</aside>'], ['', '<footer>' + box + '</footer>'], ['', '<div>' + box + '</div>'], ['', '<article><p>' + box + '</p></article>']])
      assert.deepEqual(read(inside, beside), [0, 1, ''], box);
  // A box in the footer of the article is part of that footer. Other footers in the body are no news.
  assert.deepEqual(read('<footer>© 가상일보</footer>', '<footer>기자 소개<aside>바로잡습니다. 예산은 13억 원입니다.</aside></footer>'), [0, 1, '']);
  // One box, however often it says so, and two boxes. What the page does not show is no box.
  assert.deepEqual(read('', '<div class="fix"><h4>바로잡습니다</h4><p>예산은 13억 원이기에 바로잡습니다.</p></div><div>정정: 표결은 9표입니다.</div>'), [0, 2, '']);
  assert.deepEqual(read('', '<div style="display:none">정정보도</div><nav><aside>바로잡습니다</aside></nav><h3>“기강 바로잡겠다” 장관 취임</h3>'), [0, 0, '']);
});

test('본문 바깥에 article이나 main이 없어도 빠진 정정 상자를 알린다', t => {
  const {parse} = editor(t).w.JournalWebDocument, told = html => { const {text, web} = parse(html); assert.doesNotMatch(text, /5명/u); return [web.corrections, web.asides]; };
  for (const tag of ['aside', 'footer', 'div']) {
    const box = '<' + tag + '><h4>바로잡습니다</h4><p>다친 사람은 5명입니다.</p></' + tag + '>';
    assert.deepEqual(told(newsPage(h => '<div class="view">' + h + '<div itemprop="articleBody">' + longBody + '</div>' + box + '</div>')), [0, 1], tag);
    assert.deepEqual(told(newsPage(h => '<article>' + h + longBody + '</article>' + box)), [0, 1], tag);
    assert.deepEqual(told(newsPage(h => '<main><article>' + h + longBody + '</article>' + box + '</main>')), [0, 1], tag);
    assert.deepEqual(told(newsPage(h => '<article>' + h + '<div class="entry-content">' + longBody + '</div></article>' + box)), [0, 1], tag);
  }
  // The headline itself, in whatever element, is no box.
  for (const title of ['[정정] 자료실 “관행 바로잡겠다”', '자료실 “잘못된 관행 바로잡습니다”', '시, 자료실 이용자 통계 정정']) for (const tag of ['h1', 'h2', 'div', 'span', 'strong', 'p']) {
    const page = beside => '<title>' + title + ' - 가상일보</title><h1>' + title + '</h1>' + beside + '<div itemprop="articleBody">' + longBody + '</div>';
    for (const beside of [title, title.replace(/[“”]/gu, '"'), '홈 &gt; 사회 &gt; ' + title]) assert.deepEqual(told(page('<' + tag + '>' + beside + '</' + tag + '>')), [0, 0], tag + beside);
    // A correction may name the headline.
    assert.deepEqual(told(page('<div>‘' + title + '’ 기사를 바로잡습니다.</div>')), [0, 1], title);
  }
});

test('마침표 없이 긴 글에 정정이라는 말이 있어도 금방 읽는다', t => {
  const {parse} = editor(t).w.JournalWebDocument, long = '정정 ' + '가나 다라마 '.repeat(30000);
  for (const words of [long, '정정'.repeat(60000), '수정: ' + '3월 5일 '.repeat(30000) + '끝', '정정 ' + '!'.repeat(120000) + '가']) {
    const start = performance.now();
    parse(newsPage(h => '<article>' + h + longBody + '<p>' + words + '</p><footer>' + words + '</footer></article><footer>' + words + '</footer>'));
    assert.ok(performance.now() - start < 5000, words.slice(0, 9));
  }
});

test('작은 글씨로 적은 비율·소수·천 단위 수치는 그대로 읽는다', async t => {
  const {parse} = editor(t).w.JournalWebDocument;
  for (const [marked, text] of [['늘었다<sup>(+3.2%)</sup>.', '늘었다(+3.2%).'], ['61.4%<sub>3%</sub>', '61.4% 3%'], ['가격은 <sup>1,234</sup>원', '가격은 1,234원'], ['310<sup>2024.12.25</sup>', '310 2024.12.25'],
    ['310<sup>-0.5</sup>', '310 -0.5'], ['1,300억 원<sub>(2024)</sub>', '1,300억 원(2024)'], ['310<sup>1,2</sup>명', '310¹,²명'], ['10<sup>-6</sup>', '10⁻⁶'], ['310<sup>[3]</sup>명', '310[³]명']])
    assert.equal(parse(newsPage(h => '<main><article>' + h + '<div class="entry-content">' + longBody + '<p>' + marked + '</p></div></article></main>')).text.split('\n')[12], text);
});

test('측정 중인 화면은 웹문서를 처음 잴 때와 같은 방식으로 읽는다', async t => {
  const p = editor(t, undefined, '?field=1');
  await p.upload('document-file', '기사.html', markedPage, /수정 확인 필요$/);
  assert.deepEqual(p.el('document-text').value.split('\n').slice(12), [
    '버스는 73대, 상담원은 3101)명이다. 터는 103㎡이고 CO2를 줄인다.', '주민은 45명54명이다. 대출은 1,3002025년 기준권이다.',
    '“자료를 감췄다.”', '인구는 900명이다.', '끝숨은 말말']);
});

test('측정 중인 화면은 PDF 검색 파일의 주의와 이름을 처음 잴 때처럼 다룬다', async t => {
  const made = JSON.parse(searchFile), note = '2쪽 ‘73대’에는 각주 번호가 섞였을 수 있습니다. 원본 PDF와 대조하세요.';
  for (const query of ['?field=1', '?study=1']) {
    const p = editor(t, undefined, query);
    await p.upload('document-file', '검색.json', searchFile, /후보가 있는 쪽을 열 수 있습니다\.$/);
    for (const notes of [[note], note, [3]]) await p.upload('document-file', '검색.json', JSON.stringify({...made, notes}), /이미 불러온 본문/);
    await p.upload('document-file', '검색.json', JSON.stringify({...made, pdfSha256:'b'.repeat(64), pdfName:'고용\u202E동향.pdf', notes:[note]}), /^고용\u202E동향\.pdf · PDF 4쪽을 불러왔습니다\. 같은 원본 PDF를 연결하면 후보가 있는 쪽을 열 수 있습니다\.$/u);
  }
});

test('본문이 기사로 보기에 짧으면 유료 기사이거나 잘린 페이지일 수 있다고 알린다', async t => {
  const p = editor(t), parse = p.w.JournalWebDocument.parse;
  const page = letters => newsPage(h => h + '<div itemprop="articleBody"><p>' + '가 '.repeat(letters) + '</p></div>');
  assert.deepEqual([299, 300].map(letters => parse(page(letters)).web.short), [true, false]);
  const parts = Array.from({length:4}, () => '<article>' + longBody + '</article>').join('');
  assert.equal(parse(newsPage(h => h + '<div itemprop="articleBody">' + longBody + parts + '</div>')).web.short, true);
  await p.upload('document-file', '기사.html', page(250), /본문이 짧습니다\. 유료 기사이거나 일부만 저장된 페이지/);
  await p.upload('document-file', '기사.html', page(400), /본문을 불러왔습니다\. 게시 확인 필요 · 수정 확인 필요$/);
});

test('제목 아래에 적힌 날짜가 메타데이터와 다르면 날짜를 확인하게 한다', t => {
  const {w} = editor(t);
  const dates = (header, meta = '<meta property="article:published_time" content="2026-12-20T18:53:49+09:00">', above = '') => {
    const {published, modified, dateUncertain} = w.JournalWebDocument.parse(meta + newsPage(h => above + '<div>' + h + header +
      '<div itemprop="articleBody">' + longBody + '<p>조사 기준일은 2026-11-30</p></div></div>')).web;
    return [published, modified, dateUncertain];
  };
  const stamp = '2026-12-20T18:53:49+09:00';
  for (const same of ['', '<p>입력 2026.12.20 18:53</p>', '<span>입력</span> <span>2026-12-20 18:53:49</span>', '<time datetime="2026-12-20">어제</time>',
    '<p>2026년 12월 20일(일) 오후 6:53</p>', '<p><a href="/1">2026.12.01</a></p>', '<p>행사는 2026.12.31에 끝난다</p>'])
    assert.deepEqual(dates(same), [stamp, '', false], same);
  assert.deepEqual(dates('', undefined, '<p>2026.12.24</p>'), [stamp, '', false]);
  for (const other of ['<p>입력 2026.12.19 18:53</p>', '<p>등록일: 2026-12-19</p>'])
    assert.deepEqual(dates(other), ['', '', true], other);
  assert.deepEqual(dates('<p>2026.12.19</p>'), [stamp, '', true]);
  assert.deepEqual(dates('<time datetime="2026-12-19T09:00:00+09:00">그제</time>'), [stamp, '', true]);
  assert.deepEqual(dates('<p>입력 2026.12.20 18:53 수정 2026.12.21 00:02</p>'), [stamp, '', true]);
  // Near midnight the same instant is another day in UTC.
  assert.deepEqual(dates('<p>입력 2026.12.21 00:30</p>', '<meta property="article:published_time" content="2026-12-20T15:30:00Z">'), ['2026-12-20T15:30:00Z', '', false]);
});

test('직접 적은 자료 정보도 다른 글에서 발췌하면 확인하게 한다', async t => {
  const enter = p => {
    p.type('source-title', '이용자 모임 성명');
    p.type('source-url', 'https://group.example/statement');
    p.type('source-version', '2026-05-06 발표');
  };
  for (const reopen of [false, true]) {
    let p = editor(t);
    p.type('document-text', statement);
    useParagraph(p, statement);
    enter(p);
    assert.equal(p.el('source-location-review').hidden, true);
    if (reopen) {
      const work = await downloadText(p, 'save-work');
      p = editor(t);
      p.choose('import-file', '작업.json', work);
      await t.waitFor(() => assert.equal(p.el('source-title').value, '이용자 모임 성명'));
    }
    p.type('document-text', clause);
    useParagraph(p, clause);
    assert.equal(p.el('source-location-review').hidden, false);
    assert.equal(saveSource(p), '· 0개');
  }
  // An article that quotes the whole statement is another document.
  const p = editor(t), report = '도서관은 예산이 모자란다고 답했다.';
  p.type('document-text', statement);
  useParagraph(p, statement);
  enter(p);
  assert.equal(saveSource(p), '· 1개');
  p.type('document-text', '자료실 운영을 두고 논란이 이어졌다.\n' + statement + '\n' + report);
  useParagraph(p, report);
  assert.equal(p.el('source-location-review').hidden, false);
  assert.equal(saveSource(p), '· 1개');
});

test('같은 글이면 순서를 바꾸거나 발췌문을 고쳐도 자료 정보를 다시 확인하지 않는다', async t => {
  const second = '제8조(대출) ① 자료는 한 번에 다섯 권까지 빌린다.', hidden = p => p.el('source-location-review').hidden;
  // Details first, then the excerpt, then an earlier paragraph of the same text.
  let p = editor(t);
  p.type('document-text', second);
  p.type('source-title', '이용 안내문');
  useParagraph(p, second);
  p.type('document-text', clause + '\n' + second);
  useParagraph(p, clause);
  assert.equal(hidden(p), true);
  p.type('document-text', statement);
  useParagraph(p, statement);
  assert.equal(hidden(p), false);
  // Everything typed by hand, and the excerpt corrected afterwards.
  p = editor(t);
  p.type('source-excerpt', '자료실은 밤');
  p.type('source-title', '이용자 모임 성명');
  p.type('source-excerpt', statement);
  assert.equal(hidden(p), true);
  // A title the file does not carry is reviewed until it is saved, and not again after that.
  p = editor(t);
  await p.upload('document-file', '법령.json', JSON.stringify(documentFile({text:clause + '\n' + second})), /본문을 불러왔습니다/);
  useParagraph(p, clause).click();
  p.type('source-title', '이용 안내문');
  useParagraph(p, second);
  assert.equal(hidden(p), false);
  p.type('source-locator', '제8조');
  p.el('source-location-checked').click();
  p.el('source-save').click();
  assert.equal(p.el('source-count').textContent, '· 1개');
  for (const paragraph of [clause, second, clause]) {
    useParagraph(p, paragraph);
    assert.equal(hidden(p), true, paragraph);
    assert.equal(p.el('source-title').value, '이용 안내문');
  }
});

test('표기만 다른 같은 게시 시각은 어긋난 날짜로 보지 않는다', t => {
  const {w} = editor(t);
  const dates = (...values) => {
    const {published, dateUncertain} = w.JournalWebDocument.parse(values.map(value => '<meta property="article:published_time" content="' + value + '">').join('') +
      newsPage(h => h + '<div itemprop="articleBody">' + longBody + '</div>')).web;
    return [published, dateUncertain];
  };
  const stamp = '2026-12-23T19:57:56+09:00';
  for (const same of ['2026-12-23T19:57:56+0900', '2026-12-23 19:57:56', '2026-12-23T19:57', '2026-12-23', '2026-12-23T10:57:56Z'])
    for (const values of [[stamp, same], [same, stamp]]) {
      const [published, uncertain] = dates(...values);
      assert.equal(uncertain, false, same);
      assert.equal(new Date(published).getTime(), new Date(stamp).getTime(), same);
    }
  // A morning in Korea is the day before in UTC.
  assert.deepEqual(dates('2026-12-23T22:00:00Z', '2026-12-24'), ['2026-12-23T22:00:00Z', false]);
  for (const other of ['2026-12-23 19:58:56', '2026-12-23T19:57:56Z', '2026-12-22', '2026-12-23T19:57:56-0900'])
    assert.equal(dates(stamp, other)[1], true, other);
});

test('본문 뒤 문단과 다른 기사 목록의 날짜는 게시일과 견주지 않는다', t => {
  const {w} = editor(t);
  const uncertain = (header, tail) => w.JournalWebDocument.parse('<meta property="article:published_time" content="2026-12-20T18:53:49+09:00">' +
    newsPage(h => '<article>' + h + header + '<p>자료실 이용자가 늘었다.</p>' + longBody + tail + '</article>')).web.dateUncertain;
  for (const tail of ['<p>접수 기간</p><p>2026.12.31</p>', '<ul><li><a href="/1">다른 기사 제목입니다</a> <span>2026.12.01</span></li></ul>'])
    assert.equal(uncertain('<p>입력 2026.12.20 18:53</p>', tail), false, tail);
  assert.equal(uncertain('<span>가상일보</span><p>입력 2026.12.19 18:53</p>', ''), true);
});

test('날짜가 붙은 다른 기사 묶음과 댓글은 본문에서 빼고 링크가 든 문장은 남긴다', t => {
  const {w} = editor(t);
  const parse = extra => w.JournalWebDocument.parse(newsPage(h => '<article>' + h + longBody + extra + '</article>'));
  const links = ['지역 도서관 예산 심의 시작', '새 열람실 공사 일정 확정'];
  const cards = '<div><h4>주요 뉴스</h4>' + links.map((text, i) => '<div><a href="/' + i + '">' + text + '</a><span>12월 2' + i + '일</span></div>').join('') + '</div>';
  const plain = parse('').text;
  const list = '<ul>' + links.map((text, i) => '<li><a href="/' + i + '">' + text + '</a><span>12월 2' + i + '일</span></li>').join('') + '</ul>';
  const ranks = '<div>' + links.map((text, i) => '<dl><dt>' + (i + 1) + '</dt><dt><a href="/' + i + '">' + text + '</a></dt></dl>').join('') + '</div>';
  for (const box of [cards, list, ranks]) {
    assert.equal(parse(box).text, plain, box);
    assert.equal(parse(box).web.linkBoxes, 1);
  }
  assert.equal(parse('<div id="comments"><p>독자가 쓴 의견입니다.</p></div>').text, plain);
  const [first, second] = links.map((text, i) => '<a href="/' + i + '">' + text + '</a>');
  for (const kept of ['<div>근거는 ' + first + '과 ' + second + '이다.</div>', '<ul><li>' + first + '을 알렸다.</li><li>' + second + '을 미뤘다.</li></ul>',
    '<div><dl><dt>자료</dt><dd>' + first + '</dd><dd>' + second + '</dd></dl></div>']) {
    const {text, web} = parse(kept);
    assert.equal(web.linkBoxes, 0, kept);
    for (const link of links) assert.ok(text.slice(plain.length).includes(link), kept);
  }
});

test('긴 페이지도 문단이나 링크 묶음마다 문서 전체를 다시 훑지 않는다', t => {
  const {w} = editor(t);
  const {prototype} = w.Node;
  // How often run() uses a member on the document or on the story as a whole.
  const count = (name, kind, whole, run) => {
    const original = Object.getOwnPropertyDescriptor(prototype, name);
    let calls = 0;
    Object.defineProperty(prototype, name, {...original, [kind](...args) {
      if (this.localName === whole) calls++;
      return original[kind].apply(this, args);
    }});
    try { run(); } finally { Object.defineProperty(prototype, name, original); }
    return calls;
  };
  const read = extra => w.JournalWebDocument.parse(newsPage(h => '<article>' + h + longBody + extra + '</article>'));
  assert.ok(count('compareDocumentPosition', 'value', 'h1', () => read(longBody.repeat(40))) < 50);
  const boxes = Array.from({length:200}, (_, i) => '<div><a href="/' + i + '"><h3>다른 기사 ' + i + '</h3></a></div>').join('');
  assert.ok(count('textContent', 'get', 'article', () => assert.equal(read(boxes).web.linkBoxes, 200)) < 50);
});

test('검색 파일 이름의 글자 방향 표시가 뒤따르는 안내를 뒤집지 않는다', async t => {
  const p = editor(t);
  await p.upload('document-file', '문서.json', JSON.stringify(documentFile({name:'보고서\u202Epwh.txt', notes:['표 2개는 \u2066싣지 않았습니다.']}, {title:'이용 \u202E안내'})), /본문을 불러왔습니다/);
  assert.match(p.el('document-file-status').textContent, /^보고서pwh\.txt 본문.*표 2개는 싣지 않았습니다\.$/u);
  useParagraph(p, clause).click();
  assert.equal(p.el('source-title').value, '이용 안내');
  const made = JSON.parse(searchFile);
  await p.upload('document-file', '검색.json', JSON.stringify({...made, pdfName:'고용\u202E동향.pdf', extractor:'도구 \u2067이름\u202E', notes:['2쪽을 원본 PDF와 대조하세요.']}), /^고용동향\.pdf · PDF 4쪽을 불러왔습니다\. 추출 도구는 도구 이름입니다\. .*2쪽을 원본 PDF와 대조하세요\.$/u);
  await p.upload('document-pdf', '고용\u202E동향.pdf', pdfBytes, /^고용동향\.pdf 연결 완료/u);
  await p.upload('document-file', '기사\u202E.html', newsPage(h => '<article>' + h + longBody + '</article>'), /^기사\.html 본문을 불러왔습니다/u);
});
