// TakeNote — settings page
const SUPPORT_URL = 'https://ba9chich.com/en/omarcherifx33';

const SettingsView = {
  app: null,
  init(app) { this.app = app; },
  render() {
    const s = this.app.settings;
    const box = $('#settings-inner');
    box.innerHTML = '';
    box.append(h('h1', {}, esc(t('settings'))));

    const card = (ico, title, desc, control) => {
      const c = h('div', { class: 'set-card' }, `${icon(ico)}<div class="s-text"><div class="s-title">${esc(title)}</div>${desc ? `<div class="s-desc">${esc(desc)}</div>` : ''}</div>`);
      if (control) c.append(control);
      return c;
    };
    const select = (value, options, onChange) => {
      const sel = h('select', { class: 'cmd-select' });
      options.forEach(([v, l]) => sel.append(h('option', { value: v, ...(String(v) === String(value) ? { selected: true } : {}) }, esc(l))));
      sel.onchange = () => onChange(sel.value);
      return sel;
    };
    const toggle = (value, onChange) => {
      const w = h('label', { class: 'toggle' });
      const i = h('input', { type: 'checkbox', ...(value ? { checked: true } : {}) });
      i.onchange = () => onChange(i.checked);
      w.append(i, h('span'));
      return w;
    };
    const section = (title) => box.append(h('div', { class: 'set-h' }, esc(title)));

    section(t('appearance'));
    box.append(card('color', t('theme'), t('themeDesc'), select(s.theme, [['system', t('themeSystem')], ['light', t('themeLight')], ['dark', t('themeDark')]], (v) => this.app.setSettings({ theme: v }))));
    box.append(card('text_paragraph_direction', t('language'), t('languageDesc'), select(s.uiLanguage, [['en', 'English'], ['ar', 'العربية']], (v) => { this.app.setSettings({ uiLanguage: v }); })));

    section(t('textFormatting'));
    const fontSel = select(s.fontFamily, this.app.fontOptions(), (v) => { this.app.setSettings({ fontFamily: v }); preview(); });
    box.append(card('text_font', t('defaultFont'), t('defaultFontDesc'), fontSel));
    box.append(card('text_bold', t('weight'), '', select(s.fontWeight, this.app.weightOptions(), (v) => { this.app.setSettings({ fontWeight: +v }); preview(); })));
    box.append(card('text_font_size', t('size'), '', select(s.fontSize, this.app.sizeOptions().map(x => [x, x]), (v) => { this.app.setSettings({ fontSize: +v }); preview(); })));
    const pv = h('div', { class: 'preview-text', dir: 'auto' }, esc(t('fontPreview')));
    const preview = () => { const st = this.app.settings; Object.assign(pv.style, { fontFamily: fontStack(st.fontFamily), fontWeight: st.fontWeight, fontSize: st.fontSize + 'px' }); };
    preview();
    box.append(pv);
    box.append(card('text_column_one', t('wordWrap'), t('wordWrapDesc'), toggle(s.wordWrap !== false, (v) => this.app.setSettings({ wordWrap: v }))));
    box.append(card('text_underline', t('spellcheck'), t('spellcheckDesc'), toggle(s.spellcheck !== false, (v) => this.app.setSettings({ spellcheck: v }))));

    section(t('storage'));
    const chg = h('button', { class: 'btn' }, esc(t('change')));
    chg.onclick = () => this.changeDir();
    const openBtn = h('button', { class: 'btn' }, icon('folder_open'));
    openBtn.onclick = () => tn.openPathExternal(s.notesDir);
    const ctl = h('div', { style: 'display:flex;gap:6px' }); ctl.append(openBtn, chg);
    box.append(card('folder', t('notesDir'), s.notesDir, ctl));

    section(t('behavior'));
    box.append(card('arrow_reset', t('restoreSession'), t('restoreSessionDesc'), toggle(s.restoreSession !== false, (v) => this.app.setSettings({ restoreSession: v }))));
    box.append(card('add', t('newTabType'), '', select(s.newTabType, [['note', t('newTabNote')], ['text', t('newTabText')]], (v) => this.app.setSettings({ newTabType: v }))));
    box.append(card('info', t('statusBar'), t('statusBarDesc'), toggle(s.showStatusBar !== false, (v) => this.app.setSettings({ showStatusBar: v }))));
    box.append(card('arrow_download', t('checkUpdates'), '', toggle(s.checkUpdates !== false, (v) => this.app.setSettings({ checkUpdates: v }))));

    section(t('about'));
    const about = h('div', { class: 'set-card' }, `<img class="about-logo" src="icon.png" alt=""><div class="s-text"><div class="s-title"><b>TakeNote</b> v${esc(this.app.info.version)}</div><div class="s-desc">${esc(t('aboutText'))}<br>${esc(t('madeBy'))}</div></div>`);
    const upd = h('button', { class: 'btn' }, esc(t('checkNow')));
    upd.onclick = () => this.app.checkUpdates(true);
    about.append(upd);
    box.append(about);
    const links = h('div', { class: 'set-card' });
    const gh = h('a', { class: 'link' }, `${esc(t('github'))}`); gh.onclick = () => tn.openExternal('https://github.com/' + this.app.info.repo);
    const sp = h('a', { class: 'link' }, `${esc(t('support'))} ♥`); sp.onclick = () => this.app.showSupport();
    links.innerHTML = icon('heart');
    const lt = h('div', { class: 's-text', style: 'display:flex;gap:24px' }); lt.append(gh, sp);
    links.append(lt);
    box.append(links);
  },

  async changeDir() {
    const s = this.app.settings;
    const dir = await tn.pickDir(s.notesDir);
    if (!dir || dir === s.notesDir) return;
    const r = await dialog({ title: t('moveNotesTitle'), text: t('moveNotesText'), buttons: [{ label: t('moveNotes'), value: 'move', accent: true }, { label: t('no'), value: 'keep' }, { label: t('cancel'), value: null, cancel: true }] });
    if (!r) return;
    await this.app.flushAll();
    this.app.settings = await tn.changeNotesDir(dir, r === 'move');
    // note tabs may now point to files that moved / no longer exist
    await this.app.reloadNoteTabs();
    await Library.refresh();
    this.render();
  }
};
