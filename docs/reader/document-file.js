// Search files live only in the current tab. Paragraph numbers count nonblank
// lines exactly as the evidence finder does. Page numbers count every PDF page.
(function (root) {
  'use strict';
  const byId = id => document.getElementById(id);
  const body = byId('document-text');
  const sourceInput = byId('document-file');
  const pdfInput = byId('document-pdf');
  const pdfPanel = byId('document-pdf-panel');
  const status = byId('document-file-status');
  // The timed studies keep the messages that they were measured with.
  const MEASURED = /[?&](?:field|study)=1(?:&|$)/u.test(root.location?.search ?? '');
  // Files that editors often get and that this page does not read, with the way that works. The name of
  // the file stays out of the command: a shell would run what stands in it.
  const COPIED = '필요한 부분을 복사해 아래 ‘원자료 본문’에 붙여 넣으세요.';
  const OTHER_KINDS = [
    [/\.pdf$/iu, 'PDF 파일은 이 화면에서 바로 열 수 없습니다. 받아 둔 저장소 폴더의 터미널에서 python3 tools/prepare_pdf_source.py "원본.pdf"를 실행하고, 만들어진 .journal-source.json을 여기서 여세요. ' +
      'Poppler가 없으면 cargo run --release -p journal-pdf -- "원본.pdf" --builtin을 실행하세요. 터미널을 쓰지 않는다면 PDF에서 ' + COPIED],
    [/\.hwpx?$/iu, '한글 문서는 이 화면에서 바로 열 수 없습니다. 받아 둔 저장소 폴더의 터미널에서 cargo run --release -p journal-hwp -- "원본.hwp"를 실행하고, 만들어진 .journal-source.json을 여기서 여세요. ' +
      '터미널을 쓰지 않는다면 한글에서 ' + COPIED],
    [/\.(?:xls[xmb]?|csv|tsv|ods)$/iu, '엑셀·CSV 파일은 이 화면에서 열 수 없습니다. 표 프로그램에서 연 뒤 머리글과 단위가 적힌 줄까지 함께 복사해 아래 ‘원자료 본문’에 붙여 넣으세요.'],
    [/\.docx?$/iu, '워드 문서는 이 화면에서 열 수 없습니다. 워드에서 ' + COPIED]
  ];
  // The picker greys out a kind that is not listed, so nobody would see the advice.
  if (!MEASURED) sourceInput.accept += ',.pdf,.hwp,.hwpx,.xls,.xlsx,.xlsm,.xlsb,.csv,.tsv,.ods,.doc,.docx';
  let current = null;
  let web = null;
  let pdfUrl = '';
  let verifiedFile = null;
  let sourceRequest = 0;
  let pdfRequest = 0;

  function readBytes(file) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result);
      reader.onerror = () => reject(new Error('파일을 읽지 못했습니다.'));
      reader.readAsArrayBuffer(file);
    });
  }

  // The text of a file and the encoding that it was read with. UTF-8 comes first. Every try is
  // strict, so a file that fits none of them is refused.
  function decode(bytes, name) {
    const read = label => {
      try {
        const decoder = new TextDecoder(label, {fatal:true});
        return {raw:decoder.decode(bytes), encoding:decoder.encoding};
      } catch { return null; }
    };
    const start = new Uint8Array(bytes).subarray(0, 4096), others = [];
    if (!MEASURED && !/\.json$/iu.test(name)) {
      const mark = {'255,254':'utf-16le', '254,255':'utf-16be'}[start.subarray(0, 2).join()];
      const head = /\.html?$/iu.test(name) && String.fromCharCode(...start).match(/<meta[^>]*?\bcharset\s*=\s*["']?\s*([\w:.-]+)/iu)?.[1];
      others.push(...(mark ? [mark] : [head || 'euc-kr', 'euc-kr']));
      // Every file fits a Latin encoding, and Korean pages are often labelled with one by mistake.
      if (/^(?:iso-?8859|latin|windows-125|us-ascii)/iu.test(others[0])) others.reverse();
    }
    for (const label of ['utf-8', ...others]) {
      const text = read(label);
      if (text && (label === 'utf-8' || !/[\u0000-\u0008\u000e-\u0019\u001b-\u001f\u007f-\u009f]/u.test(text.raw))) return text;
    }
    throw new Error('파일을 UTF-8로 저장한 뒤 다시 선택하세요.');
  }

  const line = value => typeof value === 'string' && !/\p{Cc}/u.test(value);
  const areNotes = notes => Array.isArray(notes) && notes.every(note => line(note) && note.trim());
  // A direction override in one of these would print the rest of the status, cautions included, backwards.
  const plain = value => value.replace(/[\u202A-\u202E\u2066-\u2069]/gu, '').trim();
  const shown = name => MEASURED ? name : plain(name);

  // One text made from a statute or a Hangul document, with the details its source states.
  function parseDocument(file) {
    const date = value => {
      if (value === '') return true;
      const day = typeof value === 'string' && /^\d{4}-\d{2}-\d{2}$/u.test(value) ? new Date(value + 'T00:00:00Z') : NaN;
      return Number.isFinite(+day) && day.toISOString().slice(0, 10) === value;
    };
    const address = value => {
      if (value === '') return true;
      try {
        const url = new URL(value);
        return line(value) && /^https?:$/u.test(url.protocol) && !url.username && !url.password;
      } catch { return false; }
    };
    const {kind, name, sha256, extractor, source, notes, text} = file;
    if (!['law', 'hwp', 'hwpx'].includes(kind) || !line(name) || !name.trim() || !line(extractor) || !extractor.trim() ||
        typeof sha256 !== 'string' || !(kind === 'law' ? sha256 === '' : /^[0-9a-f]{64}$/u.test(sha256)) ||
        !line(source?.title) || !line(source.version) || !address(source.url) || !date(source.published) || !date(source.modified) ||
        !areNotes(notes) ||
        typeof text !== 'string' || text.includes('\u0000'))
      throw new Error('한글 문서·법령 검색 파일의 형식이 올바르지 않습니다. 파일을 다시 만들어 여세요.');
    if (!text.trim()) throw new Error('검색 파일에 읽을 수 있는 본문이 없습니다.');
    return {text, document:null, web:{kind, name:plain(name), sha256, extractor:plain(extractor), notes:notes.map(plain),
      title:plain(source.title), url:source.url, published:source.published, modified:source.modified, version:plain(source.version)}};
  }

  function parseSource(name, raw) {
    if (/\.txt$/iu.test(name)) {
      if (!raw.trim() || raw.includes('\u0000'))
        throw new Error('본문이 있는 UTF-8 텍스트 파일을 선택하세요.');
      return {text:raw, document:null};
    }
    if (/\.html?$/iu.test(name)) return root.JournalWebDocument.parse(raw);
    if (!/\.json$/iu.test(name)) throw new Error('저장한 웹문서(.html), 텍스트(.txt), PDF·한글 문서·법령에서 만든 검색 파일(.json) 가운데 하나를 선택하세요.');
    let file;
    try { file = JSON.parse(raw.replace(/^\uFEFF/u, '')); } catch { /* handled below */ }
    if (file?.format === 'journal-document-text-v1') return parseDocument(file);
    if (file?.format !== 'journal-pdf-text-v1') throw new Error('PDF·한글 문서·법령에서 만든 검색 파일인지 확인하세요.');
    const notes = MEASURED ? [] : file.notes ?? [];
    if (typeof file.pdfName !== 'string' || !file.pdfName.trim() ||
        typeof file.pdfSha256 !== 'string' || !/^[0-9a-f]{64}$/u.test(file.pdfSha256) ||
        !Array.isArray(file.pages) || !file.pages.every(page => typeof page === 'string' && !/[\f\u0000]/u.test(page)) ||
        !areNotes(notes))
      throw new Error('PDF 검색 파일 형식을 확인하세요.');
    const paragraphs = [];
    file.pages.forEach((page, index) => {
      for (const line of page.split(/\r\n|[\n\r\u2028\u2029]/u)) {
        if (line.trim()) paragraphs.push(index + 1);
      }
    });
    if (!paragraphs.length) throw new Error('검색 파일에 읽을 수 있는 본문이 없습니다.');
    // Readers place lines and columns differently. Files made before this field existed lack it.
    const extractor = typeof file.extractor === 'string' ? shown(file.extractor).trim() : '';
    return {text:file.pages.join('\n\f\n'), document:{name:shown(file.pdfName), hash:file.pdfSha256, count:file.pages.length, paragraphs, extractor,
      notes:notes.map(plain)}};
  }

  function updatePage(slot) {
    const page = slot.dataset.sourcePhysicalPage;
    slot.replaceChildren();
    if (!pdfUrl) {
      slot.textContent = '후보 위치 · PDF ' + page + '쪽';
      return;
    }
    const link = document.createElement('a');
    link.href = pdfUrl + '#page=' + page;
    link.target = '_blank';
    link.rel = 'noopener noreferrer';
    link.textContent = '연결한 원본 PDF ' + page + '쪽 열기 ↗';
    slot.append(link);
  }

  function appendPageInfo(card, paragraph) {
    const page = current?.paragraphs[paragraph - 1];
    if (!page) return;
    const slot = document.createElement('p');
    slot.dataset.sourcePhysicalPage = page;
    updatePage(slot);
    card.append(slot);
  }

  function excerptLocation(entry) {
    if (!current || !verifiedFile) return null;
    const first = current.paragraphs[(entry.startParagraph ?? entry.paragraph) - 1];
    const last = current.paragraphs[entry.paragraph - 1];
    if (!first || !last || first > last) return null;
    return {first, last, hash:current.hash, file:verifiedFile};
  }

  function clear() {
    sourceRequest++;
    pdfRequest++;
    current = null;
    web = null;
    if (pdfUrl) URL.revokeObjectURL(pdfUrl);
    pdfUrl = '';
    verifiedFile = null;
    pdfPanel.hidden = true;
    status.textContent = '';
    for (const slot of document.querySelectorAll('[data-source-physical-page]')) slot.remove();
  }

  body.addEventListener('input', clear);
  sourceInput.addEventListener('change', async () => {
    const file = sourceInput.files[0];
    if (!file) return;
    const request = ++sourceRequest;
    sourceInput.value = '';
    try {
      if (/\.html?$/iu.test(file.name) && file.size > 16 * 1024 * 1024) throw new Error('16 MB 이하의 HTML 파일을 선택하거나 본문을 직접 붙여넣으세요.');
      const bytes = await readBytes(file);
      const other = !MEASURED && OTHER_KINDS.find(([name]) => name.test(file.name));
      if (other) throw new Error(other[1]);
      const {raw, encoding} = decode(bytes, file.name);
      const source = parseSource(file.name, raw);
      if (request !== sourceRequest) return;
      // Textarea values use LF even when a TXT or a JSON page contains CRLF.
      const sameText = body.value === source.text.replace(/\r\n?/gu, '\n');
      const origin = (pdf, page) => JSON.stringify([pdf?.hash, pdf?.notes, page || null]);
      if (sameText && origin(current, web) === origin(source.document, source.web)) {
        status.textContent = pdfUrl ? '같은 검색 파일입니다. 원본 PDF 연결을 유지했습니다.'
          : '이미 불러온 본문입니다. 현재 검색 결과를 유지했습니다.';
        return;
      }
      if (body.value.trim() && !confirm('검색할 원자료 본문과 판본을 선택한 파일로 바꿀까요?')) return;
      body.value = source.text;
      body.dispatchEvent(new Event('input', {bubbles:true}));
      current = source.document;
      web = source.web || null;
      pdfPanel.hidden = !current;
      status.textContent = current ? current.name + ' · PDF ' + current.count + '쪽을 불러왔습니다.' + (current.extractor && ' 추출 도구는 ' + current.extractor + '입니다.') + ' 같은 원본 PDF를 연결하면 후보가 있는 쪽을 열 수 있습니다.' + current.notes.map(note => ' ' + note).join('')
        : (web?.name || shown(file.name)) + ' 본문을 불러왔습니다.';
      if (web) {
        const details = web.version ? [web.version] : ['게시 ' + (web.published || '확인 필요'), '수정 ' + (web.modified || '확인 필요')];
        if (web.extractor) status.textContent += ' 추출 도구는 ' + web.extractor + '입니다.';
        if (web.short) details.push('본문이 짧습니다. 유료 기사이거나 일부만 저장된 페이지일 수 있으니 원문과 대조하세요.');
        if (web.dateUncertain) details.push('날짜 표시가 다르거나 형식을 확인할 수 없습니다.');
        if (web.urlUncertain) details.push('문서 주소를 원본에서 확인하세요.');
        if (web.tables) details.push('표는 제외했습니다. 필요한 표는 머리글과 함께 붙여넣으세요.');
        if (web.linkBoxes) details.push('본문에 섞인 다른 글 링크 묶음 ' + web.linkBoxes + '개는 뺐습니다.');
        if (web.corrections) details.push('정정 안내로 보이는 상자 ' + web.corrections + '개는 본문에 넣었습니다.');
        if (web.asides) details.push('상자 ' + web.asides + '개는 본문에서 뺐습니다. 정정 안내인지 원문에서 확인하세요.');
        if (web.unseen) details.push('화면에 보이지 않는 글 ' + web.unseen + '곳은 뺐습니다.');
        if (web.struck) details.push('취소선이 그어진 글 ' + web.struck + '곳이 본문에 남아 있습니다. 고치기 전 내용인지 원문에서 확인하세요.');
        if (web.notes) details.push(...web.notes);
        status.textContent += ' ' + details.join(' · ');
      }
      if (encoding !== 'utf-8') status.textContent += ' UTF-8 파일이 아니어서 ' + encoding.toUpperCase() + '로 읽었습니다. 글자가 깨져 보이면 원본을 UTF-8로 저장해 다시 여세요.';
    } catch (error) {
      if (request === sourceRequest) status.textContent = error.message;
    }
  });

  pdfInput.addEventListener('change', async () => {
    const file = pdfInput.files[0];
    if (!file || !current) return;
    const request = ++pdfRequest;
    pdfInput.value = '';
    try {
      const bytes = await readBytes(file);
      if (request !== pdfRequest) return;
      if (String.fromCharCode(...new Uint8Array(bytes).subarray(0, 5)) !== '%PDF-') throw new Error('원본 PDF 파일을 선택하세요.');
      if (!root.crypto?.subtle) throw new Error('이 브라우저에서는 PDF 판본을 대조할 수 없습니다. 원본에서 후보 쪽을 직접 여세요.');
      const digest = await root.crypto.subtle.digest('SHA-256', bytes);
      if (request !== pdfRequest) return;
      const hash = Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('');
      if (hash !== current.hash) throw new Error('검색 파일에 기록된 PDF와 판본이 다릅니다. 검색 파일을 만들 때 사용한 PDF를 선택하세요.');
      const next = URL.createObjectURL(file.slice(0, file.size, 'application/pdf'));
      if (pdfUrl) URL.revokeObjectURL(pdfUrl);
      pdfUrl = next;
      verifiedFile = file;
      for (const slot of document.querySelectorAll('[data-source-physical-page]')) updatePage(slot);
      status.textContent = shown(file.name) + ' 연결 완료 · 검색 후보에서 해당 PDF 쪽을 열 수 있습니다.';
    } catch (error) {
      if (request === pdfRequest) status.textContent = error.message;
    }
  });
  root.JournalDocumentFile = Object.freeze({clear, appendPageInfo, excerptLocation, get webInfo() { return web; }, get pdfSha256() { return current?.hash; }});
})(globalThis);
