// CDP profiler for Orbit (Android WebView via adb forward, or any Chromium with --remote-debugging-port).
// usage: node cdp-prof.mjs <label> [port=9222] [pageUrlBase]
// Scenarios: idle (populated chat), stream (perf=stream), switch (6 agent switches via drawer).
// For each: rAF frame stats + trace breakdown of the renderer main thread (scripting / style+layout /
// paint / composite+raster / GPU) + for "stream" a CPU profile's top self-time functions.
import fs from 'node:fs';

const label = process.argv[2] || 'run';
const port = process.argv[3] || '9222';
const outDir = new URL('../../.perf-out/', import.meta.url);
fs.mkdirSync(outDir, { recursive: true });

const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = targets.find((t) => t.type === 'page' && /index\.html|localhost|appassets/.test(t.url)) || targets.find((t) => t.type === 'page');
const base = (process.argv[4] || page.url).split('#')[0];
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r));
let nextId = 1;
const pending = new Map();
const listeners = new Set();
ws.addEventListener('message', (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    const { res, rej } = pending.get(msg.id);
    pending.delete(msg.id);
    msg.error ? rej(new Error(JSON.stringify(msg.error))) : res(msg.result);
  } else for (const l of listeners) l(msg);
});
const send = (method, params = {}) =>
  new Promise((res, rej) => {
    const id = nextId++;
    pending.set(id, { res, rej });
    ws.send(JSON.stringify({ id, method, params }));
  });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const evalJs = async (expr) => (await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true })).result.value;

async function load(hash) {
  await send('Page.navigate', { url: 'about:blank' });
  await sleep(300);
  await send('Page.navigate', { url: `${base}#${hash}` });
  await sleep(2500);
}

const FRAME_SAMPLER = `window.__fs = {frames:0, long:0, max:0, last:performance.now(), stop:false, gaps:[]};
(function tick(t){ const f=window.__fs; if(f.stop) return; const d=t-f.last; f.last=t; f.frames++; f.gaps.push(d); if(d>34) f.long++; if(d>f.max) f.max=d; requestAnimationFrame(tick); })(performance.now()); true`;
const FRAME_READ = `(() => { const f=window.__fs; f.stop=true; const g=f.gaps.slice(1).sort((a,b)=>a-b); const p=(q)=>g[Math.floor(q*(g.length-1))]||0; return {frames:f.frames, long:f.long, maxMs:Math.round(f.max), p50:+p(0.5).toFixed(1), p95:+p(0.95).toFixed(1)}; })()`;

async function trace(fn) {
  const events = [];
  const onData = (m) => { if (m.method === 'Tracing.dataCollected') events.push(...m.params.value); };
  listeners.add(onData);
  await send('Tracing.start', {
    transferMode: 'ReportEvents',
    traceConfig: { includedCategories: ['devtools.timeline', 'disabled-by-default-devtools.timeline', 'toplevel', 'blink', 'cc', 'gpu', 'viz', 'v8.execute'] },
  });
  await fn();
  const done = new Promise((r) => listeners.add((m) => m.method === 'Tracing.tracingComplete' && r()));
  await send('Tracing.end');
  await done;
  listeners.delete(onData);
  return events;
}

const BUCKET = {
  scripting: ['FunctionCall', 'EvaluateScript', 'TimerFire', 'FireAnimationFrame', 'EventDispatch', 'v8.compile', 'MajorGC', 'MinorGC', 'V8.GC_SCAVENGER', 'RunMicrotasks', 'v8.run'],
  styleLayout: ['UpdateLayoutTree', 'Layout', 'RecalculateStyles', 'ScheduleStyleRecalculation', 'PrePaint', 'Layerize', 'UpdateLayer'],
  paint: ['Paint', 'PaintImage', 'Decode Image', 'PaintArtifactCompositor'],
  composite: ['Commit', 'CompositeLayers', 'RasterTask', 'ProxyMain::BeginMainFrame::commit', 'ImageDecodeTask', 'TileManager::AssignGpuMemoryToTiles'],
  gpu: ['GPUTask', 'SkiaOutputSurfaceImplOnGpu::SwapBuffers', 'Graphics.Pipeline', 'DisplayScheduler::DrawAndSwap', 'Display::DrawAndSwap'],
};
function summarize(events) {
  // thread names
  const tname = new Map();
  for (const e of events) if (e.ph === 'M' && e.name === 'thread_name') tname.set(`${e.pid}:${e.tid}`, e.args.name);
  const main = [...tname].find(([, n]) => n === 'CrRendererMain')?.[0];
  const out = {};
  for (const [b, names] of Object.entries(BUCKET)) out[b] = 0;
  const perThread = {};
  const byName = {};
  for (const e of events) {
    if (e.ph !== 'X' || !e.dur) continue;
    const key = `${e.pid}:${e.tid}`;
    const th = tname.get(key) || key;
    for (const [b, names] of Object.entries(BUCKET)) {
      if (names.includes(e.name)) {
        // count top-level-ish: renderer main for scripting/style/paint, any thread for raster/gpu
        if ((b === 'scripting' || b === 'styleLayout' || b === 'paint') && key !== main) continue;
        out[b] += e.dur / 1000;
        perThread[th] = (perThread[th] || 0) + e.dur / 1000;
      }
    }
    if (key === main) byName[e.name] = (byName[e.name] || 0) + e.dur / 1000;
  }
  for (const k in out) out[k] = Math.round(out[k]);
  const topMain = Object.entries(byName).sort((a, b) => b[1] - a[1]).slice(0, 12).map(([n, ms]) => `${n} ${Math.round(ms)}`);
  return { ms: out, topMain };
}

async function measure(name, action, ms) {
  let frames;
  const events = await trace(async () => {
    await evalJs(FRAME_SAMPLER);
    if (action) await action();
    await sleep(ms);
    frames = await evalJs(FRAME_READ);
  });
  const sum = summarize(events);
  fs.writeFileSync(new URL(`${label}-${name}.trace.json`, outDir), JSON.stringify(events));
  return { scenario: name, durationMs: ms, ...frames, ...sum };
}

const results = [];
await send('Page.enable');
await send('Runtime.enable');

await load('state=populated&agent=claude' + (process.env.EXTRA_HASH || ''));
results.push(await measure('idle', null, 4000));

await load('state=populated&perf=stream&agent=claude' + (process.env.EXTRA_HASH || ''));
await send('Profiler.enable');
await send('Profiler.setSamplingInterval', { interval: 200 });
await send('Profiler.start');
const s = await measure('stream', null, 5000);
const { profile } = await send('Profiler.stop');
fs.writeFileSync(new URL(`${label}-stream.cpuprofile`, outDir), JSON.stringify(profile));
// self time per function
const self = new Map();
const dt = profile.timeDeltas; const idx = new Map(profile.nodes.map((n) => [n.id, n]));
for (let i = 0; i < profile.samples.length; i++) {
  const n = idx.get(profile.samples[i]); const f = n.callFrame;
  const k = `${f.functionName || '(anon)'} ${(f.url || '').split('/').pop()}:${f.lineNumber}`;
  self.set(k, (self.get(k) || 0) + (dt[i] || 0) / 1000);
}
s.topJsSelf = [...self].filter(([k]) => !/^\((idle|program|garbage collector)\)/.test(k)).sort((a, b) => b[1] - a[1]).slice(0, 10).map(([k, v]) => `${k} ${Math.round(v)}`);
s.gcMs = Math.round(self.get('(garbage collector) :-1') || 0);
results.push(s);

await load('state=populated&agent=agy&open=drawer' + (process.env.EXTRA_HASH || ''));
results.push(
  await measure(
    'switch',
    async () => {
      const order = ['claude', 'codex', 'agy', 'claude', 'agy', 'codex'];
      for (const a of order) {
        await evalJs(`document.querySelector('.agent-pick.tile-${a}')?.click(); true`);
        await sleep(450);
      }
    },
    1200
  )
);

fs.writeFileSync(new URL(`${label}-summary.json`, outDir), JSON.stringify(results, null, 2));
console.log(JSON.stringify(results, null, 1));
ws.close();
process.exit(0);
