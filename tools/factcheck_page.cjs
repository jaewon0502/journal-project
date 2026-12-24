// The fact check page in jsdom, for the tests of its form, its files and its results.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const path = require('node:path');
const {JSDOM, VirtualConsole} = require('jsdom');
const workspace = require('../docs/reader/workspace-snapshot.js');
const folder = path.join(__dirname, '../docs/reader');

function open(t, suffix = '', configureWindow) {
  const errors = [], blobs = [], log = new VirtualConsole();
  log.on('jsdomError', error => errors.push(error.message));
  const w = new JSDOM(readFileSync(path.join(folder, 'factcheck.html'), 'utf8'), {
    url:'https://journal.example/factcheck.html' + suffix, runScripts:'outside-only', virtualConsole:log
  }).window, doc = w.document;
  configureWindow?.(w);
  w.TextEncoder = TextEncoder;
  w.confirm = () => true;
  w.URL.createObjectURL = blob => { blobs.push(blob); return 'blob:journal'; };
  w.URL.revokeObjectURL = () => {};
  doc.addEventListener('click', event => {
    if (event.target.closest('a[download]')) event.preventDefault();
  });
  for (const script of doc.querySelectorAll('script[src]')) w.eval(readFileSync(path.join(folder, script.getAttribute('src')), 'utf8'));
  t.after(() => { w.close(); assert.deepEqual(errors, []); });
  const el = id => doc.getElementById(id);
  const click = id => el(id).click();
  const set = (id, value) => {
    el(id).value = value;
    el(id).dispatchEvent(new w.Event('input', {bubbles:true}));
  };
  // The text of the file that a button downloads.
  const file = button => {
    const count = blobs.length;
    click(button);
    assert.equal(blobs.length, count + 1, button);
    return new Promise((resolve, reject) => {
      const reader = new w.FileReader();
      reader.onload = () => resolve(reader.result);
      reader.onerror = reject;
      reader.readAsText(blobs.at(-1));
    });
  };
  const text = id => el(id).textContent;
  const p = {
    w, doc, el, click, set, file, text,
    start(article) { set('article', article); el('article-form').requestSubmit(); },
    work:async () => JSON.parse(await file('save-work')),
    list:() => [...el('row-list').querySelectorAll('button')],
    listed:() => p.list().map(button => button.querySelector('strong').textContent),
    show(filter) { el('row-filter').value = filter; el('row-filter').dispatchEvent(new w.Event('change')); },
    // Open sentence n through its record in the results.
    row(n) { [...el('report-rows').children[n - 1].querySelectorAll('button')].at(-1).click(); },
    record:n => el('report-rows').children[n - 1],
    choices:() => [...el('verdict').options].filter(option => option.value && !option.disabled).map(option => option.value),
    boxes:list => [...el(list).querySelectorAll('input[type=checkbox]')],
    chosen:list => p.boxes(list).filter(box => box.checked).map(box => box.value),
    tick(list, id) { p.boxes(list).find(box => box.value === id).click(); },
    addSource(source, button = 'source-save') {
      for (const [key, value] of Object.entries(source)) if (key !== 'id') el('source-' + key).value = value;
      el('source-form').requestSubmit(el(button));
    },
    // Sources stand in the order in which they were added.
    editSource(n, change) {
      [...el('source-list').children[n - 1].querySelectorAll('button')].find(button => button.textContent === '자료 수정').click();
      for (const [key, value] of Object.entries(change)) set('source-' + key, value);
      el('source-form').requestSubmit(el('source-save'));
    },
    // Record the present sentence with these fields.
    judge({status, sources = [], content, contentSources = [], reason = '자료와 대조했다.', ...fields}) {
      set('verdict', status);
      if (content) set('content-status', content);
      for (const id of sources) p.tick('row-sources', id);
      for (const id of contentSources) p.tick('content-sources', id);
      for (const [id, value] of Object.entries(fields)) if (value !== true) set(id, value);
      set('reason', reason);
      for (const [id, value] of Object.entries(fields)) if (value === true) click(id);
      click('acknowledged');
      el('decision-form').requestSubmit();
    }
  };
  return p;
}
// Open a work file. Returns the questions that the page asked.
async function load(p, data, accept = true) {
  const {w, el} = p, asked = [];
  w.confirm = text => { asked.push(text); return accept; };
  Object.defineProperty(el('import-file'), 'files', {configurable:true, value:[new w.File([JSON.stringify(data)], 'work.json')]});
  el('file-status').textContent = '';
  el('import-file').dispatchEvent(new w.Event('change'));
  for (let i = 0; i < 300 && !el('file-status').textContent; i++) await new Promise(resolve => setTimeout(resolve, 10));
  assert.match(el('file-status').textContent, /열었습니다/);
  return asked;
}
function work(article, sources, extra = {}) {
  return {format:workspace.schema, article, articleDraft:article, demo:false, sources, receipts:[], rowDrafts:[],
    sourceDraft:{id:null, fields:Object.fromEntries(workspace.sourceFields.map(key => [key, '']))}, ...extra};
}
// A page in the frame of the timed study. `replies` gets what it tells the study page.
function study(t, article, sources) {
  const replies = [], host = {postMessage:message => replies.push(message)};
  const p = open(t, '?study=1', w => Object.defineProperty(w, 'parent', {value:host}));
  const event = new p.w.Event('message');
  Object.assign(event, {data:{type:'journal-study-task', nonce:'task-1', article, sources}, source:host, origin:p.w.location.origin});
  p.w.dispatchEvent(event);
  assert.equal(replies.at(-1).type, 'journal-study-loaded');
  return {...p, replies};
}
module.exports = {open, load, work, study};
