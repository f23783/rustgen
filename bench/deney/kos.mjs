// Kullanım: nice -n 5 node kos.mjs [--bayrak=<chromium bayrağı>]... [--shot=dizin] [--sure=sn] '<sayfa>?<sorgu>' ...
// Sayfalar: deney.html, taban.html (bu dizin); model-*.html, rustgen.html, three.html (bench/web, scene.js yerine scene-ucus.js verilir).
// Kendi Xvfb ekranını ve geçici profilini açar; yalnız kendi başlattığı süreçleri kapatır. GPU saatini de kaydeder.
// PKG=dizin: rustgen wasm paketinin donmuş kopyası (ağaçta başkası derleme yaparken sayı oynamasın).
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path'; import os from 'node:os'; import { spawn, execFileSync } from 'node:child_process';
const here = import.meta.dirname, web = path.join(here, '../web'), args = process.argv.slice(2), opt = k => args.filter(a => a.startsWith(`--${k}=`)).map(a => a.slice(k.length + 3));
const shot = opt('shot')[0], limit = +(opt('sure')[0] ?? 75), jobs = args.filter(a => !a.startsWith('--')), sleep = ms => new Promise(r => setTimeout(r, ms));
if (/steamapps\/common|SteamLaunch/.test(execFileSync('ps', ['-eo', 'args'], { encoding: 'utf8', maxBuffer: 1e8 }).split('\n').filter(l => !l.includes('kos.mjs')).join('\n'))) { console.error('Oyun açık, ölçüm yapılmadı.'); process.exit(3); }
const mime = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const locate = u => u === '/scene.js' ? path.join(here, 'scene-ucus.js') : u === '/scene-asil.js' ? path.join(web, 'scene.js') : u.endsWith('.glb') ? path.join(here, '../models', u)
  : u.startsWith('/pkg/') && process.env.PKG ? path.join(process.env.PKG, u.slice(5)) : fs.existsSync(path.join(here, u)) ? path.join(here, u) : path.join(web, u);
const srv = http.createServer((q, s) => { const f = locate(path.normalize(new URL(q.url, 'http://x').pathname)); fs.readFile(f, (e, b) => { s.writeHead(e ? 404 : 200, { 'content-type': mime[path.extname(f)] || 'application/octet-stream', 'cache-control': 'no-store', 'cross-origin-opener-policy': 'same-origin', 'cross-origin-embedder-policy': 'require-corp' }); s.end(b); }); }).listen(0, '127.0.0.1');
await new Promise(r => srv.once('listening', r)); const port = srv.address().port, dsp = ':' + (500 + process.pid % 400), prof = fs.mkdtempSync(path.join(os.tmpdir(), 'rustgen-deney-'));
const env = { ...process.env, DISPLAY: dsp }; delete env.WAYLAND_DISPLAY;
const x = spawn('Xvfb', [dsp, '-screen', '0', '1400x900x24'], { stdio: 'ignore' }); await sleep(700);
const c = spawn('chromium', ['--ozone-platform=x11', '--user-data-dir=' + prof, '--remote-debugging-port=0', '--no-first-run', '--enable-unsafe-webgpu', '--enable-features=Vulkan,VulkanFromANGLE,DefaultANGLEVulkan', '--use-angle=vulkan', '--ignore-gpu-blocklist', '--disable-gpu-vsync', '--disable-frame-rate-limit', '--disable-background-timer-throttling', '--window-size=1380,860', ...opt('bayrak'), 'about:blank'], { env, stdio: 'ignore', detached: true });
const smi = spawn('nvidia-smi', ['--query-gpu=clocks.gr,clocks.mem,utilization.gpu', '--format=csv,noheader,nounits', '-lms', '250'], { stdio: ['ignore', 'pipe', 'ignore'] }); let clk = []; smi.stdout.on('data', d => { for (const l of String(d).trim().split('\n')) clk.push(l.split(',').map(Number)); });
const end = code => { try { process.kill(-c.pid, 'SIGTERM'); } catch {} x.kill(); smi.kill(); setTimeout(() => { try { process.kill(-c.pid, 'SIGKILL'); } catch {} fs.rmSync(prof, { recursive: true, force: true, maxRetries: 5 }); process.exit(code); }, 1200); };
process.on('SIGINT', () => end(1)); process.on('SIGTERM', () => end(1));
const med = a => a.sort((p, q) => p - q)[a.length >> 1];
try {
  let dp; for (let i = 0; i < 60 && !dp; i++) { await sleep(200); try { dp = fs.readFileSync(path.join(prof, 'DevToolsActivePort'), 'utf8').split('\n')[0]; } catch {} }
  const tab = (await (await fetch(`http://127.0.0.1:${dp}/json`)).json()).find(t => t.type === 'page'), ws = new WebSocket(tab.webSocketDebuggerUrl); await new Promise(r => ws.onopen = r);
  let id = 0; const wait = new Map(); ws.onmessage = m => { const d = JSON.parse(m.data); if (d.method === 'Runtime.exceptionThrown') console.error(d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text); if (d.method === 'Runtime.consoleAPICalled') console.error('sayfa:', ...d.params.args.map(a => a.value)); wait.get(d.id)?.(d.result); wait.delete(d.id); };
  const cdp = (method, params = {}) => new Promise(r => { wait.set(++id, r); ws.send(JSON.stringify({ id, method, params })); }); await cdp('Runtime.enable');
  const ev = async e => (await cdp('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true }))?.result?.value;
  for (const j of jobs) {
    clk = []; await cdp('Page.navigate', { url: `http://127.0.0.1:${port}/${j}` }); let r; const t0 = Date.now(); while (Date.now() - t0 < limit * 1000 && !r) { await sleep(250); r = await ev('window.RESULT && JSON.stringify(window.RESULT)'); }
    const busy = clk.filter(l => l[2] > 20); console.log(JSON.stringify({ is: j, saat_mhz: busy.length ? [med(busy.map(l => l[0])), Math.min(...busy.map(l => l[0])), med(busy.map(l => l[1]))] : null, ...(r ? JSON.parse(r) : { error: `zaman aşımı ${limit} sn` }) }));
    if (shot) { await sleep(150); const p = await cdp('Page.captureScreenshot', { format: 'png' }); fs.mkdirSync(shot, { recursive: true }); fs.writeFileSync(path.join(shot, j.replace(/[^\w.=-]+/g, '_') + '.png'), Buffer.from(p.data, 'base64')); }
  }
  end(0);
} catch (e) { console.error(e); end(1); }
