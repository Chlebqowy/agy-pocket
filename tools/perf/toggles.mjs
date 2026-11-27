const port = process.argv[2] || '9222';
const hash = process.argv[3] || 'state=populated&agent=claude';
const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = targets.find((t) => t.type === 'page');
const base = page.url.split('#')[0];
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r));
let id = 1; const pend = new Map();
ws.addEventListener('message', (e) => { const m = JSON.parse(e.data); if (m.id) { pend.get(m.id)?.(m.result); pend.delete(m.id); } });
const send = (method, params = {}) => new Promise((r) => { const i = id++; pend.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ev = async (x) => (await send('Runtime.evaluate', { expression: x, awaitPromise: true, returnByValue: true }))?.result?.value;
const fps = `new Promise(res=>{let n=0,t0=performance.now(),max=0,last=t0;function f(t){n++;max=Math.max(max,t-last);last=t;if(t-t0<3000)requestAnimationFrame(f);else res({fps:+(n/((t-t0)/1000)).toFixed(1),maxMs:Math.round(max)})}requestAnimationFrame(f)})`;
const variants = {
  baseline: '',
  noShellFilter: `.app-shell{filter:none!important}`,
  noAnimations: `*,*::before,*::after{animation-play-state:paused!important}`,
  noBackdropBlur: `*,*::before,*::after{backdrop-filter:none!important;-webkit-backdrop-filter:none!important}`,
  noFilterNoAnim: `.app-shell{filter:none!important} *,*::before,*::after{animation-play-state:paused!important}`,
  all3: `.app-shell{filter:none!important} *,*::before,*::after{animation-play-state:paused!important;backdrop-filter:none!important;-webkit-backdrop-filter:none!important}`,
};
await send('Page.navigate', { url: 'about:blank' }); await sleep(300);
await send('Page.navigate', { url: `${base}#${hash}` }); await sleep(2500);
console.log('running animations:', await ev(`document.getAnimations().map(a=>(a.animationName||a.transitionProperty)+':'+(a.effect?.target?.className?.baseVal ?? a.effect?.target?.className ?? '').toString().slice(0,40)).join(' | ')`));
for (const [name, css] of Object.entries(variants)) {
  await ev(`(()=>{let s=document.getElementById('__perf');if(!s){s=document.createElement('style');s.id='__perf';document.head.appendChild(s)}s.textContent=${JSON.stringify(css)};return true})()`);
  await sleep(600);
  console.log(name.padEnd(16), JSON.stringify(await ev(fps)));
}
process.exit(0);
