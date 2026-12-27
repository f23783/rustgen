// Motorlar: rustgen (animasyon Rust'ta), rustgen-js (three.js sayfasının aynısı, rustgen'in JavaScript API'siyle), webgl, webgpu, [webgl|webgpu]-[nosort|nocull]-batched.
// Kullanım: node run.mjs '<engine>:<mode>:<n | @model | !api (mode: evre 0-3) | !morf (mode: evre 0-1) | !karakter-<n> ya da !yuz-<n> (mode: dynamic | static | gecis) | /js/ornek/index.html (yalnız görüntü)>[:gunes|nokta|ikisi[-tek]][:isik|arka|bulanik[-don]][:<ton>[-pozlama]]' ... [--shot=dizin] [--hizli: yalnız görüntü, süreler güvenilmez]. Tek tarayıcı, ölçümler sırayla (GPU paylaşılırsa sayı bozulur).
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path'; import os from 'node:os'; import { spawn } from 'node:child_process';
const root = import.meta.dirname, args = process.argv.slice(2), shot = args.find(a => a.startsWith('--shot='))?.slice(7), an = args.find(a => a.startsWith('--an='))?.slice(5), jobs = args.filter(a => !a.startsWith('--'));   // --an: görüntünün alındığı saniye
const mime = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const srv = http.createServer((q, s) => { const u = path.normalize(new URL(q.url, 'http://x').pathname), f = path.join(root, /\.(glb|hdr)$/.test(u) ? '../models' : u.startsWith('/js/') ? '../..' : '', u); fs.readFile(f, (e, b) => { s.writeHead(e ? 404 : 200, { 'content-type': mime[path.extname(f)] || 'application/octet-stream', 'cross-origin-opener-policy': 'same-origin', 'cross-origin-embedder-policy': 'require-corp' }); s.end(b); }); }).listen(0, '127.0.0.1');
await new Promise(r => srv.once('listening', r)); const port = srv.address().port, sleep = ms => new Promise(r => setTimeout(r, ms));
const dsp = ':' + (90 + process.pid % 400), prof = fs.mkdtempSync(path.join(os.tmpdir(), 'rustgen-'));
const env = { ...process.env, DISPLAY: dsp }; delete env.WAYLAND_DISPLAY;
const x = spawn('Xvfb', [dsp, '-screen', '0', '1400x900x24'], { stdio: 'ignore' }); await sleep(700);
const c = spawn('chromium', ['--ozone-platform=x11', '--user-data-dir=' + prof, '--remote-debugging-port=0', '--no-first-run', '--enable-unsafe-webgpu', '--enable-features=Vulkan,VulkanFromANGLE,DefaultANGLEVulkan', '--use-angle=vulkan', '--ignore-gpu-blocklist', '--disable-gpu-vsync', '--disable-frame-rate-limit', '--disable-background-timer-throttling', '--window-size=1380,860', 'about:blank'], { env, stdio: 'ignore', detached: true });
const end = code => { try { process.kill(-c.pid, 'SIGTERM'); } catch {} x.kill(); setTimeout(() => { fs.rmSync(prof, { recursive: true, force: true, maxRetries: 5 }); process.exit(code); }, 900); };
process.on('SIGINT', () => end(1)); process.on('SIGTERM', () => end(1));
try {
  let dp; for (let i = 0; i < 60 && !dp; i++) { await sleep(200); try { dp = fs.readFileSync(path.join(prof, 'DevToolsActivePort'), 'utf8').split('\n')[0]; } catch {} }
  const tab = (await (await fetch(`http://127.0.0.1:${dp}/json`)).json()).find(t => t.type === 'page'), ws = new WebSocket(tab.webSocketDebuggerUrl); await new Promise(r => ws.onopen = r);
  let id = 0; const wait = new Map(); ws.onmessage = m => { const d = JSON.parse(m.data); wait.get(d.id)?.(d.result); wait.delete(d.id); };
  const cdp = (method, params = {}) => new Promise(r => { wait.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  const ev = async e => (await cdp('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true }))?.result?.value;
  console.error('GPU:', await ev(`(async()=>{const a=await navigator.gpu?.requestAdapter();const g=document.createElement('canvas').getContext('webgl2');const x=g?.getExtension('WEBGL_debug_renderer_info');return JSON.stringify({webgpu:a?.info?.vendor+' '+a?.info?.architecture+' '+a?.info?.description,features:a?[...a.features].filter(f=>/indirect|subgroup|timestamp/.test(f)):0,webgl:g?.getParameter(x.UNMASKED_RENDERER_WEBGL)})})()`));
  for (const j of jobs) {
    const [engine, mode, n, shadow = '', ortam = '', ton = ''] = j.split(':'), model = n.startsWith('@') ? n.slice(1) : null, page = n === '!api' || n === '!morf' ? n.slice(1) + '.html' : /^!(karakter|yuz)-/.test(n) ? 'karakter.html' : n.startsWith('/') ? n.slice(1) : (model ? 'model-' : '') + (engine === 'rustgen' ? 'rustgen.html' : 'three.html');
    const etiket = Object.fromEntries(Object.entries({ shadow, ortam, ton }).filter(([, v]) => v)), hizli = args.includes('--hizli');
    const q = new URLSearchParams({ engine, mode, ...(model ? { model } : { n: n.replace(/^!\w+-/, ''), ...(n.startsWith('!yuz-') && { model: 'yuz' }) }), ...etiket, ...(hizli && { hizli }), ...(an && { an }) });
    await cdp('Page.navigate', { url: `http://127.0.0.1:${port}/${page}?${q}` });
    let r = n.startsWith('/') && (await sleep(4000), await ev('JSON.stringify({ sayfa: location.pathname, tuval: document.querySelector("canvas")?.width })')); for (let i = 0; i < 240 && !r; i++) { await sleep(250); r = await ev('window.RESULT && JSON.stringify(window.RESULT)'); }
    console.log(JSON.stringify({ ...etiket, ...(r ? JSON.parse(r) : { engine, mode, n, error: 'zaman aşımı 60 sn' }) }));
    if (shot) { const p = await cdp('Page.captureScreenshot', { format: 'png' }); fs.mkdirSync(shot, { recursive: true }); fs.writeFileSync(path.join(shot, `${engine}-${mode}-${n.replace(/[@!]|\W+/g, '')}${shadow && '-' + shadow}${ortam && '-' + ortam}${ton && '-' + ton}.png`), Buffer.from(p.data, 'base64')); }
  }
  end(0);
} catch (e) { console.error(e); end(1); }
