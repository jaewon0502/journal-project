// Print seeded variations of recorded calls: mutate.cjs <calls.jsonl> <count> [seed] [module]
// Small edits (a year, a digit, a missing line) reach branches the tests do not.
'use strict';
const fs = require('node:fs');
const [file, count, seed = '1', only] = process.argv.slice(2);
let state = Number(seed) >>> 0;
const random = () => { state = state + 0x6d2b79f5 >>> 0; let t = Math.imul(state ^ state >>> 15, 1 | state); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
const pick = list => list[Math.floor(random() * list.length)];
const calls = fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).map(JSON.parse).filter(c => !only || c.module === only);
const groups = Object.values(Object.groupBy(calls, c => `${c.module}.${c.fn}`));
const bits = ['년', '월', '일', '%', '%p', '원', '억 원', '백만원', '조', '명', '건', ' ', '  ', '\t', '\n', '\r\n', '|', ',', '.', '-', '−', '△', '~', '(', ')', '“', '”', '"', '「', '」', '·', ':', '：', '１２', '㎏', '①', '\u00a0', '\ufeff', '😀',
  '예산', '결산', '집행률', '집행액', '지출', '본예산', '확정', '정부안', '요구액', '대비', '증가', '감소', '올해', '지난해', '작년', '전년', '합계', '계', '구분', '단위', '(단위: 백만원)', '않', '예정', '이고 ', '이며 ', '지만 ', '위원장', '의원', '장관', '시장', '2023', '2024', '2023년', '2024년 3월', '2024.3.5.'];
const edits = [
  t => t.replace(/\d/g, d => random() < .15 ? String(Math.floor(random() * 10)) : d),
  t => t.replace(/(?:19|20)\d\d/g, y => random() < .5 ? String(Number(y) + pick([-1, 1, 2, -10])) : y),
  t => { const l = t.split('\n'); l.splice(Math.floor(random() * l.length), 1); return l.join('\n'); },
  t => { const l = t.split('\n'), i = Math.floor(random() * l.length); l.splice(i, 0, pick(l)); return l.join('\n'); },
  t => { const l = t.split('\n'), i = Math.floor(random() * l.length), j = Math.floor(random() * l.length); [l[i], l[j]] = [l[j], l[i]]; return l.join('\n'); },
  t => { const w = t.split(' '); w.splice(Math.floor(random() * w.length), 1); return w.join(' '); },
  t => { const w = t.split(' '), i = Math.floor(random() * w.length); w.splice(i, 0, pick(w)); return w.join(' '); },
  t => { const c = [...t], i = Math.floor(random() * (c.length + 1)); c.splice(i, 0, pick(bits)); return c.join(''); },
  t => { const c = [...t]; c.splice(Math.floor(random() * c.length), 1 + Math.floor(random() * 3)); return c.join(''); },
  t => t.replaceAll(' ', pick(['', '  ', '\t', '\u3000'])),
  t => t.replace(/[,()%.~-]/g, c => random() < .2 ? String.fromCharCode(c.charCodeAt(0) + 0xfee0) : c),
];
const change = (value, donor) => {
  if (typeof value === 'string') {
    if (random() < .12 && typeof donor === 'string') return donor;
    for (let n = 1 + Math.floor(random() * 3); random() < .75 && n > 0; n--) value = pick(edits)(value);
    return value;
  }
  if (Array.isArray(value)) return value.map((v, i) => change(v, donor?.[i]));
  if (value && typeof value === 'object') return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, k.startsWith('$') || k === 'year' && random() < .8 ? v : change(v, donor?.[k])]));
  if (typeof value === 'number' && random() < .1) return Math.max(0, value + pick([-1, 1]));
  return value;
};
for (let i = 0; i < Number(count); i++) {
  const group = pick(groups), call = pick(group);
  process.stdout.write(JSON.stringify({module: call.module, fn: call.fn, args: change(call.args, pick(group).args)}) + '\n');
}
