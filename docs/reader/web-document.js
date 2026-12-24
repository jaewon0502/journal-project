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
  // How a box opens that corrects the story. Elsewhere the same letters are part of 재정정책, 행정정보 or
  // 수정구, and 수정 before a date is the time of the last change.
  const CORRECTION = /^[\s\p{P}\p{S}]*(?:바로\s?잡습니다|[정수]정합니다|알려\s?드립니다|정정(?:\s?및\s?반론)?\s?보도문|(?:바로\s?잡음|고침|정정(?:\s?보도)?)(?![ \t]*[\p{L}\d])|수정\s*[:：\]〉>】)](?!\s*\d{4}[-./]))/u;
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
    return CORRECTION.test(text);
  }

  // Put back the speaker of a quotation and the boxes that correct the story. Count the other boxes
  // in the body and corrections beside it, so that none is left out without a word.
  function returnBoxes(body, waiting) {
    const around = body.parentElement?.closest('article, main, [role="main"]') || body;
    const corrections = [];
    let asides = 0;
    for (const [place, box] of waiting) {
      if (!weight(box) || !around.contains(place)) continue;
      const inside = body.contains(place), corrects = [box, ...box.querySelectorAll('aside, footer')].some(isCorrection);
      if (inside && (corrects || box.matches('footer') && place.parentElement.closest('blockquote'))) {
        place.replaceWith(box);
        if (corrects) corrections.push(box);
      } else if (corrects || inside && box.matches('aside')) asides++;
    }
    return {asides, corrections};
  }

  // Leave out what the page does not show, and keep notes and struck words apart from the figures beside them.
  function separateMarks(body) {
    let unseen = 0, struck = 0;
    for (const el of body.querySelectorAll('[style]')) {
      if (!UNSEEN.test(el.getAttribute('style')) || !body.contains(el) || !weight(el)) continue;
      el.remove();
      unseen++;
    }
    for (const el of body.querySelectorAll('del, s, strike')) {
      if (!weight(el)) continue;
      el.prepend(' ');
      el.append(' ');
      struck++;
    }
    for (const el of body.querySelectorAll('sup, sub')) {
      const small = el.matches('sup') ? '⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁻⁼⁽⁾' : '₀₁₂₃₄₅₆₇₈₉₊₋₋₌₍₎';
      // Small print keeps its figures: 1,300 with (2024년) below it, or a change of 3.2%. Notes and
      // exponents are short whole numbers.
      if (!/\p{L}|[%％]|\d[.]\d|\d,\d{3}|\d{4}/u.test(el.textContent)) el.textContent = el.textContent.replace(/[\d+\-−=()]/gu, c => small['0123456789+-−=()'.indexOf(c)]);
      else if (/^\s*[+\-−]?\d/u.test(el.textContent)) el.prepend(' ');
    }
    return {unseen, struck};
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
        if (el.parentElement?.closest('aside, footer')) continue;
        const place = document.createComment('');
        el.replaceWith(place);
        waiting.push([place, el]);
      } else el.remove();
    }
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
    const {asides, corrections} = returnBoxes(body, waiting);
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
      const line = pending.replace(/\s+/gu, ' ').trim();
      if (line) lines.push(line);
      pending = '';
    };
    function read(element) {
      for (const child of element.childNodes) {
        if (child.nodeType === 3) { pending += child.data; continue; }
        if (child.nodeType !== 1) continue;
        const block = child.matches('p, div, section, header, footer, aside, h1, h2, h3, h4, h5, h6, blockquote, li, ul, ol, br, figure, figcaption, pre, dl, dt, dd');
        if (block) flush();
        read(child);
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
