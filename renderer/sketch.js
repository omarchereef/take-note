// TakeNote — quick sketch pad
const Sketch = (() => {
  const COLORS = ['#1a1a1a', '#e81123', '#ff8c00', '#ffb900', '#107c10', '#0078d4', '#5c2d91', '#ffffff'];
  let canvas, ctx, stage, dpr = 1;
  let tool = 'pen', color = COLORS[0], size = 4;
  let undo = [], redo = [];
  let drawing = false, last = null, pts = [];
  let resolver = null, dirty = false;

  function init() {
    canvas = $('#sk-canvas'); stage = $('#sk-stage');
    ctx = canvas.getContext('2d', { willReadFrequently: true });
    const box = $('#sk-colors');
    COLORS.forEach(c => box.append(h('span', { style: `background:${c}`, 'data-c': c, onclick: () => setColor(c) })));
    const custom = h('input', { type: 'color', value: '#0078d4', title: 'Custom color' });
    custom.addEventListener('input', () => setColor(custom.value));
    box.append(custom);
    setColor(color);
    $$('#sk-tools .cmd').forEach(b => b.addEventListener('click', () => { tool = b.dataset.tool; $$('#sk-tools .cmd').forEach(x => x.classList.toggle('active', x === b)); }));
    $('#sk-size').addEventListener('input', (e) => { size = +e.target.value; $('#sk-size-val').textContent = size; });
    $('#sk-undo').onclick = doUndo; $('#sk-redo').onclick = doRedo;
    $('#sk-clear').onclick = () => { snapshot(); ctx.clearRect(0, 0, canvas.width, canvas.height); dirty = true; };
    $('#sk-bg').addEventListener('change', applyBg);
    $('#sk-cancel').onclick = () => close(null);
    $('#sk-insert').onclick = () => close(exportImage());
    canvas.addEventListener('pointerdown', down);
    canvas.addEventListener('pointermove', move);
    canvas.addEventListener('pointerup', up);
    canvas.addEventListener('pointercancel', up);
    canvas.addEventListener('pointerleave', up);
    window.addEventListener('resize', () => { if (!$('#sketch').hidden) resize(true); });
    document.addEventListener('keydown', (e) => {
      if ($('#sketch').hidden) return;
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(null); }
      else if (e.ctrlKey && e.key.toLowerCase() === 'z' && !e.shiftKey) { e.preventDefault(); e.stopPropagation(); doUndo(); }
      else if (e.ctrlKey && (e.key.toLowerCase() === 'y' || (e.shiftKey && e.key.toLowerCase() === 'z'))) { e.preventDefault(); e.stopPropagation(); doRedo(); }
    }, true);
  }
  function setColor(c) { color = c; $$('#sk-colors span').forEach(s => s.classList.toggle('on', s.dataset.c === c)); if (tool === 'eraser') { tool = 'pen'; $$('#sk-tools .cmd').forEach(x => x.classList.toggle('active', x.dataset.tool === 'pen')); } }
  function applyBg() { stage.className = 'sketch-stage ' + $('#sk-bg').value; }

  function resize(keep) {
    const r = stage.getBoundingClientRect();
    dpr = window.devicePixelRatio || 1;
    const w = Math.round(r.width * dpr), hh = Math.round(r.height * dpr);
    if (canvas.width === w && canvas.height === hh) return;
    let old = null;
    if (keep && canvas.width) { old = document.createElement('canvas'); old.width = canvas.width; old.height = canvas.height; old.getContext('2d').drawImage(canvas, 0, 0); }
    canvas.width = w; canvas.height = hh;
    if (old) ctx.drawImage(old, 0, 0);
  }

  function snapshot() {
    undo.push(ctx.getImageData(0, 0, canvas.width, canvas.height));
    if (undo.length > 40) undo.shift();
    redo = [];
  }
  function doUndo() { if (!undo.length) return; redo.push(ctx.getImageData(0, 0, canvas.width, canvas.height)); ctx.putImageData(undo.pop(), 0, 0); }
  function doRedo() { if (!redo.length) return; undo.push(ctx.getImageData(0, 0, canvas.width, canvas.height)); ctx.putImageData(redo.pop(), 0, 0); }

  const pos = (e) => { const r = canvas.getBoundingClientRect(); return { x: (e.clientX - r.left) * dpr, y: (e.clientY - r.top) * dpr, p: e.pressure || .5 }; };
  function style() {
    ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    if (tool === 'eraser') { ctx.globalCompositeOperation = 'destination-out'; ctx.strokeStyle = '#000'; ctx.globalAlpha = 1; }
    else if (tool === 'marker') { ctx.globalCompositeOperation = 'multiply'; ctx.strokeStyle = color; ctx.globalAlpha = .35; }
    else { ctx.globalCompositeOperation = 'source-over'; ctx.strokeStyle = color; ctx.globalAlpha = 1; }
  }
  let base = null;
  function down(e) {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    canvas.setPointerCapture(e.pointerId);
    snapshot(); drawing = true; dirty = true;
    last = pos(e); pts = [last];
    if (tool === 'marker') base = ctx.getImageData(0, 0, canvas.width, canvas.height);
    style();
    ctx.beginPath();
    const w = width(last.p);
    if (tool !== 'marker') { ctx.lineWidth = w; ctx.moveTo(last.x, last.y); ctx.lineTo(last.x + .01, last.y + .01); ctx.stroke(); }
  }
  const width = (p) => {
    const s = size * dpr * (tool === 'eraser' ? 3 : tool === 'marker' ? 4 : 1);
    return tool === 'pen' ? Math.max(1, s * (0.55 + p * 0.9)) : s;
  };
  function move(e) {
    if (!drawing) return;
    let evs = e.getCoalescedEvents ? e.getCoalescedEvents() : [];
    if (!evs.length) evs = [e];
    for (const ev of evs) {
      const p = pos(ev);
      pts.push(p);
      if (tool === 'marker') {
        // redraw the whole marker stroke over the base so it doesn't darken where it overlaps itself
        ctx.putImageData(base, 0, 0); style(); ctx.lineWidth = width(.5);
        ctx.beginPath(); ctx.moveTo(pts[0].x, pts[0].y);
        for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i].x, pts[i].y);
        ctx.stroke();
      } else {
        ctx.lineWidth = width(p.p);
        const mx = (last.x + p.x) / 2, my = (last.y + p.y) / 2;
        ctx.beginPath(); ctx.moveTo(last.mx ?? last.x, last.my ?? last.y);
        ctx.quadraticCurveTo(last.x, last.y, mx, my); ctx.stroke();
        p.mx = mx; p.my = my;
      }
      last = p;
    }
  }
  function up() { if (!drawing) return; drawing = false; base = null; ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over'; }

  function exportImage() {
    if (!dirty) return null;
    const { width: w, height: hh } = canvas;
    const data = ctx.getImageData(0, 0, w, hh).data;
    let x0 = w, y0 = hh, x1 = -1, y1 = -1;
    for (let y = 0; y < hh; y += 2) for (let x = 0; x < w; x += 2) {
      if (data[(y * w + x) * 4 + 3] > 8) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
    }
    if (x1 < 0) return null;
    const pad = Math.round(16 * dpr);
    x0 = Math.max(0, x0 - pad); y0 = Math.max(0, y0 - pad); x1 = Math.min(w, x1 + pad); y1 = Math.min(hh, y1 + pad);
    const out = document.createElement('canvas');
    out.width = x1 - x0; out.height = y1 - y0;
    const o = out.getContext('2d');
    const bg = $('#sk-bg').value;
    if (bg !== 'transparent') {
      o.fillStyle = '#fff'; o.fillRect(0, 0, out.width, out.height);
      if (bg === 'grid') {
        o.strokeStyle = '#e6e9ef'; o.lineWidth = Math.max(1, dpr);
        const step = 24 * dpr;
        for (let x = -((x0) % step); x < out.width; x += step) { o.beginPath(); o.moveTo(x + .5, 0); o.lineTo(x + .5, out.height); o.stroke(); }
        for (let y = -((y0) % step); y < out.height; y += step) { o.beginPath(); o.moveTo(0, y + .5); o.lineTo(out.width, y + .5); o.stroke(); }
      }
    }
    o.drawImage(canvas, x0, y0, out.width, out.height, 0, 0, out.width, out.height);
    return { dataUrl: out.toDataURL('image/png'), width: Math.round(out.width / dpr), bg };
  }

  function open(existingSrc) {
    return new Promise((resolve) => {
      resolver = resolve;
      undo = []; redo = []; dirty = false;
      $('#sketch').hidden = false;
      applyBg();
      canvas.width = 0;
      requestAnimationFrame(() => {
        resize(false);
        ctx.clearRect(0, 0, canvas.width, canvas.height);
        if (existingSrc) {
          const img = new Image();
          img.onload = () => {
            const s = Math.min(1, (canvas.width * .9) / (img.width * dpr), (canvas.height * .9) / (img.height * dpr));
            const w = img.width * dpr * s, hh = img.height * dpr * s;
            ctx.drawImage(img, (canvas.width - w) / 2, (canvas.height - hh) / 2, w, hh);
            dirty = true;
          };
          img.crossOrigin = 'anonymous'; // else the drawing could not be saved again
          img.src = existingSrc;
        }
      });
    });
  }
  function close(result) { $('#sketch').hidden = true; const r = resolver; resolver = null; r && r(result); }
  return { init, open };
})();
