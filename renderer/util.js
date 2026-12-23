// TakeNote — shared helpers
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => Array.from(r.querySelectorAll(s));
const icon = (name) => `<svg><use href="#i-${name}"/></svg>`;
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
function h(tag, attrs = {}, html) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'class') e.className = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (v !== undefined && v !== null && v !== false) e.setAttribute(k, v === true ? '' : v);
  }
  if (html != null) e.innerHTML = html;
  return e;
}
function debounce(fn, ms) {
  let tm;
  const d = (...a) => { clearTimeout(tm); tm = setTimeout(() => fn(...a), ms); };
  d.flush = (...a) => { clearTimeout(tm); return fn(...a); };
  d.cancel = () => clearTimeout(tm);
  return d;
}

// ---- Bidi: first strong character decides the direction ----
const RTL_RE = /[֐-ࣿיִ-﷿ﹰ-﻿]/;
const STRONG_RE = /[֐-ࣿיִ-﷿ﹰ-﻿A-Za-zÀ-ʯͰ-ϿЀ-ӿ԰-֏ऀ-෿฀-࿿぀-鿿가-힯]/;
function detectDir(text) {
  const m = STRONG_RE.exec(text || '');
  if (!m) return null;
  return RTL_RE.test(m[0]) ? 'rtl' : 'ltr';
}

function fmtDate(ts, withTime = true) {
  if (!ts) return '';
  const d = new Date(ts), now = new Date();
  const loc = LANG === 'ar' ? 'ar-TN' : undefined;
  const sameDay = d.toDateString() === now.toDateString();
  if (sameDay) return d.toLocaleTimeString(loc, { hour: '2-digit', minute: '2-digit' });
  const opts = { day: 'numeric', month: 'short' };
  if (d.getFullYear() !== now.getFullYear()) opts.year = 'numeric';
  return d.toLocaleDateString(loc, opts) + (withTime ? ' ' + d.toLocaleTimeString(loc, { hour: '2-digit', minute: '2-digit' }) : '');
}

// ---- Sanitizer for pasted HTML ----
const ALLOWED = new Set(['P', 'DIV', 'BR', 'B', 'STRONG', 'I', 'EM', 'U', 'S', 'STRIKE', 'DEL', 'UL', 'OL', 'LI', 'H1', 'H2', 'H3', 'H4', 'BLOCKQUOTE', 'A', 'SPAN', 'IMG', 'PRE', 'CODE', 'SUB', 'SUP', 'MARK', 'FONT', 'TABLE', 'THEAD', 'TBODY', 'TR', 'TD', 'TH', 'HR']);
const DROP = new Set(['SCRIPT', 'STYLE', 'META', 'LINK', 'TITLE', 'HEAD', 'IFRAME', 'OBJECT', 'EMBED', 'SVG', 'NOSCRIPT', 'TEMPLATE', 'BUTTON', 'INPUT', 'SELECT', 'TEXTAREA', 'FORM']);
function sanitizeHtml(html, keepNoteAssets = true) {
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, 'text/html');
  const walk = (node) => {
    for (const ch of Array.from(node.childNodes)) {
      if (ch.nodeType === 8) { ch.remove(); continue; }
      if (ch.nodeType === 3 && !ch.parentElement?.closest('pre')) {
        const v = ch.nodeValue.replace(/[\t\n\r ]+/g, ' ');
        if (v === ' ' && (!ch.previousSibling || !ch.nextSibling || /^(P|DIV|LI|UL|OL|H\d|BLOCKQUOTE|TABLE|TR|TD|TBODY|BR)$/.test((ch.previousSibling || ch.nextSibling).nodeName))) { ch.remove(); continue; }
        ch.nodeValue = v; continue;
      }
      if (ch.nodeType !== 1) continue;
      const tag = ch.tagName;
      if (DROP.has(tag)) { ch.remove(); continue; }
      walk(ch);
      if (tag === 'H4') { const n = doc.createElement('h3'); n.append(...ch.childNodes); ch.replaceWith(n); continue; }
      if (!ALLOWED.has(tag)) { ch.replaceWith(...ch.childNodes); continue; }
      const keep = {};
      if (tag === 'A' && /^https?:|^mailto:/i.test(ch.getAttribute('href') || '')) keep.href = ch.getAttribute('href');
      if (tag === 'IMG') {
        const src = ch.getAttribute('src') || '';
        if ((keepNoteAssets && tn.isAssetUrl(src)) || src.startsWith('data:image/')) keep.src = src;
        else { ch.remove(); continue; }
        if (ch.classList.contains('sketch')) keep.class = 'sketch';
        if (ch.dataset.sketch) keep['data-sketch'] = '1';
        if (ch.style.width) keep.style = `width:${ch.style.width}`;
      }
      if (tag === 'LI' && ch.dataset.checked) keep['data-checked'] = ch.dataset.checked;
      if (tag === 'UL' && ch.classList.contains('checklist')) keep.class = 'checklist';
      if (tag === 'TABLE') keep.class = 'tn-table';
      if (tag === 'BLOCKQUOTE' && ch.classList.contains('callout')) { keep.class = 'callout'; keep['data-icon'] = ch.dataset.icon || '💡'; }
      if (ch.dataset && ch.dataset.dir) keep['data-dir'] = ch.dataset.dir;
      // keep simple inline styling
      if (tag === 'SPAN' || tag === 'FONT') {
        const st = [];
        const c = ch.style.color || ch.getAttribute('color');
        const bg = ch.style.backgroundColor;
        if (c) st.push(`color:${c}`);
        if (bg && bg !== 'transparent') st.push(`background-color:${bg}`);
        if (ch.style.fontWeight && /bold|[6-9]00/.test(ch.style.fontWeight)) st.push('font-weight:700');
        if (ch.style.fontStyle === 'italic') st.push('font-style:italic');
        if (!st.length) { ch.replaceWith(...ch.childNodes); continue; }
        keep.style = st.join(';');
      }
      for (const a of Array.from(ch.attributes)) ch.removeAttribute(a.name);
      for (const [k, v] of Object.entries(keep)) ch.setAttribute(k, v);
      if (tag === 'FONT') { const n = doc.createElement('span'); n.setAttribute('style', ch.getAttribute('style') || ''); n.append(...ch.childNodes); ch.replaceWith(n); }
    }
  };
  walk(doc.body);
  return doc.body.innerHTML;
}

// ---- Dialogs ----
function dialog({ title, text, input, inputValue = '', check, buttons }) {
  return new Promise((resolve) => {
    const ov = $('#dialog');
    $('#dlg-title').textContent = title || '';
    $('#dlg-text').textContent = text || '';
    $('#dlg-text').hidden = !text;
    const inp = $('#dlg-input');
    inp.hidden = !input; inp.value = inputValue; inp.placeholder = input || '';
    $('#dlg-check-wrap').hidden = !check;
    if (check) { $('#dlg-check').checked = !!check.value; $('#dlg-check-label').textContent = check.label; }
    const acts = $('#dlg-actions');
    acts.innerHTML = '';
    const done = (v) => { ov.hidden = true; document.removeEventListener('keydown', onKey, true); resolve(v); };
    const btns = buttons || [{ label: t('ok'), value: true, accent: true }, { label: t('cancel'), value: null }];
    btns.forEach(b => acts.append(h('button', {
      class: 'btn' + (b.accent ? ' accent' : '') + (b.danger ? ' danger' : ''),
      onclick: () => done(input ? (b.value ? inp.value.trim() : null) : (check ? { value: b.value, checked: $('#dlg-check').checked } : b.value))
    }, esc(b.label))));
    const onKey = (e) => {
      if (e.key === 'Escape') { e.stopPropagation(); done(input ? null : (btns.find(b => b.cancel)?.value ?? null)); }
      if (e.key === 'Enter' && (input || document.activeElement?.tagName !== 'BUTTON')) { e.preventDefault(); e.stopPropagation(); const a = btns.find(b => b.accent) || btns[0]; done(input ? (a.value ? inp.value.trim() : null) : a.value); }
    };
    document.addEventListener('keydown', onKey, true);
    ov.hidden = false;
    setTimeout(() => { if (input) { inp.focus(); inp.select(); } else acts.querySelector('.accent')?.focus(); }, 30);
  });
}
const promptText = (title, ph, value) => dialog({ title, input: ph || ' ', inputValue: value, buttons: [{ label: t('ok'), value: true, accent: true }, { label: t('cancel'), value: false }] });
const confirmBox = (title, text, okLabel, danger) => dialog({ title, text, buttons: [{ label: okLabel || t('ok'), value: true, accent: true, danger }, { label: t('cancel'), value: false, cancel: true }] });

// ---- Context / dropdown menu ----
let menuClose = null;
function showMenu(items, x, y, anchor) {
  const m = $('#ctxmenu');
  m.innerHTML = '';
  const close = () => { m.hidden = true; document.removeEventListener('mousedown', outside, true); document.removeEventListener('keydown', key, true); window.removeEventListener('blur', close); menuClose = null; };
  const outside = (e) => { if (!m.contains(e.target)) close(); };
  const key = (e) => { if (e.key === 'Escape') { e.preventDefault(); close(); } };
  if (menuClose) menuClose();
  for (const it of items) {
    if (!it) continue;
    if (it === '-') { m.append(h('div', { class: 'msep' })); continue; }
    if (it.colors) {
      const row = h('div', { class: 'colors' });
      it.colors.forEach(c => row.append(h('span', { class: c ? '' : 'none', style: c ? `background:${c}` : '', title: c || 'none', onclick: () => { close(); it.onPick(c); } })));
      m.append(row);
      continue;
    }
    const mi = h('div', { class: 'mi' + (it.danger ? ' danger' : '') + (it.disabled ? ' disabled' : '') },
      `${it.check !== undefined ? `<span class="chk">${it.check ? '✓' : ''}</span>` : (it.icon ? icon(it.icon) : '<span class="chk"></span>')}<span>${esc(it.label)}</span>${it.key ? `<span class="k">${esc(it.key)}</span>` : ''}`);
    mi.addEventListener('click', () => { close(); it.action && it.action(); });
    m.append(mi);
  }
  m.hidden = false;
  if (anchor) { const r = anchor.getBoundingClientRect(); x = document.documentElement.dir === 'rtl' ? r.right - m.offsetWidth : r.left; y = r.bottom + 4; }
  const w = m.offsetWidth, hh = m.offsetHeight;
  m.style.left = Math.max(4, Math.min(x, innerWidth - w - 4)) + 'px';
  m.style.top = Math.max(4, Math.min(y, innerHeight - hh - 4)) + 'px';
  setTimeout(() => { document.addEventListener('mousedown', outside, true); document.addEventListener('keydown', key, true); window.addEventListener('blur', close); }, 0);
  menuClose = close;
}

// ---- Toast ----
let toastTm;
function toast(text, actionLabel, action, ms = 4000) {
  const el = $('#toast');
  el.innerHTML = `<span>${esc(text)}</span>`;
  if (actionLabel) el.append(h('button', { class: 'btn small', onclick: () => { el.hidden = true; action(); } }, esc(actionLabel)));
  el.hidden = false;
  clearTimeout(toastTm);
  toastTm = setTimeout(() => { el.hidden = true; }, ms);
}

// ---- Tooltips ----
(function tooltips() {
  let tm, cur;
  document.addEventListener('mouseover', (e) => {
    const el = e.target.closest('[data-tip]');
    if (el === cur) return;
    cur = el; clearTimeout(tm); $('#tooltip').hidden = true;
    if (!el) return;
    tm = setTimeout(() => {
      const tip = $('#tooltip');
      tip.textContent = t(el.dataset.tip);
      tip.hidden = false;
      const r = el.getBoundingClientRect();
      tip.style.left = Math.max(4, Math.min(r.left + r.width / 2 - tip.offsetWidth / 2, innerWidth - tip.offsetWidth - 4)) + 'px';
      tip.style.top = (r.bottom + 6) + 'px';
    }, 550);
  });
  document.addEventListener('mousedown', () => { clearTimeout(tm); $('#tooltip').hidden = true; });
})();

// ---- Icons (emoji) & covers ----
const EMOJIS = ('📝 📒 📓 📔 📕 📗 📘 📙 📚 📖 🗒️ 🗂️ 📁 📂 📌 📍 📎 🖇️ ✏️ 🖊️ 🖌️ 🎨 🖼️ 🎬 🎥 🎞️ 📷 🎵 🎧 🎤 🎮 🕹️ 💡 🔥 ⭐ ✨ ⚡ 💎 🚀 🎯 🏆 🎁 🎉 ❤️ 💜 💙 💚 💛 🧡 🤍 ✅ ☑️ ❗ ❓ ⚠️ 🔒 🔑 🧠 💼 💰 💳 🧾 📈 📊 🗓️ ⏰ ⌛ 🏠 🏢 🕌 ✈️ 🚗 🌍 🌙 ☀️ 🌱 🌸 🍕 ☕ 🍰 🛒 🎓 🏋️ ⚽ 🐈 🐶 👤 👥 💬 📞 ✉️ 💻 📱 ⚙️ 🔧 🧪 🧩 🇹🇳').split(' ');
// Soft "bloom" backgrounds in the Windows 11 / TakeNote palette (index = saved value, keep the order).
const COVERS = [
  'radial-gradient(70% 120% at 85% 10%, #3E5199 0%, transparent 60%), radial-gradient(60% 110% at 8% 100%, rgba(255,111,97,.45) 0%, transparent 60%), #1E2A44',
  'radial-gradient(60% 120% at 18% 20%, #FFD0C4 0%, transparent 62%), radial-gradient(55% 110% at 85% 85%, #FFC2D4 0%, transparent 60%), #FFEDE7',
  'radial-gradient(60% 120% at 15% 15%, #C9DFFF 0%, transparent 62%), radial-gradient(55% 110% at 88% 90%, #D5CCFF 0%, transparent 60%), #EAF2FF',
  'radial-gradient(60% 120% at 12% 85%, #B4EAD8 0%, transparent 62%), radial-gradient(55% 110% at 85% 15%, #C8E9FF 0%, transparent 60%), #E5F7F0',
  'radial-gradient(60% 120% at 20% 20%, #DCD2FF 0%, transparent 62%), radial-gradient(55% 110% at 85% 85%, #FFD6EA 0%, transparent 60%), #F1ECFF',
  'radial-gradient(60% 120% at 15% 80%, #FFE19A 0%, transparent 62%), radial-gradient(55% 110% at 85% 20%, #FFC9B6 0%, transparent 60%), #FFF4DA',
  'radial-gradient(70% 120% at 80% 15%, #1F6FA8 0%, transparent 60%), radial-gradient(60% 110% at 10% 95%, rgba(47,191,155,.45) 0%, transparent 60%), #0F2E4A',
  'radial-gradient(70% 130% at 25% 0%, #3B7BF6 0%, transparent 60%), radial-gradient(60% 120% at 90% 100%, #8B7CF6 0%, transparent 62%), #0E2350',
  'radial-gradient(60% 120% at 15% 20%, #E6EBF2 0%, transparent 62%), radial-gradient(55% 110% at 85% 85%, #F5EBDF 0%, transparent 60%), #F3F4F6',
  'radial-gradient(70% 120% at 85% 10%, #434A5C 0%, transparent 60%), radial-gradient(60% 110% at 10% 100%, rgba(139,124,246,.35) 0%, transparent 60%), #262A33'
];
// Illustrated covers: renderer/covers/<name>.svg (drawing) + <name>-bg.svg (tile). Made by build/gen-covers.py.
const ART_COVERS = {
  work: '#E8EEFB', content: '#FFE7EC', games: '#E7E4FF', todo: '#DDF5EC', ideas: '#FFF3D1', study: '#E3EEFF', music: '#EFE9FF', film: '#E9ECF5',
  design: '#FFE9E3', code: '#E2E8F4', travel: '#A9CCFF', calm: '#CFE7FF', night: '#1E2A44', food: '#FFEBD6', finance: '#E4F4E8'
};
// A picture cover may carry a saved position: "<url>#p=<x>,<y>" (percent, like background-position).
function coverParts(cover) {
  const m = /^(.*)#p=(-?[\d.]+),(-?[\d.]+)$/.exec(cover || '');
  return m ? { base: m[1], x: +m[2], y: +m[3] } : { base: cover || '', x: 50, y: 50 };
}
function coverWithPos(base, x, y) {
  base = coverParts(base).base;
  x = Math.round(Math.max(0, Math.min(100, x))); y = Math.round(Math.max(0, Math.min(100, y)));
  return x === 50 && y === 50 ? base : `${base}#p=${x},${y}`;
}
const isPictureCover = (c) => !!c && !/^(gradient|art):/.test(c);
function coverCss(cover) {
  if (!cover) return '';
  const m = /^gradient:(\d+)$/.exec(cover);
  if (m) return COVERS[+m[1]] || COVERS[0];
  const a = /^art:([a-z]+)$/.exec(cover);
  if (a) { const n = ART_COVERS[a[1]] ? a[1] : 'work'; return `url("covers/${n}.svg") center / auto 88% no-repeat, url("covers/${n}-bg.svg") center / auto 100% repeat, ${ART_COVERS[n]}`; }
  const { base, x, y } = coverParts(cover);
  return `url("${base}") ${x}% ${y}% / cover no-repeat`;
}
function showFloat(panel, anchor, x, y) {
  panel.hidden = false;
  if (anchor) { const r = anchor.getBoundingClientRect(); x = r.left; y = r.bottom + 6; }
  panel.style.left = Math.max(8, Math.min(x, innerWidth - panel.offsetWidth - 8)) + 'px';
  panel.style.top = Math.max(8, Math.min(y, innerHeight - panel.offsetHeight - 8)) + 'px';
  const off = (e) => { if (!panel.contains(e.target)) close(); };
  const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); } };
  const close = () => { panel.hidden = true; document.removeEventListener('mousedown', off, true); document.removeEventListener('keydown', key, true); };
  setTimeout(() => { document.addEventListener('mousedown', off, true); document.addEventListener('keydown', key, true); }, 0);
  return close;
}
function showEmojiPicker(anchor, onPick, x = 0, y = 0) {
  const p = $('#emoji-panel');
  p.classList.remove('cover-panel');
  p.innerHTML = '';
  const grid = h('div', { class: 'emoji-grid' });
  let close;
  EMOJIS.forEach(em => { const b = h('button', { class: 'emoji' }, em); b.addEventListener('mousedown', e => e.preventDefault()); b.onclick = () => { close(); onPick(em); }; grid.append(b); });
  const rm = h('button', { class: 'btn small' }, esc(t('removeIcon')));
  rm.onclick = () => { close(); onPick(''); };
  p.append(grid, rm);
  close = showFloat(p, anchor, x, y);
}
function showCoverPicker(anchor, onPick) {
  const p = $('#emoji-panel');
  p.innerHTML = '';
  p.classList.add('cover-panel');
  let close;
  const pick = (v) => { close(); onPick(v); };
  const up = h('button', { class: 'btn small' }, `${icon('image')}${esc(t('uploadImage'))}`);
  up.onclick = () => pick('upload');
  const art = h('div', { class: 'cover-grid art' });
  Object.keys(ART_COVERS).forEach(n => { const b = h('button', { class: 'cover-sw', style: `background:${coverCss('art:' + n)}`, title: t('art_' + n) }); b.onclick = () => pick('art:' + n); art.append(b); });
  const grid = h('div', { class: 'cover-grid' });
  COVERS.forEach((c, i) => { const b = h('button', { class: 'cover-sw', style: `background:${c}` }); b.onclick = () => pick('gradient:' + i); grid.append(b); });
  const rm = h('button', { class: 'btn small' }, esc(t('removeCover')));
  rm.onclick = () => pick('');
  const foot = h('div', { class: 'fp-row' }); foot.append(up, rm);
  p.append(h('div', { class: 'fp-title' }, esc(t('illustrations'))), art, h('div', { class: 'fp-title' }, esc(t('colors'))), grid, foot);
  close = showFloat(p, anchor);
}

// ---- Paper colors ----
const PAPERS = ['', '#ffffff', '#fdf6e3', '#fff4c2', '#e7f5ff', '#e6fcf5', '#fff0f6', '#f1f3f5', '#2b2b2b', '#1e2a44', '#14213d', '#0b0b0b'];
function hexToRgb(hx) { const m = /^#?([0-9a-f]{6})$/i.exec(hx || ''); if (!m) return null; const n = parseInt(m[1], 16); return [n >> 16 & 255, n >> 8 & 255, n & 255]; }
function paperIsDark(hx) {
  const c = hexToRgb(hx); if (!c) return false;
  const [r, g, b] = c.map(v => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.35;
}
// ---- Paper patterns (drawn in a neutral grey ink so they work on light and dark paper) ----
const PATTERNS = ['', 'lines', 'grid', 'dots', 'graph', 'waves', 'stars', 'hearts', 'leaves', 'doodles', 'confetti', 'diagonal'];
const svgUri = (w, hh, body) => `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns='http://www.w3.org/2000/svg' width='${w}' height='${hh}' viewBox='0 0 ${w} ${hh}'>${body}</svg>`)}")`;
function patternStyle(name) {
  const ink = 'rgba(128,128,128,.22)', soft = 'rgba(128,128,128,.12)', st = `fill='none' stroke='${ink}' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'`;
  switch (name) {
    case 'lines': return { image: `linear-gradient(to bottom, transparent calc(100% - 1px), ${ink} calc(100% - 1px))`, size: '100% 32px' };
    case 'grid': return { image: `linear-gradient(${soft} 1px, transparent 1px), linear-gradient(90deg, ${soft} 1px, transparent 1px)`, size: '24px 24px' };
    case 'dots': return { image: `radial-gradient(circle, ${ink} 1.3px, transparent 1.8px)`, size: '22px 22px' };
    case 'graph': return { image: `linear-gradient(${ink} 1px, transparent 1px), linear-gradient(90deg, ${ink} 1px, transparent 1px), linear-gradient(${soft} 1px, transparent 1px), linear-gradient(90deg, ${soft} 1px, transparent 1px)`, size: '60px 60px, 60px 60px, 12px 12px, 12px 12px' };
    case 'diagonal': return { image: `repeating-linear-gradient(45deg, ${soft} 0 1px, transparent 1px 14px)`, size: 'auto' };
    case 'waves': return { image: svgUri(64, 32, `<path d='M0 16q8-8 16 0t16 0 16 0 16 0' ${st}/>`), size: '64px 32px' };
    case 'stars': return { image: svgUri(90, 90, `<path d='M22 14l2.2 5 5.3.5-4 3.6 1.2 5.2-4.7-2.8-4.7 2.8 1.2-5.2-4-3.6 5.3-.5z' ${st}/><circle cx='66' cy='30' r='1.8' fill='${ink}'/><path d='M60 62v10M55 67h10' ${st}/><circle cx='22' cy='70' r='1.4' fill='${ink}'/>`), size: '90px 90px' };
    case 'hearts': return { image: svgUri(80, 80, `<path d='M20 28c-6-4-9-7-9-11a4.5 4.5 0 0 1 9-1 4.5 4.5 0 0 1 9 1c0 4-3 7-9 11z' ${st}/><path d='M60 66c-4-3-6-5-6-8a3 3 0 0 1 6-.7 3 3 0 0 1 6 .7c0 3-2 5-6 8z' ${st}/><circle cx='62' cy='20' r='1.6' fill='${ink}'/>`), size: '80px 80px' };
    case 'leaves': return { image: svgUri(96, 96, `<path d='M20 40c0-14 10-22 24-22 0 14-10 22-24 22zM20 40l14-12' ${st}/><path d='M70 82c-10 0-16-7-16-17 10 0 16 7 16 17zM70 82l-9-10' ${st}/>`), size: '96px 96px' };
    case 'doodles': return { image: svgUri(120, 120, `<circle cx='22' cy='24' r='7' ${st}/><path d='M70 18l8 14H62z' ${st}/><path d='M100 60l10 10M110 60l-10 10' ${st}/><rect x='18' y='78' width='14' height='14' rx='3' ${st}/><path d='M54 94q6-8 12 0t12 0' ${st}/><path d='M60 54v8M56 58h8' ${st}/>`), size: '120px 120px' };
    case 'confetti': return { image: svgUri(110, 110, `<rect x='16' y='18' width='10' height='4' rx='2' fill='rgba(255,111,97,.35)' transform='rotate(30 21 20)'/><circle cx='70' cy='24' r='3' fill='rgba(59,123,246,.32)'/><rect x='88' y='70' width='10' height='4' rx='2' fill='rgba(47,191,155,.38)' transform='rotate(-40 93 72)'/><circle cx='34' cy='76' r='3' fill='rgba(255,201,77,.5)'/><rect x='56' y='92' width='9' height='4' rx='2' fill='rgba(139,124,246,.38)' transform='rotate(70 60 94)'/><circle cx='100' cy='30' r='2' fill='rgba(255,111,97,.35)'/>`), size: '110px 110px' };
    default: return null;
  }
}
function applyPattern(el, name, local) {
  const p = patternStyle(name);
  el.classList.toggle('patterned', !!p);
  el.style.backgroundImage = p ? p.image : '';
  el.style.backgroundSize = p ? p.size : '';
  el.style.backgroundAttachment = p && local ? 'local' : '';
}
function showPaperPicker(anchor, current, onPick) {
  // current: { paper, pattern }. The panel stays open so colour and pattern can be combined.
  const p = $('#emoji-panel');
  p.classList.remove('cover-panel');
  const st = { paper: current.paper || '', pattern: current.pattern || '' };
  let close;
  const render = () => {
    p.innerHTML = '';
    const grid = h('div', { class: 'paper-grid' });
    PAPERS.forEach(c => {
      const b = h('button', { class: 'paper-sw' + (c === st.paper ? ' on' : '') + (c ? '' : ' auto'), style: c ? `background:${c}` : '', title: c || t('paperDefault') }, c ? '' : 'A');
      b.addEventListener('mousedown', e => e.preventDefault());
      b.onclick = () => { st.paper = c; onPick({ paper: c }); render(); };
      grid.append(b);
    });
    const custom = h('input', { type: 'color', value: /^#[0-9a-f]{6}$/i.test(st.paper) ? st.paper : '#ffffff' });
    custom.addEventListener('change', () => { st.paper = custom.value; onPick({ paper: custom.value }); render(); });
    const row = h('label', { class: 'paper-custom' }, `<span>${esc(t('customColor'))}</span>`);
    row.append(custom);
    const pats = h('div', { class: 'pattern-grid' });
    PATTERNS.forEach(n => {
      const b = h('button', { class: 'pattern-sw' + (n === st.pattern ? ' on' : ''), title: t('pat_' + (n || 'none')) });
      if (st.paper) { b.style.backgroundColor = st.paper; b.classList.add(paperIsDark(st.paper) ? 'paper-dark' : 'paper-light'); }
      if (n) applyPattern(b, n); else b.innerHTML = icon('dismiss');
      b.addEventListener('mousedown', e => e.preventDefault());
      b.onclick = () => { st.pattern = n; onPick({ pattern: n }); render(); };
      pats.append(b);
    });
    p.append(h('div', { class: 'fp-title' }, esc(t('paperColor'))), grid, row, h('div', { class: 'fp-title' }, esc(t('paperPattern'))), pats);
  };
  render();
  close = showFloat(p, anchor);
}
