// Notes beside the sources of a sentence: a later edition, a source from after the article, copies
// of one text, and words that the pasted document does not have. They are advice. Nothing is
// stored, and no verdict depends on them. A case that is not clear gets no note.
(function (root) {
  'use strict';
  const node = typeof module === 'object' && module.exports;
  const engine = node ? require('./factcheck-engine.js') : root.JournalFactcheck;

  // ---- Dates ----
  const DAY = String.raw`((?:19|20)\d\d)\s?(?:[-./]|년)\s?(\d{1,2})\s?(?:[-./]|월)\s?(\d{1,2})(?!\d)`;
  const TIME = String.raw`(?:[T ]\d\d:\d\d\S*)?`;
  // The page writes the first form itself. In the second one the date is when an edition appeared,
  // and nothing or a word or two for that stand behind it. With other words, as in 시행, 기준, 개정안
  // 시행 or 공개 행사, it is another day.
  const PRINTED = new RegExp(`^(?:게시 ${DAY}${TIME})?(?: · )?(?:수정 ${DAY}${TIME})?$`, 'u');
  const EDITION = new RegExp(String.raw`^${DAY}\s?[일.]?(?:\s?\([월화수목금토일]\))?\s*(?:$|[·,(\[]?\s*` +
    String.raw`(?:\s?(?:(?:잠정|확정|최종|정정|수정|개정|발표|공표|공고|고시|게시|공개|배포|보도|발행|판|본)(?:치|본|판|안|일|문|자료)?|임시본?|제출본|속보치|초안|원안)){1,2}(?=$|\s*[)\](,·])(?!.*예정))`, 'u');

  // '2026-09-15', or null for a day that no calendar has.
  function dayOf([year, month, day]) {
    if (!year) return null;
    const text = [year, month.padStart(2, '0'), day.padStart(2, '0')].join('-'), date = new Date(text + 'T00:00:00Z');
    return !Number.isNaN(+date) && date.toISOString().startsWith(text) ? text : null;
  }
  // When the document of this version appeared, and when it was last changed.
  function edition(version) {
    const text = version.trim(), printed = text.match(PRINTED);
    if (printed) return {first:dayOf(printed.slice(1, 4)), last:dayOf(printed.slice(4)) || dayOf(printed.slice(1, 4)), posted:dayOf(printed.slice(1, 4))};
    const day = dayOf(text.match(EDITION)?.slice(1) || []);
    return {first:day, last:day};
  }
  const articleDay = date => dayOf(date.trim().match(new RegExp('^' + DAY, 'u'))?.slice(1) || []);
  const today = () => { const now = new Date(); return dayOf([now.getFullYear(), now.getMonth() + 1, now.getDate()].map(String)); };
  // {article, source} as two dates when the source has a later one than the article. A day that is
  // still to come belongs to a plan, not to a document.
  function laterThanArticle(source, articleDate) {
    const article = articleDay(articleDate), {first} = edition(source.version);
    return article && first > article && first <= today() ? {article, source:first} : null;
  }

  // ---- Documents ----
  const sameAddress = (a, b) => engine.sameSourceDocument([], a, b);
  // The front page of a site names no document.
  function isFrontPage(address) {
    const {pathname, search, hash} = new URL(address);
    return pathname === '/' && !search && !hash;
  }
  const UNITS = {조:1e12, 억:1e8, 만:1e4, 천:1000, 백:100};
  // 3천5백만 and 35,000,000 are one amount, and so are 19억 4천만 and 1,940,000,000. A part that is
  // not smaller than the unit before it begins another one, as 7,800만 does in 300만 7,800만.
  function amount(text) {
    const amounts = [];
    let [total, group, large, small] = [0, 0, Infinity, Infinity];
    const end = () => { amounts.push(total + group); [total, group, large, small] = [0, 0, Infinity, Infinity]; };
    for (const [, figure, name] of text.matchAll(/(\d+(?:\.\d+)?)([조억만천백]*)/gu)) {
      const size = letters => [...name].filter(letter => letters.includes(letter)).reduce((product, letter) => product * UNITS[letter], 1);
      const value = figure * size('천백'), unit = size('조억만');
      if (value >= small || unit >= large) end();
      [group, small] = [group + value, size('천백')];
      if (unit > 1) [total, group, large, small] = [total + group * unit, 0, unit, Infinity];
    }
    end();
    return amounts.map(value => String(Number(value.toPrecision(15)))).join(' ');
  }
  // Words and figures with one space between them. Commas, quotation marks, bullets, raised note
  // numbers and the way to write a date or an amount change on the way from a file to the page.
  const tidy = text => text.replace(/[\u00b2\u00b3\u00b9\u2070-\u209c\u200b\u00ad\ufeff]/gu, '').normalize('NFKC').toLowerCase().replace(/\s+/gu, ' ')
    .replace(/[\u2010-\u2015\u2212△▼]/gu, '-').replace(/%\s?포인트/gu, '%p').replace(/(?<=\d),(?=\d{3}(?!\d))/gu, '')
    .replace(/(?<!\d)((?:19|20)\d\d)[./-](0?[1-9]|1[0-2])(?:[./-](\d{1,2}))?(?!\d)/gu, '$1 $2 $3 ')
    .replace(/(?<![\d.])0+(?=\d)/gu, '').replace(/\.0+(?!\d)|(?<=\.\d+)0+(?!\d)/gu, '')
    .replace(/(?<![\d.제])\d+(?:\.\d+)?[조억만천백]+(?:\s?\d+(?:\.\d+)?[조억만천백]+)*(?:\s?\d{2,4}(?![\d.%‰년월일조억만천백]))?/gu, amount)
    .replace(/[^\p{L}\p{N}%‰.-]|\.(?!\d)|(?<!\d)\.|-(?!\d)|(?<=[\p{L}\p{N}%‰.])-/gu, ' ').replace(/ +/gu, ' ').replace(/(지[는도를]?) (?=[않못말])/gu, '$1').trim();
  // The same without spaces, but for one between two figures.
  const plain = text => tidy(text).replace(/(?<!\d) | (?!-?\d)/gu, '');
  function pairsOf(text) {
    const letters = [...text];
    return new Set(letters.slice(1).map((letter, i) => letters[i] + letter));
  }
  function common(a, b) {
    let count = 0;
    for (const pair of a) if (b.has(pair)) count++;
    return count;
  }
  const alike = (a, b) => a === b || 2 * common(pairsOf(a), pairsOf(b)) / (pairsOf(a).size + pairsOf(b).size || 1);
  const figures = text => (text.match(/\d+(?:[.,]\d+)*/gu) || []).sort().join(' ');

  // The times that a text names, by unit: {월:['10'], 일:['5']}.
  function timesOf(text) {
    const times = {};
    for (const [, figure, unit] of tidy(text).matchAll(/(\d+)\s?(년|월|일|분기|주|차|회|호)/gu)) (times[unit] ??= []).push(figure);
    return times;
  }
  function isOtherTime(a, b) {
    const [one, other] = [timesOf(a), timesOf(b)];
    return Object.keys(one).some(unit => other[unit] && !one[unit].some(figure => other[unit].includes(figure)));
  }
  const withoutFigures = text => plain(text).replace(/-?\d+(?:\.\d+)*/gu, '0');
  // The version of a later edition of the same document. Two documents can have one address, as the
  // releases of a monthly list have. So it is a later change of the same post, or it has the same
  // passage and is marked as corrected, or as final beside one that is not. None when the sentence
  // cites that one, too.
  function laterEdition(source, sources, citedIds) {
    const own = edition(source.version), title = plain(source.title || '');
    // A mark in both names is a part of the name, as in 수정구.
    const isMarked = (mark, one, other) => mark.test(one.version) || mark.test(one.title || '') && !mark.test(other.title || '');
    if (!own.last || isFrontPage(source.url)) return null;
    const later = sources.filter(other => {
      const day = edition(other.version), name = plain(other.title || '');
      if (!(day.last > own.last) || figures(name) !== figures(title) || alike(name, title) < 0.5 || plain(other.excerpt) === plain(source.excerpt) || !sameAddress(source, other)) return false;
      if (own.posted && day.posted) return own.posted === day.posted;
      return (isMarked(/정정|수정|개정/u, other, source) || isMarked(/확정|최종/u, other, source) && !isMarked(/확정|최종/u, source, other)) && !isOtherTime(other.excerpt, source.excerpt) &&
        alike(withoutFigures(other.excerpt), withoutFigures(source.excerpt)) >= 0.5;
    }).sort((a, b) => edition(b.version).last.localeCompare(edition(a.version).last));
    return later.length && !later.some(({id}) => citedIds.includes(id)) ? later[0].version : null;
  }

  // ---- Copies ----
  function grouped(items, linked) {
    let groups = [];
    for (const item of items) {
      const near = groups.filter(group => group.some(other => linked(other, item)));
      groups = [...groups.filter(group => !near.includes(group)), [...near.flat(), item]];
    }
    return groups.map(group => items.filter(item => group.includes(item))).filter(group => group.length > 1);
  }
  // Long enough to be no common phrase, with the same figures: two reports of one series differ there.
  function isSameText(a, b) {
    const [short, long] = [plain(a), plain(b)].sort((x, y) => x.length - y.length);
    return short.length >= 30 && (long.includes(short) || figures(short) === figures(long) && alike(short, long) >= 0.9);
  }
  // Two names that differ only in their figures and dates, as those of the decisions of October and
  // November do. Such documents repeat a set wording. Two papers have other names.
  function isSeries(a, b) {
    const [one, other] = [a, b].map(name => tidy(name.replace(/\([월화수목금토일]\)/gu, ' ')));
    const rest = name => name.replace(/\d+(?:\.\d+)*[년월일]?|\s/gu, '');
    return figures(one) !== figures(other) && rest(one) === rest(other);
  }
  // Groups of the cited sources that repeat one original: {sources, by:'origin' | 'text', original}.
  // Two excerpts of one document are no copies. `original` tells that the original is one of them.
  function copies(cited, sources) {
    const known = sources.map(({originUrl, ...source}) => originUrl && !isFrontPage(originUrl) ? {...source, originUrl} : source);
    const documents = cited.filter((source, i) => !cited.slice(0, i).some(other => sameAddress(other, source)));
    const linked = (a, b) => engine.sameSourceDocument(known, a, b);
    const sameText = (a, b) => linked(a, b) || !isSeries(a.title || '', b.title || '') && isSameText(a.excerpt, b.excerpt);
    const byText = grouped(documents, sameText).filter(group => grouped(group, linked)[0]?.length !== group.length);
    return [...grouped(documents, linked).map(group => ({sources:group, by:'origin',
      original:group.some(source => group.some(({originUrl}) => originUrl && sameAddress(source, {...source, url:originUrl})))})),
      ...byText.map(group => ({sources:group, by:'text', original:false}))];
  }

  // ---- Words that the document does not have ----
  // The speaker that an editor puts before words from a transcript: 한도윤 의원: …, ○의장 서가람 ….
  const SPEAKER = /^(?:[○◯●◎]\s*\S+\s\S+|[^:：“"\d]{1,30}[:：])\s+/u;
  // Marks of an omission, and what an editor adds in square brackets.
  const CUT = /\[[^\]\n]*\]|\((?:중략|전략|후략|하략|생략)\)|…|⋯|\.{3}/u;
  const sentences = text => text.split(/[\r\n\f\v\u0085\u2028\u2029]+|(?<=\p{L}[.!?]["'”’)]*)\s+/u).map(line => line.trim()).filter(Boolean);
  // Whether the words stand in the text. 51% does not stand in 151%, 3.51% or -51%.
  function stands(words, text) {
    for (let at = text.indexOf(words); at >= 0; at = text.indexOf(words, at + 1))
      if (!(/^\d/u.test(words) && /[\d.-]/u.test(text[at - 1] || '')) && !(/\d$/u.test(words) && /[\d.]/u.test(text[at + words.length] || ''))) return true;
    return false;
  }

  // Figures and words of a sentence: {text, isFigure, unit}. A word behind a figure is its unit.
  function wordsOf(sentence) {
    const list = (tidy(sentence).match(/-?\d+(?:\.\d+)*|[^\d\s.-]+/gu) || []).map(text => ({text, isFigure:/\d/u.test(text), unit:''}));
    list.forEach((word, i) => { if (list[i - 1]?.isFigure && !word.isFigure) [list[i - 1].unit, word.isUnit] = [word.text[0], true]; });
    return list;
  }
  // A syllable without its final consonant and its contraction: 합 and 했 give 하, 됐 gives 되.
  const open = {1:0, 6:20, 9:8, 10:11, 14:13};
  function bare(letter = '') {
    const code = letter.charCodeAt(0) - 0xac00, vowel = Math.floor(code % 588 / 28);
    return code >= 0 && code < 11172 ? Math.floor(code / 588) * 21 + (open[vowel] ?? vowel) : letter;
  }
  const isHangul = word => /^\p{Script=Hangul}/u.test(word), isDenied = word => /지[는도를]?[않못말]/u.test(word);
  // One word with another particle or ending (차지했고 and 차지했다), or one figure.
  function isSameWord(a, b) {
    if (a.text === b.text) return true;
    // ’25년 is 2025년.
    if (a.isFigure || b.isFigure) return a.unit === '년' && b.unit === '년' && [a, b].some(({text}) => text.length === 2) && a.text.slice(-2) === b.text.slice(-2);
    if (a.isUnit && b.isUnit) return a.text[0] === b.text[0];
    return isHangul(a.text) && a.text[0] === b.text[0] && a.text.length > 1 && bare(a.text[1]) === bare(b.text[1]);
  }
  // The same for two words that stand in the same place: 합니다 and 한다, 답은 and 답이, ㎡ and 제곱미터.
  const isNear = (a, b) => a.startsWith(b) || b.startsWith(a) || isHangul(a) !== isHangul(b) || isHangul(a) && bare(a[0]) === bare(b[0]);
  const STEPS = [[1, 2], [2, 1], [1, 3], [3, 1]];
  // The words of a line beside those of a passage, in order: [{from, to, start, end}], where
  // line[from..to) stands at passage[start..end). Two words of one can be one word of the other.
  function aligned(line, passage) {
    const wide = passage.length + 1, score = new Float32Array((line.length + 1) * wide), step = new Uint8Array(score.length);
    const joinedWords = (list, from, count) => list.slice(from, from + count).map(({text}) => text).join('');
    for (let i = 1; i <= line.length; i++) for (let j = 0; j < wide; j++) {
      const at = i * wide + j;
      score[at] = score[at - wide] - 0.3;
      step[at] = 1;
      const take = (value, way) => { if (value > score[at]) [score[at], step[at]] = [value, way]; };
      if (!j) continue;
      take(score[at - 1] - (i === line.length ? 0 : 0.05), 2);
      const [a, b] = [line[i - 1], passage[j - 1]];
      if (isSameWord(a, b)) take(score[at - wide - 1] + (a.text === b.text ? 3 : 2), 3);
      STEPS.forEach(([down, right], n) => {
        if (down > i || right > j || line[i - down].text[0] !== passage[j - right].text[0]) return;
        if (joinedWords(line, i - down, down) === joinedWords(passage, j - right, right)) take(score[at - down * wide - right] + 3 * Math.max(down, right), 4 + n);
      });
    }
    const pairs = [];
    let i = line.length, j = passage.length;
    const total = score[i * wide + j];
    while (i > 0) {
      const way = step[i * wide + j];
      if (way === 1) { i--; continue; }
      if (way === 2) { j--; continue; }
      const [down, right] = way === 3 ? [1, 1] : STEPS[way - 4];
      [i, j] = [i - down, j - right];
      pairs.unshift({from:i, to:i + down, start:j, end:j + right});
    }
    return {total, pairs};
  }
  const sameUnit = (a, b) => !a.unit || !b.unit || a.unit === b.unit;
  // One wrong key: one other digit, or the same digits in another order.
  const isSlip = (a, b) => a.length === b.length && ([...a].filter((digit, i) => digit !== b[i]).length === 1 || [...a].sort().join() === [...b].sort().join());
  // What was changed in a line beside a passage: null when the passage has all of it, else the words
  // of the passage that were changed. An empty list tells that the line is not clear.
  // `isTurned` tells of a word whether the line gives its figure the opposite direction.
  function changesIn(line, passage, pairs, taken, isKnown, isTurned) {
    const places = pairs.map(pair => [line.slice(pair.from, pair.to), passage.slice(pair.start, pair.end)]);
    const near = (list, i) => list.slice(i, i + 3).some(({text}) => /^[않못없안]/u.test(text));
    const denied = pairs.filter((pair, i) => {
      const [own, other] = places[i].map(list => list.map(({text}) => text).join(''));
      return isDenied(own) !== isDenied(other) && !own.startsWith(other) && !other.startsWith(own) &&
        !(isDenied(own) ? near(passage, pair.start) : near(line, pair.from));
    });
    let isCopy = true;
    const figures = [], strange = [], words = [];
    for (let i = 0; i <= pairs.length; i++) {
      const [last, next] = [pairs[i - 1], pairs[i]], own = line.slice(last?.to ?? 0, next?.from ?? line.length);
      let from = last?.end ?? next.start, to = next?.start ?? last.end;
      // At an end of the line, only the rest of that sentence can be what stood there.
      if (!last) while (from > 0 && next.start - from < own.length && passage[from - 1].sentence === passage[next.start].sentence) from--;
      if (!next) while (to < passage.length && to - last.end < own.length && passage[to].sentence === passage[last.end - 1].sentence) to++;
      const other = passage.slice(from, to);
      if (own.length !== other.length || own.some((word, k) => word.isFigure !== other[k].isFigure)) isCopy = false;
      else own.forEach((word, k) => {
        if (isSameWord(word, other[k]) || !word.isFigure && isNear(word.text, other[k].text) && isDenied(word.text) === isDenied(other[k].text)) return;
        // Another word at the beginning is often the subject that an editor puts in. At the end it has
        // to be the same form of a word, such as 늘었다 and 줄었다, or turn a figure, as 상승 and 하락 do.
        if (word.isFigure ? !sameUnit(word, other[k]) : !last || !next && word.text.at(-1) !== other[k].text.at(-1) && !isTurned(other[k])) isCopy = false;
        else (word.isFigure ? figures : words).push([word, other[k]]);
      });
      // A figure that the whole document does not have, in the place of another one.
      for (const word of own.filter(word => word.isFigure && !isKnown(word))) {
        const one = other.find(({isFigure, text, unit}) => isFigure && unit === word.unit && text.replace('-', '') !== word.text.replace('-', ''));
        if (one) strange.push([word, one]);
      }
    }
    const matched = places.flatMap(([own]) => own).filter(({isFigure}) => !isFigure), letters = list => list.reduce((sum, {text}) => sum + text.length, 0);
    const isAll = isCopy && !figures.length && !words.length;
    if (isAll && !denied.length) return null;
    const all = line.filter(({isFigure}) => !isFigure);
    if (!matched.some(({text}) => text.length > 1) || letters(matched) < 0.5 * letters(all)) return [];
    const changed = isCopy && words.length < 2 ? [...figures, ...words] : [];
    if (isAll || !changed.length && denied.length && matched.length === all.length) changed.push(...denied.map(pair => [line[pair.from], passage[pair.start]]));
    // An excerpt that was typed by hand can be from another document.
    if (!taken) return changed.length === 1 && isCopy && (changed[0][0].isFigure ? isSlip(changed[0][0].text, changed[0][1].text) : matched.length > 2) ? [changed[0][1]] : [];
    return [...changed, ...strange].map(([, word]) => word);
  }

  let read = {text:null};
  function documentOf(text) {
    if (read.text !== text) read = {text, whole:plain(text)};
    return read;
  }
  // The parts of an excerpt that were changed after they were taken from the document:
  // [{line, closest}]. `taken` tells that a button of the page put the excerpt in. A line counts
  // when it is a copy but for a figure or one word, or when it has a figure that the document does
  // not have in the place of another one. Any other wording is the editor's own way to shorten.
  function changedLines(excerpt, text, taken) {
    const document = documentOf(text), changed = [];
    if (!document.whole) return changed;
    const has = part => !plain(part) || stands(plain(part), document.whole);
    const parts = excerpt.split(/[\r\n]+/u).flatMap(line => has(line) ? [] : line.split(CUT)).flatMap(part => has(part) ? [] : sentences(part));
    const isKnown = ({text:figure, unit}) => new RegExp(String.raw`(?<![\d.])` + figure.replace('.', String.raw`\.`) + String.raw`(?![\d.])` +
      (unit ? '(?:' + unit.replace(/[^\p{L}%‰]/gu, '') + String.raw`|[^\p{L}%‰]|$)` : ''), 'u').test(document.whole);
    // Only so many lines and pairs of words, so that a long text does not hold up the page.
    let left = 4e6;
    for (const line of parts.map(part => part.replace(SPEAKER, '')).filter(part => !has(part)).slice(0, 20)) {
      const words = wordsOf(line), own = pairsOf(plain(line));
      document.list ??= sentences(text).map(sentence => ({sentence, pairs:pairsOf(plain(sentence))}));
      const best = document.list.map(({pairs}, i) => [common(own, pairs), i]).sort((a, b) => b[0] - a[0]).slice(0, 3).filter(([score]) => score);
      // The words of a sentence with so many others on each side.
      const around = reach => best.map(([, i]) => {
        const start = Math.max(0, i - reach);
        return document.list.slice(start, i + reach + 1).flatMap((entry, n) => (entry.words ??= wordsOf(entry.sentence)).map(word => ({...word, sentence:start + n})));
      });
      const beside = around(2);
      left -= words.length * beside.reduce((sum, passage) => sum + passage.length, 0);
      if (!best.length || left < 0) continue;
      const compared = list => list.map(passage => ({passage, ...aligned(words, passage)}));
      const wide = compared(beside), alone = document.list.length > 1 ? compared(around(0)) : wide;
      const isTurned = ({sentence}) => engine.numberCheck(line, [document.list[sentence].sentence]).unsupported.some(({reason}) => reason === 'direction');
      const nearest = list => list.reduce((a, b) => b.total > a.total ? b : a);
      // The closest sentence alone comes first: 하락 in the next line would explain a 상승 that became 하락.
      const passages = [nearest(alone), ...wide];
      const results = passages.map(({passage, pairs}) => pairs.length ? changesIn(words, passage, pairs, taken, isKnown, isTurned) : []);
      if (results.includes(null)) continue;
      const first = results[0].length ? 0 : passages.indexOf(nearest(wide)), {passage, pairs} = passages[first];
      if (!results[first].length) continue;
      const places = [...pairs.map(({start}) => passage[start].sentence), ...results[first].map(({sentence}) => sentence)];
      changed.push({line, closest:document.list.slice(Math.min(...places), Math.max(...places) + 1).map(({sentence}) => sentence).join(' ')});
    }
    return changed;
  }

  const api = Object.freeze({laterEdition, laterThanArticle, copies, changedLines, sameAddress});
  if (node) module.exports = api;
  else root.JournalSourceNotes = api;
})(typeof window === 'undefined' ? globalThis : window);
