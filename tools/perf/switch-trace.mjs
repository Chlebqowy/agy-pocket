// One agent switch, traced: where do the ms go (React, style recalc, layout, paint, raster, GPU)?
const port = process.argv[2] || '9223';
const hash = process.argv[3] || 'state=populated&agent=agy';
const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = targets.find((t) => t.type === 'page');
const base = page.url.split('#')[0];
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r));
let id = 0; const pend = new Map(); const events = []; let done;
ws.addEventListener('message', (e) => {
  const m = JSON.parse(e.data);
  if (m.id && pend.has(m.id)) { pend.get(m.id)(m.result); pend.delete(m.id); }
  if (m.method === 'Tracing.dataCollected') events.push(...m.params.value);
  if (m.method === 'Tracing.tracingComplete') done();
});
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pend.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
await send('Page.navigate', { url: 'about:blank' }); await sleep(300);
await send('Page.navigate', { url: `${base}#${hash}` }); await sleep(3000);
const count = (await send('Runtime.evaluate', { expression: 'document.querySelectorAll("*").length', returnByValue: true })).result.value;
await send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { includedCategories: ['devtools.timeline', 'disabled-by-default-devtools.timeline', 'blink', 'cc', 'gpu', 'viz'] } });
await sleep(300);
// switch via the app's own path: a click on the agent chip menu isn't open, so use the slash command handler-free route
await send('Runtime.evaluate', { expression: "window.__orbitSwitch ? window.__orbitSwitch('claude') : (document.documentElement.dataset.agent='claude', 'raw')", returnByValue: true });
await sleep(1200);
const fin = new Promise((r) => (done = r));
await send('Tracing.end'); await fin;
const names = new Map();
for (const e of events) if (e.ph === 'M' && e.name === 'thread_name') names.set(`${e.pid}:${e.tid}`, e.args.name);
const sums = {};
for (const e of events) {
  if (e.ph !== 'X' || !e.dur) continue;
  const th = names.get(`${e.pid}:${e.tid}`) || '?';
  const k = ['UpdateLayoutTree', 'Layout', 'Paint', 'PrePaint', 'Layerize', 'RasterTask', 'FunctionCall', 'Commit', 'GPUTask', 'ProxyMain::BeginMainFrame'].includes(e.name) ? `${e.name} [${th}]` : null;
  if (k) sums[k] = (sums[k] || 0) + e.dur / 1000;
}
console.log('events', events.length, [...new Set(events.filter(e=>e.ph==='X').map(e=>e.name))].slice(0,25).join(','));
const rec = events.filter((e) => e.name === 'UpdateLayoutTree' && e.args?.elementCount).map((e) => e.args.elementCount);
console.log('DOM elements:', count, '| elements restyled per UpdateLayoutTree:', rec.slice(0, 6).join(', '));
for (const [k, v] of Object.entries(sums).sort((a, b) => b[1] - a[1])) console.log(String(Math.round(v)).padStart(6), 'ms', k);
process.exit(0);
