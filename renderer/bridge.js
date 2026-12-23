// Connects the interface to the Rust core (src-tauri/src/main.rs). Everything goes through `window.tn`.
(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const call = async (cmd, args) => {
    try { return await invoke(cmd, args); }
    catch (e) { throw e instanceof Error ? e : new Error(String(e)); }
  };
  // half of an emoji at the end of a cut text is not valid text outside JavaScript
  const clean = (s) => (typeof s === 'string' && s.toWellFormed ? s.toWellFormed() : s);
  const cleanNote = (n) => ({ ...n, title: clean(n.title), html: clean(n.html), text: clean(n.text) });
  const cleanTab = (t) => ({ ...t, name: clean(t.name), content: clean(t.content) });

  // ---- where a dropped file lives on disk (WebView2 only, see platform.rs) ----
  const waiting = new Map();
  let fileId = 0;
  listen('file-path', (e) => { waiting.get(e.payload.id)?.(e.payload.path); });
  const pathForFile = (f) => {
    const web = window.chrome?.webview;
    // pictures are copied from their data
    if (!web?.postMessageWithAdditionalObjects || f.type.startsWith('image/')) return Promise.resolve('');
    return new Promise((resolve) => {
      const id = ++fileId;
      const done = (p) => { waiting.delete(id); clearTimeout(timer); resolve(p || ''); };
      const timer = setTimeout(done, 2000, '');
      waiting.set(id, done);
      web.postMessageWithAdditionalObjects({ tnFile: id }, [f]);
    });
  };

  // ---- paste from the menu: browsers ignore execCommand('paste') in web pages ----
  const paste = async (el) => {
    const dt = new DataTransfer();
    try {
      for (const item of await navigator.clipboard.read()) {
        for (const type of item.types) {
          const blob = await item.getType(type);
          if (type.startsWith('image/')) dt.items.add(new File([blob], 'image.' + type.slice(6), { type }));
          else if (type.startsWith('text/')) dt.setData(type, await blob.text());
        }
      }
    } catch {
      try { dt.setData('text/plain', await navigator.clipboard.readText()); } catch { return; }
    }
    // Office copies text together with a picture of it: keep the text
    if (dt.getData('text/plain')) for (let i = dt.items.length - 1; i >= 0; i--) if (dt.items[i].kind === 'file') dt.items.remove(i);
    el.focus();
    const ev = new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true });
    if (el.dispatchEvent(ev)) document.execCommand('insertText', false, dt.getData('text/plain'));
  };

  window.tn = {
    info: () => call('app_info'),
    readyToClose: () => call('ready_to_close'),
    openExternal: (url) => call('open_external', { url }),
    showItem: (path) => call('show_item', { path }),
    openPathExternal: (path) => call('open_folder', { path }),
    settings: { get: () => call('settings_get'), set: (patch) => call('settings_set', { patch }) },
    setOverlay: (theme) => call('set_overlay', { theme }),
    session: { load: () => call('session_load'), save: (data) => call('session_save', { data: { ...data, tabs: (data.tabs || []).map(cleanTab) } }) },
    notes: {
      list: async () => { const d = await call('notes_list'); d.folders.sort((a, b) => a.localeCompare(b)); return d; },
      read: (id) => call('notes_read', { id }),
      save: (note) => call('notes_save', { note: cleanNote(note) }),
      create: (folder) => call('notes_create', { folder }),
      move: (id, folder) => call('notes_move', { id, folder }),
      duplicate: (id) => call('notes_duplicate', { id }),
      trash: (id) => call('notes_trash', { id }),
      restore: (id) => call('notes_restore', { id }),
      deleteForever: (id) => call('notes_delete_forever', { id }),
      emptyTrash: () => call('notes_empty_trash'),
      path: (id) => call('notes_path', { id }),
      importFile: (file) => call('notes_import', { file }),
      exportTxt: (_id, text, title) => call('notes_export_txt', { text: clean(text), title: clean(title) }),
      exportTnote: (id, title) => call('notes_export_tnote', { id, title: clean(title) })
    },
    folders: {
      list: () => call('folders_list'),
      create: (name) => call('folders_create', { name }),
      rename: (name, newName) => call('folders_rename', { name, newName }),
      remove: (name) => call('folders_delete', { name }),
      setMeta: (name, meta) => call('folders_set_meta', { name, meta })
    },
    groups: { save: (groups) => call('groups_save', { groups }) },
    assets: {
      saveData: (bucket, dataUrl, ext) => call('assets_save_data', { bucket, dataUrl, ext }),
      saveFile: (bucket, file) => call('assets_save_file', { bucket, file })
    },
    pickImages: () => call('pick_images'),
    pickDir: (current) => call('pick_dir', { current }),
    changeNotesDir: (dir, moveExisting) => call('change_notes_dir', { dir, moveExisting }),
    file: {
      openDialog: () => call('file_open_dialog'),
      read: (path) => call('file_read', { path }),
      write: (path, text, eol, encoding) => call('file_write', { path, text: clean(text), eol, encoding }),
      saveDialog: (suggested) => call('file_save_dialog', { suggested: clean(suggested) })
    },
    update: { check: () => call('update_check'), download: () => call('update_download'), install: () => call('update_install') },
    window: {
      minimize: () => call('win_minimize'), toggleMaximize: () => call('win_toggle_maximize'),
      isMaximized: () => call('win_is_maximized'), close: () => call('win_close')
    },
    // links to a note's own pictures: tnasset://… (or its http form inside WebView2)
    isAssetUrl: (src) => /^(tnasset:\/\/|http:\/\/tnasset\.localhost\/)/.test(src),
    pathForFile, paste,
    on: (event, fn) => { listen(event, (e) => fn(e.payload)); }
  };

  // the font list of the toolbar and the settings
  window.queryLocalFonts = async () => (await call('list_fonts')).map((family) => ({ family }));

  window.addEventListener('DOMContentLoaded', () => {
    const max = document.getElementById('win-max');
    const sync = async () => { max.classList.toggle('on', await tn.window.isMaximized()); };
    document.getElementById('win-min').onclick = tn.window.minimize;
    max.onclick = tn.window.toggleMaximize;
    document.getElementById('win-close').onclick = tn.window.close;
    window.addEventListener('resize', sync);
    sync();
  });
  // TakeNote has its own menus; never show the browser's
  window.addEventListener('contextmenu', (e) => e.preventDefault());
})();
