// TakeNote — application controller (tabs, session, commands)
const BASE_FONTS = ['Segoe UI Variable Text', 'Segoe UI', 'TN Plex Arabic', 'Arial', 'Tahoma', 'Calibri', 'Cambria', 'Candara', 'Consolas', 'Cascadia Code', 'Cascadia Mono',
  'Courier New', 'Georgia', 'Times New Roman', 'Trebuchet MS', 'Verdana', 'Sakkal Majalla', 'Traditional Arabic', 'Simplified Arabic', 'Arabic Typesetting', 'Andalus', 'Dubai', 'Aldhabi', 'Urdu Typesetting'];
const WEIGHTS = [[100, 'Thin'], [200, 'Extra Light'], [300, 'Light'], [400, 'Regular'], [500, 'Medium'], [600, 'Semibold'], [700, 'Bold'], [800, 'Extra Bold'], [900, 'Black']];
const WEIGHTS_AR = { 100: 'رفيع جدًا', 200: 'رفيع', 300: 'خفيف', 400: 'عادي', 500: 'متوسط', 600: 'شبه عريض', 700: 'عريض', 800: 'عريض جدًا', 900: 'أسود' };
const SIZES = [10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 32, 36, 42, 48, 60, 72];
const TEXT_COLORS = ['', '#1a1a1a', '#7a7574', '#e81123', '#ff8c00', '#c19c00', '#107c10', '#00b7c3', '#0078d4', '#5c2d91', '#e3008c', '#ffffff'];
const HL_COLORS = ['', '#fff100', '#ffd8a8', '#ffc9c9', '#c3fae8', '#a5d8ff', '#d0bfff', '#ffdeeb', '#d3f9d8', '#e9ecef', '#ffe066', '#b2f2bb'];

const App = {
  settings: {}, info: {}, tabs: [], active: 'home', view: 'library', libraryDirty: true,
  find: { open: false, q: '', ranges: [], cur: -1 },
  extraFonts: [], textColor: '#e81123', hlColor: '#fff100', pastePlainNext: false,

  async init() {
    this.info = await tn.info();
    this.settings = await tn.settings.get();
    this.applyTheme(); this.applyLang();
    Sketch.init(); Library.init(this); SettingsView.init(this);
    this.buildToolbar(); this.bindChrome(); this.bindKeys(); this.bindFind(); this.bindDrop();
    $('#color-bar').style.background = this.textColor; $('#hl-bar').style.background = this.hlColor;
    await Library.refresh();
    await this.restoreSession();
    for (const p of this.info.pendingFiles || []) await this.openPath(p);
    tn.on('open-path', (p) => this.openPath(p));
    tn.on('before-close', () => this.beforeClose());
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => this.applyTheme());
    this.applyChromeSettings();
    tn.on('update-available', (info) => this.offerUpdate(info));
    // keep the library in sync with the notes folder (changes made in File Explorer, sync apps…)
    const sync = () => { if (this.view === 'library') Library.refresh(); else this.libraryDirty = true; };
    tn.on('notes-changed', sync);
    window.addEventListener('focus', () => { if (this.view === 'library') Library.refresh(); });
    tn.on('update-progress', (p) => { if (this._updating) $('#toast span').textContent = t('downloadingUpdate', p.pct); });
  },
  showSupport() { $('#support').hidden = false; },

  // ------------------------------------------------ settings / theme / language
  async setSettings(patch) {
    this.settings = await tn.settings.set(patch);
    if ('theme' in patch) this.applyTheme();
    if ('uiLanguage' in patch) { this.applyLang(); this.renderTabs(); Library.renderNav(); Library.render(); this.buildWeightSelect(); SettingsView.render(); this.forEachEditor(ed => { if (ed.renderMeta) { ed.renderMeta(); ed.title.placeholder = t('titlePh'); ed.body.dataset.placeholder = t('bodyPh'); } }); }
    if (['fontFamily', 'fontSize', 'fontWeight', 'wordWrap', 'spellcheck'].some(k => k in patch)) this.forEachEditor(ed => ed.applyFont());
    this.applyChromeSettings();
    this.refreshToolbarState();
    return this.settings;
  },
  applyChromeSettings() { $('#app').classList.toggle('no-status', this.settings.showStatusBar === false); },
  applyTheme() {
    const th = this.settings.theme || 'system';
    const dark = th === 'dark' || (th === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
    document.documentElement.classList.toggle('dark', dark);
    tn.setOverlay(dark ? 'dark' : 'light');
  },
  applyLang() {
    LANG = this.settings.uiLanguage === 'ar' ? 'ar' : 'en';
    document.documentElement.lang = LANG;
    document.documentElement.dir = LANG === 'ar' ? 'rtl' : 'ltr';
    applyI18n();
    this.updateStatus();
  },

  // ------------------------------------------------ toolbar
  fontOptions() {
    const all = Array.from(new Set([...BASE_FONTS, ...this.extraFonts, this.settings.fontFamily].filter(Boolean)));
    return all.map(f => [f, f === 'TN Plex Arabic' ? t('builtInFont') : f]);
  },
  weightOptions() { return WEIGHTS.map(([v, l]) => [v, LANG === 'ar' ? WEIGHTS_AR[v] : l]); },
  sizeOptions() { return SIZES; },
  buildFontSelect() {
    const sel = $('#sel-font'), cur = sel.value;
    sel.innerHTML = '';
    for (const [v, l] of this.fontOptions()) sel.append(h('option', { value: v, style: `font-family:${fontStack(v)}` }, esc(l)));
    if (cur) sel.value = cur;
  },
  buildWeightSelect() {
    const sel = $('#sel-weight'), cur = sel.value;
    sel.innerHTML = '';
    for (const [v, l] of this.weightOptions()) sel.append(h('option', { value: v }, esc(l)));
    if (cur) sel.value = cur;
  },
  buildToolbar() {
    this.buildFontSelect(); this.buildWeightSelect();
    const size = $('#sel-size');
    SIZES.forEach(s => size.append(h('option', { value: s }, s)));
    const loadSystemFonts = async () => {
      if (this.extraFonts.length || !window.queryLocalFonts) return;
      try {
        const fonts = await window.queryLocalFonts();
        this.extraFonts = Array.from(new Set(fonts.map(f => f.family))).sort((a, b) => a.localeCompare(b));
        const cur = $('#sel-font').value;
        this.buildFontSelect(); $('#sel-font').value = cur;
      } catch {}
    };
    $('#sel-font').addEventListener('mousedown', loadSystemFonts);
    $('#sel-font').addEventListener('focus', loadSystemFonts);
    $('#sel-font').onchange = (e) => { this.activeEditor()?.setFont({ family: e.target.value }); this.activeEditor()?.focus(); };
    $('#sel-weight').onchange = (e) => { this.activeEditor()?.setFont({ weight: +e.target.value }); this.activeEditor()?.focus(); };
    $('#sel-size').onchange = (e) => { this.activeEditor()?.setFont({ size: +e.target.value }); this.activeEditor()?.focus(); };
    $$('#cmdbar [data-cmd]').forEach(b => {
      b.addEventListener('mousedown', e => e.preventDefault());
      b.onclick = () => this.noteEditor()?.exec(b.dataset.cmd);
    });
    $$('#dir-seg .cmd').forEach(b => { b.addEventListener('mousedown', e => e.preventDefault()); b.onclick = () => this.activeEditor()?.setDir(b.dataset.dir); });
    const noKeep = (id, fn) => { const b = $(id); b.addEventListener('mousedown', e => e.preventDefault()); b.onclick = fn; };
    noKeep('#btn-check', () => this.noteEditor()?.toggleChecklist());
    noKeep('#btn-image', () => this.noteEditor()?.pickImages());
    noKeep('#btn-sketch', () => this.noteEditor()?.openSketch());
    noKeep('#btn-paper', () => this.noteEditor()?.pickPaper($('#btn-paper')));
    noKeep('#btn-color', (e) => this.colorPalette($('#btn-color'), TEXT_COLORS, (c) => { if (c) { this.textColor = c; $('#color-bar').style.background = c; } this.noteEditor()?.exec('foreColor', c || (document.documentElement.classList.contains('dark') ? '#ffffff' : '#1a1a1a')); }));
    noKeep('#btn-highlight', () => this.colorPalette($('#btn-highlight'), HL_COLORS, (c) => { if (c) { this.hlColor = c; $('#hl-bar').style.background = c; } this.noteEditor()?.exec('hiliteColor', c || 'transparent'); }));
    noKeep('#btn-heading', () => {
      const ed = this.noteEditor(); if (!ed) return;
      showMenu([
        { label: 'Normal', action: () => ed.formatBlock('p') },
        { label: 'Heading 1', action: () => ed.formatBlock('h1') },
        { label: 'Heading 2', action: () => ed.formatBlock('h2') },
        { label: 'Heading 3', action: () => ed.formatBlock('h3') },
        { label: 'Quote', action: () => ed.formatBlock('blockquote') }
      ], 0, 0, $('#btn-heading'));
    });
    noKeep('#btn-pin', () => { const ed = this.noteEditor(); if (ed) this.setNoteProps(ed.note.id, { pinned: !ed.note.pinned }); });
    $('#btn-find').onclick = () => this.openFind(false);
    $('#btn-settings').onclick = () => this.showSettings();
    $('#btn-support').onclick = () => this.showSupport();
    $('#support-close').onclick = () => { $('#support').hidden = true; };
    $('#support').addEventListener('mousedown', (e) => { if (e.target.id === 'support') $('#support').hidden = true; });
    $('#support-ba9chich').onclick = () => tn.openExternal(SUPPORT_URL);
    $('#support-star').onclick = () => tn.openExternal('https://github.com/' + this.info.repo);
    $('#menu-file').onclick = (e) => this.fileMenu(e.currentTarget);
    $('#menu-edit').onclick = (e) => this.editMenu(e.currentTarget);
    $('#menu-view').onclick = (e) => this.viewMenu(e.currentTarget);
    $('#btn-newtab').onclick = () => this.settings.newTabType === 'text' ? this.newTextTab() : this.newNote('');
  },
  colorPalette(anchor, colors, onPick) {
    const p = $('#palette');
    p.innerHTML = '';
    colors.forEach(c => { const s = h('span', { class: c ? '' : 'none', style: c ? `background:${c}` : '' }); s.addEventListener('mousedown', e => e.preventDefault()); s.onclick = () => { p.hidden = true; onPick(c); }; p.append(s); });
    p.hidden = false;
    const r = anchor.getBoundingClientRect();
    p.style.left = Math.min(r.left, innerWidth - p.offsetWidth - 8) + 'px'; p.style.top = (r.bottom + 4) + 'px';
    const off = (e) => { if (!p.contains(e.target)) { p.hidden = true; document.removeEventListener('mousedown', off, true); } };
    setTimeout(() => document.addEventListener('mousedown', off, true), 0);
  },
  refreshToolbarState() {
    const ed = this.activeEditor();
    if (!ed) return;
    const f = ed.font();
    if (!this.fontOptions().some(([v]) => v === f.family)) this.buildFontSelect();
    $('#sel-font').value = f.family; $('#sel-weight').value = f.weight; $('#sel-size').value = SIZES.includes(+f.size) ? f.size : '';
    const mode = ed.currentDirMode();
    $$('#dir-seg .cmd').forEach(b => b.classList.toggle('active', b.dataset.dir === mode));
    if (ed instanceof NoteEditor) {
      const inBody = document.activeElement === ed.body;
      $$('#cmdbar [data-cmd]').forEach(b => { let on = false; try { on = inBody && document.queryCommandState(b.dataset.cmd); } catch {} b.classList.toggle('active', on); });
      $('#btn-check').classList.toggle('active', inBody && ed.inChecklist());
      if (inBody && ed.inChecklist()) $('[data-cmd="insertUnorderedList"]').classList.remove('active');
      $('#btn-pin').classList.toggle('active', !!ed.note?.pinned);
      $('#btn-pin').dataset.tip = ed.note?.pinned ? 'unpin' : 'pin';
    }
  },

  // ------------------------------------------------ chrome
  bindChrome() {
    $('#tabs').addEventListener('wheel', (e) => { $('#tabs').scrollLeft += e.deltaY; });
    document.addEventListener('contextmenu', (e) => {
      const ed = e.target.closest('.editor');
      if (!ed || e.defaultPrevented) return;
      e.preventDefault();
      this.editMenu(null, e.clientX, e.clientY);
    });
    window.addEventListener('resize', () => this.hideImgBar());
  },
  bindDrop() {
    let depth = 0;
    const isFiles = (e) => e.dataTransfer && Array.from(e.dataTransfer.types).includes('Files');
    window.addEventListener('dragenter', (e) => { if (isFiles(e) && !(this.noteEditor() && this.view === 'editor')) { depth++; $('#drop-hint').hidden = false; } });
    window.addEventListener('dragleave', () => { if (--depth <= 0) { depth = 0; $('#drop-hint').hidden = true; } });
    window.addEventListener('dragover', (e) => { if (isFiles(e)) e.preventDefault(); });
    window.addEventListener('drop', async (e) => {
      depth = 0; $('#drop-hint').hidden = true;
      if (!isFiles(e)) return;
      e.preventDefault();
      for (const f of Array.from(e.dataTransfer.files)) {
        if (f.type.startsWith('image/')) continue;
        const p = await tn.pathForFile(f);
        if (p) await this.openPath(p);
      }
    });
  },

  // ------------------------------------------------ tabs
  uid() { return 't' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6); },
  activeTab() { return this.tabs.find(t => t.id === this.active) || null; },
  activeEditor() { return this.view === 'editor' ? this.activeTab()?.editor || null : null; },
  noteEditor() { const e = this.activeEditor(); return e instanceof NoteEditor ? e : null; },
  forEachEditor(fn) { this.tabs.forEach(tb => tb.editor && fn(tb.editor)); },
  forEachNoteEditor(fn) { this.tabs.forEach(tb => tb.editor instanceof NoteEditor && tb.editor.note && fn(tb.editor)); },

  tabTitle(tb) { return tb.editor ? tb.editor.displayTitle() : (tb.name || t('untitled')); },
  updateTabTitle(tb) {
    const el = $(`#tabs [data-id="${tb.id}"] .t-title`);
    if (el) el.textContent = this.tabTitle(tb);
    if (tb.id === this.active) document.title = this.tabTitle(tb) + ' - TakeNote';
  },
  renderTabs() {
    const box = $('#tabs');
    box.innerHTML = '';
    const home = h('div', { class: 'tab home' + (this.view === 'library' ? ' active' : ''), title: t('notes') }, `<svg class="t-ico"><use href="#i-notebook"/></svg><span class="t-title">${esc(t('notes'))}</span>`);
    home.onclick = () => this.showLibrary();
    box.append(home);
    this.tabs.forEach((tb, i) => {
      const el = h('div', { class: 'tab' + (tb.id === this.active && this.view === 'editor' ? ' active' : '') + (tb.dirty ? ' dirty' : ''), 'data-id': tb.id, draggable: 'true' },
        `<svg class="t-ico"><use href="#i-${tb.type === 'note' ? 'note' : 'document_text'}"/></svg><span class="t-title" dir="auto"></span><span class="t-dot"></span><button class="t-close">${icon('dismiss')}</button>`);
      el.querySelector('.t-title').textContent = this.tabTitle(tb);
      el.title = tb.filePath || this.tabTitle(tb);
      el.addEventListener('mousedown', (e) => { if (e.button === 1) { e.preventDefault(); this.closeTab(tb); } });
      el.onclick = (e) => { if (!e.target.closest('.t-close')) this.activate(tb.id); };
      el.querySelector('.t-close').onclick = (e) => { e.stopPropagation(); this.closeTab(tb); };
      el.addEventListener('contextmenu', (e) => {
        e.preventDefault();
        showMenu([
          { label: t('closeTab'), key: 'Ctrl+W', action: () => this.closeTab(tb) },
          { label: t('closeOthers'), action: async () => { for (const o of this.tabs.slice()) if (o !== tb) if (!(await this.closeTab(o))) break; } },
          '-',
          tb.type === 'note' ? { label: t('showInExplorer'), icon: 'folder_open', action: async () => tn.showItem(await tn.notes.path(tb.noteId)) } : (tb.filePath ? { label: t('showInExplorer'), icon: 'folder_open', action: () => tn.showItem(tb.filePath) } : null)
        ], e.clientX, e.clientY);
      });
      el.addEventListener('dragstart', (e) => { e.dataTransfer.setData('text/tn-tab', tb.id); el.classList.add('dragging'); });
      el.addEventListener('dragend', () => el.classList.remove('dragging'));
      el.addEventListener('dragover', (e) => { if (e.dataTransfer.types.includes('text/tn-tab')) { e.preventDefault(); el.classList.add('drop-before'); } });
      el.addEventListener('dragleave', () => el.classList.remove('drop-before'));
      el.addEventListener('drop', (e) => {
        el.classList.remove('drop-before');
        const id = e.dataTransfer.getData('text/tn-tab');
        const from = this.tabs.findIndex(x => x.id === id);
        if (from < 0 || id === tb.id) return;
        e.preventDefault();
        const [m] = this.tabs.splice(from, 1);
        this.tabs.splice(this.tabs.indexOf(tb), 0, m);
        this.renderTabs(); this.saveSessionSoon();
      });
      box.append(el);
    });
    const act = box.querySelector('.tab.active');
    if (act) act.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  },

  setMode() {
    const app = $('#app');
    app.classList.remove('mode-library', 'mode-settings', 'mode-note', 'mode-file');
    const tb = this.activeTab();
    app.classList.add(this.view === 'library' ? 'mode-library' : this.view === 'settings' ? 'mode-settings' : (tb?.type === 'note' ? 'mode-note' : 'mode-file'));
    $('#view-library').classList.toggle('show', this.view === 'library');
    $('#view-settings').classList.toggle('show', this.view === 'settings');
    $('#view-editor').classList.toggle('show', this.view === 'editor');
    $('#btn-settings').classList.toggle('active', this.view === 'settings');
  },
  async showLibrary() {
    this.closeFind(); this.hideImgBar();
    this.view = 'library'; this.setMode(); this.renderTabs();
    document.title = 'TakeNote';
    if (this.libraryDirty) { await this.flushAll(); await Library.refresh(); }
    this.updateStatus(); this.saveSessionSoon();
  },
  showSettings() {
    if (this.view === 'settings') { return this.activeTab() ? this.activate(this.active) : this.showLibrary(); }
    this.closeFind(); this.hideImgBar();
    this.view = 'settings'; this.setMode(); this.renderTabs();
    SettingsView.render(); this.updateStatus();
  },
  activate(id) {
    const tb = this.tabs.find(x => x.id === id);
    if (!tb) return this.showLibrary();
    if (this.find.open && (this.active !== id)) this.closeFind();
    this.hideImgBar();
    this.active = id; this.view = 'editor';
    $$('#view-editor .editor').forEach(e => e.classList.toggle('show', e === tb.editor.el));
    this.setMode(); this.renderTabs();
    document.title = this.tabTitle(tb) + ' - TakeNote';
    requestAnimationFrame(() => {
      if (tb.scroll != null && !tb._scrolled) { tb._scrolled = true; if (tb.editor instanceof FileEditor) tb.editor.restoreScroll(); else tb.editor.el.scrollTop = tb.scroll; }
      tb.editor.focus();
      this.refreshToolbarState(); this.updateStatus();
    });
    this.saveSessionSoon();
  },
  async addTab(tb, activate = true, index) {
    tb.id = tb.id || this.uid();
    tb.editor = tb.type === 'note' ? new NoteEditor(tb, this) : new FileEditor(tb, this);
    $('#view-editor').append(tb.editor.el);
    const ok = await tb.editor.load();
    if (!ok) { tb.editor.destroy(); return null; }
    if (index != null) this.tabs.splice(index, 0, tb); else this.tabs.push(tb);
    if (activate) this.activate(tb.id); else this.renderTabs();
    return tb;
  },
  async newNote(folder) {
    const n = await tn.notes.create(folder || '');
    this.libraryDirty = true;
    const tb = await this.addTab({ type: 'note', noteId: n.id });
    if (tb) { tb.isNew = true; tb.editor.title.focus(); }
  },
  async newTextTab() { await this.addTab({ type: 'file', name: t('untitled'), content: '' }); },
  async openNote(id) {
    const ex = this.tabs.find(x => x.type === 'note' && x.noteId === id);
    if (ex) return this.activate(ex.id);
    await this.addTab({ type: 'note', noteId: id });
  },
  async openPath(p) {
    if (/\.tnote$/i.test(p)) {
      try { const id = await tn.notes.importFile(p); await Library.refresh(); if (id) return this.openNote(id); } catch (e) { toast(t('fileChanged') + ': ' + p); return; }
    }
    const norm = (s) => (s || '').toLowerCase();
    const ex = this.tabs.find(x => x.type === 'file' && norm(x.filePath) === norm(p));
    if (ex) return this.activate(ex.id);
    // reuse an empty untitled tab like Notepad does
    const cur = this.activeTab();
    const reuse = cur && cur.type === 'file' && !cur.filePath && !cur.editor.ta.value;
    const tb = await this.addTab({ type: 'file', filePath: p, name: p.split(/[\\/]/).pop() }, true, reuse ? this.tabs.indexOf(cur) + 1 : undefined);
    if (tb && reuse) this.removeTab(cur);
  },
  async openFileDialog() { for (const p of await tn.file.openDialog()) await this.openPath(p); },

  removeTab(tb) {
    const i = this.tabs.indexOf(tb);
    if (i < 0) return;
    this.tabs.splice(i, 1);
    tb.editor.destroy();
    if (this.active === tb.id) {
      const next = this.tabs[i] || this.tabs[i - 1];
      if (next && this.view === 'editor') this.activate(next.id);
      else { this.active = next ? next.id : 'home'; this.showLibrary(); }
    } else this.renderTabs();
    this.saveSessionSoon();
  },
  async closeTab(tb) {
    if (tb.type === 'file' && tb.editor.dirty && (tb.editor.ta.value || tb.filePath)) {
      this.activate(tb.id);
      const r = await dialog({ title: 'TakeNote', text: t('unsavedText', this.tabTitle(tb)), buttons: [{ label: t('save'), value: 'save', accent: true }, { label: t('dontSave'), value: 'discard' }, { label: t('cancel'), value: null, cancel: true }] });
      if (!r) return false;
      if (r === 'save' && !(await tb.editor.save())) return false;
    }
    if (tb.type === 'note') {
      await tb.editor.flush();
      if (tb.editor.isEmpty() && !tb.editor.title.value.trim()) { await tn.notes.deleteForever(tb.noteId); }
      this.libraryDirty = true;
    }
    this.removeTab(tb);
    return true;
  },
  closeNoteTabs(ids) { for (const tb of this.tabs.slice()) if (tb.type === 'note' && ids.includes(tb.noteId)) this.removeTab(tb); },
  async reloadNoteTabs() {
    for (const tb of this.tabs.slice()) if (tb.type === 'note') { if (!(await tb.editor.load())) this.removeTab(tb); }
  },
  async flushAll() { for (const tb of this.tabs) if (tb.editor) await tb.editor.flush(); },

  // ------------------------------------------------ note operations
  async setNoteProps(id, props, noRefresh) {
    const tb = this.tabs.find(x => x.type === 'note' && x.noteId === id);
    if (tb) { Object.assign(tb.editor.note, props); await tb.editor.save(); tb.editor.renderMeta(); this.refreshToolbarState(); }
    else { const n = await tn.notes.read(id); if (!n) return; Object.assign(n, props); await tn.notes.save(n); }
    this.libraryDirty = true;
    if (this.view === 'library' && !noRefresh) Library.refresh();
  },
  async moveNote(id, folder, noRefresh) {
    const tb = this.tabs.find(x => x.type === 'note' && x.noteId === id);
    if (tb) { await tb.editor.flush(); tb.editor.note.folder = folder; await tb.editor.save(); tb.editor.renderMeta(); }
    else await tn.notes.move(id, folder);
    this.libraryDirty = true;
    if (this.view === 'library' && !noRefresh) Library.refresh();
  },
  moveNoteMenu(id, anchor, cb, x = 0, y = 0) {
    const folders = Library.data.folders;
    const go = async (f) => { await this.moveNote(id, f); cb && cb(f); };
    showMenu([
      { label: t('noFolder'), icon: 'notebook', action: () => go('') },
      ...folders.map(f => ({ label: f, icon: 'folder', action: () => go(f) })),
      '-',
      { label: t('newFolder') + '…', icon: 'folder_add', action: async () => { const n = await promptText(t('newFolder'), t('folderName'), ''); if (n) { const f = await tn.folders.create(n); await Library.refresh(); go(f); } } }
    ], x, y, anchor);
  },
  async trashNote(id) {
    const tb = this.tabs.find(x => x.type === 'note' && x.noteId === id);
    if (tb) { await tb.editor.flush(); this.removeTab(tb); }
    await tn.notes.trash(id);
    await Library.refresh();
    toast(t('movedToTrash'), t('undoAction'), async () => { await tn.notes.restore(id); Library.refresh(); });
  },

  // ------------------------------------------------ status bar
  updateStatus() {
    const L = $('#sb-left'), R = $('#sb-right');
    const ed = this.activeEditor();
    if (!ed) {
      if (this.view === 'library') L.textContent = `${Library.data.notes.length} ${t('notes')}`; else L.textContent = '';
      R.textContent = ''; return;
    }
    const st = ed.stats();
    const z = Math.round((ed.tab.zoom || 1) * 100) + '%';
    const dirName = { auto: 'Auto', rtl: 'RTL', ltr: 'LTR' }[ed.currentDirMode() || 'auto'];
    if (ed instanceof NoteEditor) {
      L.innerHTML = `<span>${st.words} ${esc(t('words'))}</span><span>${st.chars} ${esc(t('chars'))}</span>`;
      R.innerHTML = `<span>${esc(ed.status === 'saving' ? t('saving') : t('saved'))}</span><span>${dirName}</span><span>${z}</span>`;
    } else {
      L.innerHTML = `<span>${esc(t('ln'))} ${st.ln}, ${esc(t('col'))} ${st.col}</span><span>${st.chars} ${esc(t('chars'))}</span>`;
      R.innerHTML = `<span>${dirName}</span><span>${z}</span><span>${ed.tab.eol === 'LF' ? 'Unix (LF)' : 'Windows (CRLF)'}</span><span>${esc(ed.tab.encoding || 'UTF-8')}</span>`;
    }
  },
  zoom(delta) {
    const ed = this.activeEditor(); if (!ed) return;
    const z = delta === 0 ? 1 : Math.min(5, Math.max(0.5, Math.round(((ed.tab.zoom || 1) + delta) * 10) / 10));
    ed.tab.zoom = z; ed.applyFont(); this.updateStatus(); this.saveSessionSoon();
  },

  // ------------------------------------------------ image toolbar
  showImgBar(ed, img) {
    const bar = $('#imgbar');
    bar.innerHTML = '';
    const sizes = [['S', '25%'], ['M', '50%'], ['L', '75%'], ['100%', '100%']];
    sizes.forEach(([l, w]) => { const b = h('button', { class: 'cmd' }, l); b.onclick = () => { img.style.width = w; ed.touch(); this.positionImgBar(img); }; bar.append(b); });
    if (img.dataset.sketch) { const b = h('button', { class: 'cmd icon', 'data-tip': 'sketch' }, icon('inking_tool')); b.onclick = () => { this.hideImgBar(); ed.editSketch(img); }; bar.append(b); }
    const del = h('button', { class: 'cmd icon', 'data-tip': 'delete' }, icon('delete'));
    del.onclick = () => { const r = document.createRange(); r.selectNode(img); const s = getSelection(); s.removeAllRanges(); s.addRange(r); ed.body.focus(); document.execCommand('delete'); ed.touch(); this.hideImgBar(); };
    bar.append(del);
    bar.hidden = false;
    this.positionImgBar(img);
  },
  positionImgBar(img) {
    const bar = $('#imgbar'), r = img.getBoundingClientRect();
    bar.style.left = Math.max(8, Math.min(r.left + r.width / 2 - bar.offsetWidth / 2, innerWidth - bar.offsetWidth - 8)) + 'px';
    bar.style.top = Math.max(90, r.top - bar.offsetHeight - 8) + 'px';
  },
  hideImgBar() { $('#imgbar').hidden = true; },

  // ------------------------------------------------ menus
  fileMenu(anchor) {
    const ed = this.activeEditor();
    showMenu([
      { label: t('newNote'), icon: 'note_add', key: 'Ctrl+N', action: () => this.newNote(Library.filter.type === 'folder' && this.view === 'library' ? Library.filter.folder : '') },
      { label: t('newTextTab'), icon: 'document_add', key: 'Ctrl+T', action: () => this.newTextTab() },
      { label: t('openFile'), icon: 'folder_open', key: 'Ctrl+O', action: () => this.openFileDialog() },
      '-',
      ed instanceof FileEditor ? { label: t('save'), icon: 'save', key: 'Ctrl+S', action: () => ed.save() } : null,
      ed instanceof FileEditor ? { label: t('saveAs'), key: 'Ctrl+Shift+S', action: () => ed.save(true) } : null,
      ed instanceof NoteEditor ? { label: t('save'), icon: 'save', key: 'Ctrl+S', action: () => this.saveNoteNow(ed) } : null,
      ed instanceof NoteEditor ? { label: t('saveTnote'), key: 'Ctrl+Shift+S', action: () => this.exportTnote(ed) } : null,
      ed instanceof NoteEditor ? { label: t('exportTxt'), action: () => this.exportNote(ed) } : null,
      ed instanceof NoteEditor ? { label: t('showInExplorer'), icon: 'folder_open', action: async () => tn.showItem(await tn.notes.path(ed.note.id)) } : null,
      ed instanceof NoteEditor ? { label: t('delete'), icon: 'delete', danger: true, action: () => this.trashNote(ed.note.id) } : null,
      ed ? '-' : null,
      ed ? { label: t('closeTab'), key: 'Ctrl+W', action: () => this.closeTab(ed.tab) } : null,
      { label: t('settings'), icon: 'settings', action: () => this.showSettings() },
      { label: t('exit'), action: () => tn.window.close() }
    ], 0, 0, anchor);
  },
  editMenu(anchor, x = 0, y = 0) {
    const ed = this.activeEditor();
    const run = (c) => () => { ed?.focus(); document.execCommand(c); };
    showMenu([
      { label: t('undo'), icon: 'arrow_undo', key: 'Ctrl+Z', action: run('undo') },
      { label: t('redo'), icon: 'arrow_redo', key: 'Ctrl+Y', action: run('redo') },
      '-',
      { label: t('cut'), key: 'Ctrl+X', action: run('cut') },
      { label: t('copy'), icon: 'copy', key: 'Ctrl+C', action: run('copy') },
      { label: t('paste'), key: 'Ctrl+V', action: () => { if (ed) tn.paste(ed.body || ed.ta); } },
      ed instanceof NoteEditor ? { label: t('pastePlain'), key: 'Ctrl+Shift+V', action: () => { this.pastePlainNext = true; tn.paste(ed.body); } } : null,
      '-',
      { label: t('find'), icon: 'search', key: 'Ctrl+F', action: () => this.openFind(false) },
      { label: t('replace'), key: 'Ctrl+H', action: () => this.openFind(true) },
      { label: t('selectAll'), key: 'Ctrl+A', action: () => { ed?.focus(); document.execCommand('selectAll'); } },
      { label: t('timeDate'), key: 'F5', action: () => this.insertDate() },
      '-',
      { label: t('dirAuto'), check: ed?.currentDirMode() === 'auto', action: () => ed?.setDir('auto') },
      { label: t('dirRtl'), check: ed?.currentDirMode() === 'rtl', action: () => ed?.setDir('rtl') },
      { label: t('dirLtr'), check: ed?.currentDirMode() === 'ltr', action: () => ed?.setDir('ltr') },
      ...(ed instanceof NoteEditor ? ed.tableMenuItems() : [])
    ], x, y, anchor);
  },
  viewMenu(anchor) {
    showMenu([
      { label: t('zoomIn'), key: 'Ctrl+Plus', action: () => this.zoom(0.1) },
      { label: t('zoomOut'), key: 'Ctrl+Minus', action: () => this.zoom(-0.1) },
      { label: t('zoomReset'), key: 'Ctrl+0', action: () => this.zoom(0) },
      '-',
      { label: t('statusBar'), check: this.settings.showStatusBar !== false, action: () => this.setSettings({ showStatusBar: this.settings.showStatusBar === false }) },
      { label: t('wordWrap'), check: this.settings.wordWrap !== false, action: () => this.setSettings({ wordWrap: this.settings.wordWrap === false }) },
      '-',
      { label: t('gridView'), check: this.settings.libraryView !== 'list', action: async () => { await this.setSettings({ libraryView: 'grid' }); Library.render(); } },
      { label: t('listView'), check: this.settings.libraryView === 'list', action: async () => { await this.setSettings({ libraryView: 'list' }); Library.render(); } }
    ], 0, 0, anchor);
  },
  insertDate() {
    const ed = this.activeEditor(); if (!ed) return;
    ed.focus();
    const d = new Date();
    document.execCommand('insertText', false, d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) + ' ' + d.toLocaleDateString());
  },
  async saveNoteNow(ed) { ed.scheduleSave.cancel(); await ed.save(); toast(t('savedTo', ed.note.path || '')); },
  async exportTnote(ed) {
    await ed.flush();
    const p = await tn.notes.exportTnote(ed.note.id, ed.displayTitle().replace(/[\\/:*?"<>|]/g, ''));
    if (p) toast(p);
  },
  async exportNote(ed) {
    await ed.flush();
    const p = await tn.notes.exportTxt(ed.note.id, (ed.title.value ? ed.title.value + '\n\n' : '') + ed.getText(), ed.displayTitle().replace(/[\\/:*?"<>|]/g, ''));
    if (p) toast(p);
  },

  // ------------------------------------------------ keyboard
  bindKeys() {
    document.addEventListener('keydown', (e) => {
      if (!$('#dialog').hidden || !$('#sketch').hidden) return;
      const k = e.key.toLowerCase(), c = e.ctrlKey || e.metaKey;
      const ed = this.activeEditor();
      if (c && !e.shiftKey && k === 'n') { e.preventDefault(); this.newNote(this.view === 'library' && Library.filter.type === 'folder' ? Library.filter.folder : ''); }
      else if (c && e.shiftKey && k === 'n') { e.preventDefault(); this.newTextTab(); }
      else if (c && k === 't') { e.preventDefault(); this.settings.newTabType === 'text' ? this.newTextTab() : this.newNote(''); }
      else if (c && k === 'o') { e.preventDefault(); this.openFileDialog(); }
      else if (c && k === 's') { e.preventDefault(); if (ed instanceof FileEditor) ed.save(e.shiftKey); else if (ed instanceof NoteEditor) { if (e.shiftKey) this.exportTnote(ed); else this.saveNoteNow(ed); } }
      else if (c && k === 'w') { e.preventDefault(); if (ed) this.closeTab(ed.tab); }
      else if (c && k === 'f') { e.preventDefault(); if (this.view === 'library') $('#lib-search').focus(); else this.openFind(false); }
      else if (c && k === 'h') { e.preventDefault(); this.openFind(true); }
      else if (c && (k === '=' || k === '+')) { e.preventDefault(); this.zoom(0.1); }
      else if (c && k === '-') { e.preventDefault(); this.zoom(-0.1); }
      else if (c && k === '0') { e.preventDefault(); this.zoom(0); }
      else if (c && k === ',') { e.preventDefault(); this.showSettings(); }
      else if (c && e.shiftKey && k === 'v' && ed instanceof NoteEditor) { this.pastePlainNext = true; }
      else if (c && k === 'tab') {
        e.preventDefault();
        const order = ['home', ...this.tabs.map(x => x.id)];
        let i = this.view === 'editor' ? order.indexOf(this.active) : 0;
        i = (i + (e.shiftKey ? -1 : 1) + order.length) % order.length;
        order[i] === 'home' ? this.showLibrary() : this.activate(order[i]);
      }
      else if (e.key === 'F5' && ed) { e.preventDefault(); this.insertDate(); }
      else if (e.key === 'F3' && ed) { e.preventDefault(); if (!this.find.q) this.openFind(false); else this.findStep(e.shiftKey ? -1 : 1); }
      else if (e.key === 'Escape') { if (this.find.open) this.closeFind(); else if (this.view === 'settings') this.showSettings(); }
      else if (c && k === 'b' && ed instanceof NoteEditor) { e.preventDefault(); ed.exec('bold'); }
      else if (c && k === 'i' && ed instanceof NoteEditor) { e.preventDefault(); ed.exec('italic'); }
      else if (c && k === 'u' && ed instanceof NoteEditor) { e.preventDefault(); ed.exec('underline'); }
      else if (c && e.shiftKey && (k === '7' || k === '&') && ed instanceof NoteEditor) { e.preventDefault(); ed.exec('insertOrderedList'); }
      else if (c && e.shiftKey && (k === '8' || k === '*') && ed instanceof NoteEditor) { e.preventDefault(); ed.exec('insertUnorderedList'); }
      else if (c && e.shiftKey && (k === '9' || k === '(') && ed instanceof NoteEditor) { e.preventDefault(); ed.toggleChecklist(); }
    });
  },

  // ------------------------------------------------ find / replace
  bindFind() {
    // keep the find bar under the command bar, which can wrap to several rows
    const bar = $('#cmdbar');
    const place = () => document.documentElement.style.setProperty('--cmd-bottom', Math.round(bar.getBoundingClientRect().bottom) + 'px');
    if (bar && window.ResizeObserver) new ResizeObserver(place).observe(bar);
    if (bar) place();
    const inp = $('#find-input');
    inp.addEventListener('input', () => { this.find.q = inp.value; this.runFind(true); });
    inp.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') { e.preventDefault(); this.findStep(e.shiftKey ? -1 : 1); }
      if (e.key === 'Escape') { e.preventDefault(); this.closeFind(); }
    });
    $('#replace-input').addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); this.replaceOne(); } if (e.key === 'Escape') this.closeFind(); });
    $('#find-next').onclick = () => this.findStep(1);
    $('#find-prev').onclick = () => this.findStep(-1);
    $('#find-close').onclick = () => this.closeFind();
    $('#find-toggle-replace').onclick = () => { $('#replace-row').hidden = !$('#replace-row').hidden; };
    $('#replace-one').onclick = () => this.replaceOne();
    $('#replace-all').onclick = () => this.replaceAll();
  },
  openFind(replace) {
    const ed = this.activeEditor(); if (!ed) return;
    this.find.open = true;
    $('#findbar').hidden = false;
    $('#replace-row').hidden = !replace;
    const sel = getSelection().toString() || (ed instanceof FileEditor ? ed.ta.value.slice(ed.ta.selectionStart, ed.ta.selectionEnd) : '');
    if (sel && !sel.includes('\n')) $('#find-input').value = sel;
    this.find.q = $('#find-input').value;
    $('#find-input').focus(); $('#find-input').select();
    this.runFind(true);
  },
  closeFind() {
    if (!this.find.open) return;
    this.find.open = false;
    $('#findbar').hidden = true;
    this.forEachEditor(ed => ed.clearFind());
    this.activeEditor()?.focus();
  },
  runFind(resetCur) {
    const ed = this.activeEditor(); if (!ed) return;
    const f = this.find;
    f.ranges = ed.findAll(f.q);
    if (resetCur || f.cur >= f.ranges.length) f.cur = f.ranges.length ? 0 : -1;
    ed.showFind(f.ranges, f.cur);
    $('#find-count').textContent = f.q ? (f.ranges.length ? `${f.cur + 1}/${f.ranges.length}` : '0/0') : '';
  },
  findStep(d) {
    const f = this.find, ed = this.activeEditor();
    if (!ed || !f.ranges.length) return;
    f.cur = (f.cur + d + f.ranges.length) % f.ranges.length;
    ed.showFind(f.ranges, f.cur);
    $('#find-count').textContent = `${f.cur + 1}/${f.ranges.length}`;
    if (ed instanceof FileEditor) $('#find-input').focus();
  },
  replaceOne() {
    const f = this.find, ed = this.activeEditor();
    if (!ed || f.cur < 0 || !f.ranges[f.cur]) return;
    const cur = f.cur;
    ed.replaceRange(f.ranges[cur], $('#replace-input').value);
    this.runFind(false);
    if (f.ranges.length) { f.cur = Math.min(cur, f.ranges.length - 1); ed.showFind(f.ranges, f.cur); $('#find-count').textContent = `${f.cur + 1}/${f.ranges.length}`; }
    $('#replace-input').focus();
  },
  replaceAll() {
    const f = this.find, ed = this.activeEditor();
    if (!ed || !f.ranges.length) return;
    const rep = $('#replace-input').value;
    if (ed instanceof FileEditor) {
      const v = ed.ta.value; let out = '', last = 0;
      for (const [a, b] of f.ranges) { out += v.slice(last, a) + rep; last = b; }
      out += v.slice(last);
      ed.ta.focus(); ed.ta.select(); document.execCommand('insertText', false, out);
    } else {
      for (let i = f.ranges.length - 1; i >= 0; i--) ed.replaceRange(f.ranges[i], rep);
    }
    this.runFind(true);
    $('#replace-input').focus();
  },

  // ------------------------------------------------ session
  sessionData() {
    return {
      v: 1, view: this.view === 'settings' ? 'library' : this.view, active: this.active,
      libFilter: Library.filter,
      tabs: this.tabs.map(tb => {
        const base = { id: tb.id, type: tb.type, zoom: tb.zoom || 1, dir: tb.dir };
        if (tb.type === 'note') return { ...base, noteId: tb.noteId, scroll: tb.editor.el.scrollTop };
        return { ...base, filePath: tb.filePath, name: tb.name, dirty: !!tb.dirty, eol: tb.eol, encoding: tb.encoding, ...tb.editor.sessionData() };
      })
    };
  },
  saveSessionSoon: debounce(function () { App.saveSession(); }, 500),
  saveSession() { return tn.session.save(this.sessionData()); },
  async restoreSession() {
    const s = this.settings.restoreSession !== false ? await tn.session.load() : null;
    if (s && s.libFilter) Library.filter = s.libFilter;
    if (s && Array.isArray(s.tabs)) {
      for (const st of s.tabs) {
        const tb = { ...st };
        if (tb.type === 'file' && !tb.filePath && !tb.content) continue;
        await this.addTab(tb, false);
      }
    }
    Library.renderNav(); Library.render();
    if (s && s.view === 'editor' && this.tabs.some(x => x.id === s.active)) this.activate(s.active);
    else this.showLibrary();
  },
  async beforeClose() {
    try {
      await this.flushAll();
      // drop brand-new notes left completely empty
      for (const tb of this.tabs.slice()) if (tb.type === 'note' && tb.editor.isEmpty() && !tb.editor.title.value.trim()) { await tn.notes.deleteForever(tb.noteId); this.tabs.splice(this.tabs.indexOf(tb), 1); }
      if (this.active !== 'home' && !this.tabs.some(x => x.id === this.active)) this.active = this.tabs[0]?.id || 'home';
      this.saveSessionSoon.cancel();
      await this.saveSession();
    } finally { tn.readyToClose(); }
  },

  // ------------------------------------------------ updates
  async checkUpdates(manual) {
    const r = await tn.update.check();
    if (r.error) { if (manual) toast(t('updateFailed')); return; }
    if (r.available) this.offerUpdate(r);
    else if (manual) toast(t('upToDate'));
  },
  offerUpdate(info) {
    if (this._updating) return;
    toast(t('updateAvailable', info.version), t('updateNow'), () => this.runUpdate(), 30000);
  },
  async runUpdate() {
    this._updating = true;
    toast(t('downloadingUpdate', 0), null, null, 10 * 60 * 1000);
    const d = await tn.update.download();
    if (d.error) { this._updating = false; toast(t('updateError', d.error)); return; }
    toast(t('installingUpdate'), null, null, 60000);
    try { await this.flushAll(); this.saveSessionSoon.cancel(); await this.saveSession(); } catch {}
    const r = await tn.update.install();
    if (r.error) { this._updating = false; toast(t('updateError', r.error)); }
  }
};

window.addEventListener('DOMContentLoaded', () => App.init());
