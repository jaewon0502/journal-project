(() => {
  'use strict';
  const engine = window.JournalFactcheck;
  const workspace = window.JournalWorkspaceSnapshot;
  const sourceNotes = window.JournalSourceNotes;
  const {schema, sourceFields, isMock} = workspace;
  const byId = id => document.getElementById(id);
  const labels = {
    partial: '일부 확인 · 나머지 보류', pending: '미검토', fact: '사실 확인', attribution: '발언 귀속 확인',
    opinion: '의견·가치판단', mixed: '사실과 평가 분리', held: '판단 보류', contradicted: '원자료와 충돌',
    'no-claim': '확인할 주장 없음'
  };
  const coverageLimit = '기사에서 빠진 관점과 취재 대상 선정은 별도 검토가 필요합니다. 정당·인물을 바꿔도 같은 기준을 적용하고, 제목·통계의 기간과 분모·전재 기사의 최초 출처를 확인하세요.';
  const contentLabels = {unverified: '내용 미확인', opinion: '의견·전망', supported: '별도 원자료로 사실 확인', contradicted: '독립 원자료와 충돌'};
  const guidance = {
    partial: '확인한 사실 구절을 표시하고, 남은 주장을 판단하려면 어떤 자료가 필요한지 적으세요.',
    fact: '문장에 담긴 주체, 수치, 시점, 조건과 비교 기준을 모두 확인하세요.',
    attribution: '원발언에서 화자와 인용을 확인하세요. 인용 속 주장과 기자가 인용 밖에 덧붙인 사실은 각각 대조하세요. 한 구간에 미확인 사실이 남으면 ‘일부 사실만 확인’이나 ‘판단 보류’로 기록할 수 있습니다.',
    opinion: '비판과 옹호에 같은 기준을 적용합니다. 평가 속에 확인할 수 있는 사실 주장이 있으면 해당 구절을 따로 검토하세요.',
    mixed: '원자료로 확인한 사실 구절과 글쓴이의 평가 구절을 각각 기록합니다. 일부 구절 확인으로 원문 전체의 표현을 바꾸지 않습니다.',
    held: '원자료 부족, 반대 근거, 빠진 비교 기준 등 판단을 재개할 조건을 기록하세요.',
    contradicted: '원자료와 양립할 수 없는 대목을 구체적으로 적으세요. 원자료에서 찾지 못한 경우에는 보류를 선택하세요.',
    'no-claim': '사진 출처나 기자 이름처럼 확인할 사실이 없는 줄에만 고르세요. ‘청사 이전 확정’처럼 서술어를 뺀 제목에는 확인할 주장이 있습니다. 원자료는 고르지 않아도 되고, 이유는 짧게 적으세요.'
  };
  const attestations = {
    partial: '해당 사실 구절을 원자료에서 직접 확인하고, 나머지 내용에 대한 판단을 보류했습니다.',
    fact: '원자료의 해당 위치를 열어 문장 전체의 사실 주장을 확인했습니다.',
    attribution: '원발언에서 발언자, 인용 내용과 문맥을 직접 확인했습니다.',
    mixed: '원자료에서 사실 구절을 직접 확인했고, 평가 구절 및 나머지 문맥을 대조했습니다.',
    opinion: '사실로 따로 확인해야 할 내용이 없는 의견임을 문맥에서 확인했습니다.',
    contradicted: '원자료의 해당 위치에서 주장과 충돌하는 근거를 직접 확인했습니다.',
    held: '보류 사유와 다시 판단할 때 필요한 근거를 기록했습니다.',
    'no-claim': '이 줄에 확인할 사실 주장이 없음을 확인했습니다.'
  };
  const mockArticle = [
    '해솔시의회는 돌봄버스 예산안에 찬성 7표, 반대 4표를 기록했다.',
    '들길당 대변인은 “운영비가 두 배가 될 것”이라고 주장했다.',
    '이 사업은 무책임한 선심성 정책이다.',
    '시의회가 3억 원을 의결한 것은 무책임한 결정이다.',
    '돌봄버스 도입으로 대기 시간이 전국에서 가장 짧아졌다.'
  ].join('\n');
  const mockSources = [
    {id: 'vote', title: '해솔시의회 본회의 의결록 (모의 자료)', url: 'https://example.invalid/journal/vote', version: '연습 판본 1', locator: '제3호 안건 의결 결과', excerpt: '돌봄버스 시범사업 예산안 3억 원. 표결 결과는 찬성 7표, 반대 4표로 가결되었다.'},
    {id: 'briefing', title: '들길당 브리핑 속기록 (모의 자료)', url: 'https://example.invalid/journal/briefing', version: '연습 판본 1', locator: '대변인 발언 02분 10초', excerpt: '들길당 대변인: 운영비가 두 배가 될 것이라고 봅니다. 이는 우리 당의 전망이며 시가 발표한 확정액은 아닙니다.'}
  ];
  let article = '', sources = [], receipts = [], demo = false, result = null;
  // The report on the page with the sources that it was made from.
  let shown = null;
  let loadedArticleDraft = '';
  let blindReview = null;
  // How many records of the opened file fit no sentence of the present article.
  let unplaced = null;
  // The article before the last change, with its judgments, for one step back.
  let earlier = null;
  let currentId = null, editingId = null, sourceForRow = null, dirty = false;
  let latestImport = 0;
  let drafts = new Map();
  const sourcePhrases = new Map();
  let articleAssessment = null, articleAssessmentDraft = null;
  // Set while unfinished ratings wait for a verdict that a changed rule took back. They stay when it is recorded again.
  let ratingsReturned = false;
  const rubric = window.JournalArticleRubric, rubricUI = window.JournalArticleRubricUI;
  const parameters = new URLSearchParams(location.search);
  const studyFrame = window !== window.parent && parameters.get('study') === '1';
  const fieldHandoff = window === window.parent && parameters.get('field') === '1' &&
    !parameters.has('study') && (!parameters.has('method') || parameters.get('method') === 'journal');
  // The study frame and the field study keep the steps that they were measured with.
  const measured = studyFrame || fieldHandoff;
  // The timed studies keep the page that they were measured with.
  if (measured) {
    document.querySelector('.intro').after(document.getElementById('rubric-guide'));
    for (const part of document.querySelectorAll('.steps, .steps + p')) part.remove();
  }
  if (measured) {
    // Without WebAssembly the page has its notice, and the frame still answers the study page.
    try { engine.keepMeasuredRules(); } catch (_) {}
    byId('row-filter').querySelector('[value=marked]').remove();
    byId('verdict').querySelector('[value=no-claim]').remove();
    byId('article-date-part').hidden = true;
    byId('licenses').hidden = true;
    byId('page-version').hidden = true;
  }
  byId('record-keys').hidden = measured;
  // The page itself tells what is missing. The browser would stop the form before that, with its own bubble.
  byId('decision-form').noValidate = !measured;
  const pageVersion = byId('version').textContent;
  let hasCommittedArticle = false;
  // Text from a Mac file can hold a Hangul syllable as loose letters. It looks the same, but no
  // word rule knows it. Other characters stay: composing them would also exchange some Hanja.
  const joined = text => measured ? text
    : text.replace(/[\uac00-\ud7a3]?[\u1100-\u11ff]+/gu, letters => letters.normalize('NFC'));
  const joinedSource = source => ({...source, ...Object.fromEntries(['title', 'version', 'locator', 'excerpt']
    .filter(key => source[key]).map(key => [key, joined(source[key])]))});
  // A quote pasted as loose letters is looked for in the text as the page holds it.
  const quoteIn = (text, value) => text?.includes(value) ? value : joined(value);
  // What of the present work is still in loose letters.
  const looseParts = () => [joined(article) !== article && '기사',
    sources.some(source => JSON.stringify(joinedSource(source)) !== JSON.stringify(source)) && '원자료'].filter(Boolean).join('와 ');
  let fieldCopyResult = null;
  let studyNonce = null;
  const studyKitMeta = document.querySelector('meta[name="journal-editor-kit"]');
  const studyKit = studyKitMeta?.content.length === 64 && /^[a-f0-9]+$/.test(studyKitMeta.content) ? studyKitMeta.content : null;
  let studyPort = null;
  // Local file pages have opaque origins. Only the actual parent frame receives replies.
  const localFile = location.protocol === 'file:';
  const expectedMessageOrigin = localFile ? 'null' : location.origin;
  const parentOrigin = localFile ? '*' : location.origin;
  function studyReply(type, fields = {}) {
    const packet = {type, nonce:studyNonce, ...fields};
    if (studyPort) studyPort.postMessage(packet);
    else window.parent.postMessage(packet, parentOrigin);
  }

  function node(tag, text, cls) {
    const el = document.createElement(tag);
    if (text !== undefined) el.textContent = text;
    if (cls) el.className = cls;
    return el;
  }
  function message(id, text, error = false) {
    const target = byId(id);
    target.textContent = text;
    target.classList.toggle('error', error);
  }
  function setArticleDraft(text) {
    const box = byId('article'), shown = box.value;
    loadedArticleDraft = text;
    box.value = text;
    if (box.value !== shown || blindReview) keepJoined();
  }
  function currentArticleDraft() {
    const value = byId('article').value;
    // A textarea exposes LF for CRLF and CR. Preserve the exact loaded edition while its display is unchanged.
    if (value === loadedArticleDraft.replace(/\r\n?/g, '\n')) return loadedArticleDraft;
    if (value === article.replace(/\r\n?/g, '\n')) return article;
    if (value === earlier?.article.replace(/\r\n?/g, '\n')) return earlier.article;
    return value;
  }
  function articleIsCommitted() {
    return hasCommittedArticle && currentArticleDraft() === article;
  }
  function showBlindNotice() {
    const notice = byId('blind-notice');
    notice.hidden = !blindReview;
    const action = articleIsCommitted()
      ? '평가를 마치면 ‘작업 파일 내려받기’로 저장하세요.'
      : '원문을 수정 중입니다. 배부받은 원문으로 되돌려야 이 묶음에서 비교할 수 있습니다. 바꾼 원문을 확정하면 A/B 표지가 해제됩니다.';
    const text = blindReview ? '블라인드 평가 ' + blindReview.slot + ' · 묶음 ' + blindReview.pairId.slice(0, 8) + ' · ' + action : '';
    if (notice.textContent !== text) notice.textContent = text;
  }
  function button(text, action) {
    const el = node('button', text);
    el.type = 'button';
    el.addEventListener('click', action);
    return el;
  }
  function currentRow() {
    return result?.rows.find(row => row.id === currentId);
  }
  function isOpen(row) {
    return row.needsReview;
  }
  // The verdict stands, but the list of sources is no longer the one it was recorded with.
  function isMarked(row) {
    return row.sourcesChanged === true;
  }
  function markText(row) {
    return isMarked(row) ? ' · ' + rubricUI.changedLabel : '';
  }
  function markCount() {
    const count = result.sourcesChangedCount;
    return count ? ['다시 볼 판단 ' + count + '개'] : [];
  }
  // The field study was measured on a page that took every verdict back after a change of the sources.
  function presentReport() {
    const report = workspace.activeReport(article, sources, receipts, drafts);
    // An edited article drops its records. One that is left belongs to another cut of this article.
    const cut = new Map(receipts.map(receipt => [receipt.rowId, receipt.articleBinding]));
    for (const row of report.rows) {
      if (cut.has(row.id) && cut.get(row.id) !== row.articleBinding && !row.draftPending) {
        row.reviewNote = '문장을 나누는 방식이 바뀌어 이전 판단을 연결하지 못했습니다. 새로 판단하세요.';
      }
    }
    if (!measured || !report.sourcesChangedCount) return report;
    const undone = new Map(report.rows.filter(isMarked).map(row => [row.id, row.receipt]));
    const asked = workspace.activeReport(article, sources, receipts.filter(receipt => !undone.has(receipt.rowId)), drafts);
    for (const row of asked.rows.filter(row => undone.has(row.id))) {
      row.priorDecision = undone.get(row.id);
      row.reviewNote = '이전 판단을 초안으로 불러왔습니다. 원문과 인용한 자료는 같지만 자료 목록이 달라졌습니다. 추가 근거나 반증을 확인한 뒤 다시 기록하세요.';
    }
    return asked;
  }
  // '2026-12-25 02:05 (한국시간)' for a stored time in UTC. Another text stays as it is.
  function localTime(stored) {
    const at = /^\d{4}-\d\d-\d\dT\d\d:\d\d(?::\d\d(?:\.\d+)?)?(?:Z|[+-]\d\d:\d\d)$/.test(stored) ? new Date(stored) : NaN;
    if (measured || Number.isNaN(+at)) return stored;
    const two = number => String(Math.floor(number)).padStart(2, '0'), ahead = -at.getTimezoneOffset(), size = Math.abs(ahead);
    const zone = ahead === 540 ? '한국시간' : 'UTC' + (ahead ? (ahead < 0 ? '-' : '+') + two(size / 60) + ':' + two(size % 60) : '');
    return at.getFullYear() + '-' + two(at.getMonth() + 1) + '-' + two(at.getDate()) + ' ' + two(at.getHours()) + ':' + two(at.getMinutes()) + ' (' + zone + ')';
  }
  function firstLine(text) {
    const line = Array.from(text.split(/[\r\n]/u).map(line => line.trim()).find(Boolean) || '');
    return line.length > 100 ? line.slice(0, 100).join('').trimEnd() + '…' : line.join('');
  }
  // '가람시-강변-산책로-열어_2026-12-25_0205_작업.json'. The shared copy gives no words of the article.
  function fileName(former, kind, words = article) {
    if (measured) return former;
    const lead = (joined(firstLine(words)).match(/[\p{L}\p{N}]+/gu) || []).slice(0, 5).join('-');
    const time = localTime(new Date().toISOString()).slice(0, 16).replace(':', '').replace(' ', '_');
    return [Array.from(lead).slice(0, 30).join('') || 'journal', time, kind].join('_') + former.slice(former.lastIndexOf('.'));
  }
  function download(text, filename, type) {
    const url = URL.createObjectURL(new Blob([text], {type}));
    const link = node('a');
    link.href = url;
    link.download = filename;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 2000);
  }
  function statusCounts() {
    const counts = new Map(Object.keys(labels).map(key => [key, 0]));
    for (const row of result.rows) counts.set(row.status, counts.get(row.status) + 1);
    const summary = [...counts].filter(([, count]) => count).map(([key, count]) => labels[key] + ' ' + count + '개');
    if (result.attributedCount) summary.push('‘' + labels.attribution + '’ 가운데 내용 미확인 ' + result.contentUnverifiedCount + '개 · 의견/전망 ' + result.contentOpinionCount + '개 · 별도 근거 지지 ' + result.contentSupportedCount + '개 · 내용 충돌 ' + result.contentContradictedCount + '개');
    return summary;
  }
  function sourceSummary(s) {
    return [s.title || s.id, s.version, s.locator].join(' · ');
  }
  function sourceLink(source) {
    return window.JournalSourceReader.link(source) || node('small', '화면에 제공된 모의 원자료');
  }
  function citationAddress(source) {
    const target = engine.sourceTarget(source);
    const page = target?.page || target?.localPage;
    const address = page ? target.href + '\nPDF 파일 ' + page + '쪽 · 원문이 내려받아지면 파일을 열어 이 쪽을 확인하세요.' : source.url;
    return source.pdfSha256 ? address + '\nPDF SHA-256 · ' + source.pdfSha256 : address;
  }
  function sourceDetails(source, showLink = true) {
    const section = node('div', undefined, 'source');
    section.append(node('p', sourceSummary(source), 'meta'));
    if (showLink) section.append(sourceLink(source));
    const cell = window.JournalEvidenceFiscalTable.registeredCell(source);
    if (cell?.stage === 'executionRate') {
      const value = /(?:%|퍼센트)$/u.test(cell.value.normalize('NFKC').trim()) ? cell.value : cell.value + cell.unit;
      const basis = cell.basis ? cell.basis + ' 기준 집행률' : '집행률 (분모는 원표 주석 확인)';
      section.append(node('p', cell.year + '년 ' + cell.rowLabel + ' · ' + basis + ' ' + value, 'registered-rate'));
    } else if (cell) {
      section.append(node('p', cell.year + '년 ' + cell.rowLabel + ' · ' + cell.heading + ' · 원문 표기 ' +
        cell.value + ' (단위 ' + cell.unit + ')', 'registered-amount'));
    }
    section.append(node('blockquote', source.excerpt));
    const local = window.JournalSourceReader.localControl(source);
    if (local) section.append(local);
    if (source.originUrl) section.append(node('p', '최초 원문 · ' + source.originUrl, 'meta'));
    return section;
  }
  function clearFieldCopy() {
    fieldCopyResult?.remove();
    fieldCopyResult = null;
  }
  function addFieldCopy(part, source) {
    let text;
    try {
      const citation = window.JournalFieldCitation.fromSource(source);
      text = window.JournalFieldCitation.encode(citation);
    } catch { return; }
    const copy = button('현장 답안용 위치 복사', async () => {
      if (!copy.isConnected || byId('workspace').hidden) return;
      clearFieldCopy();
      const result = node('div'), status = node('p', '', 'message');
      status.setAttribute('role', 'status');
      result.append(status);
      copy.after(result);
      fieldCopyResult = result;
      try {
        await navigator.clipboard.writeText(text);
        if (fieldCopyResult === result) status.textContent = '원자료 주소와 확인 위치를 복사했습니다. 현장 답안에 붙여넣으세요.';
      } catch {
        if (fieldCopyResult !== result) return;
        const label = node('label', '현장 답안에 붙여넣을 원자료 위치');
        const field = node('textarea');
        field.readOnly = true;
        field.rows = 3;
        field.value = text;
        label.append(field);
        result.append(label);
        status.textContent = '아래 내용을 선택했습니다. 키보드로 복사해 현장 답안에 붙여넣으세요.';
        field.focus();
        field.select();
      }
    });
    part.append(copy);
  }
  if (fieldHandoff) {
    const leaveCopiedSource = event => {
      const next = event.target.closest('#source-list > details');
      if (next && fieldCopyResult && !next.contains(fieldCopyResult)) clearFieldCopy();
    };
    byId('source-list').addEventListener('click', leaveCopiedSource);
    byId('source-list').addEventListener('focusin', leaveCopiedSource);
  }
  function showSources() {
    const catalog = byId('source-list');
    catalog.replaceChildren();
    byId('source-count').textContent = '· ' + sources.length + '개';
    for (const source of sources) {
      const part = node('details', undefined, 'source');
      part.append(node('summary', source.title || source.id), sourceDetails(source));
      if (fieldHandoff && hasCommittedArticle && !demo && !blindReview) addFieldCopy(part, source);
      part.append(button('자료 수정', () => {
        if (sourceDraftIsDirty() && !confirm('입력 중인 자료를 비우고 이 자료를 수정할까요?')) return;
        clearFieldCopy();
        clearSourceTarget();
        suggestedLocator = '';
        offerPdfLocation(null);
        sourcePdfHash = source.pdfSha256 || '';
        setLocationReview(false);
        editingId = source.id;
        detailsFrom = null;
        excerptFrom = '';
        for (const field of sourceFields) byId('source-' + field).value = source[field] || '';
        showExcerptNote();
        byId('source-form-title').textContent = '원자료 수정';
        byId('source-save').textContent = '수정 적용';
        byId('source-cancel').hidden = false;
        updateSourceDraftNote();
        byId('source-title').focus();
      }));
      catalog.append(part);
    }
  }
  let sourceBaseline = {}, prefillId = null, suggestedLocator = '';
  let pdfProposal = null, sourcePdfHash = '';
  const documentFields = ['title', 'url', 'version', 'originUrl'];
  const typedDocumentFields = new Set();
  function documentFieldsMatch(values) {
    return documentFields.every(key => byId('source-' + key).value === (values[key] || ''));
  }
  function fillDocumentFields(source) {
    typedDocumentFields.clear();
    prefillId = source?.id || null;
    sourceBaseline = workspace.sourceDefaults(source);
    for (const key of documentFields) byId('source-' + key).value = sourceBaseline[key];
  }
  // The document whose title, address and version are in the form, with those values.
  // Once the excerpt comes from other text, the editor confirms them before saving.
  let detailsFrom = null;
  const squeezed = text => joined(text).replace(/\s+/gu, '');
  const documentDetails = () => ['title', 'url', 'version'].map(key => byId('source-' + key).value.trim());
  function openedDocument() {
    const file = window.JournalDocumentFile;
    return {text:squeezed(byId('document-text').value), file:JSON.stringify([file?.webInfo, file?.pdfSha256])};
  }
  function hasExcerpt(text, excerpt) {
    const parts = excerpt.split(/\[?(?:…|\.{3})\]?/u).map(squeezed).filter(Boolean);
    return parts.length > 0 && parts.every(part => text.includes(part));
  }
  function detailsFit(opened) {
    // Text may be added before or after a pasted part. In the middle it is a quotation in another document.
    if (detailsFrom?.file) return detailsFrom.file === opened.file &&
      (opened.text.startsWith(detailsFrom.text) || opened.text.endsWith(detailsFrom.text));
    // Only the excerpt is known after a work file is reopened or when it was typed by hand.
    const excerpt = detailsFrom ? detailsFrom.text : sources.find(source => source.id === (editingId || prefillId))?.excerpt;
    return !excerpt || hasExcerpt(opened.text, excerpt);
  }
  function keepsDetails() {
    const owner = sources.find(source => source.id === (editingId || prefillId));
    const before = detailsFrom?.details || (owner ? [owner.title, workspace.sourceDefaults(owner).url, owner.version] : []);
    return documentDetails().some((value, i) => value && value === before[i]);
  }
  // Another excerpt of the document these details were entered for needs no second review.
  const detailsReviewed = () => !!detailsFrom && !detailsFrom.typed && detailsFit(openedDocument()) &&
    documentDetails().every((value, i) => value === detailsFrom.details[i]);
  const untouched = key => !typedDocumentFields.has(key) && !!sourceBaseline[key] && byId('source-' + key).value === sourceBaseline[key];
  // The address of the original goes with the address of its copy, so another copy needs another look at it.
  const strayOrigin = () => !measured && !editingId && !!prefillId && untouched('originUrl') && byId('source-url').value !== sourceBaseline.url;
  // The form starts with the details of the last source. An excerpt that is not known to come from
  // the same document needs the editor's word for them.
  function askAboutCarriedDetails() {
    const excerpt = byId('source-excerpt').value;
    if (measured || editingId || !prefillId || !excerpt.trim() || !byId('source-location-review').hidden) return;
    const opened = openedDocument();
    const left = ['title', 'url', 'version'].some(untouched) && (!hasExcerpt(opened.text, excerpt) || !detailsFit(opened));
    if (left || strayOrigin()) setLocationReview(true, false, left || 'origin');
  }
  // Details typed beside an excerpt belong to its document, unless some are left from another one.
  function claimTypedDetails() {
    const opened = openedDocument(), text = byId('source-excerpt').value;
    if (!text.trim() || !documentDetails().some(Boolean) || detailsReviewed() || strayOrigin() ||
        (!byId('source-location-review').hidden && keepsDetails())) return;
    detailsFrom = {...(hasExcerpt(opened.text, text) ? opened : {text}), details:documentDetails(), typed:true};
  }
  function offerDocumentInfo(proposal) {
    const area = byId('pdf-source-options');
    area.replaceChildren();
    area.hidden = true;
    if (!proposal || editingId) return;
    const inherited = sources.find(s => s.id === prefillId);
    const candidates = new Map();
    for (const source of sources) {
      if (source.pdfSha256 !== proposal.hash) continue;
      const info = workspace.sourceDefaults(source);
      const key = JSON.stringify(info);
      if (!candidates.has(key)) candidates.set(key, {source, info});
    }
    if (inherited?.pdfSha256 === proposal.hash && candidates.size === 1 && documentFieldsMatch(sourceBaseline)) return;
    if (inherited && (inherited.pdfSha256 !== proposal.hash || candidates.size > 1)) {
      for (const key of documentFields) {
        const field = byId('source-' + key);
        if (!typedDocumentFields.has(key) && field.value === sourceBaseline[key]) field.value = '';
      }
      prefillId = null;
      sourceBaseline = workspace.sourceDefaults();
      if (!candidates.size) {
        area.append(node('p', '이 PDF의 자료 이름·주소·판본을 확인하세요. 이전 문서에서 자동으로 채운 값은 비웠습니다.', 'hint'));
      }
    }
    if (candidates.size) {
      area.append(node('p', '같은 PDF 파일로 등록한 문서 정보입니다. 이번에 확인한 주소와 판본을 선택하세요.'));
      for (const {source, info} of candidates.values()) {
        const item = node('div', undefined, 'source');
        item.append(node('strong', info.title), node('p', info.url + ' · ' + info.version, 'meta'));
        if (info.originUrl) item.append(node('p', '최초 원문 · ' + info.originUrl, 'meta'));
        const use = button('이 문서 정보 사용', () => {
          if (pdfProposal !== proposal || editingId) return;
          if (!documentFieldsMatch({}) && !documentFieldsMatch(sourceBaseline) && !documentFieldsMatch(info) &&
              !confirm('작성한 자료 이름·주소·판본·최초 원문 주소를 선택한 문서 정보로 바꿀까요?')) return;
          fillDocumentFields(source);
          detailsFrom = {...openedDocument(), details:documentDetails()};
          dirty = true;
          sourceDraftEdited();
          message('source-status', '‘' + info.title + '’의 문서 정보를 채웠습니다. 이번 발췌문의 위치를 원본과 대조하세요.');
          byId('use-pdf-location').focus();
        });
        use.dataset.sourceId = source.id;
        item.append(use);
        area.append(item);
      }
    }
    area.hidden = !area.childElementCount;
  }
  function offerWebDocumentInfo(info) {
    const area = byId('web-source-options');
    area.replaceChildren();
    area.hidden = true;
    if (!info) return /^(게시|수정) \d{4}-\d{2}-\d{2}/.test(byId('source-version').value) && !detailsReviewed();

    const version = info.version || [info.published && '게시 ' + info.published, info.modified && '수정 ' + info.modified]
      .filter(Boolean).join(' · ');
    const fields = {title:info.title, url:info.url, version};
    const reviewed = detailsReviewed();
    // A new web excerpt may inherit the default metadata of the preceding source.
    // A matching URL alone cannot distinguish two saved revisions of a web page.
    // Articles of one statute share both, so there the title has to match as well.
    if (!reviewed && !editingId && prefillId && ((info.kind && sourceBaseline.title !== info.title) || !info.url || sourceBaseline.url !== info.url || !version || sourceBaseline.version !== version)) {
      for (const key of documentFields) {
        const input = byId('source-' + key);
        if (!typedDocumentFields.has(key) && input.value === sourceBaseline[key]) input.value = '';
      }
      prefillId = null;
      sourceBaseline = workspace.sourceDefaults();
    }
    const needsDocumentReview = !reviewed && Object.entries(fields).some(([key, proposed]) => {
      const current = byId('source-' + key).value.trim();
      return current && current !== proposed;
    });
    if (editingId) return needsDocumentReview;
    area.hidden = false;
    area.append(node('p', info.version ? '파일에 표시된 자료 이름과 주소, 판본을 원본과 대조하세요.'
      : '파일에 표시된 자료 이름과 주소, 게시·수정 시각을 원본과 대조하세요. 게시 시각은 문서의 공개 시점입니다.', 'hint'));
    area.append(node('p', [info.title || '자료 이름 확인 필요', info.url || '문서 주소 확인 필요',
      ...(info.version ? [info.version] : ['게시 ' + (info.published || '확인 필요'), '수정 ' + (info.modified || '확인 필요')])].join(' · '), 'meta'));
    if (!Object.values(fields).some(Boolean)) return needsDocumentReview;
    const use = button(info.kind ? '확인한 문서 정보 입력' : '확인한 웹문서 정보 입력', () => {
      if (!use.isConnected || window.JournalDocumentFile?.webInfo !== info || editingId) return;
      const changes = Object.entries(fields).filter(([key, value]) => value && byId('source-' + key).value !== value);
      if (!changes.length) return;
      const urlChange = changes.some(([key]) => key === 'url');
      if ((changes.some(([key]) => byId('source-' + key).value.trim()) ||
          (urlChange && byId('source-originUrl').value.trim())) &&
          !confirm('직접 입력한 문서 정보가 달라집니다. 파일에서 대조한 표시로 바꿀까요?')) return;
      if (urlChange && byId('source-originUrl').value) changes.push(['originUrl', '']);
      for (const [key, value] of changes) {
        const input = byId('source-' + key);
        input.value = value;
        input.dispatchEvent(new Event('input', {bubbles:true}));
      }
      detailsFrom = {...openedDocument(), details:documentDetails()};
      message('source-status', info.kind ? '문서 정보를 입력했습니다. 원본에서 발췌 위치와 판본을 확인하세요.'
        : '웹문서 정보를 입력했습니다. 원본에서 발췌 위치와 날짜의 뜻을 확인하세요.');
      byId('source-locator').focus();
    });
    area.append(use);
    return needsDocumentReview;
  }
  function offerPdfLocation(proposal) {
    offerWebDocumentInfo(null);
    pdfProposal = proposal;
    if (!proposal) {
      byId('pdf-source-options').replaceChildren();
      byId('pdf-source-options').hidden = true;
    }
    byId('source-pdf-proposal').hidden = !proposal;
    if (!proposal) {
      byId('source-pdf-proposal-text').textContent = '';
      return;
    }
    const pages = proposal.first === proposal.last ? 'PDF ' + proposal.first + '쪽' :
      '첫 구절 PDF ' + proposal.first + '쪽 · 마지막 구절 ' + proposal.last + '쪽';
    byId('source-pdf-proposal-text').textContent = proposal.file.name + ' · ' + pages +
      '. 위 문서 주소에서 받은 PDF가 맞는지 확인하면 쪽번호와 파일 식별값을 함께 기록합니다.';
  }
  function draftPageLabel() {
    const page = byId('source-pdfPage').value.trim();
    if (page) return 'PDF ' + page + '쪽';
    try {
      const hash = new URL(byId('source-url').value).hash;
      const pageInAddress = new URLSearchParams(hash.slice(1)).get('page');
      if (pageInAddress) return '문서 주소의 #page=' + pageInAddress;
    } catch { /* The editor may still be typing the document address. */ }
    return '';
  }
  // Set while the review is shown only because details of another document are left in the form.
  // It is 'origin' if that is only the address of the original.
  let staleDetailsOnly = false;
  function setLocationReview(visible, checked = false, staleOnly = false) {
    staleDetailsOnly = visible && staleOnly;
    byId('source-location-review').hidden = !visible;
    byId('source-location-checked').checked = visible && checked;
    const origin = byId('source-originUrl').value.trim();
    byId('source-location-summary').textContent = visible
      ? [...(staleOnly && !measured ? [...documentDetails(), origin && '최초 원문 ' + origin] : []), draftPageLabel(), byId('source-locator').value.trim() || '확인 위치를 입력하세요.'].filter(Boolean).join(' · ') : '';
  }
  function sourceDraftIsDirty() {
    const original = sources.find(source => source.id === editingId) || sourceBaseline;
    return sourcePdfHash !== (original.pdfSha256 || '') || !byId('source-location-review').hidden ||
      sourceFields.some(field => byId('source-' + field).value !== (original[field] || ''));
  }
  function sourceDraftNote() {
    if (!result || !sourceDraftIsDirty()) return '';
    const source = sources.find(s => s.id === editingId);
    if (!source) return '등록 전인 새 원자료가 있습니다. 이 결과는 이미 등록한 자료로 계산했습니다.';
    const numbers = [];
    result.rows.forEach((row, i) => {
      const r = row.receipt;
      if (r && (r.sourceIds.includes(source.id) || r.contentSourceIds?.includes(source.id))) numbers.push(i + 1);
    });
    return '원자료 ‘' + (source.title || source.id) + '’ 수정 중입니다. 이 결과에는 수정 전 판본을 사용했습니다.' +
      (numbers.length ? ' 이 자료를 인용한 문장 번호는 ' + numbers.join(', ') + '입니다.' : '');
  }
  function updateNextSearch() {
    byId('save-find-next').hidden = !currentId || !byId('document-text').value.trim() || !!editingId ||
      sourceDraftIsDirty() || !result?.rows.some(row => row.id !== currentId && row.status === 'pending');
  }
  // An address with a token or a signature opens the document for everybody who gets it.
  const openAddress = url => engine.withoutAccess(url) ?? url;
  const withAccess = () => measured ? [] : sources.filter(source => [source.url, source.originUrl].some(url => url && engine.withoutAccess(url) !== null));
  const sourceNames = list => list.map(source => '‘' + (source.title || source.id) + '’').join(', ');
  function showAddressNote() {
    const area = byId('address-note'), fields = measured ? [] : ['url', 'originUrl'].filter(key => engine.withoutAccess(byId('source-' + key).value) !== null);
    if (area.hidden === !fields.length) return;
    area.hidden = !fields.length;
    area.replaceChildren(...(fields.length ? [node('p', '주소에 접속용 토큰이나 서명이 들어 있습니다. 결과 파일이나 작업 파일을 받은 사람도 이 주소로 자료를 열 수 있습니다. 뺀 주소로도 열리는지 확인하세요.'),
      button('토큰과 서명을 뺀 주소로 바꾸기', () => {
        const before = documentDetails();
        for (const key of ['url', 'originUrl']) {
          const field = byId('source-' + key), open = openAddress(field.value);
          if (open === field.value) continue;
          field.value = open;
          typedDocumentFields.add(key);
        }
        // It is the same document, so its page number and its details stay as they were checked.
        if (detailsFrom?.details.every((value, i) => value === before[i])) detailsFrom = {...detailsFrom, details:documentDetails()};
        dirty = true;
        sourceDraftEdited();
        // The last message told of the token that is out now.
        message('source-status', '');
        byId('source-url').focus();
      })] : []));
  }
  // 'box' while the excerpt in the form is one that a button took from the text in the box, and
  // 'before' when that text is gone.
  let excerptFrom = '';
  // The words of the excerpt that the pasted text does not have, beside its closest line.
  function excerptNotes() {
    const text = joined(byId('document-text').value), excerpt = joined(byId('source-excerpt').value);
    if (measured || !text.trim() || !excerpt.trim() || excerptFrom === 'before') return [];
    // When a source with another address or version was taken from this text, the text is not the
    // document of this one.
    const letters = squeezed(text);
    const isOther = source => {
      if (source.id === editingId || !hasExcerpt(letters, source.excerpt)) return false;
      if (source.version.trim() !== byId('source-version').value.trim()) return true;
      try { return !sourceNotes.sameAddress(source, {...source, url:byId('source-url').value.trim()}); } catch { return false; }
    };
    if (!excerptFrom && sources.some(isOther)) return [];
    const short = line => '‘' + (line.length > 120 ? line.slice(0, 120).trimEnd() + '…' : line) + '’', found = sourceNotes.changedLines(excerpt, text, excerptFrom === 'box');
    return found.slice(0, 3).map(({line, closest}) => '‘원자료 본문’ 칸의 글에 없는 구절입니다 · ' + short(line) + ' 가장 가까운 줄 · ' + short(closest))
      .concat(found.length > 3 ? '그 밖에도 본문과 다른 줄이 더 있습니다.' : []);
  }
  function showExcerptNote() {
    const lines = excerptNotes();
    byId('excerpt-note').hidden = !lines.length;
    byId('excerpt-note').replaceChildren(...lines.map(line => node('p', line, 'verbatim')));
  }
  byId('source-excerpt').addEventListener('input', event => { if (!event.target.value.trim()) excerptFrom = ''; });
  byId('source-excerpt').addEventListener('change', showExcerptNote);
  function updateSourceDraftNote() {
    updateNextSearch();
    showAddressNote();
    const note = sourceDraftNote();
    const label = byId('source-draft-note');
    if (label.textContent !== note) label.textContent = note;
    byId('result-source-draft').hidden = !note;
  }
  function sourceDraftEdited() {
    if (sourceForRow && sourceForRow !== currentRow()?.articleBinding) clearSourceTarget();
    updateSourceDraftNote();
  }
  function clearSourceTarget() {
    sourceForRow = null;
    byId('source-save-link').hidden = true;
    byId('finding-for').hidden = true;
  }
  function targetSourceTo(row) {
    sourceForRow = row.articleBinding;
    const link = byId('source-save-link');
    link.textContent = (result.rows.indexOf(row) + 1) + '번 문장의 대조 자료로 추가';
    link.hidden = false;
    // The form is long, so the sentence stays beside it.
    byId('finding-for').hidden = measured;
    byId('finding-title').textContent = (result.rows.indexOf(row) + 1) + '번 문장의 근거를 찾고 있습니다.';
    byId('finding-text').textContent = row.text;
  }
  byId('back-to-row').addEventListener('click', focusCase);
  function clearSourceForm(reuse = {}) {
    clearSourceTarget();
    suggestedLocator = '';
    offerPdfLocation(null);
    offerParagraph('');
    sourcePdfHash = '';
    setLocationReview(false);
    editingId = null;
    detailsFrom = null;
    excerptFrom = '';
    byId('source-form').reset();
    showExcerptNote();
    fillDocumentFields(reuse);
    byId('source-form-title').textContent = '원자료 추가';
    byId('source-save').textContent = '자료 추가';
    byId('source-cancel').hidden = true;
    updateSourceDraftNote();
  }
  function pickedSources(list) {
    return [...byId(list).querySelectorAll('input:checked')].map(input => input.value);
  }
  // Fields of a part that is not on the page are left out.
  function decisionDraft() {
    const row = currentRow(), quote = (id, text = row?.text) => quoteIn(text, byId(id).value);
    return {
      status: byId('verdict').value, reason: byId('reason').value,
      sourceIds: pickedSources('row-sources'),
      factSpan: quote('fact-span'), opinionSpan: quote('opinion-span'),
      contentStatus: byId('content-status').value,
      contentSourceIds: byId('content-sources-part').hidden ? [] : pickedSources('content-sources'),
      contentReason: byId('content-reason').value,
      contentChecked: byId('content-checked').checked,
      ...(!byId('reported-part').hidden && {reportedFactChecked: byId('reported-checked').checked}),
      ...(!byId('record-check').hidden && {contentRecordChecked: byId('record-checked').checked}),
      // The correction of a recorded verdict keeps its letters, or a tick alone would change the record.
      correction: byId('verdict').value === 'contradicted' ? quote('correction', [row?.text, row?.receipt?.correction].join('\n')).trim() : '',
      correctionChecked: byId('verdict').value === 'contradicted' && byId('correction-checked').checked,
      acknowledged: byId('acknowledged').checked
    };
  }
  // A fact that somebody tells needs a source for the words and another one for what they say.
  function updateReportedPart() {
    const row = currentRow(), list = byId('content-sources-part');
    const isFact = ['fact', 'mixed'].includes(byId('verdict').value) && !!row, needed = isFact && engine.reportsSpeech(row.text);
    // 군 통계에 따르면 … needs one source. An older verdict on it can hold two, and the second one stays
    // in sight for as long as it is ticked, or the part would vanish under the hand that takes the tick away.
    const second = pickedSources('content-sources').length > 0;
    const reported = needed || isFact && (second || byId('reported-part').contains(document.activeElement)) && engine.citesRecord(row.text);
    // Moving the list takes the focus out of it, so it moves only to another part.
    if (byId('reported-part').contains(list) !== reported) {
      if (reported) byId('reported-hint').after(list);
      else byId('content-details').before(list);
    }
    const records = reported ? sources.filter(source => pickedSources('content-sources').includes(source.id) && engine.needsRecordCheck(source)) : [];
    byId('record-ack').textContent = records.length ? records.map(source => '‘' + (source.title || source.id) + '’').join(', ') +
      ' 자료에 말한 사람이나 발표가 나옵니다. 말을 다시 전한 글이 아니라 사실을 직접 적은 기록임을 확인했습니다.' : '';
    byId('reported-part').hidden = !reported;
    byId('record-check').hidden = !records.length;
    byId('reported-checked').required = needed || reported && second;
    byId('record-checked').required = records.length > 0;
    byId('verdict').setAttribute('aria-describedby', (byId('no-fact').hidden ? '' : 'no-fact ') + (reported ? 'verdict-help reported-hint' : 'verdict-help'));
    return reported;
  }
  // Figures of a sentence that the excerpts of these sources do not hold. This is advice beside a
  // verdict: nothing is stored, and no option or tick depends on it.
  const numberReasons = {
    missing: '선택한 발췌에서 찾지 못한 수치', direction: '발췌와 부호나 증감 방향이 다른 수치', 'other-item': '다른 항목·연도 옆에 있는 수치',
    unit: '발췌에 다른 단위로 적힌 수치', label: '발췌에 다르게 적힌 번호', 'no-year': '발췌에 적혀 있지 않은 연도',
    'other-year': '발췌의 다른 해 값과 맞는 수치'
  };
  const checkedNumbers = new Map(), checkedSpeakers = new Map();
  // 지난해 and 올해 count from this year. The timed studies and the blind review have no date.
  const articleYear = () => asksViews() ? engine.articleYear(byId('article-date').value) : null;
  const excerptsOf = ids => sources.filter(source => ids.includes(source.id)).map(source => source.excerpt);
  function numberCheck(row, ids) {
    const excerpts = excerptsOf(ids);
    const year = articleYear();
    const key = JSON.stringify([row.text, excerpts, year]);
    if (!checkedNumbers.has(key)) checkedNumbers.set(key, engine.numberCheck(row.text, excerpts, year ? byId('article-date').value : undefined));
    return checkedNumbers.get(key);
  }
  const numberAdvice = '이것만으로 틀렸다고 할 수는 없습니다. 같은 항목의 수치와 증감 방향을 원자료에서 확인하세요.';
  // '52억 원 - 47억 원 = 5억 원'. The result is the figure of the article, so the copy without the
  // article gives its place instead.
  function calculation({how}, place) {
    const [, steps] = how.match(/^(.+) [=≒] [^=≒]+$/u) || [];
    return '발췌로 계산한 값 · ' + (place ? place + ' · ' + (steps || '목록을 센 수') : how);
  }
  // `place` tells where a figure stands, for the copy without the article.
  function numberLines(row, ids, role, place) {
    if (measured) return [];
    const {unsupported, calculated} = numberCheck(row, ids);
    // Both years, so that the editor finds the value in the excerpt. The copy without the article
    // leaves out the years and the calculation, which ends with the figure.
    const words = place || (({text, year, found}) => text + (year ? '(문장은 ' + year + ', 발췌는 ' + found + ')' : ''));
    const missing = Object.entries(numberReasons).flatMap(([reason, name]) => {
      const entries = unsupported.filter(entry => entry.reason === reason), found = new Set(entries.map(words));
      const steps = new Set(place ? [] : entries.filter(entry => entry.how).map(entry => '발췌로 계산한 ' + entry.found + ' 값 · ' + entry.how));
      return found.size ? [name + ' · ' + [...found].join(', '), ...steps] : [];
    });
    const named = lines => lines.map(line => role ? role + ' · ' + line : line);
    return [...named(missing), ...(missing.length ? [numberAdvice] : []),
      ...named(calculated.map(entry => calculation(entry, place?.(entry))))];
  }
  const speakerAdvice = '기사가 말한 사람을 맞게 적었는지 원자료의 화자 표기를 확인하세요. 발췌에 빠진 발언이 있을 수도 있습니다.';
  // Quotations that the chosen minutes give to another speaker. Advice like the notes on figures.
  function speakerLines(row, ids, place) {
    if (measured) return [];
    const excerpts = excerptsOf(ids), key = JSON.stringify([row.text, excerpts]);
    if (!checkedSpeakers.has(key)) checkedSpeakers.set(key, engine.otherSpeakers(row.text, excerpts));
    const others = checkedSpeakers.get(key), words = place || (({text}) => '“' + text + '”');
    const named = [...new Set(others.map(other => other.label))].map(label => '발췌에서 ‘' + label + '’의 말로 적힌 인용 · ' +
      others.filter(other => other.label === label).map(words).join(', '));
    return named.length ? [...named, speakerAdvice] : [];
  }
  // Cited sources that repeat one original are no separate evidence.
  function copyLines(ids) {
    if (measured) return [];
    return sourceNotes.copies(sources.filter(source => ids.includes(source.id)), sources).map(({sources:group, by, original}) =>
      (by === 'text' ? '발췌문이 거의 같은 자료 ' : original ? '원문과 이를 옮긴 자료 ' : '같은 원문을 옮긴 자료 ') + group.length + '건 · ' + sourceNames(group) +
      (by === 'text' ? '. 같은 글을 옮긴 자료인지 확인하세요.' : '. 따로 확인한 근거 ' + group.length + '건으로 세지 마세요.'));
  }
  // What the dates say about one cited source: a later edition of it, and that it is newer than the article.
  function editionLines(source, citedIds) {
    if (measured) return [];
    const later = sourceNotes.laterEdition(source, sources, citedIds), dates = asksViews() && sourceNotes.laterThanArticle(source, byId('article-date').value);
    return [later && '같은 문서의 다른 판본이 있습니다 · ' + later,
      dates && '기사보다 날짜가 뒤인 자료입니다 · 기사 ' + dates.article + ', 자료 ' + dates.source + '. 기사를 쓸 때 볼 수 있던 내용인지 확인하세요.'].filter(Boolean);
  }
  // A transcript holds every figure that was said, so the two kinds of sources of speech are read apart.
  function numberNotes(row, {status, sourceIds, contentSourceIds = []}, place) {
    const speech = status === 'attribution' || contentSourceIds.length > 0 || engine.reportsSpeech(row.text);
    return [[...copyLines(sourceIds), ...speakerLines(row, sourceIds, place), ...numberLines(row, sourceIds, speech && '원발언', place)],
      [...copyLines(contentSourceIds), ...numberLines(row, contentSourceIds, '내용 근거', place)]];
  }
  function showNumberNotes() {
    const row = currentRow();
    const notes = row ? numberNotes(row, decisionDraft()) : [[], []];
    for (const [i, id] of ['number-notes', 'content-number-notes'].entries()) {
      byId(id).hidden = !notes[i].length;
      byId(id).replaceChildren(...notes[i].map(line => node('p', line)));
    }
    const cited = [...pickedSources('row-sources'), ...pickedSources('content-sources')];
    for (const area of document.querySelectorAll('.edition-note')) {
      const lines = editionLines(sources.find(source => source.id === area.dataset.sourceId), cited);
      area.hidden = !lines.length;
      area.replaceChildren(...lines.map(line => node('p', line, 'hint')));
    }
  }
  function editionNote(source) {
    const area = node('div', undefined, 'edition-note');
    area.dataset.sourceId = source.id;
    area.hidden = true;
    return area;
  }
  // Why 사실 확인 is not on offer, and which verdict to take. The first offer is the one that fits.
  function noFactNote({text, allowedStatuses}) {
    if (measured || allowedStatuses.includes('fact')) return '';
    const name = status => '‘' + byId('verdict').querySelector('[value=' + status + ']').textContent + '’', [first] = allowedStatuses;
    if (first === 'mixed') return '평가하는 말이 사실과 함께 있어 문장 전체를 ‘사실 확인’으로 기록할 수 없습니다. ' + name('mixed') + '을 고르고 두 구절을 나누세요.';
    if (first === 'opinion') return '평가하는 말이 있어 ‘사실 확인’은 고를 수 없습니다. ' + name('opinion') + '을 고르세요. 확인할 사실도 있으면 ' + name('mixed') + '을 고르세요.';
    const isSpeech = engine.reportsSpeech(text);
    // ‘2027년 경제정책방향’을 발표했다: the marks hold a title, and nobody is quoted.
    if (isSpeech && /[”’"'」』〉》]\s?[을를](?:\s|$)/u.test(text) && !/[”’"'」』](?:이?라?[고며는]|이?라면서)|[다라냐자까](?:고|며|면서|는)(?:\s|$)/u.test(text)) return '';
    return (isSpeech ? '전한 말을 사실 하나로 떼어 읽지 못해 ' : '의혹이나 혐의를 적은 문장이라 ') +
      '‘사실 확인’은 고를 수 없습니다. 누가 그렇게 말했는지 확인했으면 ' + name(first) + '을 고르세요.' +
      (!isSpeech && allowedStatuses.includes('partial') ? ' 문장에서 확인한 사실 구절만 있으면 ' + name('partial') + '를 고르세요.' : '');
  }
  // Before a verdict is chosen: which one fits words that somebody else said.
  function speechGuidance() {
    const row = currentRow();
    if (measured || !row?.allowedStatuses.includes('fact') || !engine.reportsSpeech(row.text)) return '';
    return '다른 사람의 말을 전하는 문장입니다. 그렇게 말했다는 것만 확인했으면 ‘발언자·인용 내용 확인’을 고르세요. ‘사실 확인’은 말한 내용이 맞는지까지 별도 자료로 확인했을 때 고릅니다.';
  }
  function updateGuidance() {
    const status = byId('verdict').value;
    const reported = updateReportedPart();
    byId('correction-part').hidden = status !== 'contradicted';
    const content = byId('content-status').value;
    byId('attribution-part').hidden = status !== 'attribution';
    byId('content-details').hidden = content === 'unverified';
    byId('content-conflict-note').hidden = content !== 'contradicted';
    byId('content-sources-part').hidden = !reported && (status !== 'attribution' || !['supported','contradicted'].includes(content));
    const contentAttestations = {opinion: '발언에 추가로 확인해야 할 사실 주장이 없는 의견·전망임을 확인했습니다.',
      supported: '원발언과 독립된 원자료를 직접 대조해 발언 안의 사실 주장을 확인했습니다.',
      contradicted: '발언 당시의 같은 대상·기간·단위를 다룬 독립 원자료에서 이 사실 주장 전체와 양립할 수 없는 내용을 확인하고, 판단 이유에 그 차이를 적었습니다.'};
    byId('content-ack').textContent = contentAttestations[content] || '';
    byId('mixed-parts').hidden = !['partial', 'mixed'].includes(status);
    byId('opinion-part').hidden = status !== 'mixed';
    byId('verdict-help').textContent = guidance[status] || speechGuidance() || '정치적 표현을 만났다면 사실 주장, 발언의 귀속, 글쓴이의 평가를 구분하세요.';
    byId('ack-text').textContent = attestations[status] || '문장의 범위와 판단 이유를 확인했습니다.';
    showNumberNotes();
  }
  function showSourceChoices(row, selectedIds) {
    const area = byId('row-sources');
    area.replaceChildren();
    byId('source-search').hidden = byId('source-search-label').hidden = !measured && !sources.length;
    if (!sources.length) area.append(node('p', '연결할 원자료를 먼저 추가하세요.', 'hint'));
    else if (row.sourceCaution) area.append(node('p', row.sourceCaution, 'callout'));
    const matches = new Map((row.sourceMatches || []).map(match => [match.id, match.reason]));
    const suggested = new Set(row.sourceIds || []);
    const ranks = new Map(row.sourceIds.map((id, i) => [id, i]));
    const sorted = [...sources].sort((a, b) => (ranks.get(a.id) ?? Infinity) - (ranks.get(b.id) ?? Infinity));
    for (const [index, source] of sorted.entries()) {
      const part = node('div', undefined, 'source');
      const label = node('label', undefined, 'source-line');
      const check = node('input');
      check.type = 'checkbox';
      check.value = source.id;
      check.checked = selectedIds.includes(source.id);
      label.append(check, node('span', (source.title || source.id) + ' · ' + source.version));
      if (suggested.has(source.id)) label.append(node('span', '대조 후보', 'badge'));
      const details = node('details');
      details.open = row.sourceCaution ? check.checked : source.id === row.sourceIds[0];
      details.append(node('summary', source.locator), sourceDetails(source, false));
      if (matches.has(source.id)) details.append(node('small', matches.get(source.id)));
      part.append(label);
      const caution = engine.filingSourceCaution(row.text, source);
      if (caution) {
        const note = node('p', caution, 'hint');
        note.id = 'filing-source-note-' + index;
        check.setAttribute('aria-describedby', note.id);
        part.append(note);
        if (check.checked) details.open = true;
        check.addEventListener('change', () => { if (check.checked) details.open = true; });
      }
      part.append(editionNote(source), sourceLink(source), details);
      area.append(part);
    }
    filterSources();
  }
  function filterSources() {
    const plain = text => joined(text).toLocaleLowerCase(), query = plain(byId('source-search').value.trim());
    // The notes beside a source are words of the page, and they name other sources.
    const words = el => [...el.childNodes].filter(part => !part.classList?.contains('edition-note')).map(part => part.textContent).join('');
    for (const el of byId('row-sources').children) {
      if (el.classList.contains('source')) el.hidden = !plain(words(el)).includes(query);
    }
  }
  function isOffered(status) {
    return [...byId('verdict').options].some(option => option.value === status && !option.disabled);
  }
  // Why the present rules refuse the verdict of an older file. Nothing is recorded here.
  function refusal(row) {
    try {
      engine.decide(row, row.priorDecision, sources);
      return '';
    } catch (err) { return ' ' + err.message; }
  }
  function priorNote(row, draft) {
    let note = row.reviewNote || (row.receipt ? '같은 원문과 원자료로 기록한 기존 판단입니다. 변경하려면 새로 확인해 기록하세요.' : '');
    if (draft?.afterEdit) note = draft.sourceLink
      ? '추가하거나 고친 자료로 원발언과 내용 근거가 같은 문서임이 드러나 이전 판단을 초안으로 옮겼습니다. 독립된 원자료로 내용을 확인한 뒤 다시 기록하세요.'
      : draft.sourceEdit
      ? '인용한 원자료를 수정해 이전 판단을 초안으로 옮겼습니다. 수정한 자료를 다시 대조한 뒤 기록하세요.'
      : draft.formerText && joined(draft.formerText) === joined(row.text)
      ? '고쳤다가 되돌린 문장이라 이유와 자료만 초안으로 옮겼습니다. 판단은 새로 고르세요.'
      : draft.formerText
      ? '고친 문장이라 이전에 적은 이유와 자료만 초안으로 옮겼습니다. 고치기 전 문장은 ‘' + draft.formerText + '’입니다. 지금 문장을 대조해 판단을 새로 고르세요.'
      : measured
      ? '원문 수정 전의 판단을 초안으로 옮겼습니다. 이 구간과 주변 문맥은 같으며, 현재 기사를 대조한 뒤 다시 기록해야 합니다.'
      : '원문 수정 전의 판단을 초안으로 옮겼습니다. 이 문장은 그대로지만 앞뒤 문장은 달라졌을 수 있으니, 현재 기사를 대조한 뒤 다시 기록하세요.';
    if (draft?.speechRecovery === 'attribution') note = '원발언 자료와 귀속 판단 이유만 초안으로 불러왔습니다. 발언 속 사실은 명부·결산표·현장 기록 등 다른 원자료로 확인하세요.';
    if (draft?.speechRecovery === 'edited') note = '같은 발언을 다시 인용한 이전 내용 판정은 제외했습니다. 작성 중인 판단을 대조한 뒤 다시 기록하세요.';
    if (draft?.speechCatalogChanged) note += ' 자료 목록도 달라졌습니다. 추가·변경된 자료를 확인하세요.';
    if (draft?.oldFile) note += ' 예전 파일에서 불러온 초안입니다. 지금 문장에 대해 적은 내용인지 확인하세요.';
    const {recorded} = draft || {};
    if (labels[recorded?.status] && typeof recorded.reason === 'string') note += ' 고치기 전에 기록한 판단은 ‘' + labels[recorded.status] + '’, 이유는 ‘' + recorded.reason + '’입니다.';
    const {status} = draft || row.receipt || row.priorDecision || {};
    if (!draft && row.priorDecision && isOffered(status)) note += refusal(row);
    if (labels[status] && !isOffered(status)) note += ' 전에 고른 판단은 ‘' + labels[status] + '’입니다. 이 문장에서는 고를 수 없으니 판단을 새로 고르세요. 적어 둔 이유와 자료는 남아 있습니다.';
    return note;
  }
  // The sources to look at before the mark is cleared.
  function showMark(row) {
    const list = isMarked(row) ? engine.markedSources(article, sources, row) : null;
    byId('marked-part').hidden = !list;
    const area = byId('marked-sources');
    area.replaceChildren();
    if (!list) return;
    const items = ids => sources.filter(source => ids.includes(source.id)).map(source => {
      const item = node('details', undefined, 'source');
      item.append(node('summary', sourceSummary(source)), sourceDetails(source));
      return item;
    });
    const others = list.uncited.filter(id => !list.added.includes(id));
    if (list.added.length) area.append(node('p', '판단한 뒤에 추가한 자료', 'report-label'), ...items(list.added));
    if (others.length) {
      // A long list of old sources stays closed, so that the button is near the new ones.
      const rest = node('details');
      rest.open = !list.added.length;
      rest.append(node('summary', (list.added.length ? '인용하지 않은 다른 자료 ' : '이 판단에 인용하지 않은 자료 ') + others.length + '개'));
      if (!list.added.length) rest.append(node('p', '어느 자료가 달라졌는지, 빠진 자료가 있는지는 기록에 남지 않습니다.', 'hint'));
      rest.append(...items(others));
      area.append(rest);
    }
    if (!list.uncited.length) area.append(node('p', '판단할 때 있던 자료 가운데 지금 목록에서 빠진 자료가 있습니다.', 'report-label'));
  }
  // The jump is not animated, so reduced motion needs no rule of its own.
  function focusCase() {
    byId('row-heading').focus({preventScroll:true});
    byId('row-heading').scrollIntoView?.({block:'start'});
  }
  // The controls that a refused record is about, by the names in the decision.
  const refusedControls = {status:'verdict', reason:'reason', sourceIds:'row-sources', factSpan:'fact-span', opinionSpan:'opinion-span',
    contentStatus:'content-status', contentReason:'content-reason', contentChecked:'content-checked', contentSourceIds:'content-sources',
    contentRecordChecked:'record-checked', reportedFactChecked:'reported-checked', correction:'correction', correctionChecked:'correction-checked',
    acknowledged:'acknowledged'};
  function clearRefusal() {
    for (const control of byId('decision-form').querySelectorAll('[aria-invalid]')) {
      control.removeAttribute('aria-invalid');
      control.removeAttribute('aria-errormessage');
    }
    byId('decision-status').hidden = true;
    message('decision-status', '');
  }
  // The reason stands by the button, and the focus goes to the field. Where both do not fit in
  // the window, as with a long list of sources, the reason moves to the field.
  function showRefusal(text, field) {
    clearRefusal();
    message('review-status', '');
    const status = byId('decision-status'), part = byId(refusedControls[field] || 'verdict');
    // The first box that the search leaves in sight.
    const firstBox = () => [...part.querySelectorAll('input[type=checkbox]')].find(box => !box.closest('.source[hidden]'));
    if (field === 'sourceIds' && !firstBox()) {
      // The search hides every box that the reason is about.
      byId('source-search').value = '';
      filterSources();
    }
    const control = part.matches('input, select, textarea') ? part : firstBox() || byId('go-add-source');
    byId('record').parentElement.before(status);
    status.hidden = false;
    message('decision-status', text, true);
    if (control.id !== 'go-add-source') {
      control.setAttribute('aria-invalid', 'true');
      control.setAttribute('aria-errormessage', 'decision-status');
    }
    control.focus();
    const {top, bottom} = status.getBoundingClientRect();
    if (top >= 0 && bottom <= window.innerHeight) return;
    (part === control ? control.closest('label') || control : part).before(status);
    status.scrollIntoView?.({block:'nearest'});
  }
  function showTickNote(text = '') {
    byId('ack-note').hidden = !text;
    byId('ack-note').textContent = text;
  }
  // The last message about one sentence. It does not stay when the editor opens another one.
  let shownId = null, rowMessage = '';
  function tellOfRow(text) {
    rowMessage = text;
    message('review-status', text);
  }
  function showCase() {
    const row = currentRow();
    if (!measured && shownId !== currentId && rowMessage === byId('review-status').textContent) message('review-status', '');
    shownId = currentId;
    clearRefusal();
    showTickNote();
    if (sourceForRow && sourceForRow === row?.articleBinding) targetSourceTo(row);
    else if (sourceDraftIsDirty()) byId('source-save-link').hidden = byId('finding-for').hidden = true;
    else clearSourceTarget();
    updateNextSearch();
    byId('case').hidden = !row;
    if (!row) return;
    const index = result.rows.indexOf(row);
    byId('row-heading').textContent = '문장 ' + (index + 1) + ' · ' + rowLabel(row) + (row.positions.length > 1 ? ' · 연속 반복 ' + row.positions.length + '곳' : '');
    byId('row-text').textContent = row.text;
    byId('row-text').scrollTop = 0;
    byId('row-context').textContent = row.context || row.text;
    byId('document-query').value = row.text;
    clearSearchContext();
    byId('finder-results').replaceChildren();
    message('finder-status', '');
    byId('row-hints').replaceChildren(...row.hints.map(hint => node('li', hint)));
    const savedDraft = drafts.get(row.id);
    const values = savedDraft || row.receipt || row.priorDecision || row.attributionDraft || {};
    for (const option of byId('verdict').options) {
      option.disabled = !!option.value && !row.allowedStatuses.includes(option.value);
    }
    const noFact = noFactNote(row);
    byId('no-fact').textContent = noFact;
    byId('no-fact').hidden = !noFact;
    byId('prior-note').textContent = priorNote(row, savedDraft);
    showMark(row);
    byId('verdict').value = isOffered(values.status) ? values.status : '';
    byId('reason').value = values.reason || '';
    byId('fact-span').value = values.factSpan || '';
    byId('opinion-span').value = values.opinionSpan || '';
    byId('correction').value = values.correction || '';
    byId('content-status').value = values.contentStatus || 'unverified';
    byId('content-reason').value = values.contentReason || '';
    byId('content-checked').checked = savedDraft?.contentChecked === true;
    byId('reported-checked').checked = savedDraft?.reportedFactChecked === true;
    byId('record-checked').checked = savedDraft?.contentRecordChecked === true;
    byId('content-sources').replaceChildren(...sources.map((s, index) => {
      const item = node('div', undefined, 'source');
      const label = node('label', undefined, 'source-line');
      const input = node('input');
      input.type = 'checkbox';
      input.value = s.id;
      input.checked = (values.contentSourceIds || []).includes(s.id);
      label.append(input, node('span', sourceSummary(s)));
      const details = node('details');
      details.append(node('summary', '근거 위치와 발췌 보기'), sourceDetails(s, false));
      item.append(label);
      const caution = !measured && engine.retoldSpeechCaution(s);
      if (caution) {
        const note = node('p', caution, 'hint');
        note.id = 'content-source-note-' + index;
        input.setAttribute('aria-describedby', note.id);
        item.append(note);
      }
      item.append(editionNote(s), sourceLink(s), details);
      return item;
    }));
    byId('correction-checked').checked = savedDraft?.correctionChecked === true;
    byId('source-search').value = '';
    showSourceChoices(row, values.sourceIds || []);
    byId('acknowledged').checked = savedDraft?.acknowledged === true;
    updateGuidance();
  }
  function rowLabel(row) {
    return row.draftPending ? '판단 작성 중' : labels[row.status] + markText(row);
  }
  // Whether the chosen list shows this sentence. The one that is being edited stays in it.
  function isListed(row) {
    const filter = byId('row-filter').value;
    if (filter === 'marked') return isMarked(row) || (row.id === currentId && !!row.draftPending);
    return filter === 'all' || isOpen(row);
  }
  // The next marked sentence, or the full list on the same sentence after the last one.
  function nextMarked(row) {
    const index = result.rows.indexOf(row);
    const next = [...result.rows.slice(index + 1), ...result.rows.slice(0, index)].find(isMarked);
    if (!next) byId('row-filter').value = 'all';
    return (next || row).id;
  }
  function reviewRow(row) {
    if (currentId === row.id) {
      focusCase();
      return;
    }
    if (!isListed(row)) byId('row-filter').value = 'all';
    currentId = row.id;
    showQueue(true);
  }
  function reviewAction(row, number) {
    const actions = node('div', undefined, 'actions compact');
    actions.append(button(number + '번 문장 검토 열기', () => reviewRow(row)));
    return actions;
  }
  function openConflictEvidence(id) {
    const part = byId('report-evidence-' + id);
    if (!part) return;
    const row = result.rows.find(item => item.id === id);
    if (row?.context && row.context !== row.text && !part.querySelector('.conflict-context')) {
      const context = node('div', undefined, 'conflict-context');
      context.append(node('small', '기사 앞뒤 문맥'), node('blockquote', row.context));
      part.querySelector('.verbatim').after(context);
    }
    for (const evidence of part.querySelectorAll('details[data-conflict-evidence]')) evidence.open = true;
    part.focus();
  }
  function showQueue(focus = false, keepForm = false) {
    const previousId = currentId;
    const list = byId('row-list');
    list.replaceChildren();
    const visible = result.rows.filter(isListed);
    if (!visible.some(row => row.id === currentId)) currentId = visible[0]?.id || null;
    for (const row of visible) {
      const index = result.rows.indexOf(row);
      const item = node('li');
      const pick = button('', () => reviewRow(row));
      pick.className = 'row-button';
      pick.setAttribute('aria-current', String(currentId === row.id));
      pick.append(node('strong', (index + 1) + ' · ' + rowLabel(row)), document.createTextNode(row.text.length > 60 ? row.text.slice(0, 60) + '…' : row.text));
      item.append(pick);
      list.append(item);
    }
    byId('queue-empty').hidden = !!visible.length;
    if (!keepForm || previousId !== currentId) showCase();
    else if (currentRow()) {
      const row = currentRow();
      byId('row-heading').textContent = '문장 ' + (result.rows.indexOf(row) + 1) + ' · ' + rowLabel(row);
      byId('prior-note').textContent = priorNote(row, drafts.get(row.id));
      showMark(row);
    }
    if (focus && currentId) focusCase();
  }
  function resultScope() {
    if (!result.rows.length) return '검토할 문장이 없습니다.';
    const marked = markCount().length ? ' 자료가 추가되거나 바뀐 뒤 다시 보지 않은 판단이 ' + result.sourcesChangedCount + '개 있습니다.' : '';
    if (result.complete) return '모든 검토 항목의 판단을 기록했습니다. 항목별 확인 범위와 근거를 확인하세요.' + marked;
    return '추가 확인이 필요한 검토 항목은 ' + result.pendingCount + '개입니다.' + (result.contentUnverifiedCount
      ? ' 이 중 ' + result.contentUnverifiedCount + '개는 발언 사실을 확인했고, 발언 내용의 검증이 남았습니다.' : '') + marked;
  }
  const revisionInputs = new Map();
  function selectedRevisions() {
    return [...revisionInputs].filter(([input]) => input.checked).map(([, choice]) => choice);
  }
  function updateRevisionPreview() {
    const preview = byId('revision-preview');
    const selected = selectedRevisions();
    byId('download-revision').disabled = !selected.length;
    byId('revision-count').textContent = '정정 문구가 있는 ' + revisionInputs.size + '곳 중 ' + selected.length + '곳 선택';
    preview.hidden = !selected.length;
    byId('revision-preview-text').textContent = selected.length && preview.open
      ? window.JournalRevisionDraft.apply(result, selected) : '';
  }
  function showRevisions() {
    const panel = byId('revision-draft');
    const list = byId('revision-choices');
    const keys = new Set(selectedRevisions().map(choice => choice.binding + '/' + choice.start));
    revisionInputs.clear();
    list.replaceChildren();
    message('revision-status', '');
    const choices = blindReview || parameters.has('study') || !articleIsCommitted() ? [] : window.JournalRevisionDraft.proposals(result);
    panel.hidden = !choices.length;
    if (!choices.length) {
      panel.open = false;
      byId('revision-preview').open = false;
      updateRevisionPreview();
      return;
    }
    const rows = new Map(result.rows.map((row, i) => [row.id, {row, number:i + 1}]));
    for (const choice of choices) {
      const {row, number} = rows.get(choice.rowId);
      const item = node('div', undefined, 'source');
      const label = node('label', undefined, 'check-line');
      const input = node('input');
      input.type = 'checkbox';
      input.checked = keys.has(choice.binding + '/' + choice.start);
      revisionInputs.set(input, choice);
      const repeated = row.positions.length > 1;
      const occurrence = repeated ? ' · ' + row.positions.length + '곳 중 ' +
        (row.positions.findIndex(position => position.start === choice.start) + 1) + '번째' : '';
      label.append(input, document.createTextNode('구간 ' + number + occurrence + markText(row)));
      const original = node('p', '원문 · ', 'verbatim');
      if (repeated) original.append(result.article.slice(Math.max(0, choice.start - 50), choice.start));
      original.append(node('mark', choice.original));
      if (repeated) original.append(result.article.slice(choice.end, choice.end + 50));
      const evidence = node('details');
      evidence.append(node('summary', '정정의 근거와 판단 이유'));
      evidence.ontoggle = () => {
        if (!evidence.isConnected || !evidence.open || evidence.childElementCount > 1) return;
        evidence.append(node('p', row.receipt.reason));
        for (const id of row.receipt.sourceIds) evidence.append(sourceDetails(sources.find(s => s.id === id)));
      };
      item.append(label, original, node('p', '수정 · ' + choice.replacement, 'verbatim'), evidence);
      list.append(item);
    }
    updateRevisionPreview();
  }
  byId('revision-choices').addEventListener('change', () => {
    message('revision-status', '');
    updateRevisionPreview();
  });
  byId('revision-preview').addEventListener('toggle', updateRevisionPreview);
  byId('download-revision').addEventListener('click', () => {
    if (blindReview || parameters.has('study') || !articleIsCommitted()) return;
    try {
      const text = window.JournalRevisionDraft.apply(result, selectedRevisions());
      const packet = {...workspace.independentInput(currentWork()), article:text, articleDraft:text};
      download(JSON.stringify(packet, null, 2), fileName('journal-revision-draft.json', '수정본', text), 'application/json');
      message('revision-status', '수정본 작업 파일 내려받기를 요청했습니다. 이 파일을 새 창에서 열어 바뀐 기사와 원자료를 대조하세요.');
    } catch (err) { message('revision-status', err.message, true); }
  });
  // Three optional questions. The answers are the editor's own words: nothing is detected or suggested.
  const viewFields = ['affected', 'absent', 'source'];
  let viewsSkipped = false;
  function readViews(saved) {
    const text = key => typeof saved?.[key] === 'string' ? saved[key] : '';
    return {...Object.fromEntries(viewFields.map(key => [key, text(key)])), skipped:saved?.skipped === true};
  }
  function currentViews() {
    return {...Object.fromEntries(viewFields.map(key => [key, byId('views-' + key).value])), skipped:viewsSkipped};
  }
  function hasViews(views = currentViews()) {
    return views.skipped || viewFields.some(key => views[key].trim());
  }
  function setViews(views) {
    for (const key of viewFields) byId('views-' + key).value = views[key];
    viewsSkipped = views.skipped;
    // Answers stay in sight. Without any, the one line of the section asks, and the sentences come first.
    byId('missing-views').open = !viewsSkipped && hasViews(views);
  }
  // The two editors of a blind review are not asked, so their files hold no answers to lose.
  // The timed studies keep the steps that they were measured with. The same goes for the date.
  const asksViews = () => !blindReview && !measured;
  function viewLines() {
    if (!asksViews()) return [];
    const views = currentViews();
    if (!hasViews(views)) return ['빠진 관점 · 답하지 않음'];
    if (views.skipped) return ['빠진 관점 · 건너뜀'];
    return ['빠진 관점', ...viewFields.map(key =>
      byId('views-' + key).labels[0].textContent + ' ' + (views[key].trim() || '답하지 않음'))];
  }
  function showViews() {
    byId('missing-views').hidden = byId('article-date-part').hidden = !asksViews();
    byId('views-state').textContent = viewsSkipped ? '· 건너뜀' : '';
    byId('answer-views').hidden = !asksViews() || hasViews();
    showSummary();
  }
  function askViews() {
    byId('missing-views').open = true;
    byId('missing-views').firstElementChild.focus({preventScroll:true});
    byId('missing-views').scrollIntoView?.({block:'start'});
  }
  byId('missing-views').addEventListener('input', () => {
    dirty = true;
    viewsSkipped = false;
    showViews();
  });
  // Opening the section again takes the skip back, so kept answers count again.
  byId('missing-views').addEventListener('toggle', () => {
    if (!viewsSkipped || !byId('missing-views').open) return;
    dirty = true;
    viewsSkipped = false;
    showViews();
  });
  byId('skip-views').addEventListener('click', () => {
    dirty = true;
    setViews({...currentViews(), skipped:true});
    showViews();
    // The button is gone now, and the sentences are next.
    if (byId('case').hidden) byId('missing-views').firstElementChild.focus();
    else focusCase();
  });
  byId('answer-views').addEventListener('click', askViews);
  // '2, 5~7번' for the sentences 2, 5, 6 and 7.
  function rowNumbers(rows, all = result.rows) {
    const runs = [];
    for (const number of rows.map(row => all.indexOf(row) + 1).sort((a, b) => a - b)) {
      if (runs.at(-1)?.at(-1) === number - 1) runs.at(-1).push(number);
      else runs.push([number]);
    }
    return runs.map(run => run.length > 2 ? run[0] + '~' + run.at(-1) : run.join(', ')).join(', ') + '번';
  }
  // The notes on figures of a recorded verdict, worked out once for a year of the article. A row
  // lives as long as its report.
  let noteLines = new WeakMap(), countedYear = null;
  // The notes on sources from after the article that the results show. They also rest on its date.
  const laterSources = () => asksViews() ? JSON.stringify(sources.map(source => sourceNotes.laterThanArticle(source, byId('article-date').value))) : '';
  let laterShown = '';
  function recordedNotes(row) {
    const year = articleYear();
    if (countedYear !== year) [countedYear, noteLines] = [year, new WeakMap()];
    if (!noteLines.has(row)) noteLines.set(row, row.receipt ? numberNotes(row, row.receipt).flat() : []);
    return noteLines.get(row);
  }
  function unplacedCounts() {
    return [['이전 판단', unplaced.receipts], ['작성 중이던 판단', unplaced.drafts], ['기사 평가', unplaced.ratings]]
      .filter(([, count]) => count).map(([name, count]) => name + ' ' + count + '개').join(', ');
  }
  // The summary is made of parts with a title, counts and items. An item is a list of lines.
  // `ranges` holds the places of the sentences for the copy without the article, which has no title.
  function articlePart(ranges) {
    const title = firstLine(article);
    return {items:[...(title && !ranges ? [['첫 줄 · ' + title]] : []),
      ...(asksViews() ? [['기사 날짜 · ' + (byId('article-date').value.trim() || '적지 않음')]] : [])]};
  }
  // Each sentence stands in one count, so the counts add up to the number of sentences.
  function countPart(corrected, conflicts, open) {
    const {rows} = result;
    const told = status => rows.filter(row => row.status === 'attribution' && row.receipt.contentStatus === status);
    const counts = [
      {name:'사실 확인', count:result.confirmedCount},
      {name:'발언과 내용 확인', count:result.contentSupportedCount, seldom:true, rows:told('supported'),
        meaning:'그렇게 말했다는 것과 말한 내용을 서로 다른 자료로 확인했습니다.'},
      {name:'발언만 확인', count:result.contentOpinionCount, rows:told('opinion'),
        meaning:'그렇게 말했다는 것만 확인했습니다. 말한 내용은 의견이나 전망입니다.'},
      {name:'발언 내용 충돌', count:result.contentContradictedCount, seldom:true, rows:told('contradicted'),
        meaning:'말은 그대로 옮겼지만 말한 내용이 원자료와 어긋납니다.'},
      // Its label tells it from the verdict ‘일부 확인 · 나머지 보류’, which stays open.
      {name:'일부만 확인', label:labels.mixed, count:result.mixedCount, rows:rows.filter(row => row.status === 'mixed'),
        meaning:'사실을 적은 부분만 확인했습니다. 나머지는 의견이나 평가입니다.'},
      {name:'정정', count:corrected.length},
      {name:'원자료와 충돌', count:conflicts.length, seldom:true},
      {name:'의견', count:result.opinionCount},
      {name:'확인할 주장 없음', count:result.noClaimCount || 0},
      {name:'남은 문장', count:open.length}
    ];
    return {title:'문장 ' + rows.length + '개',
      counts:counts.filter(entry => entry.count || !entry.seldom).map(({name, label, count}) => name + (label ? '(' + label + ')' : '') + ' ' + count),
      items:[...counts.filter(entry => entry.meaning && entry.count).map(entry => [entry.name + ' (' + rowNumbers(entry.rows) + ') · ' + entry.meaning]),
        ...(rows.every(row => row.status === 'pending') ? [['아직 확인한 문장이 없습니다.']] : [])]};
  }
  function summaryHead(row, ...more) {
    const repeated = row.positions.length > 1 ? ['원문 ' + row.positions.length + '곳'] : [];
    return [rowNumbers([row]), ...more, ...repeated].join(' · ') + markText(row);
  }
  function summaryPlace(row, ranges) {
    return '원문 글자 위치 · ' + ranges[result.rows.indexOf(row)];
  }
  function conflictItem(row, ranges, line) {
    return [summaryHead(row), ranges ? summaryPlace(row, ranges) : '원문 · ' + row.text, line,
      ...row.receipt.sourceIds.map(id => '근거 · ' + sourceSummary(sources.find(source => source.id === id)))];
  }
  function correctionPart(corrected, ranges) {
    return {title:'정정 ' + corrected.length + '개', items:[
      ['바꿀 문구까지 원자료와 대조한 문장입니다. 기사에 반영했다는 뜻은 아니어서 아래 ‘추가 확인’ 개수에도 들어 있습니다.'],
      ...corrected.map(row => conflictItem(row, ranges, '수정 문구 · ' + row.receipt.correction))]};
  }
  // The verdict is finished, as in the rate of finished verdicts. The article is what remains to be changed.
  function conflictPart(conflicts, ranges) {
    return {title:'원자료와 충돌 ' + conflicts.length + '개', items:[
      ['원자료와 어긋난다고 판단했고, 바꿀 문구는 적지 않은 문장입니다. 판단은 끝났지만 기사를 고쳐야 하므로 아래 ‘추가 확인’ 개수에도 들어 있습니다.'],
      ...conflicts.map(row => conflictItem(row, ranges, '판단 이유 · ' + row.receipt.reason))]};
  }
  function ratingPart() {
    const {bias, saved} = rubric.evaluate(result, sources, articleAssessment);
    const severe = bias.items.filter(({rating}) => rating?.level >= 2);
    return severe.length && {title:'기사 평가에서 2단계 이상 ' + severe.length + '개', items:severe.map(({id, title, rating}) =>
      [title + ' · ' + rating.level + '단계 · ' + rubric.severityLabels[rating.level] + (saved.sourcesChanged?.includes(id) ? ' · ' + rubricUI.changedLabel : '') +
        ' · 기사 구절 ' + rowNumbers(result.rows.filter(row => row.id === rating.rowId)) + ' · 판단 이유 · ' + rating.reason])};
  }
  function openPart(open, ranges) {
    const judged = open.filter(row => row.status !== 'pending').map(row => {
      const lines = [summaryHead(row, labels[row.status], ...(row.status === 'attribution' ? [contentLabels.unverified] : [])), ranges ? summaryPlace(row, ranges) : row.text];
      if (row.status === 'partial') lines.push('남은 구절 · ' + row.receipt.remainingSpans.map(span => reportExcerpt(row.text, span.trim(), !ranges)).join(' / '));
      return lines;
    });
    // The sentences without a verdict need only their numbers.
    const groups = [true, false].map(started => open.filter(row => row.status === 'pending' && !!row.draftPending === started));
    return {title:'남은 문장 ' + open.length + '개', items:[...(result.rows.some(row => row.status !== 'pending') ? [['아직 확인이 끝나지 않았습니다.']] : []), ...judged,
      ...groups.filter(rows => rows.length).map(rows => [rowLabel(rows[0]) + ' · ' + rowNumbers(rows)])]};
  }
  // What a reader needs first, in this order. The page and both text files print it, so they cannot differ.
  function resultSummary(ranges = null) {
    if (measured) return [];
    const corrected = result.rows.filter(row => row.receipt?.correction);
    const conflicts = result.rows.filter(row => row.status === 'contradicted' && !corrected.includes(row));
    const open = result.rows.filter(row => isOpen(row) && row.status !== 'contradicted');
    const [viewsTitle, ...answers] = viewLines();
    const [marked] = markCount();
    const [missing, misnamed] = [numberAdvice, speakerAdvice].map(advice => result.rows.filter(row => recordedNotes(row).includes(advice)));
    return [
      articlePart(ranges),
      countPart(corrected, conflicts, open),
      corrected.length && correctionPart(corrected, ranges),
      conflicts.length && conflictPart(conflicts, ranges),
      ratingPart(),
      open.length && openPart(open, ranges),
      viewsTitle && {name:'views', title:viewsTitle, items:answers.map(line => [line])},
      marked && {title:marked + ' · ' + rowNumbers(result.rows.filter(isMarked)),
        items:[['위 개수에 이미 들어 있는 문장입니다. 판단한 뒤에 자료가 추가되거나 바뀌었는데 아직 다시 보지 않았습니다.']]},
      misnamed.length && {title:'발췌에 다른 사람의 말로 적힌 인용이 있는 문장 ' + misnamed.length + '개 · ' + rowNumbers(misnamed),
        items:[['기사와 회의록의 화자가 다르게 읽힌 인용입니다. 이것만으로 틀렸다고 할 수는 없습니다. 어떤 인용인지는 아래 자세한 기록에 적었습니다.']]},
      missing.length && {title:'발췌에서 찾지 못한 수치가 있는 문장 ' + missing.length + '개 · ' + rowNumbers(missing),
        items:[['다른 항목·연도 옆에 있거나 다르게 적힌 수치도 셉니다. 이것만으로 틀렸다고 할 수는 없습니다. 어떤 수치인지는 아래 자세한 기록에 적었습니다.']]},
      unplaced && {title:'연결하지 못한 예전 기록 · ' + unplacedCounts(),
        items:[['파일을 저장한 뒤 문장을 나누는 방식이 바뀌어 지금 문장과 맞지 않습니다. 위 개수에는 들어 있지 않으며, 내용은 원래 파일에 남아 있습니다.']]}
    ].filter(Boolean);
  }
  function showSummary() {
    const parts = resultSummary(), views = byId('result-views');
    byId('result-summary').hidden = byId('records-title').hidden = !parts.length;
    views.replaceChildren();
    byId('summary-parts').replaceChildren(...parts.map(({name, title, counts, items}) => {
      const part = name === 'views' ? views : node('div');
      part.className = 'summary-part';
      if (title) part.append(node('h4', title, 'report-label'));
      if (counts) {
        const group = node('div', undefined, 'status-group');
        group.append(...counts.map(text => node('span', text)));
        part.append(group);
      }
      for (const lines of items) {
        const item = lines.length > 1 ? node('div', undefined, 'summary-item') : part;
        item.append(...lines.map(line => node('p', line, 'verbatim')));
        if (item !== part) part.append(item);
      }
      return part;
    }));
    if (!views.isConnected) byId('summary-parts').append(views);
  }
  function summaryLines(ranges) {
    const parts = resultSummary(ranges);
    return parts.length ? ['', '요약', ...parts.flatMap(({title, counts, items}) =>
      [...(title ? [title] : []), ...(counts ? [counts.join(' · ')] : []), ...items.flat(), '']), '자세한 기록'] : [];
  }
  // Which of the two kinds of sources of speech this one is.
  function sourceRole(r, id) {
    if (r.status !== 'attribution' && !r.reportedFactChecked) return '';
    return r.contentSourceIds?.includes(id) ? '내용 근거' : '원발언';
  }
  function checkedPart(r) {
    return r.status === 'mixed' ? '사실 구절의 내용' : '발언 내용';
  }
  function showAddressCaution() {
    const open = withAccess();
    byId('address-caution').hidden = !open.length;
    byId('address-caution-text').textContent = open.length ? '원자료 ' + open.length + '개의 주소에 접속용 토큰이나 서명이 들어 있습니다 · ' + sourceNames(open) +
      '. 그대로 넣으면 결과 파일을 받은 사람도 그 주소로 자료를 열 수 있습니다. 작업 파일에는 주소가 그대로 들어갑니다.' : '';
  }
  function showReport() {
    laterShown = laterSources();
    showRevisions();
    showAddressCaution();
    showViews();
    const rows = byId('report-rows');
    rows.replaceChildren();
    byId('result-tag').textContent = [result.complete ? '문장 검토 완료' : '추가 확인 필요', ...markCount()].join(' · ');
    byId('result-scope').textContent = resultScope();
    byId('coverage-limit').textContent = coverageLimit;
    byId('result-demo').hidden = !demo;
    byId('result-counts').replaceChildren(...[...statusCounts(), ...markCount()].map(text => node('span', text)));
    for (const [index, row] of result.rows.entries()) {
      const part = node('section', undefined, 'report-row');
      const label = node('p', (index + 1) + ' · ' + rowLabel(row) + (row.positions.length > 1 ? ' · 원문 ' + row.positions.length + '곳' : ''), 'report-label');
      part.id = 'report-evidence-' + row.id;
      label.id = 'report-label-' + row.id;
      part.setAttribute('aria-labelledby', label.id);
      part.tabIndex = -1;
      part.append(label, node('p', row.text, 'verbatim'));
      if (row.reviewNote && (!row.receipt || isMarked(row))) {
        const note = node('p', row.reviewNote, 'hint');
        note.id = 'report-note-' + row.id;
        part.setAttribute('aria-describedby', note.id);
        part.append(note);
      }
      if (row.receipt) {
        const r = row.receipt;
        if (r.status === 'partial') part.append(node('p', '사실 구절 · ' + r.factSpan), node('p', '남은 구절 · ' + r.remainingSpans.join(' / ')));
        if (r.status === 'mixed') part.append(node('p', '사실 구절 · ' + r.factSpan), node('p', '평가 구절 · ' + r.opinionSpan));
        if (r.status === 'attribution') {
          part.append(node('p', '발언 내용 · ' + contentLabels[r.contentStatus]));
          if (r.contentClaim) part.append(node('p', '내용을 대조한 인용 구간 · ' + r.contentClaim));
          if (r.contentReason) part.append(node('p', r.contentReason, 'hint'));
        }
        if (r.reportedFactChecked) part.append(node('p', checkedPart(r) + ' · ' + contentLabels.supported));
        if (r.correction) part.append(node('p', '근거와 대조한 수정 문구 · ' + r.correction));
        part.append(node('p', r.reason, 'hint'), node('small', '기록 시각 · ' + localTime(r.recordedAt)));
        const cited = [...r.sourceIds, ...(r.contentSourceIds || [])];
        for (const id of cited) {
          const s = sources.find(source => source.id === id);
          const detail = node('details');
          if (r.status === 'contradicted' || (r.status === 'attribution' && r.contentStatus === 'contradicted' && r.contentSourceIds.includes(id))) {
            detail.dataset.conflictEvidence = '';
          }
          detail.append(node('summary', [sourceRole(r, id), sourceSummary(s)].filter(Boolean).join(' · ')), sourceDetails(s, false));
          part.append(detail, ...editionLines(s, cited).map(line => node('p', line, 'hint')), sourceLink(s));
        }
        part.append(...recordedNotes(row).map(line => node('p', line, 'hint')));
      }
      if (!studyFrame) part.append(reviewAction(row, index + 1));
      rows.append(part);
    }
  }
  // Returns the ratings that a changed source took away.
  function refresh(keepForm = false, standardsDraft = null) {
    clearFieldCopy();
    result = presentReport();
    const before = shown;
    let dropped = [];
    shown = {report:result, sources};
    if (before && !measured && (articleAssessment || articleAssessmentDraft)) {
      ({assessment:articleAssessment, draft:articleAssessmentDraft, dropped} =
        rubric.carry(before, shown, articleAssessment, articleAssessmentDraft));
    }
    if (ratingsReturned && articleAssessmentDraft) articleAssessmentDraft = {...articleAssessmentDraft, binding:rubric.bind(result)};
    if (standardsDraft && !rubric.restoreDraft(result, sources, articleAssessmentDraft)) {
      // The new source went into a draft that hides a verdict, so the ratings wait for that verdict.
      // Adding it leaves the citations of the unfinished comparison intact.
      articleAssessmentDraft.entries.standards = {...standardsDraft, addedSourceBinding:rubric.bind(result)};
    }
    demo = demo || sources.some(isMock);
    byId('workspace').hidden = false;
    byId('demo-notice').hidden = !demo;
    byId('new-work').hidden = false;
    byId('undo-article').hidden = !earlier;
    const occurrences = result.rows.reduce((n, row) => n + row.positions.length, 0);
    byId('counts').textContent = ['원문 ' + occurrences + '곳', '검토 항목 ' + result.rows.length + '개',
      '추가 확인 ' + result.pendingCount + '개', ...markCount()].join(' · ');
    if (!keepForm) showSources();
    showQueue(false, keepForm);
    showReport();
    updateSourceDraftNote();
    renderArticleAssessment();
    return dropped;
  }
  function dimensionTitle(id) {
    return '‘' + rubric.dimensions.find(dimension => dimension.id === id).title + '’';
  }
  function droppedText(dropped) {
    return dropped.length ? ' 기사 평가에서 이 자료를 인용한 내용을 뺐습니다. 다시 평가할 항목 · ' + dropped.map(dimensionTitle).join(', ') : '';
  }
  function renderArticleAssessment() {
    if (studyFrame) return;
    showRatingPanel();
    rubricUI.render(byId('article-rubric'), result, sources, articleAssessment, value => {
      articleAssessment = value; dirty = true;
      showRatingPanel();
      showSummary();
    }, articleAssessmentDraft, value => {
      articleAssessmentDraft = value; dirty = true;
    }, reviewAction, openConflictEvidence, quoteIn);
  }
  // Rating the whole article is a task of its own. It stays folded until somebody uses it, and its
  // line keeps the count in sight. A blind review and the timed studies are there to rate.
  let ratingUsed = null;
  function showRatingPanel() {
    const {accuracy, saved, stale} = rubric.evaluate(result, sources, articleAssessment);
    const used = measured || !!blindReview || !!stale || !!saved || !!articleAssessmentDraft;
    if (used !== ratingUsed) byId('rating-panel').open = used;
    ratingUsed = used;
    byId('rating-state').textContent = '· 판정 완료 ' + accuracy.reviewed + '/' + accuracy.total + (used ? '' : ' · 편향은 평가하지 않음');
  }
  function openSourceTools(find) {
    byId('sources-panel').open = true;
    if (editingId) {
      if (sourceDraftIsDirty() && !confirm('수정 중인 원자료의 변경을 비우고 새 자료를 추가할까요? 취소하면 현재 수정을 계속할 수 있습니다.')) {
        byId('source-title').focus();
        return;
      }
      clearSourceForm();
      message('source-status', '새 원자료를 추가합니다.');
    }
    const row = currentRow();
    if (row) {
      const target = result.rows.indexOf(row) + 1;
      if (!sourceDraftIsDirty() || row.articleBinding === sourceForRow ||
          confirm('작성 중인 원자료 초안을 ' + target + '번 문장의 대조 자료로 연결할까요? 취소하면 초안을 그대로 유지합니다.')) {
        targetSourceTo(row);
      } else {
        byId('source-save-link').hidden = byId('finding-for').hidden = true;
        message('source-status', '원자료 초안을 유지했습니다. ' + target + '번 문장과 연결하지 않았습니다.');
      }
    }
    if (find) {
      byId('finder').open = true;
      byId('document-query').value = row?.text || '';
      clearSearchContext();
      if (row && byId('document-text').value.trim()) {
        findPassages();
        byId('find-passages').focus();
        return;
      }
      byId('finder-results').replaceChildren();
      message('finder-status', '');
    }
    byId(find ? 'document-text' : 'source-title').focus();
  }
  function resetWork(text, initialSources, initialReceipts, sample, tag = null, committed = true) {
    revisionInputs.clear();
    sourcePhrases.clear();
    checkedNumbers.clear();
    byId('share-article-url').value = '';
    byId('address-clean').checked = true;
    window.JournalSourceReader.clearLocal();
    // Clear transient text and decisions when opening a different workspace.
    articleAssessment = null;
    articleAssessmentDraft = null;
    ratingsReturned = false;
    article = text;
    hasCommittedArticle = committed;
    sources = initialSources;
    receipts = initialReceipts;
    demo = sample;
    blindReview = tag;
    drafts = new Map();
    unplaced = null;
    earlier = null;
    currentId = null;
    setViews(readViews());
    countUnsaved(0);
    byId('article-date').value = '';
    clearSourceForm();
    // The question before another work covers a corrected preview, too.
    dropJoined();
    setArticleDraft(text);
    showBlindNotice();
    window.JournalDocumentFile?.clear();
    byId('document-text').value = '';
    clearSearchContext();
    byId('finder-results').replaceChildren();
    byId('row-filter').value = 'open';
    byId('sources-panel').open = false;
    byId('finder').open = false;
    for (const id of ['file-status','source-status','review-status','result-status','finder-status','article-status']) message(id, '');
    refresh();
    byId('article-panel').open = false;
  }
  function hasWork() {
    return !!article || byId('article').value.trim().length > 0 || sources.length > 0 || hasViews() ||
      byId('article-date').value.trim().length > 0;
  }
  // The first line of an article for a question, without marks that could turn the line around.
  const quotedLine = text => '‘' + (firstLine(text).replace(/[\p{Cc}\p{Cf}]/gu, '') || '본문 없음') + '’';
  function canReplace(next = '') {
    return !hasWork() && !isEdited(joinOffer) || confirm(['현재 화면의 작업을 교체할까요? 계속할 작업은 먼저 파일로 저장하세요.',
      ...(measured ? [] : ['지금 작업 · ' + quotedLine(currentArticleDraft() || article), next])].filter(Boolean).join('\n'));
  }

  // The pairs of letters beside each other, and the share of them that two sentences have in common.
  function letterPairs(text) {
    const letters = [...squeezed(text)];
    return new Set(letters.slice(1).map((letter, i) => letters[i] + letter));
  }
  const commonShare = (a, b) => 2 * [...a].filter(pair => b.has(pair)).length / (a.size + b.size || 1);
  // What a sentence is recognised by. A figure has all its digits and the letter after it: 30대, 4.1%, 5만4000톤.
  const digits = String.raw`\d[\d,.]*(?:[조억만천]\s?\d[\d,.]*)*`;
  const [figureText, figureName, partText] = [digits, digits + '\\D?', '(?:' + digits + '|\\S)\\s*'].map(text => new RegExp(text, 'gu'));
  const traits = (row, at) => ({row, at, text:joined(row.text), letters:letterPairs(row.text), words:letterPairs(row.text.replace(figureText, '')),
    figures:squeezed(row.text).match(figureName) || [], parts:joined(row.text).match(partText) || []});
  // How many parts two sentences have in common at the beginning.
  function commonStart(old, now) {
    const end = now.parts.findIndex((part, i) => part.trim() !== old.parts[i]?.trim());
    return end < 0 ? now.parts.length : end;
  }
  // An amount is no name: 1,234명, 24명이, 24명 중에. It may have been exchanged itself. 30대는 may be either.
  const isAmount = phrase => /\d(?:[,.조억만천]|\S{0,2}(?:(?:\s\S)?[은는이가을를의]|\s\S에)\s)/u.test(phrase);
  // The whole phrase from a place on, if it can name the sentence: 30대 실업률은, 3층에서, 김 의원은. A quotation is no name.
  function nameAfter(parts, from) {
    const phrase = parts.slice(from).join('').match(/^.*?(?:[은는이가을를에]|에서)\s/su)?.[0] || '';
    if (!phrase || isAmount(phrase) && !/[은는]\s$/u.test(phrase)) return '';
    return /[“"][^”"]*$/u.test(parts.slice(0, from).join('') + phrase) ? '' : phrase;
  }
  // The two names at the first difference: 동구 인구는, 서구 인구는. With another particle or a phrase put before it the name is the same.
  function newNames(old, now, from) {
    const names = [old, now].map(({parts}) => nameAfter(parts, from));
    return names.every(name => name && !/^(?:.|에서)\s$/u.test(name)) && !now.text.includes(names[0]) && !old.text.includes(names[1]) ? names : null;
  }
  // What two sentences have in common: letters, words without figures, figures and the beginning up to the first difference.
  function likeness(old, now) {
    const letters = commonShare(old.letters, now.letters), share = commonShare(old.words, now.words);
    if (Math.max(letters, share) < 0.3) return [];
    // A figure stays in its place, or in its order when another one was put in or taken out.
    const placed = old.figures.length === now.figures.length, words = [...old.words].filter(pair => now.words.has(pair));
    let next = 0;
    const figures = old.figures.filter((figure, i) => {
      const at = placed ? i : now.figures.indexOf(figure, next);
      if (now.figures[at] !== figure) return false;
      next = at + 1;
      return true;
    });
    const end = commonStart(old, now);
    return [{old, now, letters, share, words, figures, start:now.parts.slice(0, end), names:newNames(old, now, end),
      corrections:old.figures.length - figures.length + (share < 1)}];
  }
  // What a pair has that its rival for the same sentence has not: words, a figure, a whole phrase before the first difference.
  function lead(pair, rival) {
    const has = kind => pair[kind].some(item => !rival[kind].includes(item));
    const phrase = nameAfter(pair.start, rival.start.length), word = has('words');
    return {word, words:word && pair.share > rival.share, figure:has('figures'), phrase:!!phrase, name:!!phrase && !isAmount(phrase)};
  }
  function grouped(items, key) {
    const groups = new Map();
    for (const item of items) groups.set(key(item), [...(groups.get(key(item)) || []), item]);
    return groups;
  }
  // Where each sentence of the present article stands in the next one.
  function matchRows(nextRows) {
    const places = new Map(), taken = new Set();
    const put = (old, now) => { places.set(old, now); taken.add(now); };
    const left = () => [result.rows.filter(row => !places.has(row)), nextRows.filter(row => !taken.has(row))];
    const join = key => {
      const [before, after] = left().map(rows => grouped(rows, key));
      for (const [name, rows] of before) {
        const target = after.get(name) || [];
        // As many as before stand in the order that they had.
        if (rows.length === target.length && (!measured || rows.length === 1)) rows.forEach((row, i) => put(row, target[i]));
      }
    };
    // Only the neighbours tell apart sentences with the same text.
    join(row => JSON.stringify([joined(row.text), joined(row.context), row.positions.length]));
    if (measured) return {places, edited:new Set()};
    join(row => joined(row.text));
    // What is left was edited, removed or added. An edited sentence keeps most of its letters.
    // The same text here means places that nothing tells apart, so nothing is guessed.
    const compare = (olds, news) => olds.flatMap(old => news.flatMap(now => now.text === old.text ? [] : likeness(old, now)));
    const [stay, before, after] = [[...places.keys()], ...left()].map((rows, i) =>
      rows.map(row => traits(row, (i < 2 ? result.rows : nextRows).indexOf(row))));
    const pairs = compare(before, after), stayed = grouped(compare(stay, after), pair => pair.now);
    const byOld = grouped(pairs, pair => pair.old), byNow = grouped(pairs, pair => pair.now);
    // Whether a pair has the same place among the similar sentences, counted from the first and from the last.
    // Only one of the two changes when one of them was removed or added.
    const order = pair => {
      const [olds, news] = [byNow.get(pair.now), byOld.get(pair.old)], [from, to] = [olds.indexOf(pair), news.indexOf(pair)];
      return [from === to, olds.length - from === news.length - to];
    };
    // 2024년 수출은 and 2025년 수출은 count as one name beside 2024년 수입은, for the word that stayed is not in that one.
    const isRenamed = ({old, names}, rival) => {
      const [before, after] = (names || []).map(name => name.trim().split(' ').at(-1));
      return !!names && (before !== after || (rival.old === old ? rival.now : rival.old).text.includes(after));
    };
    // Whether a pair is right rather than another one. Two sentences that exchanged a figure or a word have as much
    // in common crosswise. Where the words speak for one and the beginning for the other, nothing is guessed.
    const beats = (pair, rival) => {
      const own = lead(pair, rival), other = lead(rival, pair);
      if (other.words || other.phrase || pair.corrections > 1 && !own.name) return false;
      if (!own.phrase && (isRenamed(pair, rival) || !order(pair).some(Boolean))) return false;
      if (own.words) return own.name || !other.word && (!other.figure || pair.start.length > rival.start.length);
      return other.figure ? own.name && order(pair).every(Boolean) : own.figure || own.name;
    };
    // Another sentence that was edited, removed or added has the name that this one has now or had before.
    const isTaken = ({old, now, start, names}) => {
      const has = (other, name, from) => other.text.includes(name) && !nameAfter(start, from);
      return !!names && (before.some(other => other !== old && has(other, names[1], commonStart(other, now))) ||
        after.some(other => other !== now && has(other, names[0], commonStart(old, other))));
    };
    const kept = new Map(places), stands = new Set(taken);
    // A sentence that stayed is no rival, but it shows that the words alone do not name a sentence like it.
    // A pair goes across it only with the same beginning.
    const isNamed = (pair, like) => {
      const own = lead(pair, like), other = lead(like, pair), once = pair.corrections < 2;
      const crosses = (like.old.at < pair.old.at) !== (nextRows.indexOf(kept.get(like.old.row)) < pair.now.at);
      if (crosses && !own.phrase) return false;
      return own.name ? once || !other.figure : once && (own.words && !other.figure || own.figure && !other.words);
    };
    // Between the same unchanged sentences as before.
    const inPlace = ({old, now}) => {
      const beside = (rows, at, as) => [rows.slice(0, at).reverse(), rows.slice(at + 1)].map(side => side.map(as).find(Boolean));
      const next = beside(nextRows, now.at, row => stands.has(row) && row);
      return beside(result.rows, old.at, row => kept.get(row)).every((row, i) => row === next[i]);
    };
    // There less is needed: the same beginning, or one correction. With another name something else has to be the same.
    const isKept = (pair, like) => {
      const own = lead(pair, like), once = pair.corrections < 2;
      return own.phrase || (pair.names ? once && (own.word || own.figure) : once || own.figure);
    };
    const isSure = pair => {
      const rivals = [...byOld.get(pair.old), ...byNow.get(pair.now)].filter(rival => rival !== pair), likes = stayed.get(pair.now) || [];
      // The only edited sentence is known by its place.
      if (before.length === 1 && after.length === 1 && inPlace(pair)) return true;
      if (pair.letters < 0.5) return false;
      if (!rivals.length && inPlace(pair)) return likes.every(like => isKept(pair, like)) && !isTaken(pair);
      // One that was moved away keeps its name.
      if (!rivals.length && pair.names && !nameAfter(pair.start, 0)) return false;
      return rivals.every(rival => beats(pair, rival)) && likes.every(like => isNamed(pair, like)) && !isTaken(pair);
    };
    const edited = new Set();
    for (const pair of pairs.filter(isSure)) {
      put(pair.old.row, pair.now.row);
      edited.add(pair.old.row);
    }
    return {places, edited};
  }
  // The input for the next article as unconfirmed drafts, with the sentences that were edited and those without a place.
  function carryDrafts(nextRows) {
    const {places, edited} = matchRows(nextRows);
    const recovered = new Map(), changed = [], lost = [];
    for (const old of result.rows) {
      const record = recordOf(old), d = inputOf(old.id, record), now = places.get(old);
      if (!d) continue;
      if (!now) { lost.push(old); continue; }
      if (!edited.has(old)) { recovered.set(now.id, draftFrom(d)); continue; }
      // The verdict was about other words, so only the reasons and the sources go along.
      changed.push({old, now, status:d.status});
      const {reason, sourceIds, contentSourceIds, contentReason} = d;
      recovered.set(now.id, draftFrom({reason, sourceIds, contentSourceIds, contentReason, recorded:d.recorded || record,
        formerText:d.formerText || old.text}));
    }
    return {recovered, changed, lost};
  }
  // Whether an input holds anything that the other one does not.
  function holdsMore(d, than = {}) {
    const [own, other] = [d, than].map(input => draftFrom(input)), plain = value => joined([value].flat().sort().join('\n'));
    return ['status', 'reason', 'sourceIds', 'factSpan', 'opinionSpan', 'correction', 'contentStatus', 'contentSourceIds', 'contentReason']
      .some(key => !['', 'unverified', plain(other[key])].includes(plain(own[key])));
  }
  const recordOf = row => row.receipt || row.draftRecord || row.priorDecision;
  // What the editor has put in for a sentence. An open edit stands in front of its record, so
  // the recorded verdict and its reason go along when the record is taken back.
  function inputOf(id, record) {
    const draft = drafts.get(id);
    return draft && record && workspace.draftChangesRecord(draft, record)
      ? {...draft, recorded:{status:record.status, reason:record.reason}} : draft || record;
  }
  // An earlier decision becomes an unconfirmed draft: the reviewer must check it again.
  function draftFrom(d, afterEdit = true) {
    return {
      status: d.status || '', reason: d.reason || '', sourceIds: [...(d.sourceIds || [])],
      factSpan: d.factSpan || '', opinionSpan: d.opinionSpan || '', correction: d.correction || '',
      contentStatus: d.contentStatus || 'unverified', contentSourceIds: [...(d.contentSourceIds || [])],
      contentReason: d.contentReason || '', acknowledged: false, correctionChecked: false, contentChecked: false,
      ...(d.recorded && {recorded: {status: d.recorded.status, reason: d.recorded.reason}}),
      ...(d.formerText && {formerText: d.formerText}), afterEdit
    };
  }
  // Changing a cited source invalidates the receipts that cite it. Keep the reviewer's
  // input as an unconfirmed draft instead of blanking the sentence.
  function releaseRecords(text, before, next) {
    const kept = new Set(engine.prepare(text, next, receipts).rows.filter(r => r.receipt || r.priorDecision).map(r => r.id));
    const moved = engine.report(text, before, receipts).rows.filter(r => (r.receipt || r.priorDecision) && !kept.has(r.id));
    const same = id => JSON.stringify(before.find(s => s.id === id)) === JSON.stringify(next.find(s => s.id === id));
    const cited = moved.filter(row => {
      const {sourceIds, contentSourceIds = []} = row.receipt || row.priorDecision;
      return ![...sourceIds, ...contentSourceIds].every(same);
    });
    for (const row of moved) {
      // Without a changed citation, the new list showed that two cited sources are one document.
      drafts.set(row.id, {...draftFrom(inputOf(row.id, row.receipt || row.priorDecision)),
        ...(cited.includes(row) ? {sourceEdit:true} : {sourceLink:true})});
    }
    receipts = receipts.filter(r => !moved.some(row => row.id === r.rowId));
    return {moved, cited};
  }
  // A tick says what the editor has just checked, so no file and no new source brings one along.
  function withoutTicks({reportedFactChecked, contentRecordChecked, ...draft}) {
    return {...draft, acknowledged: false, correctionChecked: false, contentChecked: false};
  }
  function speechRecovery(draft, kind = draft?.speechRecovery) {
    return ['attribution','edited'].includes(kind)
      ? {speechRecovery:kind, ...(draft?.speechCatalogChanged === true && {speechCatalogChanged:true})}
      : {};
  }

  // The article ratings, unfinished ones too, and the core marks that this article has and the one of `state` has not.
  function ratingsOnlyHere(state) {
    const content = fields => {
      const {rowId, compareRowId, ...rest} = rubric.copyFields(fields);
      return Object.values(rest).some(Boolean) ? [joined(JSON.stringify(rest))] : [];
    };
    const [here, there] = [articleState(), state].map(({article, receipts, articleAssessment, articleAssessmentDraft, shown:{report, sources}}) => {
      const saved = rubric.evaluate(report, sources, articleAssessment).saved && articleAssessment;
      // An open edit of a sentence hides the ratings until it is recorded or taken back.
      const open = [report, engine.report(article, sources, receipts)]
        .map(seen => rubric.restoreDraft(seen, sources, articleAssessmentDraft)).find(Boolean)?.entries || {};
      const of = id => [saved?.ratings?.[id], open[id], open[id]?.previous].filter(Boolean).flatMap(content);
      return {of, open, core:report.rows.filter(row => saved?.coreRowIds?.includes(row.id)).map(row => joined(row.text))};
    });
    const rated = rubric.dimensions.filter(({id}) => here.of(id).some(text => !there.of(id).includes(text)));
    const core = here.core.filter(text => !there.core.includes(text)).length;
    return [...rated.map(({id}) => dimensionTitle(id) + (here.open[id] ? '(작성 중)' : '')), ...(core ? ['핵심 주장 표시 ' + core + '개'] : [])];
  }
  // The step back brings the input of that time. What was put in for the article that is left goes
  // along where the restored one has none. The rest is told, because one more change forgets it.
  function stepBack(state, rows) {
    const {recovered, changed, lost} = carryDrafts(rows);
    const gone = lost.filter(row => holdsMore(inputOf(row.id, recordOf(row)))).length;
    const ratings = ratingsOnlyHere(state), left = [articleAssessment, articleAssessmentDraft];
    const moved = restoreArticle(state), added = [], hidden = [];
    // Where the restored article has none, the work file keeps those that do not fit, as after any other change.
    articleAssessment ??= left[0];
    articleAssessmentDraft ??= left[1];
    for (const row of rows.filter(row => recovered.has(row.id))) {
      const draft = recovered.get(row.id), edit = changed.find(({now}) => now === row);
      const own = inputOf(row.id, receipts.find(receipt => receipt.rowId === row.id)) || {};
      // The verdict about other words counts only against a verdict that stands here.
      if (holdsMore(own)) { if (holdsMore({...draft, ...(edit && own.status && {status:edit.status})}, own)) hidden.push(row); }
      else if (holdsMore(draft)) { drafts.set(row.id, draft); added.push(row); }
    }
    const edited = added.filter(row => changed.some(({now}) => now === row));
    const text = ['직전 기사로 되돌렸습니다. 그때 기록한 판단과 초안을 다시 불러왔습니다.',
      moved && '그 뒤에 자료가 바뀌어 다시 확인할 초안으로 옮긴 판단은 ' + moved + '개입니다.',
      added.length && '방금까지 보던 기사에서 새로 적은 ' + rowNumbers(added, rows) + ' 문장의 내용은 확인 전 초안으로 옮겼습니다.',
      edited.length && editedText(edited, rows),
      hidden.length && rowNumbers(hidden, rows) + ' 문장은 두 기사에 적은 내용이 달라 그때 것을 불러왔습니다.',
      gone && '이 기사에 없는 문장에 적은 내용 ' + gone + '개는 넣지 않았습니다.',
      ratings.length && '방금까지 보던 기사에만 있는 기사 평가는 넣지 않았습니다 · ' + ratings.join(', ') + '.',
      (hidden.length || gone || ratings.length) && '빠진 내용은 ‘' + byId('undo-article').textContent + '’를 한 번 더 누르면 다시 나오고, 기사를 또 고치면 사라집니다.'];
    return {unseen:{count:hidden.length + gone + ratings.length, ratings}, text:text.filter(Boolean).join(' ')};
  }
  const editedText = (edited, rows) => '고친 ' + rowNumbers(edited, rows) + ' 문장은 이유와 자료만 옮겼으니 판단을 새로 고르세요.';
  function changeQuestion(changed, lost) {
    if (measured) return lost.length && '검토한 구간 또는 주변 문맥이 달라져 이전 입력 ' + lost.length + '개를 새 기사에 옮길 수 없습니다. 계속할까요? 취소하면 기존 기사를 유지하므로 작업 파일을 먼저 저장할 수 있습니다.';
    const parts = [changed.length && '고친 문장 ' + rowNumbers(changed.map(({old}) => old)) + ' · 이유와 자료는 옮기지만 판단은 새로 골라야 합니다.',
      lost.length && '옮길 곳을 찾지 못한 문장 ' + rowNumbers(lost) + ' · 적은 내용이 새 기사에 이어지지 않습니다.',
      earlier?.unseen?.count && '직전 기사에만 남은 내용 ' + earlier.unseen.count + '개' + (earlier.unseen.ratings.length ? '(기사 평가 ' + earlier.unseen.ratings.join(', ') + ')' : '') +
        ' · 계속하면 더는 불러올 수 없습니다.'].filter(Boolean);
    return parts.length && [...parts, '그 밖에 기록한 판단은 모두 다시 확인할 초안이 됩니다.', '계속할까요? 계속한 뒤에도 이 창에서는 문장 검토의 ‘' + byId('undo-article').textContent + '’로 지금 상태를 다시 불러올 수 있습니다. 취소하면 기존 기사를 유지합니다.'].join('\n');
  }
  // Everything that belongs to the text of the article. The date, the views and the sources stay.
  function articleState() {
    return {article, receipts, drafts, unplaced, blindReview, currentId, articleAssessment, articleAssessmentDraft, shown,
      ratingsReturned:ratingsReturned && !!articleAssessmentDraft,
      url:byId('share-article-url').value, phrases:[...sourcePhrases]};
  }
  function restoreArticle(state) {
    ({receipts, unplaced, blindReview, currentId, articleAssessment, articleAssessmentDraft, ratingsReturned, shown} = state);
    drafts = new Map([...state.drafts].map(([rowId, draft]) => [rowId, withoutTicks(draft)]));
    const before = shown.sources;
    // Joining the letters of an old file changed its sources, too, in either direction. An edit by the editor stays.
    const plain = source => JSON.stringify(joinedSource(source));
    sources = sources.map(source => before.find(old => plain(old) === plain(source)) || source);
    return releaseRecords(state.article, before, sources).moved.length;
  }
  const askToJoin = () => !blindReview && !!looseParts() &&
    confirm('이 작업의 ' + looseParts() + '가 풀어진 한글 자모로 저장돼 있어 확인할 점이 제대로 안내되지 않습니다. 자모를 합칠까요? 기록한 판단은 다시 확인할 초안이 됩니다. 다른 편집자와 같은 기사를 나눠 평가하는 중이면 취소하세요. 취소하면 지금 글자와 판단을 그대로 둡니다.');
  // Text from a PDF or a mail can break every line at the edge of its page, and a line break ends a
  // unit. {count, left, headline, text}: how many lines that stop inside a sentence are joined, how many are
  // not, whether the first of them can be a headline, and the text. Null if the lines are paragraphs,
  // headlines or the rows of a table.
  function brokenLines(text) {
    const lines = text.split(/\r\n|[\n\r\u2028\u2029]/u);
    // The width of a Hangul syllable is 2. The other letters are 1 in a mail, and in print each has its own.
    const inMail = letter => letter > '\u1100' ? 2 : 1;
    const inPrint = letter => letter > '\u1100' ? 2 : /\s/u.test(letter) ? 0.6 : /[\p{L}\p{N}]/u.test(letter) ? 1.1 : 0.8;
    const found = [inMail, inPrint].map(width => brokenAt(lines, width)).filter(Boolean);
    return found.sort((a, b) => a.left - b.left)[0] ?? null;
  }
  function brokenAt(lines, letterWidth) {
    const width = line => [...line.trim()].reduce((sum, letter) => sum + letterWidth(letter), 0);
    const widths = lines.map(width), edge = widths.reduce((most, own) => Math.max(most, own), 0);
    if (edge < 30 || edge > 240) return null;
    const goesOn = i => widths[i] > 0 && widths[i + 1] > 0;
    const stops = i => goesOn(i) && !/[.!?。…][”’"')\]]*\s*$/u.test(lines[i]) && !/[\t|]|\S {2,}\S/u.test(lines[i].trim() + lines[i + 1].trim());
    // The first word of the next line had no room.
    const isFull = (i, share, least) => widths[i] + 1 + width(lines[i + 1].trim().split(/\s/u)[0]) > edge * share && widths[i] >= edge * least;
    const places = lines.map((_, i) => i), stopping = places.filter(stops), broken = stopping.filter(i => isFull(i, 1, 0.75));
    // Headlines hold no end of a sentence. Here one ends inside a line and the next one goes on below.
    const inside = broken.some(i => /[다요까죠][.!?][”’"')\]]*\s+\S/u.test(lines[i]));
    if (broken.length < 2 || !inside || broken.length < stopping.length * 0.7 ||
      stopping.length * 2 < places.filter(goesOn).length) return null;
    // A full line can count a little less than the widest one. A headline is shorter still.
    const joins = new Set(stopping.filter(i => isFull(i, 0.85, 0.5)));
    // A copy that keeps the space at the end of some lines has cut the other lines inside a word.
    const keepsSpaces = broken.some(i => /\s$/u.test(lines[i]));
    const isCut = i => {
      const next = lines[i + 1];
      // 1,0 and 02명 are 1,002명.
      const group = lines[i].match(/\d,(\d{0,2})$/u), rest = next.match(/^\d+/u)?.[0].length;
      return group && group[1].length + rest === 3 || /\d\.$/u.test(lines[i]) && rest || keepsSpaces && !/\s$/u.test(lines[i]) && !/^\s/u.test(next);
    };
    const joined = lines.map((line, i) => (joins.has(i - 1) ? line.trimStart() : line).replace(joins.has(i) ? /\s+$/u : /$^/u, '') +
      (joins.has(i) ? isCut(i) ? '' : ' ' : '\n')).join('').slice(0, -1);
    // A headline as long as the lines looks like the start of the first sentence.
    const first = widths.findIndex(own => own > 0);
    const headline = joins.has(first) && !/[다요까죠][.!?]/u.test(lines[first]);
    return {count:joins.size, left:stopping.length - joins.size, headline, text:joined};
  }
  // {box, preview, article, found, stale}: the offer below the article, the text that it was made from, and
  // the warning that this text is another one now.
  let joinOffer = null;
  // A preview without text is no correction. It would take the pasted article away.
  const isEdited = offer => !!offer?.preview.value.trim() && offer.preview.value !== offer.found.text;
  // Offer to join the lines. The article changes only when the editor says so.
  function offerJoin() {
    const text = byId('article').value;
    // The editor can have corrected the preview.
    if (joinOffer?.article === text) return joinOffer.found;
    dropJoined();
    const found = measured || blindReview ? null : brokenLines(text);
    if (!found) return null;
    const preview = node('textarea');
    preview.id = 'joined-article';
    preview.rows = 7;
    preview.value = found.text;
    preview.addEventListener('input', () => { dirty = true; });
    const label = node('label', '이어 붙인 글 미리 보기', 'field');
    label.htmlFor = preview.id;
    const box = node('div', undefined, 'callout'), left = found.left ? '짧은 줄 ' + found.left + '곳은 제목일 수 있어 그대로 두었습니다. ' : '';
    box.id = 'join-lines';
    box.append(node('p', '문장 중간에서 줄이 바뀐 곳이 ' + (found.count + found.left) + '곳 있습니다. PDF나 메일에서 옮긴 글이면 문장이 조각난 채 검토 목록에 들어갑니다. ' +
      left + (found.headline ? '첫 줄이 제목이면 미리 보기에서 본문과 줄을 나누세요. ' : '') + '아래 글에서 띄어쓰기를 확인해 고친 뒤 이어 붙이세요. 그대로 두려면 이 안내를 지나치면 됩니다.'), label, preview,
      button('줄바꿈을 이어 붙이기', () => {
        if (!takeJoined()) return message('article-status', '미리 보기가 비어 있어 본문을 그대로 두었습니다.', true);
        byId('article').dispatchEvent(new Event('input', {bubbles:true}));
        message('article-status', '줄바꿈 ' + found.count + '곳을 이어 붙였습니다. ' + left + '본문을 확인하고 검토 목록을 만드세요.');
        byId('article').focus();
      }));
    const stale = node('div');
    stale.hidden = true;
    stale.append(node('p', '본문이 바뀌었습니다. 위의 미리 보기는 바뀌기 전 본문을 이어 붙여 고친 것입니다. 이어 붙이기를 누르면 지금 본문 대신 그 글이 들어갑니다.'),
      button('고친 미리 보기 버리기', () => {
        joinOffer.article = null;
        offerJoin();
        byId('article').focus();
      }));
    box.append(stale);
    byId('article').after(box);
    joinOffer = {box, preview, article:text, found, stale};
    return found;
  }
  function dropJoined() {
    joinOffer?.box.remove();
    joinOffer = null;
  }
  // The offer comes back if the editor then keeps the old article.
  function takeJoined() {
    const taken = joinOffer;
    // An emptied preview is no text of an article.
    if (!taken.preview.value.trim()) return null;
    byId('article').value = taken.preview.value;
    dropJoined();
    return taken;
  }
  // Another text in the box above does not throw away a corrected preview.
  function keepJoined() {
    const old = isEdited(joinOffer) && joinOffer.article !== byId('article').value;
    if (joinOffer) joinOffer.stale.hidden = !old;
    return old ? null : offerJoin();
  }
  // After a no the same question does not come again. Returns the offer whose text is taken.
  function askForCorrected() {
    if (!isEdited(joinOffer) || !joinOffer.stale.hidden || joinOffer.refused === joinOffer.preview.value) return null;
    if (confirm('‘이어 붙인 글 미리 보기’에서 고친 글이 아직 본문에 들어가지 않았습니다. 고친 글로 검토 목록을 만들까요? 취소하면 지금 본문으로 만들고, 고친 글은 ‘검토할 기사’에 남겨 둡니다.')) return takeJoined();
    joinOffer.refused = joinOffer.preview.value;
    return null;
  }
  // A work file has no place for the preview, but it keeps the draft of an article. An answer holds until
  // the preview is corrected again. A preview of another text would replace the article in the file.
  function savesCorrected() {
    if (!isEdited(joinOffer) || !joinOffer.stale.hidden) return false;
    const text = joinOffer.preview.value;
    if (joinOffer.saved?.text !== text) joinOffer.saved = {text, yes:confirm('‘이어 붙인 글 미리 보기’에서 고친 글이 아직 본문에 들어가지 않았습니다. 고친 글도 작업 파일에 담을까요? 파일을 다시 열면 ‘검토할 기사’에 그 글이 나옵니다. 취소하면 고친 글을 빼고 저장합니다.')};
    return joinOffer.saved.yes;
  }
  // Set while the button for the step back sends the form. Joining only the letters of the sources
  // leaves the article as it is, so its text does not tell the two states apart.
  let goingBack = false;
  byId('article-form').addEventListener('submit', event => {
    event.preventDefault();
    const taken = goingBack ? null : askForCorrected();
    const typed = currentArticleDraft();
    if (!typed.trim()) return message('article-status', '검토할 기사를 붙여 넣으세요.', true);
    try {
      let recoveryMessage = '';
      // An article that has its judgments keeps its letters until the editor agrees.
      const join = typed === article && !goingBack && (hasCommittedArticle ? askToJoin() : !!looseParts());
      const asSaved = typed === article ? hasCommittedArticle && !join : typed === earlier?.article;
      const text = asSaved ? typed : joined(typed), changes = article !== text || join || goingBack;
      const back = changes && earlier?.article === text ? earlier : null;
      let wasLoose = text !== typed;
      if (changes && result) {
        const before = articleState(), {rows} = engine.prepare(text, sources);
        if (back) {
          const {unseen, text:told} = stepBack(back, rows);
          before.unseen = unseen;
          recoveryMessage = told;
        } else {
          const {recovered, changed, lost} = carryDrafts(rows);
          const question = changeQuestion(changed, lost);
          if (question && !confirm(question)) {
            if (taken) {
              joinOffer = taken;
              byId('article').after(taken.box);
            }
            setArticleDraft(article);
            byId('workspace').hidden = false;
            showBlindNotice();
            message('article-status', '기존 기사와 판단을 유지했습니다. 이전 작업을 보관하려면 작업 파일을 내려받으세요.' +
              (isEdited(joinOffer) ? ' 미리 보기에서 고친 글도 그대로 있습니다.' : ''));
            return;
          }
          drafts = recovered;
          receipts = [];
          unplaced = null;
          ratingsReturned = false;
          currentId = null;
          // No receipt is left that rests on the letters of these sources.
          const composed = sources.map(joinedSource);
          wasLoose ||= JSON.stringify(composed) !== JSON.stringify(sources);
          sources = composed;
          if (recovered.size || lost.length) recoveryMessage = '이전 입력 ' + recovered.size + '개를 확인 전 초안으로 옮겼습니다.' +
            (measured ? ' 문맥이 달라 옮기지 않은 입력은 ' + lost.length + '개입니다.'
              : (changed.length ? ' ' + editedText(changed.map(({now}) => now), rows) : '') +
                (lost.length ? ' 옮길 곳을 찾지 못한 입력은 ' + lost.length + '개입니다.' : ''));
          if (blindReview) {
            blindReview = null;
            recoveryMessage = ['원문을 변경해 A/B 표지를 해제했습니다.', recoveryMessage].filter(Boolean).join(' ');
          }
          // A corrected article keeps its date and the answers. Another article has its own.
          const answers = asksViews() ? [byId('article-date').value.trim() && '기사 날짜',
            viewFields.some(key => byId('views-' + key).value.trim()) && '빠진 관점의 답'].filter(Boolean) : [];
          if (answers.length && result.rows.length && !rows.some(row => result.rows.some(old => joined(old.text) === row.text))) {
            recoveryMessage = [recoveryMessage, '새 글에 이전 기사의 문장이 없습니다. 다른 기사라면 그대로 남아 있는 ' + answers.join('와 ') + '도 고치세요.'].filter(Boolean).join(' ');
          }
        }
        earlier = measured ? null : before;
      }
      if (wasLoose) recoveryMessage = ['풀어진 한글 자모를 합쳤습니다.', recoveryMessage].filter(Boolean).join(' ');
      latestImport++;
      const stops = article !== text && !back && keepJoined();
      if (stops) recoveryMessage = [recoveryMessage, '문장 중간에서 줄이 바뀐 곳이 ' + (stops.count + stops.left) + '곳 있습니다. ‘검토할 기사’를 열면 이어 붙일 수 있습니다.'].filter(Boolean).join(' ');
      if (joinOffer?.stale.hidden === false) recoveryMessage = [recoveryMessage, '미리 보기에서 고친 글은 쓰지 않았습니다. ‘검토할 기사’에 그대로 있습니다.'].filter(Boolean).join(' ');
      if (article !== text) {
        byId('share-article-url').value = back?.url || '';
        sourcePhrases.clear();
        for (const [binding, phrase] of back?.phrases || []) sourcePhrases.set(binding, phrase);
      }
      article = text;
      setArticleDraft(text);
      hasCommittedArticle = true;
      showBlindNotice();
      dirty = true;
      const dropped = refresh();
      if (back) recoveryMessage += droppedText(dropped);
      byId('article-panel').open = false;
      message('review-status', recoveryMessage);
      focusCase();
    } catch (err) { message('article-status', err.message, true); }
  });
  byId('undo-article').addEventListener('click', () => {
    setArticleDraft(earlier.article);
    goingBack = true;
    byId('article-form').requestSubmit();
    goingBack = false;
  });
  byId('article').addEventListener('input', () => {
    keepJoined();
    clearFieldCopy();
    dirty = true;
    showBlindNotice();
    byId('workspace').hidden = !articleIsCommitted();
    message('article-status', byId('workspace').hidden && article ? '변경한 원문을 검토하려면 검토 목록을 다시 만드세요.' : '');
  });
  byId('article-date').addEventListener('input', () => {
    dirty = true;
    if (!result) return;
    if (countedYear === articleYear() && laterShown === laterSources()) return showSummary();
    showNumberNotes();
    showReport();
  });
  byId('new-work').addEventListener('click', () => {
    if (!canReplace()) return;
    dirty = false;
    latestImport++;
    location.reload();
  });
  byId('load-demo').addEventListener('click', () => {
    if (!canReplace()) return;
    latestImport++;
    resetWork(mockArticle, mockSources.map(s => ({...s})), [], true);
    dirty = true;
    focusCase();
  });
  byId('source-cancel').addEventListener('click', () => clearSourceForm());
  byId('source-form').addEventListener('submit', event => {
    event.preventDefault();
    if (sourcePdfHash && engine.pdfPageInLocator(byId('source-locator').value, byId('source-pdfPage').value) === false) {
      message('source-status', '확인 위치에 적은 PDF 쪽과 발췌한 PDF 쪽이 다릅니다. 원본을 대조해 확인 위치를 고치세요.', true);
      byId('source-locator').focus();
      return;
    }
    askAboutCarriedDetails();
    if (!byId('source-location-review').hidden && !byId('source-location-checked').checked) {
      message('source-status', '등록하려면 위 확인 위치와 발췌문, 자료 이름·주소·판본을 원문에서 대조한 뒤 확인란을 선택하세요.', true);
      byId('source-location-checked').focus();
      return;
    }
    const typed = Object.fromEntries(sourceFields.map(field => {
      const value = byId('source-' + field).value;
      return [field, field === 'excerpt' ? value : value.trim()];
    }));
    // A field that the editor left alone keeps the letters of its file.
    const stored = sources.find(s => s.id === editingId), source = joinedSource(typed);
    for (const field of sourceFields) if (typed[field] === stored?.[field]) source[field] = typed[field];
    const wasLoose = sourceFields.some(field => source[field] !== typed[field]);
    let n = sources.length + 1;
    while (sources.some(s => s.id === 'source-' + n)) n++;
    source.id = editingId || 'source-' + n;
    if (!source.pdfPage) delete source.pdfPage;
    if (sourcePdfHash && source.pdfPage) source.pdfSha256 = sourcePdfHash;
    const linkToRow = event.submitter === byId('source-save-link') && !editingId && sourceForRow && currentRow()?.articleBinding === sourceForRow;
    const rowDraft = linkToRow ? {...drafts.get(currentId), ...decisionDraft()} : null;
    const next = editingId ? sources.map(s => s.id === editingId ? source : s) : [...sources, source];
    try {
      const selectedHash = sourcePdfHash || pdfProposal?.hash;
      if (selectedHash) {
        const selected = workspace.sourceDefaults(source);
        const conflict = sources.find(other => other.pdfSha256 && other.pdfSha256 !== selectedHash &&
          other.version === selected.version && workspace.sourceDefaults(other).url === selected.url);
        if (conflict && !confirm('같은 주소와 판본으로 등록한 ‘' + (conflict.title || conflict.id) +
          '’의 PDF와 이번 파일이 다릅니다. 이 주소에서 두 판본을 직접 대조했고, 지금 입력한 문서 정보로 등록할까요?')) {
          message('source-status', '등록을 보류했습니다. 이번 파일을 받은 주소와 판본을 확인하세요.');
          byId('source-url').focus();
          return;
        }
      }
      const comparison = !editingId && rubric.restoreDraft(result, sources, articleAssessmentDraft)?.entries.standards;
      const {moved, cited} = releaseRecords(article, sources, next);
      const linked = moved.length - cited.length;
      sources = next;
      if (rowDraft) {
        rowDraft.sourceIds.push(source.id);
        drafts.set(currentId, rowDraft);
      }
      drafts = new Map([...drafts].map(([rowId, draft]) => [rowId, withoutTicks(draft)]));
      dirty = true;
      message('review-status', '');
      const opened = openedDocument();
      const cautions = [...excerptNotes(), !byId('address-note').hidden && '이 자료의 주소에 접속용 토큰이나 서명이 남아 있습니다. ‘자료 수정’에서 뺀 주소로 바꿀 수 있습니다.'].filter(Boolean);
      const excerptOwner = [opened, detailsFrom].find(from => from && hasExcerpt(from.text, source.excerpt));
      clearSourceForm(source);
      if (excerptOwner) detailsFrom = {text:excerptOwner.text, file:excerptOwner.file, details:documentDetails()};
      const dropped = refresh(false, comparison && !comparison.previous ? comparison : null);
      if (rowDraft) {
        byId('sources-panel').open = false;
        byId('verdict').focus();
        tellOfRow(['새 자료를 이 문장의 대조 자료로 선택했습니다. 발췌문과 판단 범위를 확인한 뒤 기록하세요.', ...cautions].join(' '));
      }
      const marked = rubric.evaluate(result, sources, articleAssessment).saved?.sourcesChanged?.length;
      message('source-status', ['원자료를 저장했습니다.', wasLoose && '자료의 풀어진 한글 자모를 합쳤습니다.',
        cited.length && '이 자료를 인용한 판단 ' + cited.length + '개를 다시 확인할 초안으로 옮겼습니다.',
        linked && '원발언과 내용 근거가 같은 문서로 드러난 판단 ' + linked + '개를 다시 확인할 초안으로 옮겼습니다.',
        !moved.length && '문장 검토에서 연결할 수 있습니다.',
        markCount().length && '자료가 추가되거나 바뀌어 다시 볼 판단은 ' + result.sourcesChangedCount + '개입니다.',
        marked && '다시 볼 기사 평가는 ' + marked + '개입니다.', ...cautions
      ].filter(Boolean).join(' ') + droppedText(dropped));
    } catch (err) { message('source-status', err.message, true); }
  });
  byId('go-add-source').addEventListener('click', () => openSourceTools(false));
  byId('go-find').addEventListener('click', () => openSourceTools(true));
  // A press release or a web page has no page numbers. The editor decides whether the paragraph is the place.
  let paragraphPlace = '';
  function offerParagraph(place) {
    paragraphPlace = place;
    byId('paragraph-locator').hidden = !place;
    byId('use-paragraph').textContent = '‘' + place + '’으로 적기';
  }
  byId('use-paragraph').addEventListener('click', () => {
    byId('source-locator').value = suggestedLocator = paragraphPlace;
    offerParagraph('');
    if (!byId('source-location-review').hidden) setLocationReview(true);
    dirty = true;
    sourceDraftEdited();
    // The first field that is still empty is next.
    (['title', 'url', 'version'].map(key => byId('source-' + key)).find(field => !field.value.trim()) || byId('source-locator')).focus();
  });
  function useExcerpt(entry, tableLocation = '') {
    const excerpt = byId('source-excerpt'), locator = byId('source-locator');
    const maySetLocation = !locator.value.trim() || (suggestedLocator && locator.value === suggestedLocator);
    const replacingLocation = (maySetLocation || tableLocation) && locator.value !== tableLocation;
    const pageLabel = draftPageLabel();
    const inheritsLocation = !maySetLocation || !!pageLabel;
    if (excerpt.value && (excerpt.value !== entry.text || replacingLocation || inheritsLocation)) {
      const next = maySetLocation
        ? (tableLocation ? '표 위치도 ' + tableLocation + '로 바뀝니다.' : '이전 표의 자동 위치는 비웁니다.')
        : '직접 적은 위치는 유지됩니다. 이 구간과 일치하는지 확인하세요.';
      if (!confirm('선택한 원문으로 발췌문을 바꿀까요? ' + next + (pageLabel ? ' 남아 있는 쪽 지정은 ' + pageLabel + '입니다.' : ''))) return false;
    }
    if (maySetLocation) {
      locator.value = tableLocation;
      suggestedLocator = tableLocation;
    }
    excerpt.value = entry.text;
    excerptFrom = 'box';
    showExcerptNote();
    sourcePdfHash = '';
    const proposal = window.JournalDocumentFile?.excerptLocation(entry);
    offerPdfLocation(proposal);
    offerDocumentInfo(proposal);
    const needsDocumentReview = offerWebDocumentInfo(window.JournalDocumentFile?.webInfo);
    const stale = keepsDetails() && !detailsFit(openedDocument());
    setLocationReview(inheritsLocation || needsDocumentReview || stale, false, !inheritsLocation && !needsDocumentReview);
    claimTypedDetails();
    sourceDraftEdited();
    const span = entry.startParagraph && entry.startParagraph !== entry.paragraph
      ? entry.startParagraph + '~' + entry.paragraph : entry.paragraph;
    offerParagraph(measured || proposal || entry.omitted || locator.value.trim() || byId('source-pdfPage').value ? '' : '본문 ' + span + '번째 문단');
    message('source-status', '붙여넣은 글의 ' + span + '번째 문단' +
      (entry.omitted ? ' 중 선택한 행을 옮겼습니다. […]는 생략한 행입니다. ' : '을 옮겼습니다. ') +
      (tableLocation ? '원본에서 쪽번호와 표 제목·단위를 대조하고 아래 위치를 확인하세요.' :
        '원본의 쪽·표·절 등 다시 찾을 수 있는 위치를 확인해 입력하세요.'));
    dirty = true;
    byId('source-locator').focus();
    return true;
  }
  byId('use-pdf-location').addEventListener('click', () => {
    if (!pdfProposal) return;
    const {first, last, hash, file} = pdfProposal;
    const url = byId('source-url'), locator = byId('source-locator');
    const page = String(first);
    let address, target;
    try {
      address = new URL(url.value);
      target = engine.sourceTarget({url:address.href, pdfPage:page});
      if (!target) throw new Error();
    } catch {
      message('source-status', '이 PDF를 내려받은 문서 주소를 먼저 확인해 입력하세요.', true);
      url.focus();
      return;
    }
    // A direct URL can carry an old page. Keep named document routes intact.
    const fragment = new URLSearchParams(address.hash.slice(1));
    if (target.page && fragment.has('page')) {
      fragment.set('page', page);
      address.hash = fragment.toString();
      url.value = address.href;
    }
    const location = 'PDF ' + first + (first === last ? '' : '~' + last) + '쪽';
    if ((!locator.value.trim() || locator.value === suggestedLocator) &&
        !locator.value.trim().split(' · ').includes(location)) {
      locator.value = [locator.value.trim(), location].filter(Boolean).join(' · ');
      suggestedLocator = locator.value;
    }
    byId('source-pdfPage').value = page;
    sourcePdfHash = hash;
    window.JournalSourceReader.rememberVerifiedPdf(hash, file);
    if (!byId('source-location-review').hidden) setLocationReview(true);
    byId('source-pdf-proposal').hidden = true;
    byId('pdf-source-options').replaceChildren();
    byId('pdf-source-options').hidden = true;
    dirty = true;
    sourceDraftEdited();
    message('source-status', location + '을 입력했습니다. 이 자료를 등록하면 같은 PDF 판본을 다시 대조할 수 있습니다.');
    locator.focus();
  });
  function citationRows(entries) {
    const ordered = [...new Map(entries.filter(Boolean).map(row => [row.paragraph, row])).values()]
      .sort((a, b) => a.paragraph - b.paragraph);
    let previous = ordered[0].paragraph - 1, omitted = false;
    const lines = [];
    for (const row of ordered) {
      if (row.paragraph > previous + 1) { lines.push('[…]'); omitted = true; }
      lines.push(row.text);
      previous = row.paragraph;
    }
    return {text:lines.join('\n'), startParagraph:ordered[0].paragraph, paragraph:previous, omitted};
  }
  function matrixLocation(label, heading, caption) {
    const coordinate = '‘' + label + '’ 행 · ‘' + heading + '’ 열';
    return caption ? caption.text.trim() + ' · ' + coordinate : coordinate;
  }
  function fiscalLocation(cell) {
    const year = cell.heading.includes(cell.year) ? '' : cell.year + '년 · ';
    return year + matrixLocation(cell.rowLabel, cell.heading) + ' (왼쪽에서 ' + cell.column + '번째 열)';
  }
  function matrixBrowser(matrix, header) {
    const details = node('details');
    details.append(node('summary', '원표의 행과 연도 직접 선택'));
    const rowSelect = node('select'), yearSelect = node('select');
    function setup() {
      if (!details.open || rowSelect.length) return;
      const rowLabel = node('label', '원표 행 · ' + matrix.headers[0]), yearLabel = node('label', '연도 열');
      rowLabel.append(rowSelect);
      yearLabel.append(yearSelect);
      for (const [select, options] of [[rowSelect, matrix.rows.map(row => row.label)], [yearSelect, matrix.headers.slice(1)]]) {
        select.append(node('option', '선택하세요'));
        for (const option of options) select.append(node('option', option));
      }
      const preview = node('p');
      preview.setAttribute('aria-live', 'polite');
      const use = button('직접 선택한 행을 발췌문으로 사용', () => {
        const row = matrix.rows[rowSelect.selectedIndex - 1];
        if (row && yearSelect.selectedIndex > 0)
          useExcerpt(citationRows([matrix.caption, matrix.legend, header, row]),
            matrixLocation(row.label, matrix.headers[yearSelect.selectedIndex], matrix.caption));
      });
      use.disabled = true;
      function showSelection() {
        const row = matrix.rows[rowSelect.selectedIndex - 1];
        const column = yearSelect.selectedIndex;
        use.disabled = !row || column < 1;
        if (use.disabled) { preview.textContent = ''; return; }
        const value = row.values[column - 1];
        preview.textContent = '직접 선택한 위치 · ' + matrixLocation(row.label, matrix.headers[column]) +
          ' · ' + (value ? '원문 표기 ' + value : '빈 셀') +
          ' (머리글 ' + matrix.headerParagraph + '문단 · 자료 ' + row.paragraph + '문단 · 왼쪽에서 ' + (column + 1) + '번째 열)';
      }
      rowSelect.addEventListener('change', showSelection);
      yearSelect.addEventListener('change', showSelection);
      details.append(node('p', '원표의 항목과 기간을 골라 인쇄된 값을 확인하세요. 단위와 대상 범위는 원본에서 대조하세요.'));
      if (matrix.caption) details.append(node('p', matrix.caption.text, 'verbatim'));
      if (matrix.legend) details.append(node('p', matrix.legend.text, 'verbatim'));
      details.append(rowLabel, yearLabel, preview, use);
    }
    details.addEventListener('toggle', setup);
    function openAt(rowParagraph, year) {
      details.open = true;
      setup();
      rowSelect.selectedIndex = 1 + matrix.rows.findIndex(row => row.paragraph === rowParagraph);
      yearSelect.selectedIndex = 1 + matrix.years.indexOf(year);
      yearSelect.dispatchEvent(new Event('change'));
      yearSelect.focus();
    }
    return {details, openAt};
  }
  function documentRows(text) {
    const rows = [];
    let page = 0;
    for (const line of text.split(/\r\n|[\n\r\u2028\u2029]/u)) {
      if (line.includes('\f')) page++;
      if (line.trim()) rows.push({paragraph: rows.length + 1, text: line, page});
    }
    return rows;
  }
  const JOINED = '두 단이 한 줄로 이어졌을 수 있습니다. 원본에서 왼쪽 단과 오른쪽 단을 따로 읽으세요.';
  function addNearbyRows(details, list, passage, rows, tableLocation, excerpt, joinedRows) {
    const center = rows[passage.paragraph - 1];
    if (!center || center.text !== passage.text) return;
    const nearby = rows.slice(Math.max(0, passage.paragraph - 13), passage.paragraph + 12)
      .filter(row => row.page === center.page);
    const included = new Set([...passage.context, ...nearby].map(row => row.paragraph));
    list.replaceChildren();
    list.className = 'finder-lines';
    let selected = center;
    // The study frame and the field study keep the choice of one line.
    const last = measured ? null : document.createElement('select'), chosen = node('p', '', 'hint');
    chosen.setAttribute('role', 'status');
    // With the candidate of a transcript goes the label of its speaker.
    const span = () => rows.slice((selected === center && passage.speaker ? passage.speaker.paragraph : selected.paragraph) - 1, +last.value);
    function showSpan() {
      const isRange = +last.value > selected.paragraph;
      for (const item of list.children) item.classList.toggle('chosen', isRange && item.value >= selected.paragraph && item.value <= +last.value);
      chosen.textContent = isRange ? span()[0].paragraph + '~' + last.value + '문단을 순서대로 옮깁니다.' : '';
    }
    function offerLast() {
      // One line stays one line. Only an end that the editor chose is kept.
      const before = last.selectedIndex > 0 && +last.value;
      last.replaceChildren(new Option('이 행만', selected.paragraph));
      for (let next = selected.paragraph + 1; included.has(next); next++) {
        const text = rows[next - 1].text.trim();
        last.append(new Option(next + '문단까지 · ' + (text.length > 40 ? text.slice(0, 40).trimEnd() + '…' : text), next));
      }
      if ([...last.options].some(option => +option.value === before)) last.value = before;
      showSpan();
    }
    for (const index of [...included].sort((a, b) => a - b)) {
      const entry = rows[index - 1];
      const item = node('li');
      item.value = index;
      const label = node('label'), radio = document.createElement('input');
      radio.type = 'radio';
      radio.name = 'finder-line-' + passage.paragraph;
      radio.value = String(index);
      radio.checked = entry === center;
      radio.addEventListener('change', () => {
        selected = entry;
        if (last) offerLast();
      });
      label.append(radio, node('span', (entry !== center ? '' : passage.word ? '찾은 문단 · ' : '검색 후보 · ') + entry.text, 'verbatim'));
      item.append(label);
      list.append(item);
    }
    details.insertBefore(node('p', passage.speaker
      ? '다른 화자의 질문과 대답도 함께 표시합니다. 검색 후보를 선택하면 발언자 표지부터 해당 문단까지 옮깁니다.'
      : passage.word ? '이 문단의 앞뒤 최대 12문단입니다. 발췌할 행을 선택하세요.' : '후보 앞뒤 최대 12문단과 표 머리글입니다. 발췌할 행을 선택하세요.'), list);
    const joinedHere = [...included].filter(index => joinedRows.has(index)).sort((a, b) => a - b);
    if (joinedHere.length) details.append(node('p', joinedHere[0] + (joinedHere.length > 1 ? '~' + joinedHere.at(-1) : '') + '문단 사이의 줄은 ' + JOINED, 'callout'));
    if (last) {
      const label = node('label', '여러 행을 옮기려면 마지막 행도 고르세요');
      label.append(last);
      last.addEventListener('change', showSpan);
      offerLast();
      details.append(label, chosen);
    }
    details.append(button('선택한 행을 발췌문으로 사용', () => {
      if (last && +last.value > selected.paragraph) useExcerpt(citationRows(span()));
      else if (selected === center) useExcerpt(excerpt, tableLocation);
      else useExcerpt(selected);
    }));
  }
  // Words that often limit a claim or take it back, near the candidates. This is a search for words, so
  // it says nothing about the claim.
  function addQualifiers(area, text, query, passages, sourceRows, joinedRows) {
    const {lines, candidates, more} = window.JournalEvidenceFinder.qualifyingLines(text, query, passages.map(p => p.paragraph));
    const box = node('section');
    box.id = 'finder-qualifiers';
    if (!lines.length && !candidates.length) {
      box.append(node('p', '‘다만’, ‘잠정’처럼 조건이나 정정에 자주 쓰는 말로 찾은 문단은 없습니다. 다른 말로 적힌 조건은 찾지 못하니 앞뒤 글도 읽으세요.', 'hint'));
      area.append(box);
      return;
    }
    box.append(node('h3', '조건이나 반대 내용이 적힌 문단'),
      node('p', '‘다만’, ‘잠정’처럼 조건이나 정정에 자주 쓰는 말로 찾았습니다. 뜻을 읽고 고른 것이 아니어서 관계없는 문단이 섞이거나 중요한 문단이 빠질 수 있습니다. 앞뒤 글도 읽으세요.', 'hint'));
    if (candidates.length) box.append(node('p', '위 후보 중 이런 말이 있는 문단 · ' + candidates.map(line => line.paragraph + '문단 ‘' + line.word + '’').join(', ')));
    for (const line of lines) {
      const block = node('div', undefined, 'callout'), details = node('details'), list = node('ol');
      block.append(node('strong', '붙여넣은 본문 ' + line.paragraph + '문단 · ‘' + line.word + '’'), node('blockquote', line.text));
      if (joinedRows.has(line.paragraph)) block.append(node('p', JOINED));
      window.JournalDocumentFile?.appendPageInfo(block, line.paragraph);
      details.append(node('summary', '주변 원문 확인'), list);
      details.addEventListener('toggle', function expand() {
        if (!details.open) return;
        details.removeEventListener('toggle', expand);
        addNearbyRows(details, list, {...line, context:[]}, sourceRows(), '', line, joinedRows);
      });
      block.append(details, button('이 문단을 발췌문으로 사용', () => useExcerpt(line)));
      box.append(block);
    }
    if (more) box.append(node('p', '이런 말이 적힌 문단이 ' + more + '개 더 있습니다. 원문에서 확인하세요.', 'hint'));
    area.append(box);
  }
  function rememberSourcePhrase() {
    const row = currentRow();
    if (!row || byId('document-query').value.trim() !== row.text) return;
    const phrase = byId('source-phrase').value;
    if (phrase.trim()) sourcePhrases.set(row.articleBinding, {phrase, context:byId('search-context').value});
    else sourcePhrases.delete(row.articleBinding);
  }
  function clearSearchContext() {
    const row = currentRow();
    const sameQuery = row && row.text === byId('document-query').value.trim();
    const remembered = sameQuery && sourcePhrases.get(row.articleBinding);
    byId('source-phrase').value = remembered?.phrase || '';
    byId('search-context').value = remembered?.context || '';
    byId('search-context-options').open = Boolean(remembered?.context);
    byId('use-article-context').hidden = !sameQuery || !row.context || row.context === row.text;
    const lead = firstArticleLine();
    byId('use-article-title').hidden = !sameQuery || !lead || lead === row.text;
  }
  function firstArticleLine() {
    const lines = article.trim().split(/\r\n|[\n\r\u2028\u2029]/u);
    return lines.length > 1 ? lines[0].trim() : '';
  }
  function searchWithContext(context) {
    const row = currentRow();
    if (!context || row?.text !== byId('document-query').value.trim()) return;
    byId('search-context').value = context;
    rememberSourcePhrase();
    if (byId('document-text').value.trim()) findPassages();
  }
  byId('use-article-context').addEventListener('click', () => searchWithContext(currentRow()?.context));
  byId('use-article-title').addEventListener('click', () => searchWithContext(firstArticleLine()));
  function addColumnHints(block, text, query, passage, separateContext, annual) {
    if (passage.datedCell) {
      const cell = passage.datedCell;
      block.append(node('p', '자료 행의 ' + cell.column + '열 · ' + cell.heading + ' · 원문 표기 ' + cell.value));
    }
    const period = window.JournalEvidencePeriod.different(query, passage);
    if (period) {
      block.append(node('p', '질문에 적힌 시점은 ' + period.requested + ', 이 행 첫 칸은 ' + period.source
        + '입니다. 원표에서 기준 시점을 확인하세요.', 'callout'));
    }
    if (passage.matrixNavigation) block.append(node('p', '질문에 적힌 ‘' + passage.matrixNavigation.rowLabel +
      '’ 행입니다. 질문의 세부 조건과 단위는 원표에서 확인하세요.'));
    const columns = !passage.matrixNavigation && window.JournalEvidenceColumns.forRow(text, query, passage);
    if (columns) {
      const values = columns.cells.map(c => c.year + '년 · ' + c.column + '번째 수치 열 ' + c.value);
      block.append(node('p', '연도 머리글(' + columns.headerParagraph + '문단) 기준 · ' + values.join(' / ')));
      if (columns.ambiguousYears.length)
        block.append(node('p', '같은 연도의 열이 여러 개입니다. 원표에서 각 열의 상위 제목과 단위를 확인하세요.', 'callout'));
    }
    const matrix = passage.matrixCell;
    if (matrix) {
      block.append(node('p', matrix.rowLabel + ' 행 · ' + matrix.heading + ' 열 · 원문 값 ' + matrix.value +
        ' (머리글 ' + matrix.headerParagraph + '문단 · 자료 ' + matrix.rowParagraph +
        '문단 · 왼쪽에서 ' + matrix.column + '번째 열)'));
    }
    const metric = !separateContext && annual?.metric;
    if (annual?.scopeIssue === 'period') {
      block.append(node('p', '질문은 한 해의 특정 기간을 묻습니다. 연간 합계와 구별해 그 기간을 따로 집계한 원표를 확인하세요.', 'callout'));
    } else if (annual?.scopeIssue === 'unit') {
      block.append(node('p', '수치의 단위가 서로 다릅니다. 질문·표 머리글·셀에 적힌 단위와 배율을 대조하세요.', 'callout'));
    } else if (separateContext && annual?.metric) {
      block.append(node('p', '추가한 기사 문맥의 조건이 이 표에 적용되는지 확인하세요. 아래에서 해당 연도의 원표 항목을 펼칠 수 있습니다.', 'callout'));
    }
    if (metric) {
      block.append(node('p', metric.year + '년 · ' + metric.heading + ' · 원문 값 ' + metric.value +
        ' (머리글 ' + metric.headerParagraph + '문단 · 자료 ' + metric.rowParagraph +
        '문단 · 왼쪽에서 ' + metric.column + '번째 열)'));
    }
    if (annual) {
      const details = node('details');
      details.append(node('summary', annual.year + '년 원표 항목 ' + annual.cells.length + '개 보기'));
      details.addEventListener('toggle', function showCells() {
        if (!details.open) return;
        details.removeEventListener('toggle', showCells);
        const list = node('ul');
        for (const cell of annual.cells)
          list.append(node('li', cell.column + '열 · ' + cell.heading + ' · ' + cell.value));
        details.append(node('p', '머리글 ' + annual.headerParagraph + '문단 · 자료 ' + annual.rowParagraph + '문단'), list);
      });
      block.append(details);
    }
    const changes = window.JournalEvidenceColumns.changeNote(text, query, passage);
    for (const diff of changes?.comparisons || []) {
      block.append(node('p', '같은 묶음의 ' + diff.prior.year + '년 ' + diff.prior.column + '번째 열은 ' +
        diff.prior.value + ', ' + diff.current.year + '년 ' + diff.current.column + '번째 열은 ' +
        diff.current.value + '입니다. 두 표시값과 괄호 증감이 어긋납니다. 원보고서나 통계표에서 확인하세요.', 'callout'));
    }
  }
  function priorChangeCard(passage) {
    const {previous:earlier, current} = passage.changeRows;
    const location = '‘' + earlier.datedRowLabel + '’·‘' + current.datedRowLabel + '’ 행 · ‘' + earlier.datedCell.heading + '’ 열';
    const excerpt = citationRows([...passage.context, passage]);
    const card = node('div', undefined, 'source');
    card.append(node('strong', earlier.datedCell.heading + ' · 변경 이력'),
      node('p', '표에서 앞선 변경일 ' + earlier.datedRowLabel + ' · 원문 표기 ' + earlier.datedCell.value),
      node('p', '질문의 변경일 ' + current.datedRowLabel + ' · 원문 표기 ' + current.datedCell.value),
      node('blockquote', excerpt.text, 'verbatim'),
      button('머리글과 두 변경일을 발췌', () => useExcerpt(excerpt, location)));
    return card;
  }
  function annualCountSource(evidence) {
    const {counts:[previous,current], rows} = evidence;
    const section = node('section', undefined, 'annual-counts');
    section.append(node('h4', '취업자 수와 15세 이상 인구로 다시 계산하기'));
    const rate = ({employed,population}) => employed / population;
    const relative = (before,after) => (after / before - 1) * 100;
    const countLabel = n => n.toLocaleString('ko-KR') + '천 명';
    for (const entry of [previous,current]) {
      section.append(node('p', entry.year + '년 · 취업자 ' + countLabel(entry.employed) + ' ÷ 15세 이상 인구 ' +
        countLabel(entry.population) + ' × 100 = 약 ' + (rate(entry) * 100).toFixed(3) + '%'));
    }
    const low = ({employed,population}) => (employed - 0.5) / (population + 0.5);
    const high = ({employed,population}) => (employed + 0.5) / (population - 0.5);
    section.append(node('p', '두 해의 인원으로 계산한 상대 변화율은 약 ' +
      relative(rate(previous),rate(current)).toFixed(5) + '%입니다.'),
      node('p', '각 인원이 가장 가까운 천 명으로 반올림됐다고 가정하면 상대 변화율은 약 ' +
        relative(high(previous),low(current)).toFixed(5) + '%~' + relative(low(previous),high(current)).toFixed(5) +
        '%입니다. 이 범위에는 표본오차가 포함되지 않습니다.'));
    const snippet = citationRows(rows);
    const location = rows[0].text.trim() + ' · ' + previous.year + '년·' + current.year +
      '년 연간 행 · 취업자·15세 이상 인구 열(천 명) · 고용률 분모 각주';
    section.append(node('blockquote', snippet.text, 'verbatim'));
    window.JournalDocumentFile?.appendPageInfo(section, rows[0].paragraph);
    section.append(button('두 해의 인원과 분모 각주를 근거로 사용', () => useExcerpt(snippet, location)));
    return section;
  }
  function annualRateCard(passage) {
    const {population, measure, previous, current, change} = passage.annualRate;
    const label = population.replace(/세(이상|이하)/u, '세 $1') + ' ' + measure;
    const location = (change ? '' : '연간 ') + label + ' 행 · ' + previous.year + '년·' + current.year + '년 열' +
      (change ? ' · 전년대비 증감(%p) 행' : '');
    const card = node('div', undefined, 'source annual-rate');
    const base = Number(previous.value), end = Number(current.value);
    const digits = value => value.split('.')[1]?.length || 0;
    const places = Math.max(digits(previous.value), digits(current.value));
    card.append(node('strong', label),
      node('p', previous.year + '년 ' + previous.value + '% → ' + current.year + '년 ' + current.value + '%'));
    if (change) card.append(node('p', current.year + '년 전년 대비 증감 · 원표 표기 ' + change.value + '%p'));
    else {
      const difference = places <= 12 ? Number((end - base).toFixed(places)) : '(' + current.value + ' − ' + previous.value + ')';
      card.append(node('p', '두 표시값의 차이 ' + difference + '%p. 이 발췌에는 공표 증감 행이 없습니다.'));
    }
    const calculation = node('details');
    calculation.open = passage.annualRate.requestedUnit === '%';
    calculation.append(node('summary', '두 표시값으로 계산한 상대 변화율'));
    if (base > 0) {
      const pct = 100 * (end - base) / base;
      const value = Math.abs(pct) > 0 && Math.abs(pct) < 0.005
        ? (pct > 0 ? '0.005% 미만 증가' : '0.005% 미만 감소')
        : '약 ' + pct.toLocaleString('ko-KR', {maximumFractionDigits:2}) + '%';
      calculation.append(node('p', '(' + current.value + ' − ' + previous.value + ') ÷ ' + previous.value +
        ' × 100 = ' + value + '. 원표에 표시된 자릿수로 계산했습니다.'));
      if (!change && places <= 12) {
        // Conditional on rounding each percentage to the nearest displayed
        // place. These limits use only the two levels, without sampling error.
        const prevHalf = 0.5 * 10 ** -digits(previous.value), nextHalf = 0.5 * 10 ** -digits(current.value);
        const lower = (Math.max(0, end - nextHalf) / Math.min(100, base + prevHalf) - 1) * 100;
        const upper = (Math.min(100, end + nextHalf) / (base - prevHalf) - 1) * 100;
        calculation.append(node('p', '각 비율이 표시 자릿수에서 반올림됐다면 두 표시값만으로 가능한 상대 변화율의 범위는 약 ' +
          Number(lower.toFixed(2)) + '%~' + Number(upper.toFixed(2)) + '%입니다.'));
      }
      calculation.append(node('p', passage.annualCounts ? '아래 인원표에서 두 해의 취업자 수와 15세 이상 인구를 대조할 수 있습니다.' :
        '반올림 전 비율로 계산한 상대 변화율은 달라질 수 있습니다. 기사 수치가 맞는지 판정하려면 더 정밀한 비율이나 두 해의 분자와 분모를 대조하세요.'));
    } else calculation.append(node('p', '이전 해의 비율이 0%여서 상대 변화율을 계산할 수 없습니다.'));
    const entries = [...passage.context, passage];
    const snippet = citationRows(entries);
    const cited = change ? '연도 머리글과 두 행' : '연도 머리글과 비율 행';
    card.append(calculation, node('p', '붙여넣은 본문에서 발췌할 ' + cited), node('blockquote', snippet.text, 'verbatim'),
      button(cited + '을 근거로 사용', () => useExcerpt(snippet, location)));
    window.JournalDocumentFile?.appendPageInfo(card, passage.paragraph);
    if (passage.annualCounts) card.append(annualCountSource(passage.annualCounts));
    return card;
  }
  // An editor who asked for 서울 sees why a line about 서울특별시 is here.
  function nameNotices(passages) {
    const names = new Map();
    for (const {asked, found} of passages.flatMap(passage => passage.names || []))
      names.set(asked, (names.get(asked) || new Set()).add(found));
    return [...names].map(([asked, forms]) => {
      const found = [...forms];
      return '‘' + asked + '’' + particle(asked, '을', '를') + ' ' + found.map(form => '‘' + form + '’').join(', ') +
        particle(found.at(-1), '으로', '로') + '도 찾았습니다.';
    });
  }
  // The particle for the last syllable. 로 also follows ㄹ, and the names of the letters in LH and KDI end in a vowel.
  function particle(word, closed, open) {
    const end = (word.charCodeAt(word.length - 1) - 0xAC00) % 28;
    return end > 0 && !(end === 8 && open === '로') ? closed : open;
  }
  function findPassages(keepPublisherTag = false) {
    const typed = ['document-text', 'document-query', 'search-context', 'source-phrase'].map(id => byId(id).value);
    const [text, typedQuery, typedContext, phrase] = typed.map(joined);
    const query = typedQuery.trim();
    const area = byId('finder-results');
    area.replaceChildren();
    if (!text.trim() || !query) return message('finder-status', '원자료 본문과 찾을 표현을 입력하세요.', true);
    const articleContext = typedContext.trim();
    const separateContext = articleContext && articleContext !== query;
    const original = window.JournalEvidenceSearch.search(text, query, {articleContext, pdfSha256:window.JournalDocumentFile?.pdfSha256});
    const lookup = window.JournalEvidenceFinder.withSourcePhrase(text, query, phrase, original, {keepPublisherTag:keepPublisherTag === true});
    const passages = lookup.passages;
    let rows;
    const ambiguities = window.JournalEvidenceFinder.tableAmbiguities(text, query);
    const annualRows = new Map();
    if (!lookup.fiscalTable && !lookup.transcript && !lookup.labourScope && !lookup.householdScope && !lookup.wageBasis) {
      for (const p of passages) if (!p.years && !p.annualRate && !p.changeRows && !p.labourYearRows) annualRows.set(p, window.JournalEvidenceColumns.inspectAnnualRow(text, query, p));
    }
    const notices = [text, typedQuery, typedContext, phrase].some((value, i) => value !== typed[i])
      ? ['본문이나 찾을 표현의 풀어진 한글 자모를 합쳐 찾았습니다.'] : [];
    if ([...annualRows.values()].some(row => row?.scopeIssue === 'population'))
      notices.push('질문의 대상이나 범위를 이 표의 열에서 확인하기 어렵습니다. 해당 지역·집단·분야를 따로 집계한 자료인지 확인하세요.');
    if (lookup.notice) notices.push(lookup.notice);
    if (lookup.gap) notices.push(lookup.gap);
    if (lookup.state === 'needs-context') {
      const reasons = {
        'record-period':'기사에 적힌 기록 연도와 “몇 년 만”이라는 기간이 서로 맞는지 확인하세요.',
        'comparison-unit':'질문은 수량의 증감을 다루고 추가한 문맥에는 비율이 있습니다. 어느 단위를 비교할지 확인하세요.',
        'no-series':'이 지표와 기간을 함께 비교할 수 있는 연간 표를 확인하지 못했습니다. 자료의 기간과 표 머리글을 확인하세요.'
      };
      notices.push(reasons[lookup.reason] || '비교할 지표와 기간을 특정하기 어렵습니다. 기사 제목이나 앞뒤 문장의 지표·기간을 보충하세요.');
      byId('search-context-options').open = true;
    } else if (lookup.state === 'candidates') {
      notices.push('비교할 기간과 지표가 나타난 표의 행 ' + passages.length + '개를 찾았습니다.' +
        (lookup.usedArticleContext ? ' 입력한 기사 문맥을 함께 사용했습니다.' : ''));
    } else if (lookup.state === 'partial-series') {
      if (lookup.usedArticleContext) notices.push('입력한 기사 문맥을 함께 사용했습니다.');
    } else if (!lookup.gap && !lookup.transcript) {
      notices.push(passages.length ? '확인할 원문 후보 ' + passages.length + '개' : '해당 표현을 찾지 못했습니다. 다른 표현이나 원문의 표와 주석을 확인하세요.');
    }
    notices.push(...nameNotices(passages));
    if (lookup.phraseLabelOmitted) notices.push('분리 표기된 발행처·독자층은 원자료 검색어에서 제외했습니다.');
    if (lookup.phraseLabelIncluded) notices.push('분리 표기된 발행처·독자층까지 포함해 검색했습니다.');
    if (lookup.phraseSearch === 'matched') notices.push('입력한 원자료 표현의 후보를 먼저, 기사 주장으로만 찾은 후보를 이어서 표시합니다. 시점·수치·부정 표현을 원문에서 대조하세요.');
    if (lookup.phraseSearch === 'no-match') notices.push('입력한 원자료 표현으로 찾은 추가 문단은 없습니다.');
    if (lookup.phraseSearch === 'structured') notices.push('기사 주장의 표·발언·범위 대조 결과를 표시합니다. 원자료 표현은 일반 문단 검색에 적용됩니다.');
    if (lookup.needsPublicationDate) notices.push('‘올해’처럼 상대적인 시점은 기사 발행일과 원표의 연도를 대조하세요.');
    if (ambiguities.length) notices.push('같은 번호의 표 제목이 여러 개 있습니다.');
    message('finder-status', notices.join(' '));
    if (lookup.phraseLabelOmitted || lookup.phraseLabelIncluded) {
      area.append(button(lookup.phraseLabelOmitted ? '발행처 표지를 포함해 다시 찾기' : '발행처 표지를 빼고 다시 찾기',
        () => findPassages(lookup.phraseLabelOmitted === true)));
    }
    if (lookup.reserveUseChoice) {
      const choice = button('이 지출 구절만 찾기 · ' + lookup.reserveUseChoice, () => {
        byId('document-query').value = lookup.reserveUseChoice;
        clearSearchContext();
        findPassages();
      });
      area.append(choice);
    }
    for (const item of ambiguities) {
      const block = node('div', undefined, 'callout');
      block.append(node('strong', '표 ' + item.number + ' · 서로 다른 제목 ' + item.headings.length + '개'));
      const entries = node('ul');
      for (const h of item.headings) {
        entries.append(node('li', '붙여넣은 본문 ' + h.paragraph + '문단 · ' + h.title));
      }
      block.append(entries, node('p', '확인하려는 대상과 기간에 맞는 표를 고르고 원본에서 쪽과 표 제목을 확인하세요.'));
      area.append(block);
    }
    let results = area;
    const sourceRows = () => rows ??= documentRows(text);
    const joinedRows = new Set(measured || !passages.length ? [] : window.JournalEvidenceFinder.joinedColumns(text));
    const matrixTable = !lookup.fiscalTable && !lookup.labourScope && lookup.yearMatrix;
    const matrixHeader = matrixTable && sourceRows()[matrixTable.headerParagraph - 1];
    const browser = matrixTable && matrixBrowser(matrixTable, matrixHeader);
    const fallbackCount = passages.filter(passage => !passage.fiscalNavigation).length;
    if (fallbackCount && (lookup.gap || lookup.state === 'needs-context')) {
      results = node('details');
      results.append(node('summary', '표현이 겹친 위치 ' + fallbackCount + '개 보기'));
    }
    const englishSpeakers = lookup.state === 'ordinary' && !lookup.gap && !lookup.transcript
      ? window.JournalEvidenceTranscript?.englishSpeakerContexts?.(text,passages) : null;
    for (const passage of passages) {
      if (passage.changeRows || passage.annualRate) {
        const card = passage.changeRows ? priorChangeCard(passage) : annualRateCard(passage);
        if (passage.changeRows) window.JournalDocumentFile?.appendPageInfo(card, passage.paragraph);
        results.append(card);
        continue;
      }
      const block = node('div', undefined, 'source');
      if (passage.phraseMatch) {
        const matchedBy = {article:'기사 주장', phrase:'입력한 원자료 표현', both:'기사 주장과 원자료 표현'};
        block.append(node('p', matchedBy[passage.phraseMatch] + '으로 찾은 후보', 'hint'));
      }
      const years = passage.labourYearRows;
      const comparisonExcerpt = years && citationRows([...passage.context, passage]);
      if (years) {
        block.append(node('strong', years.previous + '년과 ' + years.current + '년 연간 ' + years.measure),
          node('blockquote', comparisonExcerpt.text, 'verbatim'));
      } else {
        block.append(node('strong', '붙여넣은 본문 ' + passage.paragraph + '문단'), node('blockquote', passage.text));
      }
      if (!lookup.fiscalTable && passage.fiscalStage) block.append(node('p', '찾은 예산 단계 · ' + window.JournalEvidenceFiscal.label(passage.fiscalStage)));
      if (joinedRows.has(passage.paragraph)) block.append(node('p', JOINED, 'callout'));
      const speaker = passage.speaker;
      let excerpt = speaker ? {text:speaker.excerpt, paragraph:passage.paragraph, startParagraph:speaker.paragraph} : passage;
      const includeSpeaker = speaker && speaker.paragraph !== passage.paragraph;
      if (speaker) {
        block.append(node('p', '회의록 발언자 · ' + speaker.label + ' (' + speaker.paragraph + '문단)'));
        if (speaker.match === 'adjacent-reply')
          block.append(node('p', '앞사람이 한 발언을 단서로 찾은 답변입니다. ‘주변 원문 확인’에서 누구의 표현인지 대조하세요.', 'callout'));
        else if (speaker.exactQuote === false)
          block.append(node('p', '인용문과 일부 단어가 겹칩니다. 발언의 실제 표현과 수치를 대조하세요.', 'callout'));
      }
      window.JournalDocumentFile?.appendPageInfo(block, passage.paragraph);
      const fiscal = passage.fiscalCell;
      let tableLocation = '';
      if (passage.reserveUse) {
        const item = passage.reserveUse;
        if (item.clause) block.append(node('p', '문장 중 원표로 대조한 구절 · ' + item.clause),
          node('p', '뒤에 이어지는 정책 입장은 발표 원문에서 따로 확인하세요.'));
        excerpt = citationRows([...passage.context, passage]);
        tableLocation = item.caption + ' · ‘' + item.rowLabel + '’ 행 × 지출액 열 · 단위 ' + item.unit;
        block.append(node('p', tableLocation),
          node('p', '지출결정액 ' + item.decided + ' · 지출액 ' + item.spent + ' (' + item.unit + ')', 'verbatim'));
        if (!item.matchedPurpose) {
          block.append(node('p', '이 값은 용도별 표의 합계입니다. ‘' + item.purpose + '’에 쓴 금액은 이 행에서 확인할 수 없습니다.'),
            node('p', '표에 따로 적힌 용도별 지출 예 · ' + item.exampleUses.map(row => row.label + ' ' + row.spent + item.unit).join(' · ')));
        }
      } else if (fiscal) {
        excerpt = citationRows([...passage.context, passage]);
        const coordinate = fiscalLocation(fiscal);
        tableLocation = coordinate + ' · 단위 ' + fiscal.unit;
        block.append(node('p', window.JournalEvidenceFiscal.label(fiscal.stage) + ' · ' + coordinate),
          node('p', '원문 표기 ' + fiscal.value + ' · 단위 ' + fiscal.unit + ' · 머리글 ' + fiscal.headerParagraph + '문단', 'verbatim'),
          node('p', '원본에서 이 표가 실린 쪽과 머리글·단위를 대조하세요.'));
        if (fiscal.amountComparison) {
          const {claimText, claimWon, cellWon, same} = fiscal.amountComparison;
          const won = value => BigInt(value).toLocaleString('ko-KR') + '원';
          const comparison = same
            ? '질문의 ‘' + claimText + '’과 표에 인쇄된 값은 모두 ' + won(cellWon) + '입니다.'
            : '질문의 ‘' + claimText + '’은 ' + won(claimWon) + ', 표에 인쇄된 값은 ' + won(cellWon) + '입니다. 원표의 반올림 자릿수와 주석을 확인하세요.';
          block.append(node('p', comparison, 'amount-comparison'));
        }
        if (fiscal.stage === 'executionRate') {
          block.append(node('p', fiscal.basis ? '원표에 적힌 집행률의 분모 · ' + fiscal.basis :
            '이 열에는 집행률의 분모가 적혀 있지 않습니다. 어떤 예산액을 기준으로 했는지 원표 주석을 확인하세요.'));
        }
      } else if (passage.fiscalNavigation) {
        const guide = passage.fiscalNavigation;
        const coordinate = guide.column ? fiscalLocation(guide) : '‘' + guide.rowLabel + '’ 행';
        const location = [guide.caption, coordinate].filter(Boolean).join(' · ');
        tableLocation = guide.column ? location + ' · 단위 확인 필요' : location;
        block.append(node('p', location));
        if (guide.reserveGroup) {
          excerpt = citationRows([...passage.context, passage]);
          block.append(node('p', '같은 해의 예산·지출결정액·지출액과 표 머리글·단위를 함께 발췌합니다. 필요한 금액 열은 원표에서 확인하세요.'));
        }
        if (guide.column) {
          block.append(node('p', '원문 표기 ' + guide.value + ' · 단위 미확인', 'verbatim'),
            node('p', '머리글 ' + guide.headerParagraph + '문단을 원본과 대조해 이 셀에 적용되는 단위를 확인하세요.'));
        } else if (guide.reason === 'context') {
          block.append(node('p', '이 행이 기사 문맥에서 지정한 범위를 따로 집계하는지 원표에서 확인하세요.'));
        } else if (!guide.reserveGroup) {
          block.append(node('p', '붙여넣은 표에서 이 행의 열을 구분하기 어렵습니다. 원본에서 연도·예산 단계·단위를 대조하세요.'));
        }
      } else if (years) {
        excerpt = comparisonExcerpt;
        tableLocation = passage.context[0].text.trim() + ' · ' + years.previous + '년·' + years.current + '년 연간 행 · ' + years.measure + ' 열';
      } else if (passage.years?.length) {
        const period = passage.years[0] + '~' + passage.years.at(-1) + '년';
        tableLocation = period + ' 연간 증감 행';
        block.append(node('p', '원표에 실린 기간 · ' + period));
        if (passage.yearCoverage) {
          const firstMissing = Math.min(...passage.yearCoverage.missingYears);
          const lastMissing = passage.years[0] - 1;
          const missing = firstMissing === lastMissing ? firstMissing + '년' : firstMissing + '년부터 ' + lastMissing + '년까지';
          const limit = missing + '의 기록은 추가 자료로 확인하세요.';
          block.append(node('p', limit, 'callout'));
          tableLocation += ' · ' + limit;
        }
        excerpt = citationRows([...passage.context, passage]);
      } else if (passage.labourScope) {
        block.append(node('p', '원자료의 기간 · ' + passage.context[0].text.trim()));
        excerpt = citationRows([...passage.context, passage]);
      } else if (passage.wageBasis) {
        block.append(node('p', passage.wageBasis.note, 'callout'));
        if (passage.wageBasis.periodHeading) {
          block.append(node('p', '붙여넣은 본문의 기간 표지 · ' + passage.wageBasis.periodHeading.text.trim()));
          excerpt = citationRows([passage.wageBasis.periodHeading, passage]);
        }
      } else if (!lookup.fiscalTable && !speaker && !lookup.householdScope && !lookup.wageBasis) {
        const annual = annualRows.get(passage);
        addColumnHints(block, text, query, passage, separateContext, annual);
        const metric = !separateContext && annual?.metric;
        if (passage.matrixCell) {
          tableLocation = matrixLocation(passage.matrixCell.rowLabel, passage.matrixCell.heading, matrixTable.caption);
          excerpt = citationRows([matrixTable.caption, matrixTable.legend, matrixHeader, passage]);
        } else if (passage.datedCell) {
          tableLocation = matrixLocation(passage.datedRowLabel, passage.datedCell.heading) +
            ' (붙여넣은 본문 ' + passage.paragraph + '문단 · 자료 행 ' + passage.datedCell.column + '열)';
          excerpt = citationRows([passage.context[0], passage]);
        } else if (metric) {
          tableLocation = matrixLocation(metric.year + '년', metric.heading);
          excerpt = citationRows([sourceRows()[metric.headerParagraph - 1], passage]);
        }
      }
      const merged = passage.mergedLabels;
      if (merged) {
        const above = '위쪽 행의 ' + merged.labels.map(({column, label}) => (column || '첫 칸') + ' · ' + label).join(', ');
        // Only the order of the cells tells whose row it is.
        block.append(node('p', merged.short ? '머리글보다 칸이 적은 행입니다. ' + above + '에 딸린 행인지 원표에서 확인하세요.' :
          above + ', 원표에서 확인', 'callout'));
        // The row alone does not say whose number it holds.
        if (excerpt === passage) excerpt = citationRows([...merged.rows, passage]);
      }
      if (passage.context.length) {
        const details = node('details');
        details.append(node('summary', '주변 원문 확인'));
        const list = node('ol');
        const entries = [...passage.context, passage].sort((a, b) => a.paragraph - b.paragraph);
        for (const entry of entries) {
          const item = node('li');
          item.value = entry.paragraph;
          if (entry === passage) item.append(node('strong', '선택한 문단 '));
          item.append(node('span', entry.text, 'verbatim'));
          list.append(item);
        }
        details.append(list);
        details.addEventListener('toggle', function expand() {
          if (!details.open) return;
          details.removeEventListener('toggle', expand);
          addNearbyRows(details, list, passage, sourceRows(), tableLocation, excerpt, joinedRows);
        });
        block.append(details);
      }
      const englishSpeaker = englishSpeakers?.get(passage.paragraph);
      if (englishSpeaker && !speaker) {
        const preview = node('details');
        preview.append(node('summary','원문의 화자 표지 · ' + englishSpeaker.label + ' (' + englishSpeaker.startParagraph + '~' + passage.paragraph + '문단)'),
          node('blockquote',englishSpeaker.text,'verbatim'), button('화자 표지부터 이 문단까지 발췌', () => useExcerpt(englishSpeaker)));
        block.append(preview);
      }
      if (includeSpeaker) {
        const preview = node('details');
        preview.append(node('summary', '발췌할 발언 원문 (' + speaker.paragraph + '~' + passage.paragraph + '문단)'),
          node('blockquote', speaker.excerpt, 'verbatim'));
        block.append(preview);
      }
      if (tableLocation) {
        const label = passage.reserveUse ? '용도별 지출과 전체 합계를 함께 발췌' : passage.yearCoverage ? '표에 실린 기간만 발췌' : years ? '두 해의 행과 표 머리글·주석 발췌' :
          passage.fiscalNavigation?.reserveGroup ? '선택한 행과 같은 해의 표 문맥 발췌' :
          fiscal && fiscal.stage !== 'executionRate' ? '금액 행과 표 머리글·단위 발췌' :
          passage.fiscalNavigation ? '이 행을 발췌하고 원표 위치 확인' : '이 행을 발췌하고 표 위치 확인';
        block.append(button(label, () => useExcerpt(excerpt, tableLocation)));
      } else {
        const navigation = passage.matrixNavigation;
        if (browser && navigation) {
          const label = '‘' + navigation.rowLabel + '’ 행의 ' + navigation.year + '년 열 직접 대조';
          block.append(button(label, () => browser.openAt(navigation.rowParagraph, navigation.year)));
        }
        const label = passage.labourScope || passage.wageBasis?.periodHeading ? '기간 표지와 구절을 함께 발췌' :
          includeSpeaker ? '발언자 표지부터 이 문단까지 발췌' : merged ? '표 머리글과 위쪽 행을 함께 발췌' : '이 문단을 발췌문으로 사용';
        block.append(button(label, () => useExcerpt(excerpt)));
        if (passage.wrappedOpening && excerpt === passage && !separateContext && !lookup.gap && lookup.state === 'ordinary') {
          const together = citationRows([passage.wrappedOpening, passage]);
          const preview = node('details');
          preview.append(node('summary', '연도와 대상이 적힌 앞 문단 보기 (' + together.startParagraph + '~' + together.paragraph + '문단)'),
            node('blockquote', together.text, 'verbatim'), button('이 두 문단을 함께 발췌', () => useExcerpt(together)));
          block.append(preview);
        }
      }
      (passage.fiscalNavigation ? area : results).append(block);
    }
    if (results !== area) area.append(results);
    if (browser) area.append(browser.details);
    // Candidates that only share some words are folded away, so words near them would mislead.
    if (!measured && passages.length && results === area) addQualifiers(area, text, query, passages, sourceRows, joinedRows);
  }
  byId('find-passages').addEventListener('click', findPassages);
  byId('source-phrase').addEventListener('keydown', event => {
    // In Safari the Enter that ends a Korean composition comes after it, with only keyCode 229 to tell.
    if (event.key === 'Enter' && !event.isComposing && event.keyCode !== 229) {
      event.preventDefault();
      findPassages();
    }
  });
  for (const id of ['document-text', 'document-query', 'search-context', 'source-phrase']) byId(id).addEventListener('input', () => {
    if (id === 'source-phrase' || id === 'search-context') rememberSourcePhrase();
    if (id === 'document-text') {
      if (excerptFrom) excerptFrom = 'before';
      byId('excerpt-note').hidden = true;
      offerPdfLocation(null);
      updateNextSearch();
    }
    if (id === 'document-query') clearSearchContext();
    byId('finder-results').replaceChildren();
    message('finder-status', '');
  });
  byId('source-form').addEventListener('input', event => {
    clearFieldCopy();
    dirty = true;
    const documentField = event.target.id.replace(/^source-/u, '');
    if (documentFields.includes(documentField)) typedDocumentFields.add(documentField);
    if (event.target.id === 'source-excerpt') offerPdfLocation(null);
    if (['source-excerpt','source-url','source-pdfPage'].includes(event.target.id) && sourcePdfHash) {
      sourcePdfHash = '';
      if (pdfProposal) offerPdfLocation(pdfProposal);
      const locator = byId('source-locator');
      if (suggestedLocator && locator.value === suggestedLocator) {
        const parts = suggestedLocator.split(' · ');
        if (/^PDF \d+(?:~\d+)?쪽$/u.test(parts.at(-1))) {
          parts.pop();
          suggestedLocator = locator.value = parts.join(' · ');
        }
      }
      if (event.target.id === 'source-excerpt' && draftPageLabel()) setLocationReview(true);
      message('source-status', '자료 입력이 바뀌어 PDF 판본 연결을 해제했습니다. 원문에서 발췌문과 쪽을 다시 대조하세요.');
    }
    if (event.target.id === 'source-locator') { suggestedLocator = ''; offerParagraph(''); }
    if (event.target.id === 'source-excerpt') offerParagraph('');
    if (event.target.id === 'source-url' && byId('source-pdfPage').value) {
      byId('source-pdfPage').value = '';
      message('source-status', '문서 주소를 바꿨습니다. 새 주소에서 확인한 PDF 쪽번호를 입력하세요.');
    }
    if (!byId('source-location-review').hidden && ['source-title', 'source-url', 'source-version', 'source-pdfPage', 'source-locator', 'source-excerpt',
      ...(staleDetailsOnly && !measured ? ['source-originUrl'] : [])].includes(event.target.id)) {
      // Without an excerpt there is nothing that the details could be wrong for.
      const asks = (staleDetailsOnly === 'origin' ? strayOrigin() : keepsDetails()) && (measured || !!byId('source-excerpt').value.trim());
      setLocationReview(!staleDetailsOnly || asks, false, staleDetailsOnly);
    }
    if (event.target.id === 'source-excerpt' && detailsFrom?.file && event.target.value.trim() && keepsDetails() &&
        !hasExcerpt(detailsFrom.text, event.target.value)) setLocationReview(true, false, byId('source-location-review').hidden || !!staleDetailsOnly);
    if (['title', 'url', 'version', ...(measured ? [] : ['originUrl'])].includes(documentField)) claimTypedDetails();
    askAboutCarriedDetails();
    sourceDraftEdited();
  });
  byId('return-source-draft').addEventListener('click', () => {
    byId('sources-panel').open = true;
    byId('source-' + (editingId ? 'excerpt' : 'title')).focus();
  });
  byId('row-filter').addEventListener('change', () => showQueue());
  byId('sign-again').addEventListener('click', () => {
    const row = currentRow();
    try {
      const signed = engine.signAgain(row, sources);
      const number = result.rows.indexOf(row) + 1;
      receipts = receipts.map(receipt => receipt?.rowId === row.id ? signed : receipt);
      drafts.delete(row.id);
      dirty = true;
      if (byId('row-filter').value === 'marked') currentId = nextMarked(row);
      refresh();
      tellOfRow(number + '번 문장을 다시 본 것으로 기록했습니다. 판단은 그대로입니다. ' + (result.sourcesChangedCount
        ? '다시 볼 판단이 ' + result.sourcesChangedCount + '개 남았습니다.' : '다시 볼 판단이 더 없습니다.'));
      focusCase();
    } catch (err) { message('review-status', err.message, true); }
  });
  byId('source-search').addEventListener('input', filterSources);
  // The ticks for what the editor has checked. A change of the input takes them back.
  const ticks = () => ['acknowledged', 'content-checked', 'correction-checked', 'reported-checked', 'record-checked'].filter(id => byId(id).checked);
  let tickedBefore = [];
  byId('decision-form').addEventListener('input', event => {
    if (event.target.id === 'source-search') return;
    if (!measured) {
      clearRefusal();
      // The box itself has changed already.
      tickedBefore = ticks().filter(id => id !== event.target.id);
    }
    if (event.target.id !== 'acknowledged') byId('acknowledged').checked = false;
    if (!['reported-checked','record-checked','acknowledged','reason'].includes(event.target.id)) {
      byId('reported-checked').checked = false;
      byId('record-checked').checked = false;
    }
    if (['verdict','content-status'].includes(event.target.id)) updateGuidance();
    else if (['row-sources','content-sources'].some(list => byId(list).contains(event.target))) {
      updateReportedPart();
      showNumberNotes();
    }
    if (!['content-checked','acknowledged'].includes(event.target.id)) byId('content-checked').checked = false;
    if (!['correction-checked','acknowledged'].includes(event.target.id)) byId('correction-checked').checked = false;
    if (!measured) {
      const now = ticks();
      if (tickedBefore.some(id => !now.includes(id))) showTickNote('내용을 바꿔 확인 표시를 지웠습니다. 다시 확인하고 표시하세요.');
      else if (event.target.id === 'acknowledged' && event.target.checked) showTickNote();
    }
    if (currentId) {
      const previousDraft = drafts.get(currentId);
      drafts.set(currentId, {...decisionDraft(), afterEdit: previousDraft?.afterEdit === true, ...(previousDraft?.sourceEdit ? {sourceEdit: true} : {}), ...(previousDraft?.sourceLink ? {sourceLink: true} : {}),
        ...(previousDraft?.recorded && {recorded: previousDraft.recorded}),
        ...(previousDraft?.formerText && {formerText: previousDraft.formerText}),
        ...speechRecovery(previousDraft, previousDraft?.speechRecovery && 'edited')});
      const prior = receipts.find(r => r.rowId === currentId);
      const pending = !!workspace.draftChangesRecord(drafts.get(currentId), prior);
      // Without its tick, a kept copy of the recorded verdict would hide that verdict.
      if (!pending && drafts.get(currentId).reportedFactChecked) drafts.delete(currentId);
      if (!!currentRow().draftPending !== pending) refresh(true);
      byId('prior-note').textContent = priorNote(currentRow(), drafts.get(currentId));
    }
    dirty = true;
  });
  byId('decision-form').addEventListener('submit', event => {
    event.preventDefault();
    const row = currentRow();
    if (!row) return;
    const decision = decisionDraft();
    try {
      const findNext = event.submitter === byId('save-find-next') && !byId('save-find-next').hidden;
      const receipt = engine.decide(row, decision, sources);
      receipts = receipts.filter(r => r && r.rowId !== row.id).concat(receipt);
      drafts.delete(row.id);
      const savedIndex = result.rows.indexOf(row);
      const remaining = [...result.rows.slice(savedIndex + 1), ...result.rows.slice(0, savedIndex)].filter(isOpen);
      const pending = remaining.find(candidate => candidate.status === 'pending');
      const changed = workspace.draftChangesRecord(receipt, row.receipt || undefined);
      const next = pending || (changed ? remaining[0] : null);
      currentId = next?.id || row.id;
      if (byId('row-filter').value === 'marked') {
        if (findNext && pending) byId('row-filter').value = 'open';
        else currentId = nextMarked(row);
      }
      dirty = true;
      countUnsaved(unsaved + 1);
      refresh();
      tellOfRow((savedIndex + 1) + '번 문장에 ‘' + labels[receipt.status] + '’ 판단을 기록했습니다.');
      if (studyFrame && studyNonce) {
        studyReply('journal-study-used', {status: receipt.status, sourceIds: receipt.sourceIds, reason: receipt.reason,
          ...(receipt.contentSourceIds?.length && {contentSourceIds: receipt.contentSourceIds})});
      }
      if (findNext && pending && currentId === pending.id && byId('document-text').value.trim() && !editingId && !sourceDraftIsDirty()) {
        openSourceTools(true);
      } else if (currentId) {
        focusCase();
      } else {
        byId('row-filter').focus();
      }
    } catch (err) {
      if (measured) return message('review-status', err.message, true);
      // The last tick confirms all the rest, so whatever else is missing comes before it.
      const rest = {...decision, acknowledged:true};
      let refused = decision, text = err.message, field = null;
      try { engine.decide(row, rest, sources); } catch (first) { [refused, text] = [rest, first.message]; }
      try {
        field = engine.refusedField(row, refused, sources);
        // Without the tick for reported words the engine asks for another source, even beside a fit one.
        if (field === 'reportedFactChecked' && engine.refusedField(row, {...rest, reportedFactChecked:true}, sources) !== 'contentSourceIds')
          text = '말한 내용을 별도 자료로 확인했으면 ‘말한 내용이 맞는지 …’ 확인란에 표시하세요.';
      } catch { /* no field, as for sources that cannot be read */ }
      showRefusal(decision.status ? text : '문장 판단을 고르세요.', field);
    }
  });
  byId('case').addEventListener('keydown', event => {
    if (measured || event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return;
    const records = event.ctrlKey || event.metaKey;
    // Enter alone in the search box would submit the form before a source is chosen.
    if (records || event.target.id === 'source-search') event.preventDefault();
    // A key that is held down records one sentence.
    if (records && !event.repeat) byId('decision-form').requestSubmit(byId('record'));
  });
  function sourceFormData() {
    return Object.fromEntries(sourceFields.map(k => [k, byId('source-' + k).value]));
  }
  function currentWork() {
    const rowDrafts = [...drafts].map(([rowId, {oldFile, ...data}]) => ({rowId, data: withoutTicks(data),
      ...(!oldFile && {articleBinding: result.rows.find(row => row.id === rowId)?.articleBinding})}));
    return {
      format: schema, article: hasCommittedArticle ? article : '', sources, receipts, demo, articleAssessment, articleAssessmentDraft, articleDraft: currentArticleDraft(),
      rowFilter: byId('row-filter').value,
      ...(blindReview ? {blindReview} : hasViews() ? {missingViews:currentViews()} : {}),
      ...(!blindReview && byId('article-date').value.trim() && {articleDate:byId('article-date').value}),
      ...(!measured && {savedAt:new Date().toISOString(), pageVersion}),
      rowDrafts, currentId, sourceDraft: {id: editingId, prefillId, fields: sourceFormData(),
        ...(prefillId && typedDocumentFields.size && {typedDocumentFields:[...typedDocumentFields]}),
        ...(sourcePdfHash ? {pdfSha256:sourcePdfHash} : {}),
        ...(suggestedLocator ? {suggestedLocator} : {}),
        ...(!byId('source-location-review').hidden ? {locationReview: byId('source-location-checked').checked ? 'confirmed' : 'pending'} : {}),
        ...(staleDetailsOnly && !measured ? {staleDetails: staleDetailsOnly} : {}),
        ...(sourceDraftIsDirty() ? {targetBinding: sourceForRow, panelOpen: byId('sources-panel').open} : {})}
    };
  }
  // Nothing is kept outside this window, so a few verdicts without a file are worth a word.
  let unsaved = 0;
  function countUnsaved(count) {
    unsaved = count;
    byId('save-note').hidden = measured || unsaved < 3;
    byId('save-note-text').textContent = '작업 파일에 아직 담지 않은 판단이 ' + unsaved + '개 있습니다. 창이 닫히면 사라집니다.';
  }
  byId('save-from-review').addEventListener('click', () => {
    exportWork();
    // The usual message stands in a section that may be closed.
    tellOfRow(byId('file-status').textContent);
    byId('row-heading').focus({preventScroll:true});
  });
  function exportWork() {
    if (!hasWork()) return message('file-status', '저장할 기사를 먼저 입력하세요.', true);
    try {
      const name = blindReview ? 'journal-work-' + blindReview.pairId + '-' + blindReview.slot + '.json' : fileName('journal-factcheck-work.json', '작업', article || currentArticleDraft());
      const corrected = savesCorrected() && {articleDraft:joinOffer.preview.value};
      download(JSON.stringify({...currentWork(), ...corrected}, null, 2), name, 'application/json');
      countUnsaved(0);
      message('file-status', '작업 파일 내려받기를 요청했습니다. 닫기 전에 파일이 저장됐는지 확인하세요.' +
        (corrected ? ' 미리 보기에서 고친 글은 파일을 다시 열면 ‘검토할 기사’에 나옵니다.'
          : isEdited(joinOffer) ? ' 미리 보기에서 고친 글은 파일에 없습니다. 남기려면 ‘줄바꿈을 이어 붙이기’를 누른 뒤 다시 저장하세요.' : ''));
    } catch (err) { message('file-status', '작업 파일을 만들 수 없습니다. ' + err.message, true); }
  }
  function exportReviewInput() {
    if (!result?.rows.length || !articleIsCommitted()) {
      return message('file-status', '현재 기사로 검토 목록을 만든 뒤 독립 평가용 파일을 저장하세요.', true);
    }
    const open = withAccess();
    if (open.length && !confirm('원자료 ' + sourceNames(open) + '의 주소에 접속용 토큰이나 서명이 들어 있습니다. 독립 평가용 파일에는 주소가 그대로 들어가 받은 사람도 자료를 열 수 있습니다. 이대로 만들까요? 취소하면 ‘자료 수정’에서 뺀 주소로 바꿀 수 있습니다.')) return;
    try {
      const packet = workspace.independentInput(currentWork());
      download(JSON.stringify(packet, null, 2), fileName('journal-independent-review.json', '독립평가용'), 'application/json');
      message('file-status', '독립 평가용 파일 내려받기를 요청했습니다. 두 편집자는 이 파일을 각자 열고 평가한 뒤 작업 파일을 저장하세요.');
    } catch (err) { message('file-status', '독립 평가용 파일을 만들 수 없습니다. ' + err.message, true); }
  }
  // The sentence that a file meant by each row id. An id is a place in the article, so after
  // another cut the same id can be another sentence. Older files do not say it for every draft.
  function savedCut(w, bindings) {
    const cut = new Map([...w.receipts, ...w.rowDrafts].filter(record => typeof record?.articleBinding === 'string')
      .map(record => [record.rowId, record.articleBinding]));
    try {
      // Ratings stay in the file when the article is edited. Those of an earlier article share no
      // sentence with this one, and they say nothing about the cut.
      const rated = JSON.parse(w.articleAssessment.coreBinding)[1], known = new Set([...bindings.values(), ...cut.values()]);
      if (rated.some(([, binding]) => known.has(binding))) return new Map([...rated, ...cut]);
    } catch (_) { /* no rating, or one from before this record */ }
    return cut;
  }
  function ratedDimensions(assessment, draft) {
    return [...new Set([...Object.keys(assessment?.ratings || {}), ...Object.keys(draft?.entries || {})])];
  }
  function unplacedText() {
    return '파일을 저장한 뒤 문장을 나누는 방식이 바뀌어, 지금 문장과 맞지 않는 기록이 있습니다. ' + unplacedCounts() +
      '를 연결하지 못했습니다. 그 내용은 원래 파일에 남아 있습니다.' + (unplaced.ratings ? ' 문장을 검토한 뒤 편향 평가도 다시 하세요.' : '');
  }
  function restoreWork(w) {
    workspace.validateWork(w);
    // Ask explicitly before applying any receipt from a file. A structurally valid record does not identify its author.
    const savedAt = typeof w.savedAt === 'string' ? localTime(w.savedAt) : '';
    const about = measured ? '' : '여는 파일 · ' + quotedLine(w.article || w.articleDraft) + (/^\d{4}-\S+ \d\d:\d\d \(/.test(savedAt) ? ' · 저장 ' + savedAt : ' · 저장 시각은 파일에 없음');
    if (!canReplace(about)) return;
    // The Rust reader passes over these keys, so they are read here.
    const views = readViews(w.missingViews);
    const date = typeof w.articleDate === 'string' ? w.articleDate : '';
    const hasReviewWork = w.receipts.length > 0 || w.rowDrafts.length > 0 || w.articleAssessment != null ||
      w.articleAssessmentDraft != null || (w.article.trim() && w.articleDraft !== w.article) || workspace.hasSourceDraft(w) || hasViews(views) || !!date.trim();
    const trust = !hasReviewWork || confirm('본인이나 신뢰하는 편집자가 저장한 작업을 이어갈까요? 확인을 누르면 작성 중인 기사·원자료와 판단 기록, 빠진 관점에 적은 답, 기사 날짜를 복원합니다. 독립적으로 검토하려면 취소를 누르세요. 확정한 기사와 등록된 원자료만 엽니다.' + (about && '\n' + about));
    const text = w.article || w.articleDraft;
    let keep = trust ? w.receipts.filter(r => r && typeof r.rowId === 'string') : [];
    const checked = engine.prepare(text, w.sources, keep);
    const blindFile = Object.hasOwn(w, 'blindReview');
    const tag = w.article.trim() ? workspace.blindTag(w.blindReview) : null;
    // A returned blind file may carry extra metadata on evidence, decisions or drafts.
    // Restore only the fields understood by the editor, including for a malformed tag.
    const catalog = blindFile || !trust ? w.sources.map(workspace.sourceInput) : w.sources;
    // Recover attribution inputs as drafts. A superseded content verdict cannot be exported as a receipt.
    const attributionDrafts = checked.rows.filter(row => row.attributionDraft);
    if (blindFile) keep = checked.rows.map(row => row.receipt || row.priorDecision).filter(Boolean);
    else {
      const migrated = new Set(attributionDrafts.map(row => row.id));
      keep = keep.filter(receipt => !migrated.has(receipt.rowId));
    }
    resetWork(text, catalog, keep, w.demo || catalog.some(isMock), tag, !!w.article.trim());
    const bindings = new Map(result.rows.map(row => [row.id, row.articleBinding])), cut = savedCut(w, bindings);
    if (trust) {
      if (!blindFile) {
        setViews(views);
        byId('article-date').value = date;
      }
      const fits = (rowId, binding) => bindings.has(rowId) && (typeof binding !== 'string' || binding === bindings.get(rowId));
      const draftFits = ({rowId, articleBinding}) => fits(rowId, articleBinding ?? cut.get(rowId));
      unplaced = {receipts: w.receipts.filter(r => r && !fits(r.rowId, r.articleBinding)).length,
        drafts: w.rowDrafts.filter(d => !draftFits(d) && workspace.draftChangesRecord(d.data)).length, ratings: 0};
      drafts = new Map(w.rowDrafts.filter(draftFits).map(({rowId, data}) => {
        const restored = blindFile ? {...draftFrom(data, data.afterEdit === true), sourceEdit: data.sourceEdit === true, ...(data.sourceLink === true && {sourceLink: true}), ...speechRecovery(data)}
          : withoutTicks(data);
        return [rowId, {...restored, ...(!cut.has(rowId) && {oldFile: true})}];
      }));
      const previous = new Map(w.receipts.filter(Boolean).map(receipt => [receipt.rowId, receipt]));
      for (const row of attributionDrafts) {
        const draft = drafts.get(row.id);
        const old = previous.get(row.id);
        // Keep the editor's unfinished replacement. A cached copy of the obsolete content
        // decision still needs clearing, even when the editor changed just the attribution reason.
        const notice = {speechCatalogChanged:old.binding !== row.binding};
        if (draft && (draft.status !== 'attribution' || workspace.draftChangesRecord(
          {...draft, afterEdit:false, reason:old.reason, sourceIds:old.sourceIds}, old))) {
          drafts.set(row.id, {...draft, ...speechRecovery(notice,'edited')});
          continue;
        }
        const attribution = draft || row.attributionDraft;
        drafts.set(row.id, {...draftFrom({status:'attribution', reason:attribution.reason, sourceIds:attribution.sourceIds}, false), ...speechRecovery(notice,'attribution')});
      }
      currentId = bindings.has(w.currentId) ? w.currentId : null;
      const selected = currentRow();
      // Older work files saved the row but not the filter. A completed row
      // could only be selected in the full list unless an open draft hid its receipt.
      const legacyAll = w.rowFilter === undefined && selected && !isOpen(selected) &&
        !workspace.draftChangesRecord(drafts.get(selected.id), selected.receipt);
      const filter = w.rowFilter === 'marked' && markCount().length ? 'marked' : w.rowFilter === 'all' || legacyAll ? 'all' : 'open';
      byId('row-filter').value = filter;
      const prefill = sources.find(s => s.id === w.sourceDraft.prefillId);
      clearSourceForm(prefill);
      if (prefill && Array.isArray(w.sourceDraft.typedDocumentFields)) {
        for (const key of documentFields) if (w.sourceDraft.typedDocumentFields.includes(key)) typedDocumentFields.add(key);
      }
      const edit = sources.find(s => s.id === w.sourceDraft.id);
      if (edit) {
        editingId = edit.id;
        byId('source-cancel').hidden = false;
        byId('source-form-title').textContent = '원자료 수정';
        byId('source-save').textContent = '수정 적용';
      }
      for (const field of sourceFields) byId('source-' + field).value = w.sourceDraft.fields[field] || '';
      sourcePdfHash = w.sourceDraft.pdfSha256 || '';
      if (w.sourceDraft.suggestedLocator === byId('source-locator').value)
        suggestedLocator = byId('source-locator').value;
      if (['pending', 'confirmed'].includes(w.sourceDraft.locationReview))
        setLocationReview(true, w.sourceDraft.locationReview === 'confirmed', !measured && [true, 'origin'].includes(w.sourceDraft.staleDetails) && w.sourceDraft.staleDetails);
      if (!edit) claimTypedDetails();
      refresh();
      const target = currentRow();
      if (w.article === w.articleDraft && sourceDraftIsDirty()) {
        const sameTarget = target && target.id === w.currentId && target.articleBinding === w.sourceDraft.targetBinding && w.sourceDraft.id == null;
        if (sameTarget) targetSourceTo(target);
        else if (target?.id === w.currentId && w.sourceDraft.id == null &&
                 result.rows.some(row => row.articleBinding === w.sourceDraft.targetBinding)) {
          // Preserve a parked draft's original sentence without offering it on the selected one.
          sourceForRow = w.sourceDraft.targetBinding;
        }
        const catalogDraft = w.sourceDraft.targetBinding === null && (w.sourceDraft.id == null || edit);
        byId('sources-panel').open = w.sourceDraft.panelOpen === true && !!(sameTarget || catalogDraft);
      }
      setArticleDraft(w.articleDraft);
      showBlindNotice();
      if (!articleIsCommitted()) {
        byId('article-panel').open = true;
        byId('workspace').hidden = true;
      }
    }
    const reviewed = workspace.review(result, sources, trust ? w.articleAssessment : null,
      trust ? w.articleAssessmentDraft : null);
    articleAssessment = reviewed.assessment.saved;
    articleAssessmentDraft = reviewed.draft;
    const dropped = reviewed.dropped;
    // A sentence edit can temporarily hide its saved judgment. Restore only rubric
    // records validated against the underlying committed sentences; the active
    // report continues to exclude them until the corresponding edit is reverted.
    if (trust && dropped && drafts.size && (w.articleAssessment || w.articleAssessmentDraft)) {
      const committed = workspace.review(engine.report(article, sources, keep), sources,
        w.articleAssessment, w.articleAssessmentDraft);
      if (reviewed.assessment.stale && Object.keys(committed.assessment.saved?.ratings || {}).length) {
        articleAssessment = committed.assessment.saved;
      }
      articleAssessmentDraft ??= committed.draft;
    }
    const refused = checked.rows.filter(row => row.priorDecision || row.attributionDraft).length;
    let returned = [];
    // An open edit of a sentence hides its verdict, so the recorded ones count here.
    const recorded = trust && dropped && !measured && engine.report(article, sources, keep);
    if (recorded && recorded.rows.some(row => row.priorDecision)) {
      // The ratings were made beside a verdict that a later rule takes back. They come as unfinished ones.
      const rows = recorded.rows.map(({priorDecision, ...row}) => priorDecision
        ? {...row, receipt:priorDecision, status:priorDecision.status} : row);
      const then = workspace.review({...recorded, rows}, sources, w.articleAssessment, w.articleAssessmentDraft);
      const ratings = Object.entries(then.assessment.saved?.ratings || {}).map(([id, rating]) => [id, rubric.copyFields(rating)]);
      const draft = rubric.restoreDraft(result, sources, {binding:rubric.bind(result), activeId:'',
        entries:{...Object.fromEntries(ratings), ...then.draft?.entries}});
      if (draft) { articleAssessmentDraft = draft; returned = Object.keys(draft.entries); }
    }
    ratingsReturned = !measured && !!refused && !!articleAssessmentDraft;
    renderArticleAssessment();
    dirty = false;
    countUnsaved(0);
    if (trust) {
      const kept = ratedDimensions(articleAssessment, articleAssessmentDraft);
      if ([...cut].some(([id, binding]) => bindings.get(id) !== binding)) {
        unplaced.ratings = ratedDimensions(w.articleAssessment, w.articleAssessmentDraft).filter(id => !kept.includes(id)).length;
      }
      if (!Object.values(unplaced).some(Boolean)) unplaced = null;
      showSummary();
    }
    // A later page can have verdicts that this one does not know. They stay in the file.
    const unknown = trust && !measured ? w.receipts.filter(r => typeof r?.status === 'string' && !Object.hasOwn(labels, r.status)) : [];
    const unknownRows = result.rows.filter(row => unknown.some(r => r.rowId === row.id));
    const later = typeof w.pageVersion === 'string' && w.pageVersion > pageVersion ? '더 새로운 화면(버전 ' + w.pageVersion.slice(0, 20) + ')에서 저장한 파일입니다.' : '다른 버전의 화면에서 저장한 파일일 수 있습니다.';
    const again = (unknown.length ? ' 이 화면이 모르는 판단이 ' + unknown.length + '개 있어 미검토로 보입니다' + (unknownRows.length ? ' · ' + rowNumbers(unknownRows) + ' 문장' : '') + '. ' + later : '') +
      (trust && refused ? ' 판정 기준이 바뀌어 다시 기록할 판단이 ' + refused + '개 있습니다. 그 문장을 열면 전에 적은 내용이 나옵니다.' : '') +
      (!blindReview && looseParts() ? ' 이 작업의 ' + looseParts() + '는 풀어진 한글 자모로 저장돼 있습니다. ‘검토할 기사’를 열어 ‘검토 목록 만들기’를 누르면 합칠 수 있습니다.' : '');
    if (unplaced) {
      message('file-status', '작업 파일을 열었습니다. ' + unplacedText() + again);
      return;
    }
    if (trust && dropped) {
      const [there, here] = [w, {articleAssessment, articleAssessmentDraft}].map(work => ratedDimensions(work.articleAssessment, work.articleAssessmentDraft));
      const names = list => rubric.dimensions.filter(({id}) => list.includes(id)).map(({id}) => dimensionTitle(id)).join(', ');
      const gone = measured ? '' : names(there.filter(id => !here.includes(id)));
      message('file-status', '작업 파일을 열었습니다.' + (returned.length && !gone ? '' : ' 현재 원문·근거·판정과 대조되지 않는 기사 평가 또는 초안은 현재 결과에서 제외했습니다.') +
        (gone && ' 뺀 항목은 ' + gone + '이고, 그 내용은 원래 파일에 남아 있습니다.') + again +
        (returned.length ? ' 기사 평가 ' + names(returned) + '도 확인 전 초안으로 옮겼습니다. 문장을 다시 기록한 뒤 대조해 기록하세요.' : ''));
      return;
    }
    const restoredCount = result.rows.filter(row => row.receipt).length;
    message('file-status', trust ? '작업 파일을 열었습니다. 확정한 기사와 등록된 원자료에 연결된 문장 판단은 ' + restoredCount + '건입니다.' + again
      : '기사와 원자료를 열었습니다. 각 문장을 새로 검토하세요.' + again);
  }
  byId('save-review-input').addEventListener('click', exportReviewInput);
  byId('save-work').addEventListener('click', exportWork);
  byId('load-work').addEventListener('click', () => byId('import-file').click());
  // In another encoding every sentence would come out broken, so nothing is replaced then.
  function readWork(bytes) {
    let raw;
    try { raw = new TextDecoder('utf-8', {fatal:!measured}).decode(bytes); }
    catch { throw new Error('파일의 글자 인코딩이 UTF-8이 아닙니다. 다른 프로그램에서 고쳐 저장했다면 처음 내려받은 작업 파일을 여세요. 지금 화면의 작업은 그대로 두었습니다.'); }
    try { return JSON.parse(raw); }
    catch (err) {
      throw measured ? err : new Error('작업 파일이 아니거나 내용이 잘린 파일입니다. ‘작업 파일 내려받기’로 저장한 .json 파일을 고르세요. 결과 파일(.txt)은 다시 열 수 없습니다.');
    }
  }
  byId('import-file').addEventListener('change', async event => {
    const file = event.target.files[0];
    event.target.value = '';
    if (!file) return;
    const request = ++latestImport;
    try {
      const bytes = await file.arrayBuffer().catch(() => { throw new Error('선택한 파일을 읽을 수 없습니다.'); });
      if (request === latestImport) restoreWork(readWork(bytes));
    } catch (err) {
      if (request === latestImport) message('file-status', '파일을 열지 못했습니다. ' + err.message, true);
    }
  });
  function letterRange(text, start, end, scope = '구간 안') {
    const first = Array.from(text.slice(0, start)).length + 1;
    return scope + ' ' + first + '번째~' + (first + Array.from(text.slice(start, end)).length - 1) + '번째 글자';
  }
  function reportExcerpt(text, excerpt, includeArticle, scope = '구간 안') {
    if (includeArticle) return excerpt;
    const start = text.indexOf(excerpt);
    if (start < 0 || start !== text.lastIndexOf(excerpt)) return scope + ' 위치를 하나로 특정할 수 없음';
    return letterRange(text, start, start + excerpt.length, scope);
  }
  function articleRangesForShare() {
    // The engine emits non-overlapping occurrences in article order, including adjacent duplicates.
    let offset = 0, characters = 0;
    function countTo(end) {
      while (offset < end) {
        offset += article.codePointAt(offset) > 0xffff ? 2 : 1;
        characters++;
      }
      return characters;
    }
    return result.rows.map(row => row.positions.map(({start, end}) => (countTo(start) + 1) + '~' + countTo(end)).join(', '));
  }
  // A passage of one line follows its name.
  function quotedPassage(name, text) {
    const lines = quotedLines(text);
    return lines.length > 1 ? [name, ...lines] : [name + ' · ' + text];
  }
  function rubricReportLines(includeArticle) {
    const {accuracy: a, bias: b, stale, saved} = rubric.evaluate(result, sources, articleAssessment);
    const marks = saved?.sourcesChanged || [];
    const percent = value => value == null ? '산출 대기' : Number(value.toFixed(1)) + '%';
    const label = id => result.rows.find(row => row.id === id)?.text;
    const location = id => {
      const index = result.rows.findIndex(row => row.id === id);
      if (index < 0) return '';
      const row = result.rows[index];
      if (!includeArticle && row.positions.length > 1) return ' · 구간 ' + (index + 1) + ' (원문 ' + row.positions.length + '곳)';
      const starts = row.positions.map(p => p.start + 1);
      return ' · 구간 ' + (index + 1) + (starts.length > 1 ? ' (원문 시작 위치 ' + starts.join(', ') + ')' : '');
    };
    const lines = ['기사 평가 · ' + rubric.version, '사실 정확성',
      '근거 지지율 ' + percent(a.accuracyPct) + ' (' + a.supported + '/' + a.adjudicated + ')',
      '판정 완료율 ' + percent(a.coveragePct) + ' (' + a.reviewed + '/' + a.total + ')',
      '근거 지지 ' + a.supported + ' · 반박 ' + a.contradicted + ' · 인용 속 사실 주장 충돌 ' + a.quotedConflict + ' · 미결 ' + a.unresolved + ' · ' + rubricUI.excludedText(a),
      a.summary];
    if (!a.coreRowIds.length) lines.push('핵심 구절 미지정');
    for (const id of a.coreRowIds) {
      const row = a.rows.find(item => item.rowId === id);
      lines.push('핵심 구절 · ' + row.label + (includeArticle ? ' · ' + label(id) : location(id)));
    }
    lines.push('', '편향 · ' + b.summary, '근거로 평가 ' + b.assessed + '/4 · 해당 없음 ' + b.notApplicable + ' · 미평가 ' + b.unknown +
      (marks.length ? ' · 다시 볼 평가 ' + marks.length : ''));
    const draft = rubricUI.restoreDraft(result, sources, articleAssessmentDraft);
    for (const item of b.items) {
      const r = item.rating;
      if (!r) { lines.push(item.title + ' · ' + (draft?.entries[item.id] ? '작성 중 · 미평가' : '미평가')); continue; }
      const mark = marks.includes(item.id) ? ' · ' + rubricUI.changedLabel : '';
      if (r.level === 'na') { lines.push(item.title + ' · 해당 없음' + mark + ' · ' + r.reason); continue; }
      const source = sources.find(s => s.id === r.sourceId);
      const rowNote = rubricUI.markedRowsNote(result, r);
      lines.push(item.title + ' · ' + r.level + '단계 · ' + rubric.severityLabels[r.level] + mark, ...(rowNote ? [rowNote] : []),
        '기사 구절' + location(r.rowId) + ' · ' + reportExcerpt(label(r.rowId), r.quote, includeArticle));
      if (r.compareQuote) {
        // Older ratings can bind their second excerpt to a unique position in the whole article.
        const compared = label(r.compareRowId);
        lines.push('비교 구절' + location(r.compareRowId) + ' · ' + reportExcerpt(compared ?? result.article, r.compareQuote, includeArticle, compared ? '구간 안' : '기사 원문'));
      }
      lines.push('원자료 · ' + sourceSummary(source), printedAddress(citationAddress(source)), ...quotedPassage('자료 구절', r.sourceQuote), '판단 이유 · ' + r.reason);
      if (source.originUrl) lines.push('최초 원문 · ' + printedAddress(source.originUrl));
      if (r.compareSourceId) {
        const other = sources.find(s => s.id === r.compareSourceId);
        lines.push('둘째 구절의 원자료 · ' + sourceSummary(other), printedAddress(citationAddress(other)), ...quotedPassage('둘째 자료 구절', r.compareSourceQuote));
        if (other.originUrl) lines.push('둘째 자료 최초 원문 · ' + printedAddress(other.originUrl));
      }
      if (r.impact) lines.push('독자가 다르게 받아들일 내용 · ' + r.impact);
      if (r.direction) lines.push('검토자가 기록한 영향 방향 · ' + r.direction);
    }
    if (stale) lines.push('현재 자료와 대조되지 않는 이전 평가는 제외했습니다.');
    lines.push('');
    return lines;
  }
  // Each line of a source has a mark, so none of them can pass for a line of the review.
  const quotedLines = text => measured ? [text] : text.split(/\r\n|[\n\r\v\f\u0085\u2028\u2029]/u).map(line => '> ' + line);
  // The address as the result file gives it.
  const printedAddress = text => measured || !byId('address-clean').checked ? text
    : text.split('\n').map(line => engine.withoutAccess(line)?.concat(' (접속용 토큰이나 서명을 뺀 주소)') ?? line).join('\n');
  function exportReport(includeArticle) {
    const rawUrl = byId('share-article-url').value.trim();
    const shareHeader = [];
    if (!includeArticle) {
      shareHeader.push('공유본 · 기사 본문 생략. 편집자의 판단 이유·수정 문구, 빠진 관점에 적은 답과 원자료 발췌는 그대로 실었습니다.',
        '원문 위치는 입력한 기사 전체에서, 구간 안 위치는 해당 검토 구간에서 셉니다. 첫 글자를 1로 잡고 공백과 줄바꿈도 셉니다(유니코드 코드 포인트 기준).');
      if (rawUrl) {
        try {
          const url = new URL(rawUrl);
          if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password) throw new Error();
          shareHeader.push('기사 원문 · ' + url.href);
        } catch (_) {
          byId('share-article-url').focus();
          return message('result-status', '계정 정보가 없는 HTTP 또는 HTTPS 기사 주소를 입력하세요.', true);
        }
      }
    }
    const sourceNote = sourceDraftNote();
    const ranges = includeArticle ? null : articleRangesForShare();
    const lines = ['기사 팩트체크 검토 결과', demo ? '연습 기록 · 가상 기사 또는 모의 원자료 포함' : '검토자가 입력한 판단 기록',
      ...(measured ? [] : ['화면 버전 ' + pageVersion]), ...shareHeader, ...summaryLines(ranges), resultScope(), ...(sourceNote ? [sourceNote] : []), coverageLimit, byId('counts').textContent, statusCounts().join(' · '), '',
      ...rubricReportLines(includeArticle)];
    for (const [i, row] of result.rows.entries()) {
      lines.push((i + 1) + '. ' + rowLabel(row) + (row.positions.length > 1 ? ' · 원문 ' + row.positions.length + '곳' : ''));
      if (includeArticle) lines.push(row.text);
      else lines.push('원문 글자 위치 · ' + ranges[i]);
      const r = row.receipt;
      if (row.reviewNote && (!r || isMarked(row))) lines.push(row.reviewNote);
      if (r) {
        const excerpt = value => reportExcerpt(row.text, value, includeArticle);
        if (['mixed','partial'].includes(r.status)) lines.push('사실 구절 · ' + excerpt(r.factSpan));
        if (r.status === 'mixed') lines.push('평가 구절 · ' + excerpt(r.opinionSpan));
        if (r.status === 'partial') lines.push('남은 구절 · ' + r.remainingSpans.map(excerpt).join(' / '));
        if (r.status === 'attribution') {
          lines.push('발언 내용 · ' + contentLabels[r.contentStatus]);
          if (r.contentClaim) lines.push('내용을 대조한 인용 구간 · ' + excerpt(r.contentClaim));
          if (r.contentReason) lines.push('내용 판단 이유 · ' + r.contentReason);
        }
        if (r.reportedFactChecked) lines.push(checkedPart(r) + ' · ' + contentLabels.supported);
        if (r.correction) lines.push('근거와 대조한 수정 문구 · ' + r.correction);
        lines.push('판단 이유 · ' + r.reason, '기록 시각 · ' + localTime(r.recordedAt));
        const cited = [...r.sourceIds, ...(r.contentSourceIds || [])];
        for (const id of cited) {
          const source = sources.find(s => s.id === id);
          lines.push((sourceRole(r, id) || '근거') + ' · ' + sourceSummary(source), printedAddress(citationAddress(source)),
            ...(measured && !includeArticle ? ['원자료 발췌 · ' + source.excerpt] : [...(includeArticle ? [] : ['원자료 발췌']), ...quotedLines(source.excerpt)]));
          if (source.originUrl) lines.push('최초 원문 · ' + printedAddress(source.originUrl));
          lines.push(...editionLines(source, cited));
        }
        lines.push(...(includeArticle ? recordedNotes(row) : numberNotes(row, r, ({start, end}) => letterRange(row.text, start, end)).flat()));
      }
      lines.push('');
    }
    if (includeArticle) lines.push('검토 대상 원문', article);
    try {
      download(lines.join('\n'), includeArticle ? fileName('journal-factcheck-result.txt', '결과') : fileName('journal-factcheck-share.txt', '공유본', ''), 'text/plain;charset=utf-8');
      message('result-status', includeArticle ? '검토 결과 내려받기를 요청했습니다.' : '기사 본문을 뺀 공유본 내려받기를 요청했습니다.');
    } catch (err) { message('result-status', err.message, true); }
  }
  byId('export-report').addEventListener('click', () => exportReport(true));
  byId('export-share-report').addEventListener('click', () => exportReport(false));
  if (studyFrame) {
    document.documentElement.classList.add('study-frame');
    function receiveTask(task) {
      if (!task || task.type !== 'journal-study-task' || typeof task.nonce !== 'string' || !task.nonce) return;
      if (studyKitMeta ? !studyKit || !studyPort || task.kitVersion !== studyKit : task.kitVersion != null) return;
      if (studyNonce === task.nonce) {
        studyReply('journal-study-loaded');
        return;
      }
      if (typeof task.article !== 'string' || !task.article.trim() || !Array.isArray(task.sources)) return;
      try {
        engine.prepare(task.article, task.sources, []);
        resetWork(task.article, task.sources, [], true);
        studyNonce = task.nonce;
        dirty = false;
        studyReply('journal-study-loaded');
      } catch (_) {
        studyReply('journal-study-error', {nonce:task.nonce});
      }
    }
    window.addEventListener('message', event => {
      if (event.source !== window.parent || event.origin !== expectedMessageOrigin) return;
      const request = event.data;
      if (request?.type === 'journal-study-identify' && typeof request.challenge === 'string' && request.challenge) {
        const ready = {type:'journal-study-ready', kitVersion:studyKit, challenge:request.challenge};
        studyPort?.close(); studyPort = null;
        if (!studyKit || !window.MessageChannel) return window.parent.postMessage(ready, parentOrigin);
        // The port belongs to this document. Navigation reuses the frame's WindowProxy.
        const channel = new MessageChannel();
        studyPort = channel.port1;
        const port = studyPort;
        port.onmessage = message => { if (studyPort === port) receiveTask(message.data); };
        window.parent.postMessage(ready, parentOrigin, [channel.port2]);
      } else if (!studyKitMeta) receiveTask(request);
      else if (request?.type === 'journal-study-task' && typeof request.nonce === 'string') {
        window.parent.postMessage({type:'journal-study-error', nonce:request.nonce}, parentOrigin);
      }
    });
    window.addEventListener('pagehide', () => {
      if (studyPort) {
        studyReply('journal-study-closing');
        studyPort.close(); studyPort = null;
      }
    });
    studyReply('journal-study-ready', {kitVersion:studyKit});
  }
  window.addEventListener('beforeunload', event => {
    if (dirty && !studyFrame) { event.preventDefault(); event.returnValue = ''; }
  });
})();
