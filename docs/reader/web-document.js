// Extract text and publisher-supplied metadata from a locally saved HTML page.
// Never attach imported nodes to the live document or resolve URLs against a local file.
(function (root) {
  'use strict';
  const MARK = '[itemprop~="articleBody"]';
  // Letters without spaces. On saved pages of 45 Korean publishers the shortest complete article had
  // 357; a page cut by a paywall, a one-line bulletin and a photo caption had 95 to 188.
  const SHORT_BODY = 300;
  // The timed studies keep the reading that they were measured with.
  const MEASURED = /[?&](?:field|study)=1(?:&|$)/u.test(root.location?.search ?? '');
  const UNSEEN = /(?:^|;)\s*(?:display\s*:\s*none|visibility\s*:\s*hidden)\s*(?:!|;|$)/iu;
  const SHIFTED = /(?:^|;)\s*vertical-align\s*:\s*(super|sub)\s*(?:!|;|$)/iu;
  const STRUCK = 'del, s, strike, [style*="line-through" i]';
  const BLOCK = 'p, div, section, header, footer, aside, h1, h2, h3, h4, h5, h6, blockquote, li, ul, ol, br, figure, figcaption, pre, dl, dt, dd';
  // Dates and times as printed: 2026년 3월 5일, 26.03.05, 20260305, 03/05, 3. 5. 14:20, (목), 오후 2시 20분, 3시간 전, March 5, 2026.
  const MONTH = String.raw`(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]{0,6}[.]?`;
  const TIME = new RegExp(String.raw`\d{2,4}\s?[-–./년]\s?\d{1,2}\s?[-–./월]\s?\d{1,2}(?![\d:])(?:\s?일)?|\d{8}(?!\d)|T?\d{1,2}:\d\d(?::\d\d(?:[.]\d{1,6})?)?Z?` +
    String.raw`|\d{1,2}/\d{1,2}|\d{1,2}\s?[-.]\s?\d{1,2}(?=[.\s]*(?:오전|오후|\d{1,2}:))` +
    String.raw`|(?:\d{1,4}\s?(?:초|분|시간|일|주일?|개월|달|년)|한\s?시간|하루|이틀|사흘)\s?전|(?:방금|조금)(?:\s?전)?|그저께|그제|어제|오늘|지난주` +
    String.raw`|\d{2,4}\s?년|\d{1,2}\s?(?:월|일|시(?!간)|분|초)|오전|오후|새벽|정오|자정|[월화수목금토일]요일|(?<=\()[월화수목금토일](?=\))|[AP][.]?M|KST|GMT|UTC` +
    String.raw`|${MONTH}\s\d{1,2}(?:,?\s\d{4})?|\d{1,2}\s${MONTH},?\s\d{4}|입력|등록|승인|송고|게시|발행|수정`, 'giu');
  // How a box opens that corrects the story. Elsewhere the same letters are part of 재정정책, 행정정보 or 수정구.
  const NAMED = String.raw`바로\s?잡습니다|정정합니다|정정(?:\s?및\s?반론)?\s?보도문|정정\s?(?:안내|기사|알림)(?:문|드립니다)?(?!\p{L})|(?:바로\s?잡음|고침|정정(?:\s?보도)?)(?![ \t]*[\p{L}\d])`;
  const CORRECTION = new RegExp(String.raw`^[\s\p{P}\p{S}]*(?:${NAMED}|수정합니다|알려\s?드립니다)`, 'u');
  const CHANGED = /^[\s\p{P}\p{S}]*수정\s*[:：\]〉>】)]/u;
  // How a line of any other box opens or ends that tells of a correction. In the middle the words mostly belong to other news: “바로잡겠다”고 말했다.
  const TOLD = new RegExp(String.raw`^[\s\p{P}\p{S}]*(?:${NAMED}|반론\s?보도(?:문|(?![ \t]*[\p{L}\d])))|(?:바로\s?잡(?:습니다|았습니다|음)|(?<!\p{L}|새로\s)고침` +
    String.raw`|반론\s?보도문?|(?<=^|[^\p{L}]|기사|오보|보도|오류)정정(?:합니다|했습니다|됐습니다|[함됨]|\s?(?:보도|안내|알림)문?)?)[\s\p{P}\p{S}]*$`, 'u');
  // How readers are told to ask for one: 정정·반론보도 요청은, 정정보도를 청구할, 알려 주시면, or the words with a phone number or an e-mail address.
  const ASKED = /(?:(?:정정|반론|추후)(?: ?보도)?[문을를]?(?: ?[·ㆍ,/] ?| ?및 ?| )?){1,4}(?:요청|신청|청구|문의|접수|[:：]? ?(?:0\d{1,2}[-)]\d{3,4}-\d{4}(?!\p{L}| ?→)|[\w.-]{1,40}@))/gu;
  const READERS = /[주하]시면|[주하]세요|십시오/u;
  const AMBIGUOUS = '웹문서에서 단일 기사 본문을 구별하지 못했습니다. 원문에서 확인할 대목을 붙여넣으세요.';

  const normalize = value => value.normalize('NFKC').replace(/\s+/gu, ' ').trim().toLowerCase();
  const weight = el => el.textContent.replace(/\s+/gu, '').length;
  const precedes = (first, second) => !!(first.compareDocumentPosition(second) & 4) && !first.contains(second);

  function sameTitle(heading, title) {
    const [a, b] = [normalize(heading.textContent), normalize(title)];
    return a === b || (Math.min(a.length, b.length) >= 8 && (a.includes(b) || b.includes(a)));
  }

  function unique(values) {
    const distinct = [...new Set(values.filter(Boolean))];
    return distinct.length === 1 ? distinct[0] : '';
  }

  function explicitDate(value) {
    const date = /^(\d{4})-(\d{2})-(\d{2})(?:T(?:[01]\d|2[0-3]):[0-5]\d(?::[0-5]\d(?:\.\d{1,9})?)?(?:Z|[+-](?:[01]\d|2[0-3]):[0-5]\d)?)?$/iu.exec(value);
    if (!date) return false;
    const day = new Date(date[1] + '-' + date[2] + '-' + date[3] + 'T00:00:00Z');
    return Number.isFinite(day.getTime()) && day.toISOString().slice(0, 10) === value.slice(0, 10);
  }

  function webUrl(value) {
    try {
      const url = new URL(value);
      return /^https?:$/u.test(url.protocol) && !url.username && !url.password ? url.href : '';
    } catch { return ''; }
  }

  function articleSchema(fragment, url) {
    if (!url) return [];
    const page = url.split('#')[0];
    const matched = [];
    for (const script of fragment.querySelectorAll('script[type="application/ld+json" i]')) {
      let data;
      try { data = JSON.parse(script.textContent); } catch { continue; }
      for (const rootNode of [].concat(data)) {
        for (const item of [rootNode, ...([].concat(rootNode?.['@graph'] || []))]) {
          if (!item || ![].concat(item['@type']).some(type =>
            ['Article', 'NewsArticle', 'ReportageNewsArticle', 'AnalysisNewsArticle', 'BlogPosting', 'ScholarlyArticle'].includes(type))) continue;
          const identity = item.mainEntityOfPage;
          const pageId = typeof identity === 'string' ? identity : identity?.['@id'];
          const explicit = [pageId, item.url].filter(Boolean);
          if (!explicit.length && item['@id']) explicit.push(item['@id']);
          if (explicit.length && explicit.every(value => typeof value === 'string' && webUrl(value).split('#')[0] === page)) matched.push(item);
        }
      }
    }
    return matched;
  }

  function consistentDate(tags) {
    if (!tags.length) return {value:'', uncertain:false};
    // Publishers also write '2026-12-23 19:57:56' and '+0900'.
    const dates = tags.map(value => value.replace(/^(\d{4}-\d{2}-\d{2})Z$/iu, '$1')
      .replace(/^(\d{4}-\d{2}-\d{2}) (?=\d)/u, '$1T').replace(/(T.*[+-]\d{2})(\d{2})$/iu, '$1:$2'));
    if (!dates.every(explicitDate)) return {value:'', uncertain:true};
    // Compare instants only between values with an explicit zone, never in browser-local time.
    // A value without a zone agrees when it is the same reading with less detail, or the same day.
    const zoned = dates.filter(value => /T.*(?:Z|[+-]\d{2}:\d{2})$/iu.test(value));
    const best = zoned[0] || dates.reduce((a, b) => b.length > a.length ? b : a);
    if (dates.every(value => zoned.includes(value) ? new Date(value).getTime() === new Date(best).getTime()
      : best.startsWith(value) || calendarDays(best).includes(value))) return {value:best, uncertain:false};
    const day = unique(dates.map(value => value.slice(0,10)));
    return {value:day, uncertain:true};
  }

  // The day a value names, as written. An instant with a zone also names a day in UTC and in Korea.
  function calendarDays(value) {
    const days = [value.slice(0, 10)];
    if (/T.*(?:Z|[+-]\d{2}:\d{2})$/iu.test(value)) {
      for (const hours of [0, 9]) days.push(new Date(new Date(value).getTime() + hours * 3600000).toISOString().slice(0, 10));
    }
    return days;
  }

  // Days printed between the headline and the body, such as '입력 2026-12-24 14:08'. Text above the
  // headline is left out because it often shows today's date, and so are links to other stories.
  function printedDays(fragment, body, title) {
    const days = {published:[], modified:[], unlabelled:[]};
    const headings = [...fragment.querySelectorAll('h1, h2, h3')].filter(h => title && sameTitle(h, title));
    const headline = headings.filter(h => precedes(h, body)).at(-1) || headings.find(h => body.contains(h)) ||
      [...fragment.querySelectorAll('h1')].filter(h => precedes(h, body)).at(-1);
    if (!headline) return days;
    const inside = body.contains(headline);
    const day = match => match.slice(-3).map(part => part.padStart(2, '0')).join('-');
    const walker = document.createTreeWalker(fragment, 5);
    const texts = [];
    let under = false;
    for (let at = walker.nextNode(); at; at = walker.nextNode()) {
      // Comparing positions is slow on a long page, so stop comparing once past the headline.
      under ||= precedes(headline, at);
      if (!under) continue;
      if (!inside && (at === body || body.contains(at))) break;
      if (at.nodeType === 1) {
        const stamp = at.matches('time[datetime]') && !at.closest('a') ? at.getAttribute('datetime').trim() : '';
        if (explicitDate(stamp)) days.unlabelled.push(calendarDays(stamp));
        continue;
      }
      const text = at.data.replace(/\s+/gu, ' ').trim();
      if (!text || at.parentElement?.closest('a')) continue;
      if (inside && (text.length >= 60 || /다\.$/u.test(text))) break;
      texts.push(text);
      const alone = /^(\d{4})\s?[.\-/년]\s?(\d{1,2})\s?[.\-/월]\s?(\d{1,2})[.일]?(?:\s?\(?[월화수목금토일]\)?)?(?:\s(?:오전 |오후 |AM |PM )?\d{1,2}:\d{2}(?::\d{2})?)?\.?$/iu.exec(text);
      if (alone) days.unlabelled.push([day(alone)]);
    }
    const labelled = /(입력|등록|승인|송고|게시|작성|발행|수정|업데이트)(?:일시|일자|일)?\s?:?\s?(\d{4})\s?[.\-/년]\s?(\d{1,2})\s?[.\-/월]\s?(\d{1,2})/gu;
    for (const match of texts.join(' ').matchAll(labelled))
      days[/수정|업데이트/u.test(match[1]) ? 'modified' : 'published'].push(day(match));
    return days;
  }

  // schema.org articleBody names the body itself, so a single long one outranks the page structure:
  // Korean publishers often nest it in several article elements. Leave the decision to the structure
  // when the nearest headline belongs to another story. Refuse when more text stands beside the mark than in it.
  function markedBody(fragment, title) {
    const marks = [...fragment.querySelectorAll(MARK)].filter(el => !el.parentElement?.closest(MARK) && weight(el));
    if (marks.length !== 1 || weight(marks[0]) < 200) return null;
    const mark = marks[0];
    const titled = scope => [...scope.querySelectorAll('h1')].some(h => title && sameTitle(h, title));
    let around = mark;
    while (around !== fragment && !around.querySelector('h1')) around = around.parentNode;
    if (!titled(around) && titled(fragment)) return null;
    const beside = [...around.querySelectorAll('p')].filter(p => !mark.contains(p) && !p.contains(mark) &&
      !p.closest('a') && !p.querySelector('a')).reduce((sum, p) => sum + weight(p), 0);
    if (beside > weight(mark)) throw Error(AMBIGUOUS);
    return mark;
  }

  // Links to other stories inside a body would be searched as if this story said them. Remove a box
  // labelled as related stories, a link wrapped around a paragraph or heading, a list made only of
  // links and a block made mostly of links. Return how many were removed so that the page can say so.
  function dropLinkBoxes(body, title) {
    const outsideLinks = el => {
      const copy = el.cloneNode(true);
      for (const link of copy.querySelectorAll('a')) link.remove();
      return copy.textContent.trim();
    };
    const boxes = [];
    for (const label of body.querySelectorAll('h2, h3, h4, h5, h6, p, div, span, strong, b, dt')) {
      const text = label.textContent.trim();
      if (!/^\[?(?:관련|추천) ?기사\]?:?$/u.test(text)) continue;
      let box = label;
      while (box.parentElement && box.parentElement !== body && body.contains(box.parentElement) &&
        outsideLinks(box.parentElement) === text) box = box.parentElement;
      if (box.querySelector('a')) boxes.push(box);
    }
    for (const link of body.querySelectorAll('a'))
      if (link.querySelector('p, h2, h3, h4, h5, h6') && !sameTitle(link, title)) boxes.push(link);
    for (const list of body.querySelectorAll('ul, ol')) if (weight(list) && !outsideLinks(list)) boxes.push(list);
    // Other headlines beside dates and ranks. Links in a definition are about this document.
    for (const block of body.querySelectorAll('section, div, ul, ol')) {
      const links = [...block.querySelectorAll('a')].filter(link => weight(link) >= 8);
      // Words right beside a link are a sentence of this story.
      const prose = links.some(link => [...link.parentNode.childNodes].some(node => node.nodeType === 3 && /\p{L}/u.test(node.data)));
      if (links.length > 1 && !prose && !block.querySelector('dd a') &&
        links.reduce((sum, link) => sum + weight(link), 0) * 2 > weight(block)) boxes.push(block);
    }
    let removed = 0, left = weight(body);
    for (const box of boxes) {
      // A box holding half of the body is more likely broken markup around the story itself.
      if (!body.contains(box) || weight(box) * 2 > left) continue;
      left -= weight(box);
      box.remove();
      removed++;
    }
    return removed;
  }

  function articleBody(fragment, title) {
    const scope = fragment.querySelectorAll('main, [role="main"]');
    const root = scope.length === 1 ? scope[0] : fragment;
    const articles = [...root.querySelectorAll('article')].filter(el => !el.parentElement?.closest('article'));
    function hasBody(el) {
      return !!el.querySelector('p, blockquote, li, br');
    }
    for (const article of articles) {
      const whole = weight(article);
      for (const nested of article.querySelectorAll('article')) nested.remove();
      // The body was in a nested article and only menus or notices are left.
      if (weight(article) * 2 < whole) throw Error(AMBIGUOUS);
    }
    const candidates = articles.filter(hasBody);
    let area = root;
    if (candidates.length === 1) {
      area = candidates[0];
      const otherHeadline = [...root.querySelectorAll('h1')].some(h =>
        !area.contains(h) && title && normalize(h.textContent) === normalize(title));
      if (otherHeadline && [...root.querySelectorAll('p')].some(p => !area.contains(p) && !p.closest('header')))
        throw Error(AMBIGUOUS);
    } else if (candidates.length > 1) {
      const identified = candidates.filter(a => [...a.querySelectorAll('h1')].some(h =>
        title && normalize(h.textContent) === normalize(title)));
      if (identified.length !== 1) throw Error(AMBIGUOUS);
      area = identified[0];
    } else if (articles.length || area === fragment) {
      // Some publishers use schema.org articleBody instead of an article/main
      // element. Require a single such body and its page-identifying headline.
      const bodies = [...root.querySelectorAll(MARK)].filter(hasBody);
      const owner = bodies.length === 1 && bodies[0].parentElement;
      const headings = owner ? owner.querySelectorAll('h1') : [];
      if (articles.length || !title || headings.length !== 1 || normalize(headings[0].textContent) !== normalize(title))
        throw Error(AMBIGUOUS);
      area = bodies[0];
    }
    for (const selector of [MARK, '.entry-content, .entry__content']) {
      if (area.matches?.(selector)) return area;
      const inner = [...area.querySelectorAll(selector)].filter(hasBody);
      if (inner.length === 1) return inner[0];
    }
    return area;
  }

  function isCorrection(box) {
    const texts = document.createTreeWalker(box, 4);
    let text = '';
    // A heading 정정 runs into the next paragraph without a break.
    while (texts.nextNode()) text += texts.currentNode.data + '\n';
    // 수정: with nothing but dates and times in the whole box is the time of the last change.
    const changed = CHANGED.exec(text);
    return changed ? /[^\s\p{P}|+]/u.test(text.slice(changed[0].length).replace(TIME, '')) : CORRECTION.test(text.replace(ASKED, ''));
  }

  // Where the page tells of a correction: for every such text the elements around it, from the inside out.
  // A link leads to another story, and the headline of this one may use the same words wherever it is repeated.
  function correctedPlaces(fragment, waiting, title) {
    const found = [], spaced = value => value.replace(/["“”'‘’]/gu, '"').replace(/\s+/gu, ' ').trim();
    const own = [title, ...[...fragment.querySelectorAll('h1')].map(h => h.textContent)].map(spaced);
    for (const [place, box] of [[null, fragment], ...waiting]) {
      const texts = document.createTreeWalker(box, 4);
      while (texts.nextNode()) {
        const text = texts.currentNode;
        if (!/바로\s?잡|정정|고침|반론\s?보도/u.test(text.data) || text.parentElement?.closest('a, h1, title')) continue;
        let said = spaced(text.data);
        if (own.some(name => name === said || said.length >= 8 && name.includes(said))) continue;
        for (const name of own) if (name.length >= 8) said = said.replaceAll(name, '');
        if (!said.replace(ASKED, '').split(/[.!?] |[:：]/u).some(line => !READERS.test(line) && TOLD.test(line))) continue;
        const around = [];
        for (let el = text.parentNode; el !== fragment; el = el === box ? place.parentNode : el.parentNode) around.push(el);
        if (!around.some(el => UNSEEN.test(el.getAttribute('style')))) found.push([text, around]);
      }
    }
    return found;
  }

  // Put back the speaker of a quotation and the boxes that correct the story. Count the other boxes in the
  // body and whatever else of the page tells of a correction.
  function returnBoxes(body, waiting, places) {
    const corrections = [], left = new Set();
    for (const [place, box] of waiting) {
      if (!weight(box)) continue;
      const inside = body.contains(place), corrects = [box, ...box.querySelectorAll('aside, footer')].some(isCorrection);
      if (inside && (corrects || box.matches('footer') && place.parentElement.closest('blockquote'))) {
        place.replaceWith(box);
        if (corrects) corrections.push(box);
      } else if (corrects || inside && box.matches('aside')) left.add(box);
    }
    for (const [text, around] of places) {
      if (body.contains(text)) continue;
      // The box that was taken out, or the largest one that does not hold the body.
      left.add(around.find(el => !el.parentNode) || around.filter(el => !el.contains(body)).at(-1) || text);
    }
    return {asides:left.size, corrections};
  }

  // Leave out what the page does not show, and keep struck words apart from the figures beside them.
  function separateMarks(body) {
    let unseen = 0, struck = 0;
    for (const el of body.querySelectorAll('[style]')) {
      if (!UNSEEN.test(el.getAttribute('style')) || !body.contains(el) || !weight(el)) continue;
      el.remove();
      unseen++;
    }
    for (const el of body.querySelectorAll(STRUCK)) {
      if (!weight(el) || el.parentElement?.closest(STRUCK)) continue;
      el.prepend(' ');
      el.append(' ');
      struck++;
    }
    return {unseen, struck};
  }

  // One to three digits, alone or as a list, with the signs of a note: 1), (1), *1, 1,2 and 2-3.
  const NOTE = /^(?!.*\d,\d{3})[\s([*†‡,]*\d{1,3}(?:[\s,·~\-–−()[\]*†‡]+\d{1,3})*[\s)\]*†‡,]*$/u;
  // A negative power or the charge of an ion, and what takes one: 10, a unit, a formula.
  const POWER = /^\s*(?:[\-–−]\d{1,3}|\d?[+\-−])\s*$/u;
  const BASE = /(?:(?<![\d.,])10|[×xX·]\s*10\s+|(?<!\p{L})[cdkm]?m\s+|[\p{Script=Latin}₀-₉])$/u;
  // Behind a figure, its unit, a Latin word or another note, a short number is a note or a power.
  const FIGURE = /(?:\d(?:[.,]|\s?[십백천만억조]+)?|(?<!\p{L})[수몇]?[십백천만억조]+|[%％‰\u2100-\u214F\u3300-\u33FF\p{Script=Latin}]|[⁰¹²³⁴-⁹⁾₀-₉₎],?|[⁾₎]\s+)$/u;
  // Behind another word it is a note only if the word ends there or takes an ending. A raised 171 between 찬성 and 표 is a count.
  const WORD = /(?:[\p{L}\p{M})\]}”’」』》〉〕】.,!?…]|\S["'])$/u;
  const ENDING = /^(?:$|[\s\d\uFDD0\uFDD1]|(?![.,]\d|[%％‰])\p{P}|[은는이을를의에도로와과고며으하했한할해된됐되였]|가(?!구|지)|만(?!\s?[가개건대명원])|까지|부터|처럼|보다|께서|라는|입니)/u;

  // Whether raised or lowered text goes on with the figure before it: 2,650 and .31, 12 and ,345. Behind a point or a
  // comma a raised number is a note, as in 2019.⁴, unless it opens with a zero or a unit, %, a letter or a range follows at once.
  // The point behind the day in 3. 14. is no decimal point, and 2024, opens no thousands.
  function continues(before, mark, after, raised) {
    if (/\d$/u.test(before)) return /^(?:[.]\d|,\d{3}(?!\d))/u.test(mark);
    if (!/(?<![\d.,])(?:(?<!\d[.]\s*)\d[\d,]*[.]|\d{1,3}(?:,\d{3})*,)$/u.test(before) || before.endsWith(',') && !/^\d{3}(?!\d)/u.test(mark)) return false;
    if (/^\d+$/u.test(mark)) return !raised || mark.startsWith('0') || /^(?:[.,]\d+)*[\p{L}\p{So}\p{Sc}%％‰~∼〜～→]/u.test(after);
    return /^\d+(?:[.,]\d+)*[\p{L}\p{So}\p{Sc}%％‰]\S*$/u.test(mark);
  }

  // A raised or lowered figure as it reads in its line: a note number or a power in small digits, any other
  // figure in ordinary digits and apart from the figures beside it.
  function placeFigure(before, mark, after, raised) {
    if (continues(before, mark, after, raised)) return mark;
    const plain = mark.replace(/[！-～]/gu, c => String.fromCharCode(c.charCodeAt(0) - 0xFEE0));
    const fraction = /^\s*\/\s*\uFDD1\s*\d/u.test(after), power = raised && BASE.test(before);
    const noted = FIGURE.test(before) || WORD.test(before) && (ENDING.test(after) || /[)\]*†‡]/u.test(plain));
    if (NOTE.test(plain) && !fraction && (noted || power) || POWER.test(plain) && power) {
      const small = raised ? '⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁻⁻⁼⁽⁾' : '₀₁₂₃₄₅₆₇₈₉₊₋₋₋₌₍₎';
      return plain.replace(/[\d+\-–−=()]/gu, c => small['0123456789+-–−=()'.indexOf(c)]);
    }
    const beside = /^\s*[+\-–−±▲△▼▽↑↓]?\s?\d/u.test(mark) && (FIGURE.test(before) || WORD.test(before));
    return (beside ? ' ' : '') + mark + (/[\d)]\s*$/u.test(mark) && /^\d/u.test(after) ? ' ' : '');
  }

  // U+FDD0 opens raised text, U+FDD1 opens lowered text and U+FDD2 closes both. Unicode gives them no other use.
  function placeFigures(line) {
    // Some fractions have a slash of their own.
    const marked = line.replace(/(\uFDD0\s*\d+\s*\uFDD2\s*)[⁄∕](?=\s*\uFDD1\s*\d)/gu, '$1/');
    const parts = [];
    let before = '', end = 0;
    for (const found of marked.matchAll(/([\uFDD0\uFDD1])([^\uFDD0-\uFDD2]*)\uFDD2/gu)) {
      const plain = marked.slice(end, found.index);
      end = found.index + found[0].length;
      before = (before + plain).slice(-24);
      const figure = placeFigure(before, found[2], marked.slice(end, end + 24), found[1] === '\uFDD0');
      before = (before + figure).slice(-24);
      parts.push(plain, figure);
    }
    return parts.join('').concat(marked.slice(end)).replace(/[\uFDD0-\uFDD2]/gu, '');
  }

  function parse(raw) {
    const template = document.createElement('template');
    // Browsers read noscript content here as tags, so the unclosed iframe of a tracking snippet
    // would swallow the page. jsdom does not, so only a real browser shows the difference.
    template.innerHTML = raw.replace(/<noscript>\s*<iframe\b[^>]*>\s*<\/noscript>/giu, '');
    const fragment = template.content;
    // HTML fragment parsing flattens head/body. Only direct page-level tags
    // qualify as document metadata; ignore card, image and sidebar metadata.
    const top = [...fragment.children];
    function metadata(selector, attribute) {
      return top.filter(el => el.matches(selector)).map(el => (el.getAttribute(attribute) || '').trim()).filter(Boolean);
    }
    const addresses = [...metadata('link[rel~="canonical" i]', 'href'), ...metadata('meta[property="og:url" i]', 'content')];
    const normalized = addresses.map(webUrl);
    const url = normalized.every(Boolean) ? unique(normalized) : '';
    const title = unique(metadata('meta[property="og:title" i]', 'content')) ||
      unique(top.filter(el => el.matches('title')).map(el => el.textContent.trim()));

    const schema = articleSchema(fragment, url), waiting = [];
    for (const el of fragment.querySelectorAll('#comments, script, style, noscript, template, iframe, object, embed, svg, math, nav, aside, footer, form, button, select, textarea, [hidden], [aria-hidden="true" i]')) {
      // ASP.NET pages put the whole page in one form.
      if (el.matches('form') && el.querySelector(MARK)) continue;
      // These may belong to the story, but have no part in the search for its body.
      if (!MEASURED && el.matches('aside, footer') && !el.matches('#comments, [hidden], [aria-hidden="true" i]')) {
        // One inside another, or inside something that is gone already, needs no place of its own.
        if (el.parentElement?.closest('aside, footer') || !fragment.contains(el)) continue;
        const place = document.createComment('');
        el.replaceWith(place);
        waiting.push([place, el]);
      } else el.remove();
    }
    const places = MEASURED ? [] : correctedPlaces(fragment, waiting, title);
    const marked = markedBody(fragment, title);
    const body = marked || articleBody(fragment, title);
    const printed = printedDays(fragment, body, title);
    let partial = false;
    if (marked) {
      const whole = weight(body);
      // A nested article is another story or a notice, unless it holds most of the text.
      for (const nested of body.querySelectorAll('article')) if (weight(nested) * 2 <= whole) nested.remove();
      // Removed articles that outweigh the rest may have been parts of this story.
      partial = weight(body) * 2 < whole;
    }
    const {asides, corrections} = returnBoxes(body, waiting, places);
    const linkBoxes = dropLinkBoxes(body, title);
    function dateField(property, item) {
      const tags = metadata('meta[property="article:' + property + '" i],meta[itemprop~="' + item + '"]', 'content');
      for (const el of body.querySelectorAll('time[itemprop~="' + item + '"],meta[itemprop~="' + item + '"]')) {
        const value = (el.getAttribute('datetime') || el.getAttribute('content') || '').trim();
        if (value) tags.push(value);
      }
      tags.push(...schema.map(item => item[property === 'published_time' ? 'datePublished' : 'dateModified'])
        .filter(value => typeof value === 'string' && value.trim()).map(value => value.trim()));
      if (property === 'published_time') {
        for (const time of body.querySelectorAll('header time.post-date[datetime],header time.published[datetime]')) {
          if (time.closest('header').querySelector('h1') && !time.matches('[itemprop~="dateModified"],.updated'))
            tags.push(time.getAttribute('datetime').trim());
        }
      }
      return consistentDate(tags);
    }
    // Drop a date that none of the days printed under the headline agree with.
    function comparePrinted(date, days) {
      return date.value && days.length && !days.some(day => calendarDays(date.value).includes(day)) ? {value:'', uncertain:true} : date;
    }
    const published = comparePrinted(dateField('published_time', 'datePublished'), printed.published);
    const modified = comparePrinted(dateField('modified_time', 'dateModified'), printed.modified);
    const known = [published, modified].flatMap(date => date.value ? calendarDays(date.value) : []);
    const shown = [...printed.published, ...printed.modified].map(day => [day]).concat(printed.unlabelled);
    const unmatched = known.length > 0 && shown.some(days => !days.some(day => known.includes(day)));
    const tables = body.querySelectorAll('table').length;
    for (const table of body.querySelectorAll('table')) table.remove();
    const {unseen, struck} = MEASURED ? {unseen:0, struck:0} : separateMarks(body);
    const lines = [];
    let pending = '';
    const flush = () => {
      const line = (MEASURED ? pending : placeFigures(pending)).replace(/\s+/gu, ' ').trim();
      if (line) lines.push(line);
      pending = '';
    };
    function read(element) {
      for (const child of element.childNodes) {
        if (child.nodeType === 3) { pending += child.data; continue; }
        if (child.nodeType !== 1) continue;
        const block = child.matches(BLOCK);
        if (block) flush();
        const shift = !MEASURED && !block && (child.matches('sup, sub') ? child.localName : SHIFTED.exec(child.getAttribute('style'))?.[1].toLowerCase());
        const mark = shift ? child.textContent : '';
        // Words beside a figure in small print, such as 2024년 기준, are no mark, and neither is more than one line.
        if (/[\d０-９+\-−]/u.test(mark) && !/\p{L}/u.test(mark) && !child.querySelector(BLOCK)) pending += (shift.startsWith('sup') ? '\uFDD0' : '\uFDD1') + mark + '\uFDD2';
        else {
          if (/^\s*[+\-−]?\d/u.test(mark) && !continues(pending.slice(-24), mark, '', shift.startsWith('sup'))) pending += ' ';
          read(child);
        }
        if (block) flush();
      }
    }
    read(body);
    flush();
    if (!lines.length) throw Error('웹문서에서 검색할 본문 단락을 찾지 못했습니다. 원문을 직접 확인하세요.');
    const text = lines.join('\n');
    return {text, document:null, web:{title, url, published:published.value, modified:modified.value,
      dateUncertain:published.uncertain || modified.uncertain || unmatched, urlUncertain:addresses.length > 0 && !url, tables, linkBoxes, asides,
      // A box of links or a hidden one has been taken out again.
      corrections:corrections.filter(box => body.contains(box)).length, unseen, struck,
      short:partial || text.replace(/\s+/gu, '').length < SHORT_BODY}};
  }

  root.JournalWebDocument = Object.freeze({parse});
})(globalThis);
