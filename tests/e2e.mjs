// Drives the real TakeNote.exe through WebView2's debugging port (9333, set by policy in release.yml)
// and checks what only Windows can show.
//   node tests/e2e.mjs path\to\TakeNote.exe
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const exe = process.argv[2];
const home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), 'takenote-e2e-')));
const notes = path.join(home, 'notes');
const appdata = path.join(process.env.APPDATA, 'TakeNote');
if (fs.existsSync(appdata)) throw new Error(`${appdata} exists: this test only runs on a clean machine`);
fs.mkdirSync(path.join(notes, 'عمل'), { recursive: true });
fs.mkdirSync(path.join(notes, '.takenote', 'assets', 'old1'), { recursive: true });
fs.mkdirSync(appdata, { recursive: true });
fs.copyFileSync('renderer/icon.png', path.join(notes, '.takenote', 'assets', 'old1', 'pic1.png'));
fs.writeFileSync(path.join(notes, 'عمل', 'قديمة.tnote'), JSON.stringify({
  version: 1, id: 'old1', title: 'قديمة', html: '<p>مرحبا hello</p><p><img src="tnasset://old1/pic1.png" class="sketch" data-sketch="1"></p>',
  text: 'مرحبا hello', created: 1, updated: 2, cover: 'tnasset://old1/pic1.png#p=50,20'
}));
fs.writeFileSync(path.join(appdata, 'settings.json'), JSON.stringify({ notesDir: notes, theme: 'dark', uiLanguage: 'ar', checkUpdates: false }));
const arg = path.join(home, 'arg.txt'), dropped = path.join(home, 'dropped مسقط.txt'), second = path.join(home, 'second.txt');
fs.writeFileSync(arg, 'from the command line'); fs.writeFileSync(dropped, 'dropped file'); fs.writeFileSync(second, 'second start');

const start = (...args) => spawn(exe, args, { stdio: 'inherit' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const app = start(arg);
let exited = false; app.on('exit', () => { exited = true; });

let ws, seq = 0; const calls = new Map();
const connect = async () => {
  let seen = '';
  for (let i = 0; i < 180; i++) {
    try {
      const pages = await (await fetch('http://127.0.0.1:9333/json')).json();
      seen = JSON.stringify(pages.map((p) => [p.type, p.url]));
      const page = pages.find((p) => p.type === 'page' && p.url.includes('tauri.localhost'));
      if (page) {
        ws = new WebSocket(page.webSocketDebuggerUrl);
        ws.onmessage = (m) => { const d = JSON.parse(m.data); calls.get(d.id)?.(d); calls.delete(d.id); };
        await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
        return;
      }
    } catch (e) { seen = String(e.cause?.code || e); }
    if (exited) throw new Error('TakeNote closed at start');
    await sleep(500);
  }
  throw new Error('TakeNote did not open its page: ' + seen);
};
const send = (method, params = {}) => new Promise((ok, no) => {
  const id = ++seq; calls.set(id, (d) => (d.error ? no(new Error(d.error.message)) : ok(d.result)));
  ws.send(JSON.stringify({ id, method, params }));
});
const ev = async (code) => {
  const r = await send('Runtime.evaluate', { expression: `(async()=>{${code}})()`, awaitPromise: true, returnByValue: true, userGesture: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result.value;
};
let failed = 0;
const check = async (name, fn) => {
  try {
    const r = await Promise.race([fn(), sleep(20000).then(() => { throw new Error('timeout'); })]);
    if (r !== true) throw new Error('got ' + JSON.stringify(r));
    console.log('ok   ' + name);
  } catch (e) { failed++; console.log(`FAIL ${name}: ${e.message}`); }
};
const wait = 'const wait=async(f)=>{for(let i=0;i<60;i++){const v=await f();if(v)return true;await new Promise(r=>setTimeout(r,100));}return false;};';

await connect();
for (let i = 0; i < 100 && !(await ev(`return typeof App!=='undefined'&&!!document.querySelector('#tabs .tab')`).catch(() => false)); i++) await sleep(100);
await check('starts with the old settings and notes', () => ev(`${wait} return wait(()=>window.App?.settings.theme==='dark'&&document.documentElement.lang==='ar'&&Library.data?.notes.length===1&&Library.data.notes[0].folder==='عمل')`.replace('window.App', 'App')));
await check('opens the file from the command line', () => ev(`${wait} return wait(()=>App.activeEditor()?.ta?.value==='from the command line')`));
await check('shows pictures of old notes', () => ev(`${wait} await App.openNote('old1');return wait(()=>[...document.querySelectorAll('.n-body img')].some(i=>i.naturalWidth===512))`));
await check('keeps tnasset:// links in the file', async () => {
  await ev(`const ed=App.noteEditor();ed.focus();const p=ed.body.firstElementChild,r=document.createRange();r.selectNodeContents(p);r.collapse(false);const s=getSelection();s.removeAllRanges();s.addRange(r);document.execCommand('insertText',false,' جديد 😀');ed.touch();await ed.save();`);
  const n = JSON.parse(fs.readFileSync(path.join(notes, 'عمل', 'قديمة.tnote'), 'utf8'));
  return n.html.includes('"tnasset://old1/pic1.png"') && n.html.includes('جديد 😀') && n.cover === 'tnasset://old1/pic1.png#p=50,20';
});
await check('a sketch can be edited again', () => ev(`${wait} const ed=App.noteEditor(),img=ed.body.querySelector('img.sketch'),old=img.src;const p=ed.editSketch(img);await new Promise(r=>setTimeout(r,1200));document.querySelector('#sk-save,#sk-done,#sk-insert,#sk-ok').click();await p;return img.src!==old&&wait(()=>img.naturalWidth>0)`));
await check('pastes text and pictures from the menu', async () => {
  await send('Page.bringToFront');
  return ev(`${wait} const ed=App.noteEditor();ed.focus();
    await navigator.clipboard.write([new ClipboardItem({'text/html':new Blob(['<b>منسوخ</b>'],{type:'text/html'}),'text/plain':new Blob(['منسوخ'],{type:'text/plain'})})]);
    await tn.paste(ed.body);if(!ed.body.innerHTML.includes('منسوخ'))return 'no text';
    const n=ed.body.querySelectorAll('img').length;const b=await(await fetch('icon.png')).blob();
    await navigator.clipboard.write([new ClipboardItem({'image/png':b})]);await tn.paste(ed.body);
    return wait(()=>ed.body.querySelectorAll('img').length===n+1)`);
});
await check('a dropped text file opens with its path', async () => {
  await ev(`App.showLibrary();const f=tn.pathForFile;tn.pathForFile=async(x)=>{const p=await f(x);window.__drop=[x.name,x.type,p,typeof window.chrome?.webview?.postMessageWithAdditionalObjects];return p;}`);
  const data = { items: [], files: [dropped], dragOperationsMask: 1 };
  for (const type of ['dragEnter', 'dragOver', 'drop']) await send('Input.dispatchDragEvent', { type, x: 600, y: 400, data });
  return ev(`${wait} return (await wait(()=>App.activeEditor()?.ta?.value==='dropped file'&&App.activeTab().filePath===${JSON.stringify(dropped)}))||[window.__drop,App.activeTab()?.filePath]`);
});
await check('a second start opens its file here', async () => {
  const code = await new Promise((r) => start(second).on('exit', r));
  return code === 0 && ev(`${wait} return wait(()=>App.activeEditor()?.ta?.value==='second start')`);
});
await check('sees files added in Explorer', async () => {
  await ev('App.showLibrary();await new Promise(r=>setTimeout(r,1800))');
  fs.copyFileSync(path.join(notes, 'عمل', 'قديمة.tnote'), path.join(notes, 'copy.tnote'));
  return ev(`${wait} return wait(()=>Library.data.notes.length===2&&new Set(Library.data.notes.map(n=>n.id)).size===2)`);
});
await check('maximize and restore', () => ev(`${wait} const w=innerWidth;await tn.window.toggleMaximize();const a=await wait(()=>tn.window.isMaximized());await tn.window.toggleMaximize();return a&&wait(()=>innerWidth===w)`));
await check('lists the installed fonts', () => ev(`return (await queryLocalFonts()).some(f=>f.family==='Segoe UI')`));
await check('finds the latest release', async () => { const r = await ev('return tn.update.check()'); return (!r.error && !!r.version) || r; });
await check('moves the notes to another folder', () => ev(`const s=await tn.changeNotesDir(${JSON.stringify(path.join(home, 'moved'))},true);const l=await tn.notes.list();return s.notesDir.endsWith('moved')&&l.notes.length===2`));
if (process.env.SHOTS) {
  fs.mkdirSync(process.env.SHOTS, { recursive: true });
  const shot = async (n) => fs.writeFileSync(path.join(process.env.SHOTS, n), Buffer.from((await send('Page.captureScreenshot')).data, 'base64'));
  await ev(`await Library.refresh();App.showLibrary();await new Promise(r=>setTimeout(r,600))`); await shot('library.png');
  await ev(`await App.openNote('old1');await new Promise(r=>setTimeout(r,600))`); await shot('note.png');
}
await check('the close button saves and quits', async () => {
  await ev(`setTimeout(()=>document.querySelector('#win-close').click(),100)`);
  for (let i = 0; i < 50 && !exited; i++) await sleep(100);
  const s = JSON.parse(fs.readFileSync(path.join(appdata, 'session.json'), 'utf8'));
  return exited && s.tabs.length >= 3;
});
console.log(failed ? `${failed} failed` : 'all passed');
process.exit(failed ? 1 : 0);
