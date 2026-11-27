// Drives a bridge (port argv[2]) wired to the fake claude: one turn in `auto`, one in `manual`.
import fs from 'node:fs';
const port = process.argv[2] || '8790';
const log = process.argv[3];
const ws = new WebSocket(`ws://127.0.0.1:${port}/ws`);
await new Promise((r, j) => { ws.addEventListener('open', r); ws.addEventListener('error', j); });
const events = [];
const waiters = new Map();
let n = 0;
ws.addEventListener('message', (e) => {
  const m = JSON.parse(e.data);
  events.push(m);
  if (m.reqId && waiters.has(m.reqId)) { waiters.get(m.reqId)(m); waiters.delete(m.reqId); }
  if (m.type === 'acp:permission_request') onPerm?.(m.permission);
});
let onPerm = null;
const send = (type, p = {}) => new Promise((res) => { const reqId = `t${n++}`; waiters.set(reqId, res); ws.send(JSON.stringify({ reqId, type, ...p })); });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const check = (name, ok, extra = '') => console.log(`${ok ? 'PASS' : 'FAIL'} ${name} ${extra}`);

// --- auto
const s1 = (await send('session:new', { backend: 'claude', mode: 'auto', cwd: process.cwd() })).session;
const r1 = await Promise.race([send('session:prompt', { sessionId: s1.id, text: 'hi', backend: 'claude' }), sleep(15000).then(() => 'timeout')]);
check('auto turn finished (WebSearch auto-approved)', r1 !== 'timeout');
const ups = events.filter((e) => e.type === 'acp:update' && e.sessionId === s1.id).map((e) => e.update);
const chunks = ups.filter((u) => u.sessionUpdate === 'agent_message_chunk').map((u) => u.content.text).join('');
check('sub-agent delta kept out of main reply', !chunks.includes('LEAK'), JSON.stringify(chunks));
check('main reply streamed once', chunks === 'main answer', JSON.stringify(chunks));
check('subagent_message on the Task card', ups.some((u) => u.sessionUpdate === 'subagent_message' && u.parentToolCallId === 'toolu_task' && u.content.text === 'sub says hi'));
const grep = ups.find((u) => u.sessionUpdate === 'tool_call' && u.toolCallId === 'toolu_g');
check('Grep nested under Task + titled', grep?.parentToolCallId === 'toolu_task' && grep?.title === 'Grep: TODO in src', grep?.title);
const task = ups.find((u) => u.sessionUpdate === 'tool_call' && u.toolCallId === 'toolu_task');
check('Task card titled as sub-agent', task?.title === 'Sub-agent (Explore): scan the repo' && task?.kind === 'agent', task?.title);
check('no permission box in auto', !events.some((e) => e.type === 'acp:permission_request'));

// --- manual (switching from auto restarts the worker without bypass)
await send('session:set_mode', { sessionId: s1.id, modeId: 'manual', backend: 'claude' });
let perm = null;
onPerm = (p) => { perm = p; send('permission:respond', { rpcId: p.rpcId, optionId: 'reject_once' }); };
const r2 = await Promise.race([send('session:prompt', { sessionId: s1.id, text: 'again', backend: 'claude' }), sleep(15000).then(() => 'timeout')]);
check('manual turn finished after Deny', r2 !== 'timeout');
check('manual shows Allow / Deny box', perm && perm.options.map((o) => o.name).join('/') === 'Allow/Deny', perm && perm.options.map((o) => o.name).join('/'));

const lines = fs.readFileSync(log, 'utf8').split('\n');
const argLines = lines.filter((l) => l.startsWith('ARGS') && l.includes('stream-json'));
check('auto launched with bypassPermissions', /--permission-mode bypassPermissions/.test(argLines[0] || ''), argLines[0]);
check('manual relaunched without bypass', argLines.length >= 2 && !/bypassPermissions/.test(argLines[argLines.length - 1]), argLines[argLines.length - 1]);
check('deny sent to claude', lines.some((l) => l.startsWith('IN') && l.includes('"r1"') && l.includes('deny')));
ws.close();
process.exit(0);
