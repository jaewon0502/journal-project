// Print a call for every checksum, receipt and work file saved in the repository.
//   digestValue  each JSON document, and each receipt with the checksum it carries
//   prepare, read, …  each work file, whose receipts must still be accepted
//   sha256Text  the text of each JSON, JavaScript, Markdown and HTML file
'use strict';
const fs = require('node:fs'), path = require('node:path');
const root = path.join(__dirname, '../..'), skipped = new Set(['node_modules', 'target', '.git']);
const {validateWork} = require('./reference/workspace-snapshot.js');
const seen = new Set(), files = {json: 0, text: 0, receipts: 0, work: 0};
const call = (module, fn, args, more) => {
  const line = JSON.stringify({module, fn, args, ...more});
  if (!seen.has(line)) { seen.add(line); process.stdout.write(line + '\n'); }
};
function visit(value) {
  if (!value || typeof value !== 'object') return;
  if (typeof value.checksum === 'string' && typeof value.protocol === 'string') {
    const {checksum, ...body} = value;
    call('factcheck-engine', 'digestValue', [body], {stored: checksum});
    files.receipts++;
  }
  if (value.format === 'journal-local-factcheck-v1') {
    files.work++;
    for (const fn of ['read', 'validateWork', 'independentInput']) call('workspace-snapshot', fn, [value]);
    call('field-citation', 'registered', [value]);
    try { validateWork(value); call('workspace-snapshot', 'hasSourceDraft', [value]); } catch { /* The page never asks. */ }
  }
  if (typeof value.article === 'string' && Array.isArray(value.sources))
    call('factcheck-engine', 'prepare', [value.article, value.sources, Array.isArray(value.receipts) ? value.receipts : []]);
  Object.values(value).forEach(visit);
}
function walk(directory) {
  for (const entry of fs.readdirSync(directory, {withFileTypes: true}).sort((a, b) => a.name < b.name ? -1 : 1)) {
    const file = path.join(directory, entry.name);
    if (entry.isDirectory()) { if (!skipped.has(entry.name)) walk(file); continue; }
    if (!entry.isFile() || !/\.(?:jsonl?|c?js|md|html)$/u.test(entry.name) || fs.statSync(file).size > 2_000_000) continue;
    const text = fs.readFileSync(file, 'utf8');
    files.text++;
    call('factcheck-engine', 'sha256Text', [text]);
    if (!/\.jsonl?$/u.test(entry.name)) continue;
    for (const part of entry.name.endsWith('l') ? text.split('\n').filter(Boolean) : [text]) {
      let value;
      try { value = JSON.parse(part); } catch { continue; }
      files.json++;
      call('factcheck-engine', 'digestValue', [value]);
      visit(value);
    }
  }
}
walk(root);
console.error(`${files.text} text files, ${files.json} JSON documents, ${files.receipts} receipts, ${files.work} work files`);
