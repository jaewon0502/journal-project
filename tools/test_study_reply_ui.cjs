// What the study page shows when the journal inside it reports a verdict the study does not ask for.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {JSDOM} = require('jsdom');
const folder = path.join(__dirname, '../docs/reader');

function trial(t) {
  const dom = new JSDOM(fs.readFileSync(path.join(folder, 'editor-study.html'), 'utf8'), {url:'https://study.example/editor-study.html', runScripts:'outside-only'});
  t.after(() => dom.window.close());
  const w = dom.window;
  let ticks = 0;
  Object.defineProperty(w.performance, 'now', {value:() => ticks});
  for (const script of w.document.querySelectorAll('script[src]')) w.eval(fs.readFileSync(path.join(folder, script.getAttribute('src')), 'utf8'));
  const el = id => w.document.getElementById(id);
  el('invite-code').value = 'J1-3-E0000000000000001';
  el('qualified').checked = true;
  el('enroll').requestSubmit();
  el('begin-trial').click();
  ticks += 1000;
  const frame = w.document.querySelector('iframe');
  const send = data => w.dispatchEvent(new w.MessageEvent('message', {data, source:frame.contentWindow, origin:w.location.origin}));
  let task;
  frame.contentWindow.postMessage = message => { task = message; };
  send({type:'journal-study-ready'});
  const reply = verdict => send({type:'journal-study-used', nonce:task.nonce, reason:'기록과 표를 봤다.', ...verdict});
  const shown = () => [el('verdict').value, el('source').value, el('reason').value];
  const records = () => JSON.parse(w.localStorage.getItem('journal-editor-study-workspace-v1')).records;
  return {el, reply, shown, records, sources:task.sources.map(source => source.id)};
}

test('전언을 사실로 확인한 판단은 발언 기록이 아니라 내용을 확인한 자료를 대표 근거로 옮긴다', t => {
  const p = trial(t), [speech, content] = p.sources;
  p.reply({status:'fact', sourceIds:[speech], contentSourceIds:[content]});
  assert.deepEqual(p.shown(), ['supported', content, '기록과 표를 봤다.']);
  assert.match(p.el('journal-status').textContent, /^저널에 판단을 기록했습니다\. 아래의 최종 판정과 대표 근거를 확인해 제출하세요\.$/);
  p.reply({status:'fact', sourceIds:[speech], contentSourceIds:p.sources.slice(0, 2)});
  assert.deepEqual(p.shown().slice(0, 2), ['supported', '']); // Two sources: the editor picks one.
  // Without content sources, or with unknown ones, the message reads as before.
  p.reply({status:'fact', sourceIds:[speech]});
  assert.deepEqual(p.shown().slice(0, 2), ['supported', speech]);
  p.reply({status:'fact', sourceIds:[speech], contentSourceIds:['없는 자료']});
  assert.deepEqual(p.shown().slice(0, 2), ['supported', speech]);
  p.el('answer').requestSubmit();
  const saved = p.records()[0].trials[0];
  assert.equal(saved.verdict, 'supported');
  assert.doesNotMatch(JSON.stringify(saved), /contentSource|reportedFact/);
});

test('실험의 네 판정에 없는 판단은 비워 둔 까닭과 할 일을 알리고 고르기 전에는 제출하지 않는다', t => {
  const p = trial(t), [speech, content] = p.sources;
  for (const [status, name] of [['mixed', '사실과 평가 분리'], ['attribution', '발언 귀속 확인'], ['partial', '일부 확인']]) {
    p.reply({status:'held', sourceIds:[speech]});
    assert.equal(p.el('verdict').value, 'insufficient');
    p.reply({status, sourceIds:[speech], ...(status === 'mixed' ? {contentSourceIds:[content]} : {})});
    assert.deepEqual(p.shown(), ['', status === 'mixed' ? content : speech, '기록과 표를 봤다.'], status);
    const text = p.el('journal-status').textContent;
    assert.ok(text.includes('‘' + name + '’ 판단을 기록했습니다'), text);
    assert.match(text, /같은 판정이 없습니다\. 최종 판정을 직접 고르고/);
  }
  p.reply({status:'later-build', sourceIds:[]});
  assert.match(p.el('journal-status').textContent, /^저널에 판단을 기록했습니다\. 아래 목록에는 같은 판정이 없습니다/);
  p.el('answer').requestSubmit();
  assert.equal(p.records()[0].trials.length, 0);
  p.el('verdict').value = 'supported';
  p.el('answer').requestSubmit();
  assert.equal(p.records()[0].trials.length, 1);
});
