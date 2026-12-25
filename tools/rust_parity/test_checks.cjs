// The checks must fail on planted faults: node --test tools/rust_parity/test_checks.cjs
'use strict';
const test = require('node:test'), assert = require('node:assert/strict');
const fs = require('node:fs'), os = require('node:os'), path = require('node:path'), {spawnSync} = require('node:child_process');

const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'parity-'));
test.after(() => fs.rmSync(folder, {recursive: true}));
const lines = (name, list) => { const file = path.join(folder, name); fs.writeFileSync(file, list.map(item => JSON.stringify(item) + '\n').join('')); return file; };
const run = (script, args, env = {}) => spawnSync(process.execPath, [path.join(__dirname, script), ...args], {encoding: 'utf8', maxBuffer: 2 ** 28, env: {...process.env, ...env}});
const row = {module: 'factcheck-engine', fn: 'prepare', args: ['가.']}, find = {module: 'finder', fn: 'find', args: ['가', '나']};
// Run a line of shell with the functions of common.sh.
const shell = (script, env = {}, cwd = path.join(__dirname, '../..')) => spawnSync('bash', ['-c', `set -euo pipefail; . tools/rust_parity/common.sh; ${script}; echo went on`],
  {encoding: 'utf8', cwd, env: {...process.env, PARITY_DIR: folder, ...env}});
// Compare one pair of answers, or a list of pairs, with these intended differences.
function compare(pairs, intended = [], env = {}) {
  const paths = path.join(folder, 'paths.tsv');
  fs.rmSync(paths, {force: true});
  const done = run('compare.cjs', [lines('calls.jsonl', pairs.map(([call]) => call)), lines('answers.jsonl', pairs.map(([, answer]) => answer))],
    {INTENDED: lines('intended.json', [intended]), PATHS: paths, UNTYPED_OK: '', ...env});
  const places = fs.existsSync(paths) ? fs.readFileSync(paths, 'utf8').trim().split('\n').slice(1).map(line => line.split('\t')) : [];
  return {...done, passes: done.status === 0, places};
}

test('an answer without a type, a made-up answer to a crash and a missing function fail', () => {
  const answered = {...row, result: 1}, crashed = {...row, throws: 'x is null', crash: true};
  assert.ok(compare([[answered, {result: 1}]]).passes);
  assert.ok(!compare([[answered, {untyped: 'a reason'}]]).passes);
  assert.ok(compare([[answered, {untyped: 'a reason'}]], [], {UNTYPED_OK: '1'}).passes);
  assert.ok(!compare([[answered, {unported: true}]]).passes);
  assert.ok(!compare([[crashed, {result: 'made up'}]]).passes);
  assert.ok(compare([[crashed, {unported: true}], [crashed, {untyped: 'a reason'}]]).passes);
});

test('only a phrase that the page never asks is left out', () => {
  const phrase = text => [{module: 'finder', fn: 'withSourcePhrase', args: ['본문', '질문 ', text, {}], result: 1}, {result: 2}];
  assert.ok(compare([phrase(''), phrase('\u3000'), phrase(' 질문')]).passes);
  assert.ok(!compare([phrase('질문 하나')]).passes);
});

test('every place of every call is listed, and each needs an item', () => {
  const pair = [{...row, result: {rows: [{id: 'a', allowed: ['fact'], note: '가'}], key: 1}}, {result: {rows: [{id: 'a', allowed: ['fact', 'none'], note: '나'}], key: 1}}];
  const strict = compare(Array(5).fill(pair));
  assert.ok(!strict.passes);
  assert.deepEqual(strict.places.map(([item, , line, place]) => [item, line, place]),
    [1, 2, 3, 4, 5].flatMap(line => [['NONE', String(line), 'result.rows.0.allowed.1'], ['NONE', String(line), 'result.rows.0.note']]));
  const allowed = {item: 3, module: 'factcheck-engine', path: 'result.rows.*.allowed.*', reason: '새 판정'};
  const half = compare([pair], [allowed]);
  assert.ok(!half.passes);
  assert.deepEqual(half.places.map(([item]) => item), ['3', 'NONE']);
  assert.ok(compare([pair], [allowed, {item: 4, module: 'factcheck-engine', path: 'result.**.note', reason: '안내'}]).passes);
  assert.ok(!compare([pair], [allowed, {item: 4, module: 'factcheck-engine', fn: 'decide', path: 'result.**.note', reason: '안내'}]).passes);
  assert.ok(!compare([pair], [allowed, {item: 4, module: 'finder', path: 'result.**.note', reason: '안내'}]).passes);
});

test('an entry with a text counts only where the answer of Rust holds it', () => {
  const answer = (...reasons) => ({result: {rows: [{matches: reasons.map(reason => ({reason}))}]}});
  const entry = {item: 5, module: 'factcheck-engine', path: 'result.rows.*.matches.*', says: '(자료에는 ', reason: '이름'};
  const pair = (js, rust) => [[{...row, ...answer(...js)}, answer(...rust)]];
  assert.ok(compare(pair([], ['함께 나온 표현 · 서울(자료에는 서울특별시)']), [entry]).passes);
  assert.ok(!compare(pair([], ['함께 나온 표현 · 예산']), [entry]).passes);
  assert.ok(!compare(pair(['함께 나온 표현 · 서울(자료에는 서울특별시)'], []), [entry]).passes);
  assert.ok(!compare(pair([], []), [{...entry, says: ' '}]).passes);
});

test('an entry with a text of the call counts only for calls that hold it', () => {
  const entry = {item: 5, module: 'factcheck-engine', path: 'result.rows.*', asks: '\ufeff', reason: '보이지 않는 글자'};
  const pair = text => [[{...row, args: [text], result: {rows: []}}, {result: {rows: ['정부안']}}]];
  assert.ok(compare(pair('정\ufeff부안'), [entry]).passes);
  assert.ok(!compare(pair('정부안'), [entry]).passes);
  assert.match(compare(pair('정부안'), [{...entry, asks: ''}]).stderr, /wrong asks/);
});

test('an entry with a condition counts only where the other place differs in the same call', () => {
  const answer = (text, status) => ({result: {rows: [{text, status}]}});
  const cut = [{...row, ...answer('가. 나.', 'fact')}, answer('가.', 'pending')], lost = [{...row, ...answer('가.', 'fact')}, answer('가.', 'pending')];
  const entry = (place, more) => ({item: 2, module: 'factcheck-engine', path: `result.rows.*.${place}`, reason: '문장 나누기', ...more});
  const entries = [entry('text'), entry('status', {needs: 'result.rows.*.text'})];
  assert.ok(compare([cut], entries).passes);
  assert.ok(!compare([lost], entries).passes);
  assert.ok(!compare([cut, lost], entries).passes);
  for (const needs of ['', 'result', 'result.*', '**']) assert.match(compare([cut], [entry('status', {needs})]).stderr, /wrong needs/);
});

test('the list of places shows all that differs in a long value', () => {
  const long = (...ends) => ends.map(end => '가'.repeat(400) + end).join('') + '나'.repeat(400);
  const {passes, places: [[, , , , js, rust]], stdout} = compare([[{...row, result: long('A', 'C')}, {result: long('B', 'D')}]]);
  assert.ok(!passes);
  assert.equal(js.replace('A', 'B').replace('C', 'D'), rust);
  assert.match(js, /^\+340 "가+A가+C나+" \+340$/);
  assert.match(stdout, /first at result: .*A.*C.* \/ .*B.*D/);
});

test('a new refusal needs an item, and a checksum stored in a file never has one', () => {
  const refused = [{...row, result: 1}, {throws: '거절'}], stored = [{...row, result: 'a', stored: 'a'}, {result: 'b'}];
  assert.ok(!compare([refused]).passes);
  assert.ok(compare([refused], [{item: 1, module: 'factcheck-engine', path: 'throws', reason: '거절'}]).passes);
  assert.ok(!compare([stored], [{item: 1, module: 'factcheck-engine', path: 'result', reason: '값'}]).passes);
});

test('the order of keys counts for the review modules only', () => {
  const swapped = call => compare([[{...call, result: {a: 1, b: 2}}, {result: {b: 2, a: 1}}]]);
  assert.deepEqual(swapped(row).places.map(([, , , place]) => place), ['result.$order']);
  assert.ok(!swapped(row).passes);
  assert.ok(swapped(find).passes);
});

test('an entry without a reason or with a path that accepts everything is refused', () => {
  const good = {item: 1, module: 'finder', path: 'result.*.text', reason: '이유'};
  assert.ok(compare([], [good]).passes);
  for (const wrong of [{reason: ' '}, {reason: undefined}, {item: undefined}, {module: 'evidence-finder'}, {path: 'result.**'}, {path: 'result.*.**'}, {path: '**.text'}, {path: 'stored'}, {paths: 'x'}])
    assert.match(compare([], [{...good, ...wrong}]).stderr, /entry 1 has a wrong/, JSON.stringify(wrong));
});

test('a side that stops early is noticed', () => {
  const calls = lines('two.jsonl', [row, row]), one = lines('one.jsonl', [{result: 1}]);
  assert.notEqual(run('answers.cjs', [calls, one]).status, 0);
  assert.notEqual(run('compare.cjs', [calls, one]).status, 0);
  assert.match(shell('keep set printf "one\\ntwo\\n"').stdout, /went on/);
  assert.equal(fs.readFileSync(path.join(folder, 'set-input.jsonl'), 'utf8'), 'one\ntwo\n');
  // Neither the short set nor the older one stays for check-page.sh.
  assert.doesNotMatch(shell('keep set bash -c "echo one; exit 3"').stdout, /went on/);
  assert.ok(!fs.existsSync(path.join(folder, 'set-input.jsonl')));
  assert.match(shell('keep empty true').stderr, /the set empty has no calls/);
  assert.doesNotMatch(shell('keep empty true').stdout, /went on/);
});

test('a recording that was stopped or cut is made again', () => {
  // A small repository with one test, which makes ten calls.
  const root = path.join(folder, 'repository'), out = path.join(folder, 'recorded'), calls = path.join(out, 'recorded-input.jsonl');
  const put = (name, text) => { fs.mkdirSync(path.dirname(path.join(root, name)), {recursive: true}); fs.writeFileSync(path.join(root, name), text); };
  for (const name of ['common.sh', 'record.cjs', 'codec.cjs', 'reference']) fs.cpSync(path.join(__dirname, name), path.join(root, 'tools/rust_parity', name), {recursive: true});
  put('docs/reader/evidence-finder.js', '');
  put('node_modules/jsdom/package.json', '{}');
  put('tools/test_one.cjs', `require('node:test')('ten calls', () => { for (let i = 0; i < 10; i++) require('../docs/reader/evidence-finder.js').passageQuery('질문 ' + i); });`);
  const git = (...args) => assert.equal(spawnSync('git', ['-c', 'user.name=test', '-c', 'user.email=test@example.invalid', '-c', 'commit.gpgsign=false', ...args], {cwd: root}).status, 0);
  git('init', '-q'); git('add', 'tools', 'docs'); git('commit', '-qm', 'one'); git('commit', '-qm', 'two', '--allow-empty');
  // A sort that stops after three lines, as on a full disk.
  put('stopped/sort', '#!/bin/sh\nhead -3\nexit 130\n');
  fs.chmodSync(path.join(root, 'stopped/sort'), 0o755);
  const record = env => {
    const {status, stdout} = shell('record', {PARITY_DIR: out, PARITY_BASE: 'HEAD', NODE_TEST_CONTEXT: undefined, ...env}, root);
    return {status, again: /recording the tests/.test(stdout), lines: fs.existsSync(calls) ? fs.readFileSync(calls, 'utf8').trim().split('\n').length : 0};
  };
  const stopped = {PATH: `${path.join(root, 'stopped')}:${process.env.PATH}`};
  assert.deepEqual(record(stopped), {status: 130, again: true, lines: 0});
  assert.deepEqual(record(), {status: 0, again: true, lines: 10});
  assert.deepEqual(record(), {status: 0, again: false, lines: 10});
  assert.deepEqual(record({...stopped, PARITY_BASE: 'HEAD~1'}), {status: 130, again: true, lines: 0});
  assert.deepEqual(record(), {status: 0, again: true, lines: 10});
  fs.writeFileSync(calls, fs.readFileSync(calls, 'utf8').split('\n').slice(0, 4).join('\n') + '\n');
  assert.deepEqual(record(), {status: 0, again: true, lines: 10});
});

test('the page check needs calls and a module that exists', () => {
  const calls = lines('find.jsonl', [find]);
  assert.equal(run('bridge.cjs', [calls, 'finder']).status, 0);
  assert.match(run('bridge.cjs', [calls, 'evidence-finder']).stderr, /there is no module evidence-finder/);
  assert.match(run('bridge.cjs', [lines('none.jsonl', [])]).stderr, /has no calls/);
});

const halves = done => done.stdout.split('\n').filter(line => /\\ud[89a-f]/i.test(line)).map(line => JSON.parse(line));
test('half of a surrogate pair gives the same addresses and orders on the page', () => {
  const calls = halves(run('edge-calls.cjs', []));
  assert.ok(['sourceTarget', 'sourceIdentity', 'prepare', 'decide'].every(fn => calls.some(call => call.fn === fn)));
  const done = run('bridge.cjs', [lines('halves.jsonl', calls)]);
  assert.equal(done.status, 0, done.stdout);
});

// The functions that read a rating.
const readers = ['evaluate', 'read', 'restoreDraft', 'review', 'save'];
// The number of cut calls for each function in the table of bridge.cjs.
const cuts = ({stdout}) => Object.fromEntries([...stdout.matchAll(/│ [\w-]+\.(\w+) .*│ (\d+) +│\n/g)].map(([, fn, count]) => [fn, Number(count)]).filter(([, count]) => count));

test('a quote that is cut inside an emoji may be refused, and nothing else may differ', () => {
  const calls = halves(run('edge-calls.cjs', [])).filter(call => readers.includes(call.fn)), file = lines('cut.jsonl', calls);
  assert.deepEqual(Object.keys(cuts(run('bridge.cjs', [file]))).sort(), readers);
  // Faults in the page module: another refusal, and a second rating that is lost.
  const plant = (name, change) => { const plan = path.join(folder, name); fs.writeFileSync(plan, `const file = ${JSON.stringify(path.join(__dirname, '../../docs/reader/article-rubric.js'))}, api = require(file);
    require.cache[file].exports = {...api, ${change}};`); return run('bridge.cjs', [file], {NODE_OPTIONS: `--require ${JSON.stringify(plan)}`}); };
  assert.equal(plant('none.cjs', '').status, 0);
  const refusal = plant('refusal.cjs', `save: (...args) => { try { return api.save(...args); } catch { throw new Error('엉뚱한 거절'); } }`);
  assert.equal(refusal.status, 1);
  assert.match(refusal.stdout, /first at throws/);
  const lost = plant('lost.cjs', `evaluate: (...args) => { const answer = api.evaluate(...args); delete answer.saved.ratings.omission; return answer; }`);
  assert.equal(lost.status, 1);
  assert.match(lost.stdout, /first at result\.saved\.ratings\.omission/);
});

test('a seed gives the same sessions, and those with emoji pass on the page', () => {
  const said = '😀 사업비는 10억 원이다. 참여자는 😀 50명이었다 😀.';
  const article = {module: 'factcheck-engine', fn: 'prepare', args: [said, [{id: 'a', title: '결산서', url: 'https://a.example/a.pdf', locator: '1쪽', version: '확정본', excerpt: said}]]};
  const [made, again] = [1, 2].map(() => run('workflows.cjs', [lines('emoji.jsonl', [article]), '150', '4']));
  assert.ok(made.stdout === again.stdout && made.stdout.includes('recordedAt'));
  const calls = halves(made), done = run('bridge.cjs', [lines('sessions.jsonl', calls)]);
  assert.equal(done.status, 0, done.stdout);
  assert.ok(readers.every(fn => cuts(done)[fn]), done.stdout);
});

test('variations ask only what the page asks', () => {
  const ask = phrase => ({module: 'finder', fn: 'withSourcePhrase', args: ['본문', '질문', phrase, {passages: [], state: 'ordinary'}]});
  const made = run('mutate.cjs', [lines('phrases.jsonl', [ask(''), ask('질문'), ask('구절 하나')]), '2000', '1']).stdout.trim().split('\n').map(line => JSON.parse(line).args);
  assert.equal(made.length, 2000);
  assert.equal(made.filter(([, query, phrase]) => ['', query.trim()].includes(phrase.trim())).length, 0);
});

test('variations keep the codes that only the program writes', () => {
  const passage = {fiscalCell: {stage: 'spent', unit: '조 원'}, speaker: {match: 'same-turn'}, annualRate: {requestedUnit: '%p', change: {unit: '%', value: '0.1'}}};
  const call = {module: 'finder', fn: 'withSourcePhrase', args: ['본문', '질문', '구절', {passages: [passage], state: 'ordinary'}]};
  const made = run('mutate.cjs', [lines('lookup.jsonl', [call, call]), '3000', '9501']).stdout.trim().split('\n').map(line => JSON.parse(line).args[3]);
  const kept = made.map(({passages: [{fiscalCell, speaker, annualRate}], state}) => [fiscalCell.stage, speaker.match, annualRate.requestedUnit, annualRate.change.unit, state].join());
  assert.deepEqual([...new Set(kept)], ['spent,same-turn,%p,%,ordinary']);
  assert.ok(new Set(made.map(({passages: [{fiscalCell}]}) => fiscalCell.unit)).size > 100);
});
