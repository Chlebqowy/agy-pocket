const port = process.argv[2] || '9223';
const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = targets.find((t) => t.type === 'page');
const base = page.url.split('#')[0];
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r));
let id = 1; const pend = new Map();
ws.addEventListener('message', (e) => { const m = JSON.parse(e.data); if (m.id) { pend.get(m.id)?.(m.result); pend.delete(m.id); } });
const send = (method, params = {}) => new Promise((r) => { const i = id++; pend.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ev = async (x) => { const r = await send('Runtime.evaluate', { expression: x, awaitPromise: true, returnByValue: true }); return r?.result?.value ?? r?.exceptionDetails?.exception?.description; };
const run = (tokens, label, extraCss) => `new Promise(res=>{
  let s=document.getElementById('__perf');if(!s){s=document.createElement('style');s.id='__perf';document.head.appendChild(s)} s.textContent=${JSON.stringify(extraCss||'')};
  const toks=${JSON.stringify(tokens)}; const root=document.documentElement.style; let n=0, t0=0, last=0, max=0, worst=[];
  function f(t){ if(!t0){t0=t;last=t} const d=t-last; last=t; if(n>1) worst.push(d);
    const k=n%2; toks.forEach((tk,i)=>root.setProperty(tk, k? '#33aa77':'#aa3377'));
    if(toks.includes('canvas')){} n++; if(n<60) requestAnimationFrame(f); else { worst.sort((a,b)=>a-b); res(${JSON.stringify(label)}+' p50='+worst[worst.length>>1].toFixed(1)+' p90='+worst[Math.floor(worst.length*0.9)].toFixed(1)); } }
  requestAnimationFrame(f)})`;
await send('Page.navigate', { url: 'about:blank' }); await sleep(300);
await send('Page.navigate', { url: `${base}#state=populated&agent=claude` }); await sleep(3000);
const all = ['--agent-1','--agent-2','--agent-3','--agent-ink','--fill-1','--fill-2','--fill-3','--bg-1','--bg-2','--bg-3'];
const fast = `*,*::before,*::after{animation-play-state:paused!important;backdrop-filter:none!important;-webkit-backdrop-filter:none!important}`;
for (const [toks, label, css] of [
  [[], 'nothing        ', ''],
  [all, 'all tokens     ', ''],
  [['--bg-1','--bg-2','--bg-3'], 'bg only        ', ''],
  [['--agent-1','--agent-2','--agent-3','--agent-ink','--fill-1','--fill-2','--fill-3'], 'agent only     ', ''],
  [all, 'all, fast css  ', fast],
  [['--agent-1','--agent-2','--agent-3','--agent-ink','--fill-1','--fill-2','--fill-3'], 'agent, fast css', fast],
]) { console.log(await ev(run(toks, label, css))); await sleep(400); }
await ev(`document.getElementById('__perf').textContent='';['--agent-1'].forEach(()=>0);true`);
process.exit(0);
