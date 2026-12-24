// Print the calls of seeded editor sessions: workflows.cjs <calls.jsonl> <rounds> [seed]
// A session writes an article, registers sources, records verdicts and rates the article.
// The original JavaScript plays it, so that later calls get checksums and reports that fit.
'use strict';
const fs = require('node:fs'), path = require('node:path');
const {encode, decode, review, clockAt, setClock} = require('./codec.cjs');
setClock(() => clockAt(0));
const [file, rounds, seed = '1'] = process.argv.slice(2);
const {random, pick, chance, edit} = require('./variations.cjs')(seed);
const [engine, citation, snapshot, rubric, revision] = review.map(name => require(path.join(__dirname, 'reference', name + '.js')));
const apis = {'factcheck-engine': engine, 'field-citation': citation, 'workspace-snapshot': snapshot, 'article-rubric': rubric, 'revision-draft': revision};

// Emit a call, and answer it for the rest of the session. A refused call answers undefined.
function call(module, fn, ...args) {
  while (args.length && args.at(-1) === undefined) args.pop();
  process.stdout.write(JSON.stringify({module, fn, args: args.map(encode)}) + '\n');
  try { return apis[module][fn](...args); } catch { return undefined; }
}
const some = (list, p = .5) => list.filter(() => chance(p));
const copy = value => decode(JSON.parse(JSON.stringify(encode(value))));
const integer = limit => Math.floor(random() * limit);
const unique = list => [...new Set(list)];

const recorded = fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).map(JSON.parse)
  .filter(c => ['prepare', 'report'].includes(c.fn) && typeof c.args[0] === 'string');
const recordedSources = [...new Map(recorded.flatMap(c => Array.isArray(c.args[1]) ? c.args[1] : [])
  .filter(s => s && typeof s.excerpt === 'string').map(s => [s.excerpt + s.locator, s])).values()];
const numbers = ['3억 원', '50명', '12.5%', '1,200건', '2배', '절반', '7월 3일', '1.5%포인트', '20억', '4석'];
const parties = ['가나당', '다라당', '국민의힘', '한빛당', '새한빛당', '여당'];
const people = ['위원장', '김 의원', '시장', '박 장관', '시민단체', '검찰', '의회', '감사원'];
const facts = ['사업비는 #이다', '참여자는 #이었다', '의회가 예산 #을 삭감했다', '예산안이 가결됐다', '투표율은 #로 집계됐다', '지원금은 #으로 늘었다',
  '사업이 끝난 뒤 이용률이 이전보다 # 줄었다', '최종 보고서를 7월 3일 제출했다', '집행액은 # 줄었고 참여자는 #으로 늘었다', '@은 인쇄비로 #을 썼다', '@은 결산 자료를 냈다',
  '그 결정은 무책임하다', '최악의 정책이다', '올해 참여자는 #으로 늘어날 전망이다', '횡령 의혹이 제기됐다', '김 전 시장은 뇌물 혐의로 기소됐다',
  'A 후보 지지율은 45%, B 후보 지지율은 41%였다', '두 후보의 격차는 오차범위 안이다', '기준 시점은 알 수 없다', '무능한 행정으로 예산 #을 낭비했다', '2024년 도로 정비 예산은 #이다',
  '2023년 도로 정비 사업 결산액은 얼마인가'];
const verbs = ['말했다', '밝혔다', '주장했다', '반박했다', '설명했다', '덧붙였다', '물었다', '강조했다'];
const fill = text => text.replace(/#/g, () => pick(numbers)).replace(/@/g, () => pick(parties));
const fact = () => fill(pick(facts));
const particle = name => (name.at(-1).charCodeAt(0) - 0xac00) % 28 ? '은' : '는';
const marks = [['“', '”'], ['"', '"'], ['"', '”'], ['‘', '’'], ["'", "'"], ['「', '」']];
const spoken = () => {
  const who = pick(people), [open, close] = chance(.7) ? marks[0] : pick(marks), said = fact(), verb = pick(verbs);
  return pick([
    `${who}${particle(who)} ${open}${said}${close}고 ${verb}.`, `${who}${particle(who)} ${said}고 ${verb}.`, `${open}${said}.${close} ${who}${particle(who)} 이같이 말했다.`,
    `${fact().replace(/다$/, '고')} ${who}${particle(who)} ${open}${said}${close}라고 ${verb}.`, `${who}에 따르면 ${said}.`, `${open}${said}.${close} ${fact()}.`,
    `${who}${particle(who)} ${open}${said}${close}고 말한 적이 없다고 ${verb}.`, `${open}노란봉투법${close}을 의결했다.`,
    `${who}${particle(who)} ${open}${said}, ${fact()}${close}고 ${verb}.`]);
};
const sentence = () => {
  const text = chance(.35) ? pick(pick(recorded).args[0].split(/(?<=[.!?”"])\s+|\n/)) : chance(.45) ? spoken()
    : chance(.4) ? `${fact().replace(/다$/, pick(['고', '지만', '으며', '는데', '고,']))} ${fact()}.` : fact() + pick(['.', '.', '.', '!', '?', '']);
  return chance(.12) ? edit(text) : text;
};
const joints = [' ', ' ', ' ', '\n', '\n\n', '\r\n', '  '];
function writeArticle() {
  let text = '', last = '';
  for (let n = 1 + integer(6); n > 0; n--) { last = last && chance(.12) ? last : sentence(); text += last + pick(joints); }
  return chance(.7) ? text.trim() : text;
}

const pages = ['https://a.example/record.pdf', 'https://a.example/record.pdf#page=3', 'https://a.example/view?id=7&utm_source=x', 'https://a.example/view?id=7',
  'http://b.example:80/list?b=2&a=1', 'https://b.example/list?a=1&b=2', 'https://c.example/doc.html#/file/9', 'https://c.example/doc.html', 'https://c.example/viewer?file=%2Frecord.pdf',
  'https://d.example/down?token=1&no=4', 'https://d.example/down?no=4', 'https://mock.invalid/one', 'https://한글.example/자료?가=나', 'https://e.example/표.xlsx'];
const hashes = ['a', 'b', '0'].map(c => c.repeat(64));
function writeSource(id, article) {
  const said = pick(article.split(/(?<=[.!?”"])\s+|\n/)).trim() || fact(), quote = /[“"](.+?)[”"]/u.exec(said)?.[1] ?? fact(), who = pick(people);
  const base = chance(.4) ? {...decode(pick(recordedSources))} : {
    title: pick(['시의회 회의록', '도로 정비 사업 결산서', '확정 의결서', '예산안', '접수 대장', '가나당 회계 자료', '여론조사 결과표', '사전 검토용 초안']),
    locator: pick(['2쪽', '3면 1행', 'PDF 3쪽', 'PDF 뷰어 2~4쪽', '속기록 5쪽', '표 2 행', '가나당 행']), version: pick(['확정본', '초안', '2024년 7월 3일', '최종', '제출안']),
    excerpt: pick([said, `${who}: ${quote}`, `${who}${particle(who)} “${quote}”고 밝혔다.`, `${who}: ${quote}\n${pick(people)}: ${fact()}.`, `가나당 | 인쇄비 ${pick(numbers)}\n다라당 | 인쇄비 ${pick(numbers)}`,
      `${fact()}. ${fact()}.`, quote, `최종본 접수일 7월 5일, 사전 검토용 접수 7월 1일`, edit(said) || said]),
  };
  const source = {id, url: pick(pages), locator: 'x', excerpt: 'x', version: 'x', ...base, id};
  if (chance(.7)) source.url = pick(pages);
  if (chance(.25)) source.originUrl = pick(pages); else if (chance(.5)) delete source.originUrl;
  if (chance(.25)) source.pdfPage = String(1 + integer(5)); else if (chance(.6)) { delete source.pdfPage; delete source.pdfSha256; }
  if (source.pdfPage && chance(.4)) source.pdfSha256 = pick(hashes);
  if (chance(.02)) source[pick(Object.keys(source))] = pick(['', null, 7, ' ']);
  return source;
}

// The clauses of a passage, with what they need to be selected alone.
function spans(text) {
  const parts = text.split(/(?<=[고며만나데은는이가,])\s+/), at = integer(parts.length), end = at + 1 + integer(parts.length - at);
  const span = text.slice(text.indexOf(parts[at]), text.indexOf(parts[end - 1], text.indexOf(parts[at])) + parts[end - 1].length);
  const trimmed = chance(.85) ? span.replace(/[,.\s]+$/u, '') : span;
  const words = text.split(' ');
  return chance(.9) ? trimmed : words.slice(integer(words.length), 1 + integer(words.length)).join(' ');
}
const reasons = ['원자료와 대조했다.', '속기록에서 확인했다.', '표의 값이 다르다.', ' ', '확인 필요'];
function verdict(row, sources) {
  const ids = sources.map(s => s.id), cited = chance(.75) && row.sourceIds.length ? some(row.sourceIds, .7) : some(ids);
  const status = chance(.96) ? pick(row.allowedStatuses) : pick(['fact', 'attribution', 'opinion', 'mixed', 'partial', 'held', 'contradicted', 'pending', '']);
  const decision = {status, sourceIds: cited.length || chance(.1) ? cited : ids.slice(0, 1), reason: chance(.97) ? pick(reasons.slice(0, 3)) : pick(reasons), acknowledged: chance(.98)};
  if (status === 'attribution') {
    decision.contentStatus = pick([undefined, 'unverified', 'opinion', 'supported', 'supported', 'contradicted', 'contradicted']);
    decision.contentChecked = chance(.97); decision.contentReason = pick(reasons.slice(0, 3));
    decision.contentSourceIds = chance(.8) ? ids.filter(id => !cited.includes(id)) : some(ids);
  }
  if (status === 'contradicted' && chance(.8)) { decision.correction = chance(.95) ? edit(row.text) : row.text; decision.correctionChecked = chance(.95); }
  if (['partial', 'mixed'].includes(status)) { decision.factSpan = spans(row.text); decision.opinionSpan = chance(.7) ? row.text.replace(decision.factSpan, '').replace(/^[\s,]+|[\s,.]+$/gu, '') : spans(row.text); }
  if (chance(.02)) decision[pick(Object.keys(decision))] = pick([null, 'x', 1, [], ['x'], true]);
  return decision;
}
const sign = ({checksum, ...body}) => ({...body, checksum: engine.digestValue(body)});
const times = ['2026-01-02T03:04:05.006Z', '2026-01-02', '2026-01', '2026', '2026-02-30T00:00:00Z', '2026-13-01', '2026-01-02T24:00:00Z', '2026-01-02T03:04', '2026-01-02T03:04:05+09:00', '', '어제', '+012026-01-02T03:04:05Z'];
function tamper(receipts) {
  const list = copy(receipts), receipt = list.length && pick(list);
  if (!receipt) return [null, {}, 'x', {rowId: 'unit-0'}];
  const i = list.indexOf(receipt), key = pick(Object.keys(receipt));
  switch (integer(9)) {
    case 0: list.push(copy(receipt)); break;
    case 1: list[i] = {...receipt, [key]: typeof receipt[key] === 'string' ? edit(receipt[key]) : pick([null, true, []])}; break;
    case 2: list[i] = sign({...receipt, [key]: typeof receipt[key] === 'string' ? edit(receipt[key]) : pick([null, true, []])}); break;
    case 3: list[i] = sign({...receipt, recordedAt: pick(times)}); break;
    case 4: { const {binding, ...rest} = receipt; list[i] = chance(.5) ? sign(rest) : {...rest}; break; }
    case 5: { const {[key]: _, ...rest} = receipt; list[i] = sign(rest); break; }
    case 6: list[i] = sign({...receipt, extra: 1}); break;
    case 7: list[i] = {...receipt, binding: engine.digestValue(1)}; list[i] = sign(list[i]); break;
    default: list.splice(integer(list.length + 1), 0, pick([null, 3, 'x', [], {}, {rowId: 4}]));
  }
  return list;
}
function draftOf(row) {
  const r = row.receipt, draft = {status: r?.status ?? pick(['', 'pending', 'held']), reason: r?.reason ?? '', sourceIds: r?.sourceIds ?? [], factSpan: r?.factSpan ?? '', opinionSpan: r?.opinionSpan ?? '',
    contentStatus: r?.contentStatus, contentReason: r?.contentReason, contentSourceIds: r?.contentSourceIds, correction: r?.correction};
  if (chance(.6)) { const key = pick(['status', 'reason', 'factSpan', 'opinionSpan', 'correction', 'contentReason', 'contentStatus']);
    draft[key] = key === 'status' ? pick(['fact', 'held', 'attribution', 'contradicted', '']) : key === 'contentStatus' ? pick(['opinion', 'supported', null, 'x']) : pick(['', '새 이유', null, 'x']); }
  if (chance(.15)) draft.afterEdit = pick([true, false]);
  if (chance(.1)) draft.sourceIds = [...draft.sourceIds].reverse();
  return draft;
}

const piece = text => { const size = 1 + integer(text.length), at = chance(.5) ? 0 : integer(text.length); return chance(.5) ? text.trim() : (text.slice(at, at + size).trim() || text.trim()); };
function rating(report, sources, id) {
  const row = pick(report.rows), other = pick(report.rows), source = pick(sources), second = pick(sources);
  const level = chance(.08) ? 'na' : chance(.03) ? pick([4, '1', null, 1.5]) : integer(4);
  const result = {level, rowId: row.id, quote: piece(row.text), sourceId: source.id, sourceQuote: piece(source.excerpt), reason: chance(.97) ? '두 구절을 비교했다.' : ' ',
    impact: chance(.95) ? ' 책임을 다르게 읽는다. ' : '', direction: pick(['', '가나당에 유리', ' 다라당 '])};
  if (['framing', 'standards'].includes(id) || chance(.2)) { result.compareQuote = piece(other.text); if (chance(.8)) result.compareRowId = other.id; }
  if (id === 'standards' && chance(.85) || chance(.1)) { result.compareSourceId = second.id; result.compareSourceQuote = piece(second.excerpt); }
  if (chance(.03)) result[pick(Object.keys(result))] = pick([null, 'x', 1, '', []]);
  return result;
}
const legacyBind = report => JSON.stringify([rubric.version, report.rows.map(r => [r.id, r.binding, r.status, r.receipt?.checksum ?? null, !!r.draftPending])]);
function ratingDraft(report, sources, saved) {
  const entries = {};
  for (const id of some(['wording', 'framing', 'omission', 'standards'], .6)) {
    const raw = rubric.copyFields(chance(.4) && saved?.ratings[id] || rating(report, sources, id)), entry = {...raw};
    if (chance(.4)) entry.previous = saved?.ratings[id] ?? rating(report, sources, id);
    if (id === 'standards' && chance(.4)) { const {compareSourceId, compareSourceQuote, ...one} = rating(report, sources, id); entry.legacyPrevious = chance(.7) ? rubric.copyFields(one) : pick([one, null, {}, {...rubric.copyFields(one), level: ''}]); }
    if (chance(.3)) entry.addedSourceBinding = chance(.7) ? rubric.bind(report) : 'x';
    if (chance(.05)) entry[pick(Object.keys(entry))] = pick([null, 'x', 1, '']);
    entries[id] = entry;
  }
  return {binding: chance(.8) ? rubric.bind(report) : pick([legacyBind(report), 'x', null]), activeId: pick(['wording', 'standards', '', 'x', undefined]), entries};
}

function session() {
  let article = writeArticle();
  const sources = Array.from({length: integer(5)}, (_, i) => writeSource(pick(['s', 'source-', '자료']) + i, article));
  let report = call('factcheck-engine', 'prepare', article, sources, []);
  if (!report?.rows.length) return;
  const receipts = [];
  for (const row of some(report.rows, .85)) for (let tries = 0; tries < 4; tries++) {
    const receipt = call('factcheck-engine', 'decide', row, verdict(row, sources), sources);
    if (receipt) { receipts.push(receipt); break; }
  }
  report = call('factcheck-engine', 'prepare', article, sources, receipts);
  call('factcheck-engine', 'prepare', article, sources, tamper(receipts));
  const later = copy(sources);
  if (chance(.5)) later.push(writeSource('added', article)); else if (later.length) { const s = pick(later); s.excerpt = edit(s.excerpt) || 'x'; }
  call('factcheck-engine', 'prepare', article, later, receipts);
  if (chance(.3)) call('factcheck-engine', 'prepare', edit(article), sources, receipts);

  const drafts = new Map(some(report.rows, .3).map(row => [row.id, draftOf(row)]));
  for (const row of some(report.rows, .3)) call('workspace-snapshot', 'draftChangesRecord', drafts.get(row.id) ?? draftOf(row), row.receipt ?? undefined);
  const active = call('workspace-snapshot', 'activeReport', article, sources, receipts, drafts) ?? report;
  call('article-rubric', 'bind', active);
  for (const candidate of [rubric.bind(active), legacyBind(active)]) call('article-rubric', 'matches', candidate, pick([active, report]));

  let saved = null, draft = null;
  if (sources.length) {
    const ratings = {};
    for (const id of ['wording', 'framing', 'omission', 'standards']) for (let tries = 0; tries < 5 && chance(.8); tries++) {
      const entry = rating(active, sources, id), checked = call('article-rubric', 'save', active, sources, {coreRowIds: [], ratings: {[id]: entry}});
      if (checked) { ratings[id] = entry; break; }
    }
    const input = {coreRowIds: some(active.rows.map(r => r.id), .4), ratings: chance(.03) ? {...ratings, tone: {}} : ratings};
    if (chance(.04)) input.coreRowIds.push(pick(['unit-0', 'x', 3]));
    saved = call('article-rubric', 'save', active, sources, chance(.98) ? input : pick([null, {}, {...input, ratings: []}])) ?? null;
    if (saved && chance(.15)) saved.binding = legacyBind(active);
    if (saved?.ratings.standards && chance(.3)) { delete saved.ratings.standards.compareSourceId; delete saved.ratings.standards.compareSourceQuote; }
    if (saved && chance(.1)) saved[pick(Object.keys(saved))] = pick([null, 'x', [], {}]);
    draft = chance(.6) ? ratingDraft(active, sources, saved?.ratings ? saved : null) : null;
    for (const now of [active, report]) {
      call('article-rubric', 'evaluate', now, sources, saved);
      call('article-rubric', 'restoreDraft', now, sources, draft, saved);
    }
    call('workspace-snapshot', 'review', active, sources, saved, draft);
  }

  const proposals = call('revision-draft', 'proposals', active);
  if (proposals?.length) {
    const chosen = some(copy(proposals), .7).reverse();
    if (chosen.length && chance(.3)) { const item = pick(chosen), key = pick(Object.keys(item)); item[key] = pick([edit(String(item[key])), null, 0, item.start + 1]); }
    if (chosen.length && chance(.15)) chosen.push(pick(chosen));
    call('revision-draft', 'apply', active, chosen);
  }

  const form = pick([{}, sources[0] ?? {}, snapshot.sourceDefaults(chance(.5) || !sources.length ? undefined : {...sources[0], url: 'https://a.example/x.pdf#page=2', originUrl: undefined, pdfPage: undefined})]);
  const work = {format: snapshot.schema, article, articleDraft: chance(.95) ? article : edit(article), demo: chance(.1), sources, receipts: chance(.85) ? receipts : tamper(receipts),
    rowDrafts: [...drafts].map(([rowId, data]) => ({rowId, data})), articleAssessment: saved, articleAssessmentDraft: draft, currentId: null,
    sourceDraft: {id: chance(.4) ? sources[0]?.id ?? null : null, ...(chance(.3) ? {prefillId: sources[0]?.id ?? null} : {}),
      ...(chance(.1) ? {pdfSha256: pick(hashes)} : {}), ...(chance(.1) ? {locationReview: pick(['pending', 'confirmed', 'none'])} : {}),
      fields: Object.fromEntries(snapshot.sourceFields.map(key => [key, form[key] ?? (['originUrl', 'pdfPage'].includes(key) && chance(.3) ? null : '')]))}};
  if (chance(.12)) { const target = pick([work, work.sourceDraft, work.sourceDraft.fields, work.rowDrafts[0]?.data ?? work]), key = pick(Object.keys(target)); target[key] = pick([undefined, null, '', 'x', 1, [], {}]); }
  const file = copy(work);
  call('workspace-snapshot', 'read', file);
  call('workspace-snapshot', 'validateWork', file);
  if (chance(.5)) call('workspace-snapshot', 'independentInput', file);
  let valid = true;
  try { snapshot.validateWork(file); } catch { valid = false; }
  if (valid) call('workspace-snapshot', 'hasSourceDraft', file);
  call('field-citation', 'registered', file);
  for (const source of some(sources, .5)) {
    call('field-citation', 'fromSource', source);
    call('workspace-snapshot', 'sourceIdentity', source);
    call('workspace-snapshot', 'sourceDefaults', source);
    call('factcheck-engine', 'sameSourceDocument', sources, source, pick(sources));
    call('factcheck-engine', 'filingSourceCaution', pick(report.rows).text, source);
  }
  if (chance(.3)) call('workspace-snapshot', 'sourceIdentities', sources);
}
for (let round = 0; round < Number(rounds); round++) session();
