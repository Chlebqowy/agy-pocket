// Reference screenshots of the web UI (Orbit Web) at a phone viewport, via headless Edge + CDP.
// Headless Edge on Windows enforces a ~500 px minimum window width, so a plain `--screenshot`
// at 412 px lays out too wide; this emulates the device metrics instead.
//
// usage: node tools/webshot.mjs <outDir> <name>=<hash>[@<js>] ...
//   env: WEB_URL (default http://localhost:5199/), W=412 H=915 DPR=1, WAIT=2500 (ms after load),
//        EDGE (path to msedge.exe)
// <js> runs after load (e.g. clicks: document.querySelector('.tab-settings').click()), then WAIT again.
// Example: node tools/webshot.mjs shots/web home=state=empty drawer=state=populated&open=drawer
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';
import os from 'node:os';

const [outDir, ...specs] = process.argv.slice(2);
if (!outDir || !specs.length) {
  console.error('usage: node tools/webshot.mjs <outDir> <name>=<hash>[@<js>] ...');
  process.exit(2);
}
const base = process.env.WEB_URL || 'http://localhost:5199/';
const W = +(process.env.W || 412), H = +(process.env.H || 915), DPR = +(process.env.DPR || 1);
const WAIT = +(process.env.WAIT || 2500);
const edge = process.env.EDGE || 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const port = 9300 + Math.floor(Math.random() * 500);
const prof = fs.mkdtempSync(path.join(os.tmpdir(), 'webshot-'));
fs.mkdirSync(outDir, { recursive: true });

const proc = spawn(edge, ['--headless=new', '--disable-gpu', '--hide-scrollbars', `--remote-debugging-port=${port}`, `--user-data-dir=${prof}`, 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let targets;
for (let i = 0; i < 50; i++) {
  try { targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); if (targets.some((t) => t.type === 'page')) break; } catch {}
  await sleep(200);
}
const page = targets.find((t) => t.type === 'page');
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r));
let nextId = 1;
const pending = new Map();
ws.addEventListener('message', (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.rej(new Error(JSON.stringify(m.error))) : p.res(m.result); }
});
const send = (method, params = {}) => new Promise((res, rej) => { const id = nextId++; pending.set(id, { res, rej }); ws.send(JSON.stringify({ id, method, params })); });

await send('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: DPR, mobile: true });
await send('Emulation.setTouchEmulationEnabled', { enabled: true });
for (const spec of specs) {
  const eq = spec.indexOf('=');
  const name = spec.slice(0, eq);
  let rest = spec.slice(eq + 1), js = '';
  const at = rest.indexOf('@');
  if (at >= 0) { js = rest.slice(at + 1); rest = rest.slice(0, at); }
  await send('Page.navigate', { url: 'about:blank' });
  await sleep(200);
  await send('Page.navigate', { url: `${base}#${rest}` });
  await sleep(WAIT);
  if (js) {
    const r = await send('Runtime.evaluate', { expression: js, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) console.error(name, 'js error:', r.exceptionDetails.text, r.exceptionDetails.exception?.description);
    await sleep(WAIT);
  }
  const shot = await send('Page.captureScreenshot', { format: 'png' });
  const file = path.join(outDir, `${name}.png`);
  fs.writeFileSync(file, Buffer.from(shot.data, 'base64'));
  console.log('wrote', file);
}
ws.close();
proc.kill();
