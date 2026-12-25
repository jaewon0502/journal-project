// The names, times, versions and encodings of the files that the page writes and opens.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {execFileSync} = require('node:child_process');
const {open, load, work} = require('./factcheck_page.cjs');
const engine = require('../docs/reader/factcheck-engine.js');

const article = '가람시, “강변” 산책로 3.5km 열어 / 5월 개장\n개장식 참여자는 50명이었다.';
// Click a button that downloads a file and give its name.
function nameOf(p, button) {
  let name;
  const {click} = p.w.HTMLAnchorElement.prototype;
  p.w.HTMLAnchorElement.prototype.click = function () { name = this.download; click.call(this); };
  p.click(button);
  p.w.HTMLAnchorElement.prototype.click = click;
  return name;
}
async function choose(p, contents) {
  p.el('file-status').textContent = '';
  Object.defineProperty(p.el('import-file'), 'files', {configurable:true, value:[new p.w.File([contents], 'work.json')]});
  p.el('import-file').dispatchEvent(new p.w.Event('change'));
  for (let i = 0; i < 300 && !p.text('file-status'); i++) await new Promise(resolve => setTimeout(resolve, 10));
  return p.text('file-status');
}

test('파일 이름은 기사 첫 낱말과 저장 시각으로 짓고, 공유본에는 기사 낱말이 없다', async t => {
  const p = open(t), time = String.raw`_\d{4}-\d\d-\d\d_\d{4}_`;
  p.start(article);
  for (const [button, words, end] of [['save-work', '가람시-강변-산책로-3-5km', '작업.json'], ['export-report', '가람시-강변-산책로-3-5km', '결과.txt'],
    ['save-review-input', '가람시-강변-산책로-3-5km', '독립평가용.json'], ['export-share-report', 'journal', '공유본.txt']])
    assert.match(nameOf(p, button), new RegExp('^' + words + time + end.replace('.', String.raw`\.`) + '$', 'u'), button);
  p.start('도서관 이용자가 늘었다.');
  assert.match(nameOf(p, 'save-work'), /^도서관-이용자가-늘었다_/);
  p.start('……\n!!');
  assert.match(nameOf(p, 'save-work'), /^journal_/);
});

test('파일을 열 때 두 작업의 첫 줄과 저장 시각을 묻는 글에 적는다', async t => {
  const p = open(t);
  p.start(article);
  p.judge({status:'held'});
  const saved = await p.work();
  assert.ok(Math.abs(Date.now() - new Date(saved.savedAt)) < 60_000);
  p.start('도서관 이용자가 늘었다.');
  const asked = await load(p, {...saved, savedAt:'2026-12-24T17:05:11.053Z'});
  assert.equal(asked.length, 2);
  assert.match(asked[0], /지금 작업 · ‘도서관 이용자가 늘었다\.’\n여는 파일 · ‘가람시, “강변” 산책로 3\.5km 열어 \/ 5월 개장’ · 저장 2026-12-2\d \d\d:\d\d \(.+\)$/);
  assert.match(asked[1], /여는 파일 · ‘가람시, .+ · 저장 2026-12-2\d/);
  // A file from before this record, and one with another value there.
  for (const savedAt of [undefined, 7, '어제', '2026-12-24']) {
    const [question] = await load(p, {...saved, savedAt});
    assert.match(question, /여는 파일 · .+ · 저장 시각은 파일에 없음$/);
  }
  const [question] = await load(p, {...saved, article:'가\u202e나\n' + article, articleDraft:'가\u202e나\n' + article});
  assert.match(question, /여는 파일 · ‘가나’/);
});

test('화면 버전은 화면 아래와 작업 파일, 결과 파일에 같고, 모르는 판단은 몇 번 문장인지 알린다', async t => {
  const p = open(t), version = p.text('version');
  assert.match(version, /^\d{4}-\d\d-\d\d$/);
  const text = '예산은 3억 원이다.\n참가자는 50명이다.';
  const receipts = engine.prepare(text, []).rows.map(row => engine.decide(row, {status:'held', sourceIds:[], reason:'자료가 없다.', acknowledged:true}, []));
  await load(p, work(text, [], {receipts}));
  assert.doesNotMatch(p.text('file-status'), /모르는 판단/);
  const saved = await p.work();
  assert.equal(saved.pageVersion, version);
  for (const button of ['export-report', 'export-share-report']) assert.ok((await p.file(button)).split('\n').includes('화면 버전 ' + version));
  const future = {...saved, pageVersion:'2099-01-01', receipts:[receipts[0], {...receipts[1], status:'later-verdict'}]};
  await load(p, future);
  assert.match(p.text('file-status'), /모르는 판단이 1개 있어 미검토로 보입니다 · 2번 문장\. 더 새로운 화면\(버전 2099-01-01\)/);
  // Nothing of it is lost when the work is saved again.
  assert.deepEqual((await p.work()).receipts, future.receipts);
  await load(p, {...future, pageVersion:undefined});
  assert.match(p.text('file-status'), /다른 버전의 화면에서 저장한 파일일 수 있습니다/);
});

test('읽을 수 없는 파일은 까닭을 우리말로 알리고 지금 작업을 그대로 둔다', async t => {
  const p = open(t);
  p.start(article);
  p.judge({status:'held'});
  const before = await p.work(), asked = [];
  p.w.confirm = question => { asked.push(question); return true; };
  const saved = JSON.stringify({...before, article:'다른 기사다.', articleDraft:'다른 기사다.'});
  assert.match(await choose(p, '기사 팩트체크 검토 결과'), /작업 파일이 아니거나 내용이 잘린 파일입니다.*결과 파일\(\.txt\)은 다시 열 수 없습니다/);
  assert.match(await choose(p, saved.slice(0, -20)), /내용이 잘린 파일/);
  // '다른 기사다.' in the older Korean encoding.
  const [start, end] = JSON.stringify({article:'@'}).split('@'), old = Uint8Array.from([0xb4, 0xd9, 0xb8, 0xa5, 0x20, 0xb1, 0xe2, 0xbb, 0xe7, 0xb4, 0xd9, 0x2e]);
  assert.equal(new TextDecoder('euc-kr').decode(old), '다른 기사다.');
  assert.match(await choose(p, Buffer.concat([Buffer.from(start), old, Buffer.from(end)])), /UTF-8이 아닙니다.*지금 화면의 작업은 그대로/);
  assert.deepEqual(asked, []);
  const {savedAt, ...after} = await p.work(), {savedAt:_, ...same} = before;
  assert.deepEqual(after, same);
  // The mark at the start of a file that another program saved.
  assert.match(await choose(p, '\ufeff' + saved), /작업 파일을 열었습니다/);
  assert.equal(p.el('article').value, '다른 기사다.');
});

test('기록 시각은 그 컴퓨터의 시각과 시간대로 보이고 저장한 값은 그대로다', () => {
  const run = `const {open, load, work} = require('./tools/factcheck_page.cjs'), engine = require('./docs/reader/factcheck-engine.js');
    (async () => {
      const p = open({after() {}}), text = '예산은 3억 원이다.';
      Date.now = () => Date.parse('2026-12-24T17:05:11.053Z');
      const [row] = engine.prepare(text, []).rows, receipt = engine.decide(row, {status:'held', sourceIds:[], reason:'없다', acknowledged:true}, []);
      await load(p, work(text, [], {receipts:[receipt]}));
      const line = (await p.file('export-report')).split('\\n').find(line => line.startsWith('기록 시각'));
      console.log(JSON.stringify([line, p.record(1).querySelector('small').textContent === line, (await p.work()).receipts[0].recordedAt]));
      process.exit();
    })();`;
  for (const [zone, shown] of [['Asia/Seoul', '2026-12-25 02:05 (한국시간)'], ['UTC', '2026-12-24 17:05 (UTC)'], ['America/New_York', '2026-12-24 12:05 (UTC-05:00)'],
    ['Asia/Kolkata', '2026-12-24 22:35 (UTC+05:30)']]) {
    const answer = JSON.parse(execFileSync(process.execPath, ['-e', run], {cwd:__dirname + '/..', env:{...process.env, TZ:zone}, encoding:'utf8'}));
    assert.deepEqual(answer, ['기록 시각 · ' + shown, true, '2026-12-24T17:05:11.053Z'], zone);
  }
});
