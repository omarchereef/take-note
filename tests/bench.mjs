// Compares two TakeNote builds on this Windows machine: start time, memory, CPU at idle and while typing.
// A file called take-note-native.exe is driven through its window instead of a debugging port.
//   node tests/bench.mjs name=path\to\TakeNote.exe name=path\to\TakeNote.exe
// Memory and CPU are summed over the app and every process below it (Electron helpers, WebView2).
// WebView2 builds need the debugging port set by policy, see .github/workflows/release.yml.
import { spawn, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const builds = process.argv.slice(2).map((a) => a.split(/=(.*)/s));
const PORT = 9333, RUNS = +(process.env.RUNS || 4);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ps = (cmd) => execFileSync('powershell', ['-NoProfile', '-Command', cmd], { encoding: 'utf8', maxBuffer: 1e8 });

// the same library for both: 200 notes in 5 folders, half of them with an icon, a third with a drawn cover
const appdata = path.join(process.env.APPDATA, 'TakeNote'), notes = path.join(process.env.TEMP, 'bench-notes');
const ICONS = ['🚀', '📚', '🎬', '🌙', '🛒', '💼', '🏔'], COVERS = ['art:design', 'art:film', 'art:food', 'art:study', 'art:work', 'gradient:2'];
const fill = () => {
fs.rmSync(notes, { recursive: true, force: true });
for (let i = 0; i < 200; i++) {
  const dir = path.join(notes, `Folder ${i % 5}`); fs.mkdirSync(dir, { recursive: true });
  const text = Array.from({ length: 30 }, (_, k) => (k % 2 ? 'A line of English text with some words' : 'سطر عربي فيه بعض الكلمات')).join('\n');
  fs.writeFileSync(path.join(dir, `Note ${i}.tnote`), JSON.stringify({ version: 1, id: 'bench' + i, title: `Note ${i}`, text, html: text.split('\n').map((l) => `<p>${l}</p>`).join(''), created: i + 1, updated: i + 1, ...(i % 2 ? { icon: ICONS[i % 7] } : {}), ...(i % 3 ? {} : { cover: COVERS[i / 3 % COVERS.length] }) }));
}
};
fs.mkdirSync(appdata, { recursive: true });

function usage(root) {
  const all = JSON.parse(ps(`$p=@{}; Get-CimInstance Win32_PerfRawData_PerfProc_Process | % { $p[[int]$_.IDProcess]=[double]$_.WorkingSetPrivate }; Get-CimInstance Win32_Process | % { [pscustomobject]@{ id=$_.ProcessId; up=$_.ParentProcessId; name=$_.Name; cpu=([double]$_.KernelModeTime+[double]$_.UserModeTime)/1e4; mem=$p[[int]$_.ProcessId] } } | ConvertTo-Json -Compress`));
  const tree = new Set([root]);
  for (let n = 0; n !== tree.size;) { n = tree.size; for (const p of all) if (tree.has(p.up)) tree.add(p.id); }
  // the spell checker of Windows works for the app in a process of its own
  const mine = all.filter((p) => (tree.has(p.id) || /^MsSpellCheckingHost/i.test(p.name)) && !/conhost/i.test(p.name));
  return { mem: mine.reduce((s, p) => s + (p.mem || 0), 0) / 1048576, cpu: mine.reduce((s, p) => s + p.cpu, 0), count: mine.length };
}

async function attach() {
  for (let i = 0; i < 1200; i++) {
    try {
      const page = (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).find((p) => p.type === 'page' && /index\.html|tauri\.localhost/.test(p.url));
      if (page) {
        const ws = new WebSocket(page.webSocketDebuggerUrl); await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
        let seq = 0; const calls = new Map();
        ws.onmessage = (m) => { const d = JSON.parse(m.data); calls.get(d.id)?.(d.result); calls.delete(d.id); };
        const send = (method, params = {}) => new Promise((r) => { calls.set(++seq, r); ws.send(JSON.stringify({ id: seq, method, params })); });
        return { send, ev: async (c) => (await send('Runtime.evaluate', { expression: `(async()=>{${c}})()`, awaitPromise: true, returnByValue: true })).result?.value, close: () => ws.close() };
      }
    } catch { /* not up yet */ }
    await sleep(25);
  }
  throw new Error('no page');
}

// The native build has no web page to talk to: a PowerShell helper finds its window and sends it clicks and letters.
function native(exe) {
  const helper = spawn('powershell', ['-NoProfile', '-Command', '-'], { stdio: ['pipe', 'pipe', 'inherit'] });
  let out = ''; const waiting = [];
  helper.stdout.on('data', (d) => { out += d; for (let i; (i = out.indexOf('\n')) >= 0; out = out.slice(i + 1)) { const l = out.slice(0, i).trim(); if (l.startsWith('=')) waiting.shift()?.(l.slice(1)); } });
  const run = (cmd) => new Promise((r) => { waiting.push(r); helper.stdin.write(cmd.replace(/\s*\n\s*/g, ' ') + '\n'); });
  return {
    ready: () => run(`Add-Type -AssemblyName System.Drawing,System.Windows.Forms; Add-Type -Namespace W -Name U -MemberDefinition '[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string t); [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);'; '=ok'`),
    start: async () => (await run(`$s=[Diagnostics.Stopwatch]::StartNew(); $a=Start-Process '${exe}' -PassThru; do { $h=[W.U]::FindWindow('TakeNoteNative','TakeNote - ready'); if ($h -eq 0) { Start-Sleep -Milliseconds 5 } } while ($h -eq 0 -and $s.ElapsedMilliseconds -lt 60000); "=$($a.Id) $($s.Elapsed.TotalMilliseconds) $h"`)).split(' ').map(Number),
    open: () => run(`$xy=[IntPtr](520*65536+340); [void][W.U]::PostMessage($h,0x201,[IntPtr]1,$xy); [void][W.U]::PostMessage($h,0x202,[IntPtr]0,$xy); '=ok'`),
    wheel: (d) => run(`[void][W.U]::PostMessage($h,0x20A,[IntPtr](${d}*65536),[IntPtr](500*65536+700)); '=ok'`),
    type: (c) => run(`[void][W.U]::PostMessage($h,0x102,[IntPtr]${c.charCodeAt(0)},[IntPtr]1); '=ok'`),
    quit: () => run(`[void][W.U]::PostMessage($h,0x10,[IntPtr]0,[IntPtr]0); '=ok'`),
    shot: (f) => run(`$b=New-Object Drawing.Bitmap 1280,800; [Drawing.Graphics]::FromImage($b).CopyFromScreen(0,0,0,0,$b.Size); $b.Save('${f}'); '=ok'`),
    close: () => helper.stdin.end(),
  };
}

const mid = (a) => { const s = [...a].sort((x, y) => x - y); return (s[Math.floor((s.length - 1) / 2)] + s[Math.ceil((s.length - 1) / 2)]) / 2; };
const results = {};
for (let run = 0; run <= RUNS; run++) for (const [name, exe] of run % 2 ? builds : [...builds].reverse()) {
  fill(); // typing changes a note: every run starts from the same files
  fs.rmSync(path.join(appdata, 'session.json'), { force: true });
  fs.writeFileSync(path.join(appdata, 'settings.json'), JSON.stringify({ notesDir: notes, theme: 'light', uiLanguage: 'en', checkUpdates: false, windowBounds: { x: 0, y: 0, width: 1280, height: 800 } }));
  const nat = /native/i.test(path.basename(exe)) && native(exe);
  let app, page; const r = {};
  if (nat) {
    await nat.ready(); const [pid, ms, h] = await nat.start(); if (!h) throw new Error('no native window');
    app = { pid }; r.start = ms;
  } else {
    const t0 = performance.now();
    app = spawn(exe, [`--remote-debugging-port=${PORT}`], { stdio: 'ignore' });
    page = await attach();
    while (!(await page.ev(`return document.querySelectorAll('.card,.fcard').length>100`))) await sleep(20);
    r.start = performance.now() - t0;
  }
  if (nat && run === 1) await nat.shot(path.resolve('native-library.png'));
  await sleep(12000);
  const a = usage(app.pid), ta = performance.now();
  await sleep(15000);
  const b = usage(app.pid), tb = performance.now();
  Object.assign(r, { memLibrary: b.mem, processes: b.count, cpuIdle: (b.cpu - a.cpu) / (tb - ta) * 100 });
  // 100 wheel steps through the library, down and back up
  const e = usage(app.pid), te = performance.now();
  for (let i = 0; i < 100; i++) { const down = i < 50; await (nat ? nat.wheel(down ? -120 : 120) : page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 700, y: 500, deltaX: 0, deltaY: down ? 100 : -100 })); await sleep(60); if (i === 49 && page) r.scrolledTo = await page.ev(`return Math.max(...[...document.querySelectorAll('#lib-list, #lib-list *')].map((e) => e.scrollTop))`); if (i === 49 && nat && run === 1) await nat.shot(path.resolve('native-scrolled.png')); }
  const f = usage(app.pid), tf = performance.now();
  Object.assign(r, { cpuScroll: (f.cpu - e.cpu) / (tf - te) * 100, memScrolled: f.mem });
  await sleep(1000);
  // 200 real key presses, 10 per second, with autosave running
  if (nat) await nat.open(); else await page.ev(`await App.openNote('bench7');App.noteEditor().body.focus()`);
  await sleep(1500);
  const c = usage(app.pid), tc = performance.now();
  for (let i = 0; i < 200; i++) { const text = i % 6 ? 'ب' : ' '; await (nat ? nat.type(text) : page.send('Input.insertText', { text })); await sleep(100); }
  const d = usage(app.pid), td = performance.now();
  Object.assign(r, { cpuTyping: (d.cpu - c.cpu) / (td - tc) * 100, memNote: d.mem });
  if (nat && run === 1) await nat.shot(path.resolve('native-note.png'));
  // what was typed must be in the file, the last letter too when the window closes right after it
  await sleep(2000);
  const file = () => { const n = nat ? 199 : 7; return JSON.parse(fs.readFileSync(path.join(notes, `Folder ${n % 5}`, `Note ${n}.tnote`), 'utf8')); };
  r.saved = /ب{5} ب{5}/.test(file().html) && /ب{5} ب{5}/.test(file().text) && file().html.endsWith('<p>سطر عربي فيه بعض الكلمات</p><p>A line of English text with some words</p>') && file().icon === (nat ? ICONS[199 % 7] : ICONS[0]);
  if (nat) { await nat.type('Z'); await nat.quit(); await sleep(1500); r.savedOnClose = file().text.includes('Z'); }
  (nat || page).close();
  ps(`Stop-Process -Id ${app.pid} -Force -ErrorAction SilentlyContinue; Start-Sleep 2; Get-Process TakeNote,take-note-native,msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep 1`);
  if (run) (results[name] ??= []).push(r); // the first run only warms the disk cache
  console.log(run ? `run ${run}` : 'warm-up', name, JSON.stringify(r, (_, v) => (typeof v === 'number' ? +v.toFixed(2) : v)));
}
console.log('\nmedian of ' + RUNS + ' runs (CPU: % of one core; memory: private working set, MB; start: ms)');
console.table(Object.fromEntries(Object.entries(results).map(([n, l]) => [n, Object.fromEntries(Object.keys(l[0]).map((k) => [k, typeof l[0][k] === 'boolean' ? l.every((r) => r[k]) : +mid(l.map((r) => r[k])).toFixed(2)]))])));
