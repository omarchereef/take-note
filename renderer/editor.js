// TakeNote — editors: rich NoteEditor and plain-text FileEditor
document.execCommand('defaultParagraphSeparator', false, 'p');

const BLOCK_SEL = 'p,div,h1,h2,h3,blockquote,pre,li';
const isBlock = (n) => n && n.nodeType === 1 && /^(P|DIV|H1|H2|H3|BLOCKQUOTE|PRE|LI|UL|OL|TABLE|HR)$/.test(n.tagName);

function fontStack(family) {
  const f = family && family !== 'TN Plex Arabic' ? `"${family}", ` : '';
  return `${f}"TN Plex Arabic", "Segoe UI", sans-serif`;
}

// ======================= Note editor =======================
class NoteEditor {
  constructor(tab, app) {
    this.tab = tab; this.app = app; this.note = null; this.saving = Promise.resolve(); this.status = 'saved';
    this.el = h('div', { class: 'editor note' });
    this.page = h('div', { class: 'page' });
    this.cover = h('div', { class: 'n-cover' });
    this.head = h('div', { class: 'n-head' });
    this.iconEl = h('button', { class: 'n-icon' });
    this.addBar = h('div', { class: 'n-addbar' });
    this.title = h('input', { class: 'n-title', placeholder: t('titlePh'), spellcheck: 'false', dir: 'auto' });
    this.meta = h('div', { class: 'n-meta' });
    this.body = h('div', { class: 'n-body', contenteditable: 'true', 'data-placeholder': t('bodyPh') });
    this.head.append(this.iconEl, this.addBar);
    this.page.append(this.head, this.title, this.meta, this.body);
    this.el.append(this.cover, this.page);
    this.scheduleSave = debounce(() => this.save(), 700);
    this.bind();
  }

  async load() {
    const n = await tn.notes.read(this.tab.noteId);
    if (!n) return false;
    this.note = n;
    this.title.value = n.title || '';
    this.body.innerHTML = n.html || '<p><br></p>';
    if (!this.body.firstChild) this.body.innerHTML = '<p><br></p>';
    this.normalize(true);
    this.applyFont();
    this.renderMeta();
    this.renderHeader();
    this.updateEmpty();
    return true;
  }

  // ---------- icon & cover (Notion-style) ----------
  applyPaper() {
    const p = this.note.paper;
    this.el.classList.remove('papered', 'paper-dark', 'paper-light');
    if (p) { this.el.style.setProperty('--paper', p); this.el.classList.add('papered', paperIsDark(p) ? 'paper-dark' : 'paper-light'); }
    else this.el.style.removeProperty('--paper');
    applyPattern(this.el, this.note.pattern, true);
  }
  pickPaper(anchor) { showPaperPicker(anchor, this.note, (patch) => this.setMeta(patch)); }
  renderHeader() {
    const n = this.note;
    this.endReposition && this.endReposition();
    this.applyPaper();
    this.cover.hidden = !n.cover;
    this.el.classList.toggle('has-cover', !!n.cover);
    this.cover.style.background = coverCss(n.cover);
    this.cover.innerHTML = '';
    if (n.cover) {
      const bar = h('div', { class: 'cover-actions' });
      const chg = h('button', { class: 'btn small' }, esc(t('changeCover'))); chg.onclick = () => this.pickCover(chg);
      if (isPictureCover(n.cover)) { const mv = h('button', { class: 'btn small' }, esc(t('reposition'))); mv.onclick = () => this.startReposition(); bar.append(mv); }
      const rm = h('button', { class: 'btn small' }, esc(t('removeCover'))); rm.onclick = () => this.setMeta({ cover: '' });
      bar.append(chg, rm); this.cover.append(bar);
    }
    this.iconEl.hidden = !n.icon;
    this.iconEl.textContent = n.icon || '';
    this.iconEl.onclick = () => showEmojiPicker(this.iconEl, (em) => this.setMeta({ icon: em }));
    this.addBar.innerHTML = '';
    if (!n.icon) { const b = h('button', { class: 'add-btn' }, `☺ ${esc(t('addIcon'))}`); b.onclick = () => showEmojiPicker(b, (em) => this.setMeta({ icon: em })); this.addBar.append(b); }
    if (!n.cover) { const b = h('button', { class: 'add-btn' }, `${icon('image')}${esc(t('addCover'))}`); b.onclick = () => this.pickCover(b); this.addBar.append(b); }
    { const b = h('button', { class: 'add-btn' }, `${icon('paint_brush')}${esc(t('paperStyle'))}`); b.onclick = () => this.pickPaper(b); this.addBar.append(b); }
  }
  // Drag a picture cover up/down (or sideways for tall pictures), then save the position.
  startReposition() {
    const cv = this.cover;
    const { base, x, y } = coverParts(this.note.cover);
    const img = new Image(); img.src = base;
    let px = x, py = y, drag = null;
    cv.classList.add('repositioning');
    cv.innerHTML = '';
    const hint = h('div', { class: 'cover-hint' }, esc(t('dragToReposition')));
    const bar = h('div', { class: 'cover-actions' });
    const save = h('button', { class: 'btn small accent' }, esc(t('savePosition')));
    const cancel = h('button', { class: 'btn small' }, esc(t('cancel')));
    bar.append(save, cancel); cv.append(hint, bar);
    const overflow = () => {
      const W = cv.clientWidth, H = cv.clientHeight, nw = img.naturalWidth || W, nh = img.naturalHeight || H;
      const k = Math.max(W / nw, H / nh);
      return { ox: nw * k - W, oy: nh * k - H };
    };
    const show = () => { cv.style.backgroundPosition = `${px}% ${py}%`; };
    const down = (e) => {
      if (e.button !== 0 || e.target.closest('button')) return;
      e.preventDefault();
      drag = { sx: e.clientX, sy: e.clientY, x: px, y: py, ...overflow() };
      cv.classList.add('grabbing');
    };
    const move = (e) => {
      if (!drag) return;
      if (drag.oy > 0.5) py = Math.max(0, Math.min(100, drag.y - (e.clientY - drag.sy) / drag.oy * 100));
      if (drag.ox > 0.5) px = Math.max(0, Math.min(100, drag.x - (e.clientX - drag.sx) / drag.ox * 100));
      show();
    };
    const up = () => { drag = null; cv.classList.remove('grabbing'); };
    const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); this.renderHeader(); } if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); save.click(); } };
    cv.addEventListener('mousedown', down);
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', up);
    document.addEventListener('keydown', key, true);
    this.endReposition = () => {
      cv.removeEventListener('mousedown', down);
      window.removeEventListener('mousemove', move);
      window.removeEventListener('mouseup', up);
      document.removeEventListener('keydown', key, true);
      cv.classList.remove('repositioning', 'grabbing');
      this.endReposition = null;
    };
    save.onclick = () => this.setMeta({ cover: coverWithPos(base, px, py) });
    cancel.onclick = () => this.renderHeader();
  }
  pickCover(anchor) {
    showCoverPicker(anchor, async (v) => {
      if (v === 'upload') {
        const files = await tn.pickImages();
        if (!files.length) return;
        v = await tn.assets.saveFile(this.note.id, files[0]);
        this.setMeta({ cover: v });
        this.startReposition();
        return;
      }
      this.setMeta({ cover: v });
    });
  }
  setMeta(patch) {
    Object.assign(this.note, patch);
    this.renderHeader();
    this.touch();
    this.app.libraryDirty = true;
  }

  font() {
    const s = this.app.settings;
    const f = (this.note && this.note.font) || {};
    return { family: f.family || s.fontFamily, size: f.size || s.fontSize, weight: f.weight || s.fontWeight };
  }
  applyFont() {
    const f = this.font();
    const z = this.tab.zoom || 1;
    Object.assign(this.page.style, { fontFamily: fontStack(f.family), fontSize: (f.size * z) + 'px', fontWeight: f.weight, lineHeight: this.app.settings.lineHeight || 1.7 });
    this.body.spellcheck = this.app.settings.spellcheck !== false;
  }
  setFont(patch) {
    this.note.font = { ...this.font(), ...patch };
    this.applyFont();
    this.touch();
  }

  renderMeta() {
    const n = this.note;
    this.meta.innerHTML = '';
    this.meta.append(h('span', {}, `${esc(t('edited'))} ${esc(fmtDate(n.updated))}`));
    const folderChip = h('span', { class: 'chip', title: t('moveTo') }, `${icon('folder')}${esc(n.folder || t('noFolder'))}`);
    folderChip.addEventListener('click', (e) => this.app.moveNoteMenu(n.id, folderChip, async (folder) => { await this.flush(); this.note.folder = folder; this.renderMeta(); }));
    this.meta.append(folderChip);
    if (n.pinned) this.meta.append(h('span', { class: 'chip' }, `${icon('pin')}${esc(t('pinned'))}`));
  }

  bind() {
    const b = this.body;
    this.title.addEventListener('input', () => { this.touch(); this.app.updateTabTitle(this.tab); });
    this.title.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || (e.key === 'ArrowDown')) { e.preventDefault(); this.focusBody(true); }
    });
    b.addEventListener('input', (e) => {
      if (e.inputType === 'insertText' && this.markdownShortcut(e.data)) return;
      this.normalize(false); this.updateEmpty(); this.touch();
      this.slashInput(e);
    });
    b.addEventListener('blur', () => setTimeout(() => this.closeSlash(), 150));
    b.addEventListener('keydown', (e) => this.onKey(e));
    b.addEventListener('keyup', (e) => this.onKeyUp(e));
    b.addEventListener('paste', (e) => this.onPaste(e));
    b.addEventListener('drop', (e) => this.onDrop(e));
    b.addEventListener('mousedown', (e) => this.onMouseDown(e));
    b.addEventListener('click', (e) => this.onClick(e));
    b.addEventListener('dblclick', (e) => { if (e.target.tagName === 'IMG' && e.target.dataset.sketch) this.editSketch(e.target); });
    document.addEventListener('selectionchange', () => { if (this.isActive()) this.app.refreshToolbarState(); });
    this.el.addEventListener('scroll', () => { this.tab.scroll = this.el.scrollTop; this.app.hideImgBar(); this.app.saveSessionSoon(); });
    this.el.addEventListener('wheel', (e) => { if (e.ctrlKey) { e.preventDefault(); this.app.zoom(e.deltaY < 0 ? 0.1 : -0.1); } }, { passive: false });
    this.el.addEventListener('mousedown', (e) => { if (e.target === this.el || e.target === this.page) { e.preventDefault(); this.focusBody(true); } });
  }
  isActive() { return this.app.activeTab() === this.tab; }
  focusBody(end) {
    this.body.focus();
    if (end) { const r = document.createRange(); r.selectNodeContents(this.body); r.collapse(false); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }
  }
  focus() { if (!this.title.value && this.isEmpty()) this.title.focus(); else this.body.focus(); }

  isEmpty() { return !this.body.textContent.trim() && !this.body.querySelector('img'); }
  updateEmpty() { this.body.classList.toggle('is-empty', this.isEmpty() && this.body.childNodes.length <= 1); }

  touch() {
    this.status = 'saving';
    this.app.updateStatus();
    this.scheduleSave();
  }

  // ---------- direction handling ----------
  blockOf(node) {
    while (node && node !== this.body) {
      if (node.nodeType === 1 && /^(TD|TH|LI)$/.test(node.tagName)) return node;
      if (node.nodeType === 1 && node.parentNode === this.body && !/^(UL|OL|TABLE)$/.test(node.tagName)) return node;
      node = node.parentNode;
    }
    return null;
  }
  allBlocks() {
    const out = [];
    for (const ch of this.body.children) {
      if (/^(UL|OL)$/.test(ch.tagName)) out.push(...ch.querySelectorAll('li'));
      else if (ch.tagName === 'TABLE') out.push(...ch.querySelectorAll('td,th'));
      else if (ch.tagName !== 'HR') out.push(ch);
    }
    return out;
  }
  resolveDir(block, prevDir) {
    const forced = block.dataset.dir;
    if (forced === 'rtl' || forced === 'ltr') return forced;
    return detectDir(block.textContent) || prevDir || this.defaultDir();
  }
  defaultDir() { return LANG === 'ar' ? 'rtl' : 'ltr'; }
  applyDir(block, prevDir) {
    const d = this.resolveDir(block, prevDir);
    if (block.getAttribute('dir') !== d) block.setAttribute('dir', d);
    const list = block.tagName === 'LI' ? block.parentNode : null;
    if (list && list.firstElementChild === block && list.getAttribute('dir') !== d) list.setAttribute('dir', d);
    return d;
  }
  normalize(full) {
    // wrap stray inline content at the root in paragraphs
    let run = null;
    for (const n of Array.from(this.body.childNodes)) {
      if (isBlock(n) || (n.nodeType === 1 && n.tagName === 'IMG')) { run = null; continue; }
      if (n.nodeType === 3 && !n.nodeValue.length) { n.remove(); continue; }
      if (n.nodeType === 1 && n.tagName === 'BR' && !n.nextSibling && this.body.childNodes.length === 1) {
        const p = h('p'); n.replaceWith(p); p.append(n); continue;
      }
      if (!run) { run = h('p'); n.before(run); }
      run.append(n);
      // keep caret inside when wrapping text the user is typing
    }
    if (run) { const s = getSelection(); if (s.rangeCount && run.contains(s.anchorNode)) { /* caret preserved */ } }
    if (!this.body.firstChild) this.body.innerHTML = '<p><br></p>';
    const lastEl = this.body.lastElementChild;
    if (lastEl && /^(TABLE|HR|PRE|BLOCKQUOTE)$/.test(lastEl.tagName)) this.body.append(h('p', {}, '<br>'));
    if (full) {
      let prev = null;
      for (const b of this.allBlocks()) prev = this.applyDir(b, prev);
      for (const l of this.body.querySelectorAll('ul,ol')) if (l.firstElementChild) l.setAttribute('dir', l.firstElementChild.getAttribute('dir') || this.defaultDir());
    } else {
      const s = getSelection();
      const blk = s.rangeCount ? this.blockOf(s.anchorNode) : null;
      if (blk) {
        const prevBlk = this.prevBlock(blk);
        this.applyDir(blk, prevBlk ? prevBlk.getAttribute('dir') : null);
      }
    }
  }
  prevBlock(blk) {
    const all = this.allBlocks();
    const i = all.indexOf(blk);
    return i > 0 ? all[i - 1] : null;
  }
  selectedBlocks() {
    const s = getSelection();
    if (!s.rangeCount || !this.body.contains(s.anchorNode)) return [];
    const r = s.getRangeAt(0);
    const res = this.allBlocks().filter(b => r.intersectsNode(b));
    if (!res.length) { const b = this.blockOf(s.anchorNode); if (b) res.push(b); }
    return res;
  }
  setDir(mode) {
    const blocks = this.selectedBlocks();
    if (!blocks.length) return;
    for (const b of blocks) {
      if (mode === 'auto') delete b.dataset.dir; else b.dataset.dir = mode;
      this.applyDir(b, this.prevBlock(b)?.getAttribute('dir'));
    }
    this.touch();
    this.app.refreshToolbarState();
  }
  currentDirMode() {
    const s = getSelection();
    if (!s.rangeCount || !this.body.contains(s.anchorNode)) return null;
    const b = this.blockOf(s.anchorNode);
    return b ? (b.dataset.dir || 'auto') : 'auto';
  }

  // ---------- keyboard ----------
  onKey(e) {
    if (this.slash && this.slashKey(e)) return;
    if (e.key === 'Tab' && this.cellOf(getSelection().anchorNode)) { e.preventDefault(); this.tableTab(e.shiftKey); return; }
    this._shiftCombo = e.key === 'Shift' && e.ctrlKey && !e.altKey ? e.location : (e.key === 'Control' && e.shiftKey ? this._shiftCombo : 0);
    if (e.key === 'Tab') {
      e.preventDefault();
      const li = this.blockOf(getSelection().anchorNode);
      if (li && li.tagName === 'LI') document.execCommand(e.shiftKey ? 'outdent' : 'indent');
      else if (!e.shiftKey) document.execCommand('insertText', false, '\t');
      return;
    }
    if (e.key === 'Enter' && !e.shiftKey) {
      // leaving an empty checklist item / heading resets formatting like other note apps
      const blk = this.blockOf(getSelection().anchorNode);
      if (blk && /^H[1-3]$/.test(blk.tagName) && this.caretAtEnd(blk)) {
        e.preventDefault();
        const p = h('p', blk.dataset.dir ? { 'data-dir': blk.dataset.dir } : {}, '<br>');
        blk.after(p); this.placeCaret(p); this.normalize(false); this.touch();
      }
      setTimeout(() => {
        const nb = this.blockOf(getSelection().anchorNode);
        if (nb && nb.tagName === 'LI' && nb.dataset.checked === 'true' && !nb.textContent.trim()) delete nb.dataset.checked;
      }, 0);
    }
  }
  onKeyUp(e) {
    if (e.key === 'Shift' && this._shiftCombo && e.ctrlKey) {
      this.setDir(this._shiftCombo === 2 ? 'rtl' : 'ltr');
    }
    this._shiftCombo = 0;
  }
  caretAtEnd(blk) {
    const s = getSelection();
    if (!s.rangeCount) return false;
    const r = document.createRange(); r.selectNodeContents(blk); r.setStart(s.anchorNode, s.anchorOffset);
    return !r.toString().length;
  }
  placeCaret(node, atEnd = false) {
    const r = document.createRange(); r.selectNodeContents(node); r.collapse(!atEnd);
    const s = getSelection(); s.removeAllRanges(); s.addRange(r);
  }

  // ---------- commands ----------
  exec(cmd, val) {
    this.body.focus();
    document.execCommand('styleWithCSS', false, cmd === 'foreColor' || cmd === 'hiliteColor');
    document.execCommand(cmd, false, val);
    if (cmd === 'insertUnorderedList' || cmd === 'insertOrderedList') this.cleanLists();
    this.normalize(true);
    this.touch();
    this.app.refreshToolbarState();
  }
  cleanLists() {
    // execCommand may produce nested lists inside <p>; unwrap them
    for (const l of this.body.querySelectorAll('p > ul, p > ol')) { const p = l.parentNode; if (p.childNodes.length === 1) p.replaceWith(l); }
  }
  toggleChecklist() {
    this.body.focus();
    const s = getSelection();
    const blk = s.rangeCount ? this.blockOf(s.anchorNode) : null;
    const list = blk && blk.tagName === 'LI' ? blk.parentNode : null;
    if (list && list.classList.contains('checklist')) {
      document.execCommand('insertUnorderedList');
    } else if (list && list.tagName === 'UL') {
      list.classList.add('checklist');
    } else {
      const anchor = s.anchorNode;
      if (list && list.tagName === 'OL') document.execCommand('insertOrderedList');
      document.execCommand('insertUnorderedList');
      this.cleanLists();
      const s2 = getSelection();
      let probe = s2.anchorNode;
      if (probe === this.body) probe = this.body.childNodes[s2.anchorOffset] || this.body.childNodes[s2.anchorOffset - 1];
      let ul = probe && (probe.nodeType === 1 ? probe : probe.parentElement)?.closest('ul');
      if (!ul && anchor && anchor.isConnected) ul = (anchor.nodeType === 1 ? anchor : anchor.parentElement).closest('ul');
      if (ul && this.body.contains(ul)) ul.classList.add('checklist');
    }
    this.normalize(true); this.touch(); this.app.refreshToolbarState();
  }
  formatBlock(tag) {
    this.body.focus();
    document.execCommand('formatBlock', false, `<${tag}>`);
    this.normalize(true); this.touch();
  }
  inChecklist() {
    const s = getSelection();
    const b = s.rangeCount ? this.blockOf(s.anchorNode) : null;
    return !!(b && b.tagName === 'LI' && b.parentNode.classList.contains('checklist'));
  }

  onMouseDown(e) {
    const co = e.target.closest && e.target.closest('blockquote.callout');
    if (co && this.body.contains(co)) {
      const r = co.getBoundingClientRect(), fs = parseFloat(getComputedStyle(co).fontSize);
      const rtl = co.getAttribute('dir') === 'rtl';
      const inIcon = (rtl ? e.clientX > r.right - fs * 2.6 : e.clientX < r.left + fs * 2.6) && e.clientY < r.top + fs * 2.4;
      if (inIcon) { e.preventDefault(); showEmojiPicker(null, (em) => { co.dataset.icon = em || '💡'; this.touch(); }, e.clientX, e.clientY + 10); return; }
    }
    const li = e.target.closest && e.target.closest('ul.checklist > li');
    if (li && li.parentNode.closest('.n-body') === this.body) {
      const r = li.getBoundingClientRect();
      const fs = parseFloat(getComputedStyle(li).fontSize);
      const box = fs * 1.4;
      const rtl = li.getAttribute('dir') === 'rtl';
      const inBox = rtl ? (e.clientX > r.right - box) : (e.clientX < r.left + box);
      if (inBox && e.clientY < r.top + fs * 1.8) {
        e.preventDefault();
        li.dataset.checked = li.dataset.checked === 'true' ? 'false' : 'true';
        this.touch();
      }
    }
  }
  onClick(e) {
    if (e.target.tagName === 'IMG') {
      this.body.querySelectorAll('img.selected').forEach(i => i !== e.target && i.classList.remove('selected'));
      e.target.classList.add('selected');
      const r = document.createRange(); r.selectNode(e.target);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      this.app.showImgBar(this, e.target);
    } else {
      this.body.querySelectorAll('img.selected').forEach(i => i.classList.remove('selected'));
      this.app.hideImgBar();
    }
  }

  // ---------- blocks (Notion-style) ----------
  blockCommands() {
    return [
      { id: 'text', label: t('blkText'), ico: 'text_font', keys: 'text paragraph نص', run: () => this.formatBlock('p') },
      { id: 'h1', label: t('blkH1'), ico: 'text_font_size', keys: 'h1 heading title عنوان', run: () => this.formatBlock('h1') },
      { id: 'h2', label: t('blkH2'), ico: 'text_font_size', keys: 'h2 heading عنوان', run: () => this.formatBlock('h2') },
      { id: 'h3', label: t('blkH3'), ico: 'text_font_size', keys: 'h3 heading عنوان', run: () => this.formatBlock('h3') },
      { id: 'todo', label: t('checklist'), ico: 'task_list_ltr', keys: 'todo check task checklist مهام', run: () => this.toggleChecklist() },
      { id: 'ul', label: t('bullets'), ico: 'text_bullet_list_ltr', keys: 'bullet list ul قائمة', run: () => this.exec('insertUnorderedList') },
      { id: 'ol', label: t('numbers'), ico: 'text_number_list_ltr', keys: 'number ordered ol قائمة مرقمة', run: () => this.exec('insertOrderedList') },
      { id: 'table', label: t('blkTable'), ico: 'table', keys: 'table grid جدول', run: () => this.insertTable() },
      { id: 'quote', label: t('blkQuote'), ico: 'text_quote', keys: 'quote اقتباس', run: () => this.formatBlock('blockquote') },
      { id: 'callout', label: t('blkCallout'), ico: 'lightbulb', keys: 'callout note tip ملاحظة تنبيه', run: () => this.insertCallout() },
      { id: 'divider', label: t('blkDivider'), ico: 'line_horizontal_1', keys: 'divider line hr separator فاصل خط', run: () => this.insertDivider() },
      { id: 'code', label: t('blkCode'), ico: 'code', keys: 'code كود', run: () => this.insertCode() },
      { id: 'image', label: t('insertImage'), ico: 'image', keys: 'image photo picture صورة', run: () => this.pickImages() },
      { id: 'sketch', label: t('sketch'), ico: 'inking_tool', keys: 'sketch draw drawing رسم', run: () => this.openSketch() }
    ];
  }
  slashInput(e) {
    const s = getSelection();
    if (!s.rangeCount) return;
    const node = s.anchorNode, off = s.anchorOffset;
    if (e.inputType === 'insertText' && e.data === '/' && node.nodeType === 3) {
      const before = node.nodeValue.slice(0, off - 1);
      if (!before || /\s$/.test(before)) { this.slash = { node, offset: off - 1, sel: 0 }; this.renderSlash(); return; }
    }
    if (!this.slash) return;
    if (node !== this.slash.node || off <= this.slash.offset || node.nodeValue[this.slash.offset] !== '/') return this.closeSlash();
    const q = node.nodeValue.slice(this.slash.offset + 1, off);
    if (/\s/.test(q) || q.length > 20) return this.closeSlash();
    this.slash.sel = 0;
    this.renderSlash();
  }
  slashQuery() { const s = this.slash; return s ? s.node.nodeValue.slice(s.offset + 1, getSelection().anchorOffset).toLowerCase() : ''; }
  slashItems() {
    const q = this.slashQuery();
    return this.blockCommands().filter(c => !q || c.label.toLowerCase().includes(q) || c.keys.includes(q));
  }
  renderSlash() {
    const m = $('#slash-menu');
    const items = this.slashItems();
    if (!items.length) { m.hidden = true; return; }
    this.slash.sel = Math.min(this.slash.sel, items.length - 1);
    m.innerHTML = `<div class="slash-head">${esc(t('blocks'))}</div>`;
    items.forEach((c, i) => {
      const el = h('div', { class: 'mi' + (i === this.slash.sel ? ' focus' : '') }, `${icon(c.ico)}<span>${esc(c.label)}</span>`);
      el.addEventListener('mousedown', (e) => { e.preventDefault(); this.slash.sel = i; this.pickSlash(); });
      m.append(el);
    });
    m.hidden = false;
    const r = document.createRange(); r.setStart(this.slash.node, this.slash.offset); r.setEnd(this.slash.node, this.slash.offset + 1);
    const rect = r.getBoundingClientRect();
    const x = document.documentElement.dir === 'rtl' ? rect.right - m.offsetWidth : rect.left;
    m.style.left = Math.max(8, Math.min(x, innerWidth - m.offsetWidth - 8)) + 'px';
    m.style.top = (rect.bottom + 6 + m.offsetHeight > innerHeight ? rect.top - m.offsetHeight - 6 : rect.bottom + 6) + 'px';
    m.querySelector('.focus')?.scrollIntoView({ block: 'nearest' });
  }
  slashKey(e) {
    const items = this.slashItems();
    if (e.key === 'ArrowDown') { e.preventDefault(); this.slash.sel = (this.slash.sel + 1) % items.length; this.renderSlash(); return true; }
    if (e.key === 'ArrowUp') { e.preventDefault(); this.slash.sel = (this.slash.sel - 1 + items.length) % items.length; this.renderSlash(); return true; }
    if (e.key === 'Enter' || e.key === 'Tab') { if (!items.length) { this.closeSlash(); return false; } e.preventDefault(); this.pickSlash(); return true; }
    if (e.key === 'Escape') { e.preventDefault(); this.closeSlash(); return true; }
    return false;
  }
  pickSlash() {
    const c = this.slashItems()[this.slash.sel];
    const { node, offset } = this.slash;
    this.closeSlash();
    if (!c) return;
    // remove the "/query" text, then apply the block
    const s = getSelection(), r = document.createRange();
    r.setStart(node, offset); r.setEnd(node, s.anchorNode === node ? s.anchorOffset : node.nodeValue.length);
    s.removeAllRanges(); s.addRange(r);
    document.execCommand('delete');
    c.run();
  }
  closeSlash() { this.slash = null; $('#slash-menu').hidden = true; }

  markdownShortcut(data) {
    const s = getSelection();
    if (!s.rangeCount || !s.isCollapsed) return false;
    const blk = this.blockOf(s.anchorNode);
    if (!blk || !/^(P|DIV)$/.test(blk.tagName)) return false;
    const r = document.createRange(); r.selectNodeContents(blk); r.setEnd(s.anchorNode, s.anchorOffset);
    const before = r.toString().replace(/\u00a0/g, ' ');
    let act = null;
    if (data === ' ') {
      act = { '# ': () => this.formatBlock('h1'), '## ': () => this.formatBlock('h2'), '### ': () => this.formatBlock('h3'),
        '- ': () => this.exec('insertUnorderedList'), '* ': () => this.exec('insertUnorderedList'), '1. ': () => this.exec('insertOrderedList'),
        '[] ': () => this.toggleChecklist(), '[ ] ': () => this.toggleChecklist(), '> ': () => this.formatBlock('blockquote'),
        '```': null }[before] || null;
    } else if (data === '-' && before === '---') act = () => this.insertDivider();
    else if (data === '`' && before === '```') act = () => this.insertCode();
    if (!act) return false;
    s.removeAllRanges(); s.addRange(r);
    document.execCommand('delete');
    act();
    return true;
  }
  insertTable(rows = 3, cols = 3) {
    this.body.focus();
    const row = '<tr>' + '<td><br></td>'.repeat(cols) + '</tr>';
    document.execCommand('insertHTML', false, `<table class="tn-table"><tbody>${row.repeat(rows)}</tbody></table><p><br></p>`);
    const after = this.blockOf(getSelection().anchorNode);
    const tbl = after && after.previousElementSibling && after.previousElementSibling.tagName === 'TABLE' ? after.previousElementSibling : null;
    this.normalize(true);
    if (tbl) this.placeCaret(tbl.querySelector('td'));
    this.touch();
  }
  insertCallout() {
    this.formatBlock('blockquote');
    const b = this.blockOf(getSelection().anchorNode);
    if (b && b.tagName === 'BLOCKQUOTE') { b.classList.add('callout'); b.dataset.icon = b.dataset.icon || '💡'; }
    this.touch();
  }
  insertDivider() {
    this.body.focus();
    document.execCommand('insertHTML', false, '<hr><p><br></p>');
    this.normalize(true); this.touch();
  }
  insertCode() {
    this.formatBlock('pre');
    const b = this.blockOf(getSelection().anchorNode);
    if (b && b.tagName === 'PRE') { b.dataset.dir = 'ltr'; b.setAttribute('dir', 'ltr'); }
    this.touch();
  }
  cellOf(node) { const n = node && (node.nodeType === 1 ? node : node.parentElement); const c = n && n.closest('td,th'); return c && this.body.contains(c) ? c : null; }
  tableTab(back) {
    const cell = this.cellOf(getSelection().anchorNode);
    const cells = Array.from(cell.closest('table').querySelectorAll('td,th'));
    let i = cells.indexOf(cell) + (back ? -1 : 1);
    if (i >= cells.length) { this.tableOp('rowBelow'); return; }
    if (i < 0) i = 0;
    this.placeCaret(cells[i], true);
  }
  tableOp(op) {
    const cell = this.cellOf(getSelection().anchorNode);
    if (!cell) return;
    const tr = cell.parentNode, table = tr.closest('table');
    const col = Array.from(tr.children).indexOf(cell);
    const newCell = () => h('td', {}, '<br>');
    if (op === 'rowAbove' || op === 'rowBelow') {
      const nr = h('tr'); for (let i = 0; i < tr.children.length; i++) nr.append(newCell());
      op === 'rowAbove' ? tr.before(nr) : tr.after(nr);
      this.placeCaret(nr.children[Math.min(col, nr.children.length - 1)]);
    } else if (op === 'colLeft' || op === 'colRight') {
      const rtl = (table.getAttribute('dir') || getComputedStyle(table).direction) === 'rtl';
      const before = (op === 'colLeft') !== rtl;
      table.querySelectorAll('tr').forEach(r => { const c = r.children[col]; const n = newCell(); if (!c) r.append(n); else before ? c.before(n) : c.after(n); });
    } else if (op === 'delRow') {
      if (table.querySelectorAll('tr').length <= 1) return this.tableOp('delTable');
      const next = tr.nextElementSibling || tr.previousElementSibling; tr.remove(); this.placeCaret(next.children[Math.min(col, next.children.length - 1)]);
    } else if (op === 'delCol') {
      if (tr.children.length <= 1) return this.tableOp('delTable');
      table.querySelectorAll('tr').forEach(r => r.children[col] && r.children[col].remove());
      this.placeCaret(tr.children[Math.min(col, tr.children.length - 1)]);
    } else if (op === 'delTable') {
      const p = h('p', {}, '<br>'); table.replaceWith(p); this.placeCaret(p);
    } else if (op === 'header') {
      table.classList.toggle('no-header');
    }
    this.normalize(true); this.touch();
  }
  tableMenuItems() {
    if (!this.cellOf(getSelection().anchorNode)) return [];
    const T = (op) => () => this.tableOp(op);
    return ['-',
      { label: t('rowAbove'), icon: 'table', action: T('rowAbove') }, { label: t('rowBelow'), action: T('rowBelow') },
      { label: t('colLeft'), action: T('colLeft') }, { label: t('colRight'), action: T('colRight') },
      { label: t('headerRow'), action: T('header') },
      { label: t('delRow'), action: T('delRow') }, { label: t('delCol'), action: T('delCol') },
      { label: t('delTable'), icon: 'delete', danger: true, action: T('delTable') }];
  }

  // ---------- images ----------
  saveRange() { const s = getSelection(); if (s.rangeCount && this.body.contains(s.anchorNode)) this._range = s.getRangeAt(0).cloneRange(); }
  restoreRange() {
    this.body.focus();
    const s = getSelection();
    if (this._range) { s.removeAllRanges(); s.addRange(this._range); }
    else if (!s.rangeCount || !this.body.contains(s.anchorNode)) this.focusBody(true);
  }
  async insertImages(srcs, extra = '') {
    if (!srcs.length) return;
    this.restoreRange();
    const html = srcs.map(src => `<img src="${esc(src)}"${extra}>`).join('');
    const s = getSelection();
    const blk = s.rangeCount ? this.blockOf(s.anchorNode) : null;
    if (blk && blk.tagName !== 'LI' && !blk.textContent.trim() && !blk.querySelector('img')) {
      // empty paragraph: put the image there and continue on a fresh line
      document.execCommand('insertHTML', false, html);
      document.execCommand('insertParagraph');
    } else {
      document.execCommand('insertHTML', false, html);
    }
    this.normalize(true); this.updateEmpty(); this.touch();
  }
  async pickImages() {
    this.saveRange();
    const files = await tn.pickImages();
    const srcs = [];
    for (const f of files) srcs.push(await tn.assets.saveFile(this.note.id, f));
    await this.insertImages(srcs);
  }
  async addImageBlobs(files) {
    const srcs = [];
    for (const f of files) {
      const p = await tn.pathForFile(f);
      if (p) srcs.push(await tn.assets.saveFile(this.note.id, p));
      else srcs.push(await tn.assets.saveData(this.note.id, await blobToDataUrl(f)));
    }
    await this.insertImages(srcs);
  }
  async openSketch() {
    this.saveRange();
    const r = await Sketch.open(null);
    if (!r) { this.restoreRange(); return; }
    const src = await tn.assets.saveData(this.note.id, r.dataUrl, 'png');
    await this.insertImages([src], ` class="sketch" data-sketch="1" style="width:${Math.min(r.width, 900)}px"`);
  }
  async editSketch(img) {
    const r = await Sketch.open(img.src);
    if (!r) return;
    const src = await tn.assets.saveData(this.note.id, r.dataUrl, 'png');
    img.src = src;
    img.style.width = Math.min(r.width, 900) + 'px';
    this.touch();
  }
  onPaste(e) {
    const dt = e.clipboardData;
    const files = Array.from(dt.files || []).filter(f => f.type.startsWith('image/'));
    if (files.length) { e.preventDefault(); this.saveRange(); this.addImageBlobs(files); return; }
    e.preventDefault();
    const html = dt.getData('text/html');
    if (html && !this.app.pastePlainNext) {
      let clean = sanitizeHtml(html);
      // drop images that belong to other notes' assets? keep: they still resolve
      document.execCommand('insertHTML', false, clean);
    } else {
      const text = dt.getData('text/plain');
      document.execCommand('insertText', false, text);
    }
    this.app.pastePlainNext = false;
    this.normalize(true); this.updateEmpty(); this.touch();
  }
  onDrop(e) {
    const files = Array.from(e.dataTransfer.files || []);
    const imgs = files.filter(f => f.type.startsWith('image/'));
    if (imgs.length) {
      e.preventDefault(); e.stopPropagation();
      const pos = document.caretRangeFromPoint(e.clientX, e.clientY);
      if (pos) { const s = getSelection(); s.removeAllRanges(); s.addRange(pos); this._range = pos; }
      this.addImageBlobs(imgs);
    }
  }

  // ---------- persistence ----------
  serialize() {
    const clone = this.body.cloneNode(true);
    clone.querySelectorAll('img.selected').forEach(i => i.classList.remove('selected'));
    clone.querySelectorAll('[class=""]').forEach(i => i.removeAttribute('class'));
    let html = clone.innerHTML;
    if (html === '<p><br></p>') html = '';
    const text = this.plainText().replace(/\n{3,}/g, '\n\n').trim();
    return { html, text };
  }
  plainText() {
    // works even while the editor is hidden (innerText would lose line breaks)
    const txt = (el) => { const c = el.cloneNode(true); c.querySelectorAll('br').forEach(x => x.replaceWith('\n')); return c.textContent.replace(/\n$/, ''); };
    const out = [];
    for (const ch of this.body.children) {
      if (/^(UL|OL)$/.test(ch.tagName)) {
        ch.querySelectorAll('li').forEach((li, i) => {
          const list = li.parentNode;
          const pre = list.classList.contains('checklist') ? (li.dataset.checked === 'true' ? '☑ ' : '☐ ') : (list.tagName === 'OL' ? (Array.from(list.children).indexOf(li) + 1) + '. ' : '• ');
          out.push(pre + txt(li));
        });
      } else if (ch.tagName === 'TABLE') {
        ch.querySelectorAll('tr').forEach(tr => out.push(Array.from(tr.children).map(td => txt(td).replace(/\n/g, ' ')).join(' | ')));
      } else if (ch.tagName === 'HR') out.push('———');
      else out.push((ch.classList.contains('callout') ? (ch.dataset.icon || '💡') + ' ' : '') + txt(ch));
    }
    return out.join('\n');
  }
  save() {
    if (!this.note) return Promise.resolve();
    const { html, text } = this.serialize();
    this.note.html = html; this.note.text = text; this.note.title = this.title.value.trim();
    this.note.updated = Date.now();
    const snapshot = { ...this.note };
    this.saving = this.saving.then(async () => {
      try {
        const r = await tn.notes.save(snapshot);
        this.note.folder = r.folder; this.note.path = r.path;
        this.status = 'saved';
        this.app.updateStatus();
        this.app.libraryDirty = true;
        if (this.meta.firstChild) this.meta.firstChild.textContent = `${t('edited')} ${fmtDate(this.note.updated)}`;
      } catch (err) { console.error(err); this.status = 'error'; }
    });
    return this.saving;
  }
  async flush() { if (this.status === 'saving') { this.scheduleSave.cancel(); await this.save(); } await this.saving; }
  displayTitle() {
    if (this.title.value.trim()) return this.title.value.trim();
    const first = (this.plainText() || '').split('\n').map(s => s.trim()).find(Boolean);
    return first ? first.slice(0, 60) : t('untitled');
  }
  stats() {
    const txt = (this.title.value + '\n' + this.plainText()).trim();
    return { words: txt ? txt.split(/\s+/).length : 0, chars: txt.replace(/\n/g, '').length };
  }

  // ---------- find ----------
  findAll(q) {
    const ranges = [];
    if (!q) return ranges;
    const lq = q.toLocaleLowerCase();
    const walker = document.createTreeWalker(this.body, NodeFilter.SHOW_TEXT);
    let n;
    while ((n = walker.nextNode())) {
      const v = n.nodeValue.toLocaleLowerCase();
      let i = v.indexOf(lq);
      while (i >= 0) { const r = new Range(); r.setStart(n, i); r.setEnd(n, i + q.length); ranges.push(r); i = v.indexOf(lq, i + q.length); }
    }
    return ranges;
  }
  showFind(ranges, cur) {
    if (!window.CSS || !CSS.highlights) return;
    CSS.highlights.set('tn-find', new Highlight(...ranges.filter((_, i) => i !== cur)));
    CSS.highlights.set('tn-find-cur', new Highlight(...(ranges[cur] ? [ranges[cur]] : [])));
    if (ranges[cur]) {
      const rr = ranges[cur].getBoundingClientRect(), er = this.el.getBoundingClientRect();
      if (rr.top < er.top + 60 || rr.bottom > er.bottom - 40) this.el.scrollTop += rr.top - er.top - er.height / 3;
    }
  }
  clearFind() { if (window.CSS && CSS.highlights) { CSS.highlights.delete('tn-find'); CSS.highlights.delete('tn-find-cur'); } }
  replaceRange(range, text) {
    const s = getSelection(); s.removeAllRanges(); s.addRange(range);
    this.body.focus();
    document.execCommand('insertText', false, text);
    this.touch();
  }
  getText() { return this.plainText(); }
  destroy() { this.scheduleSave.cancel(); this.el.remove(); }
}

function blobToDataUrl(b) {
  return new Promise((res, rej) => { const r = new FileReader(); r.onload = () => res(r.result); r.onerror = rej; r.readAsDataURL(b); });
}

// ======================= Plain text editor =======================
class FileEditor {
  constructor(tab, app) {
    this.tab = tab; this.app = app;
    this.el = h('div', { class: 'editor file' });
    this.ta = h('textarea', { spellcheck: 'false', wrap: 'soft' });
    this.mirror = h('div', { class: 'mirror' });
    this.el.append(this.mirror, this.ta);
    this.el.style.overflow = 'hidden';
    this.saved = '';
    this.bind();
  }
  async load() {
    const tb = this.tab;
    tb.dir = tb.dir || 'auto';
    if (tb.content != null) {
      this.ta.value = tb.content;
      if (!tb.dirty) this.saved = tb.content;
      if (tb.filePath && !tb.dirty) {
        try { const f = await tn.file.read(tb.filePath); this.ta.value = f.text; this.saved = f.text; } catch {}
      }
    } else if (tb.filePath) {
      try {
        const f = await tn.file.read(tb.filePath);
        this.ta.value = f.text; this.saved = f.text; tb.eol = f.eol; tb.encoding = f.encoding; tb.name = f.name;
      } catch (e) { toast(t('fileChanged') + ': ' + tb.filePath); return false; }
    }
    tb.eol = tb.eol || 'CRLF'; tb.encoding = tb.encoding || 'UTF-8';
    delete tb.content;
    this.applyFont(); this.applyDir();
    if (tb.sel) try { this.ta.setSelectionRange(tb.sel[0], tb.sel[1]); } catch {}
    return true;
  }
  bind() {
    this.ta.addEventListener('input', () => {
      const d = this.ta.value !== this.saved;
      if (d !== !!this.tab.dirty) { this.tab.dirty = d; this.app.renderTabs(); }
      this.app.updateStatus(); this.app.saveSessionSoon();
      if (this.app.find.open) this.app.runFind(false);
    });
    const caret = () => { this.tab.sel = [this.ta.selectionStart, this.ta.selectionEnd]; this.app.updateStatus(); };
    this.ta.addEventListener('keyup', caret);
    this.ta.addEventListener('mouseup', caret);
    this.ta.addEventListener('keydown', (e) => {
      if (e.key === 'Tab' && !e.ctrlKey) { e.preventDefault(); document.execCommand('insertText', false, '\t'); }
      this._shiftCombo = e.key === 'Shift' && e.ctrlKey && !e.altKey ? e.location : (e.key === 'Control' && e.shiftKey ? this._shiftCombo : 0);
    });
    this.ta.addEventListener('keyup', (e) => {
      if (e.key === 'Shift' && this._shiftCombo && e.ctrlKey) this.setDir(this._shiftCombo === 2 ? 'rtl' : 'ltr');
      this._shiftCombo = 0;
    });
    this.ta.addEventListener('scroll', () => { this.mirror.scrollTop = this.ta.scrollTop; this.mirror.scrollLeft = this.ta.scrollLeft; this.tab.scroll = this.ta.scrollTop; this.app.saveSessionSoon(); });
    this.ta.addEventListener('wheel', (e) => { if (e.ctrlKey) { e.preventDefault(); this.app.zoom(e.deltaY < 0 ? 0.1 : -0.1); } }, { passive: false });
  }
  font() { const s = this.app.settings; return { family: s.fontFamily, size: s.fontSize, weight: s.fontWeight }; }
  applyFont() {
    const f = this.font();
    const z = this.tab.zoom || 1;
    for (const e of [this.ta, this.mirror]) Object.assign(e.style, { fontFamily: fontStack(f.family), fontSize: (f.size * z) + 'px', fontWeight: f.weight, lineHeight: 1.6 });
    const wrap = this.app.settings.wordWrap !== false;
    this.ta.classList.toggle('nowrap', !wrap); this.mirror.classList.toggle('nowrap', !wrap);
    this.ta.wrap = wrap ? 'soft' : 'off';
    this.ta.spellcheck = false;
  }
  setFont(patch) { this.app.setSettings({ ...(patch.family ? { fontFamily: patch.family } : {}), ...(patch.size ? { fontSize: patch.size } : {}), ...(patch.weight ? { fontWeight: patch.weight } : {}) }); }
  applyDir() {
    const d = this.tab.dir || 'auto';
    for (const e of [this.ta, this.mirror]) { e.setAttribute('dir', d); e.style.unicodeBidi = d === 'auto' ? 'plaintext' : 'isolate'; }
  }
  setDir(mode) { this.tab.dir = mode; this.applyDir(); this.app.refreshToolbarState(); this.app.saveSessionSoon(); }
  currentDirMode() { return this.tab.dir || 'auto'; }
  focus() { this.ta.focus(); }
  isActive() { return this.app.activeTab() === this.tab; }
  get dirty() { return this.ta.value !== this.saved; }
  displayTitle() { return this.tab.name || t('untitled'); }
  stats() {
    const v = this.ta.value, pos = this.ta.selectionStart;
    const before = v.slice(0, pos);
    const ln = before.split('\n').length, col = pos - before.lastIndexOf('\n');
    return { ln, col, chars: v.length, words: v.trim() ? v.trim().split(/\s+/).length : 0 };
  }
  async save(as) {
    let p = this.tab.filePath;
    if (!p || as) {
      p = await tn.file.saveDialog(this.tab.name && this.tab.name !== t('untitled') ? this.tab.name : (this.firstLine() || 'Untitled') + '.txt');
      if (!p) return false;
    }
    const r = await tn.file.write(p, this.ta.value, this.tab.eol, this.tab.encoding);
    this.tab.filePath = r.path; this.tab.name = r.name;
    this.saved = this.ta.value; this.tab.dirty = false;
    this.app.renderTabs(); this.app.updateStatus(); this.app.saveSessionSoon();
    return true;
  }
  firstLine() { return (this.ta.value.split('\n').find(l => l.trim()) || '').trim().slice(0, 40).replace(/[\\/:*?"<>|]/g, ''); }
  flush() { return Promise.resolve(); }
  sessionData() { return { content: (this.tab.dirty || !this.tab.filePath) ? this.ta.value : undefined, sel: [this.ta.selectionStart, this.ta.selectionEnd], scroll: this.ta.scrollTop }; }
  restoreScroll() { if (this.tab.scroll) { this.ta.scrollTop = this.tab.scroll; } }

  // find
  findAll(q) {
    const res = [];
    if (!q) return res;
    const v = this.ta.value.toLocaleLowerCase(), lq = q.toLocaleLowerCase();
    let i = v.indexOf(lq);
    while (i >= 0) { res.push([i, i + q.length]); i = v.indexOf(lq, i + q.length); }
    return res;
  }
  showFind(ranges, cur) {
    const v = this.ta.value;
    let html = '', last = 0;
    ranges.forEach(([a, b], i) => { html += esc(v.slice(last, a)) + `<mark${i === cur ? ' class="cur"' : ''}>${esc(v.slice(a, b))}</mark>`; last = b; });
    html += esc(v.slice(last)) + '\n';
    this.mirror.innerHTML = html;
    this.mirror.style.width = this.ta.clientWidth + 'px';
    this.mirror.style.height = this.ta.clientHeight + 'px';
    if (ranges[cur]) {
      const m = this.mirror.querySelector('mark.cur');
      if (m) {
        const top = m.offsetTop;
        if (top < this.ta.scrollTop + 20 || top > this.ta.scrollTop + this.ta.clientHeight - 60) this.ta.scrollTop = top - this.ta.clientHeight / 3;
      }
      this.ta.setSelectionRange(ranges[cur][0], ranges[cur][1]);
    }
    this.mirror.scrollTop = this.ta.scrollTop;
  }
  clearFind() { this.mirror.innerHTML = ''; }
  replaceRange([a, b], text) {
    this.ta.focus();
    this.ta.setSelectionRange(a, b);
    document.execCommand('insertText', false, text);
  }
  getText() { return this.ta.value; }
  destroy() { this.el.remove(); }
}
