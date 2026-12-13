// Local code mode drives `coder agent --json-stream`: tool cards with diffs, approvals, history,
// cancel. A fake `coder` speaks the protocol.
//   node tools/local-coder-test.mjs
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

if (process.platform === 'win32') {
  console.log('skipped: the fake coder is a POSIX script');
  process.exit(0);
}
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const home = fs.mkdtempSync(path.join(os.tmpdir(), 'naron-coder-'));
const log = path.join(home, 'coder.log');
fs.writeFileSync(path.join(home, 'coder'), `#!${process.execPath}
const fs = require('node:fs');
if (process.argv[2] !== 'agent') { console.log('coder'); process.exit(0); }
const say = (event) => process.stdout.write(JSON.stringify(event) + '\\n');
let buffer = '';
let request;
process.stdin.on('data', (chunk) => {
  buffer += chunk;
  const lines = buffer.split('\\n');
  buffer = lines.pop();
  for (const line of lines) {
    fs.appendFileSync(${JSON.stringify(log)}, line + '\\n');
    const msg = JSON.parse(line);
    if (!request) {
      request = msg;
      say({ event: 'status', state: 'starting' });
      say({ event: 'status', state: 'planning' });
      say({ event: 'thought', text: 'Plan\\n' });
      say({ event: 'tool', id: 1, tool: 'edit_file', summary: 'a.txt', path: 'a.txt', diff: '--- a.txt\\n+++ a.txt\\n@@ -1 +1,2 @@\\n-old\\n+new\\n+more' });
      say({ event: 'permission', id: 1, tool: 'edit_file', summary: 'a.txt' });
    } else {
      say({ event: 'result', id: msg.id, ok: msg.allow, output: msg.allow ? 'Wrote 8 bytes to a.txt' : 'User declined this action.' });
      say({ event: 'answer', content: 'Done.' });
    }
  }
});
process.stdin.on('end', () => process.exit(0));
`, { mode: 0o755 });

const env = { PATH: `${home}:${process.env.PATH}`, HOME: home, XDG_CONFIG_HOME: `${home}/c`, XDG_STATE_HOME: `${home}/s`, XDG_DATA_HOME: `${home}/d` };
const port = 20000 + (process.pid % 20000);
const server = spawn(process.execPath, [path.join(root, 'bridge', 'server.mjs'), '--host', '127.0.0.1', '--port', String(port), '--workspace', home], { env, stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const deadline = setTimeout(() => { console.error('timed out'); server.kill(); process.exit(1); }, 40000);

try {
  let ws;
  for (let i = 0; i < 100 && !ws; i++) {
    await sleep(100);
    ws = await new Promise((r) => { const s = new WebSocket(`ws://127.0.0.1:${port}/ws`); s.onopen = () => r(s); s.onerror = () => r(null); });
  }
  const events = [];
  ws.onmessage = (e) => events.push(JSON.parse(e.data));
  const until = async (test, from = 0) => {
    for (;;) {
      const hit = events.slice(from).find(test);
      if (hit) return hit;
      await sleep(20);
    }
  };
  let seq = 0;
  const send = (type, body) => { ws.send(JSON.stringify({ type, reqId: ++seq, ...body })); return seq; };

  const created = send('session:new', { backend: 'local', mode: 'code', cwd: home });
  const { session } = await until((m) => m.reqId === created);
  assert.equal(session.mode, 'code');

  const turn = async (option) => {
    const from = events.length;
    send('session:prompt', { sessionId: session.id, text: 'Change a.txt' });
    const asked = await until((m) => m.type === 'acp:permission_request', from);
    if (option) send('permission:respond', { rpcId: asked.permission.rpcId, optionId: option });
    else send('session:cancel', { sessionId: session.id });
    const finished = await until((m) => m.type === 'acp:prompt_finished', from);
    return { asked, finished, updates: events.slice(from).filter((m) => m.type === 'acp:update').map((m) => m.update) };
  };

  const first = await turn('allow_once');
  assert.match(first.asked.permission.toolCall.rawInput, /^--- a\.txt/);
  assert.equal(first.finished.stopReason, 'end_turn');
  const call = first.updates.find((u) => u.sessionUpdate === 'tool_call');
  assert.equal(call.kind, 'edit');
  assert.deepEqual(call.rawInput, { file_path: 'a.txt' });
  const result = first.updates.find((u) => u.sessionUpdate === 'tool_call_update');
  assert.equal(result.status, 'completed');
  assert.match(result.rawOutput, /\+new[\s\S]*\(\+2 \/ -1 lines\)$/);
  assert.ok(first.updates.some((u) => u.sessionUpdate === 'agent_message_chunk' && u.content.text === 'Done.'));
  console.log('ok   plan, tool card with diff, approval and answer');

  const second = await turn('reject_once');
  assert.equal(second.updates.find((u) => u.sessionUpdate === 'tool_call_update').status, 'failed');
  const requests = fs.readFileSync(log, 'utf8').trim().split('\n').map(JSON.parse).filter((r) => r.prompt);
  assert.deepEqual(requests[1].history.map((h) => h.role), ['user', 'assistant']);
  assert.equal(requests[1].exit_on_eof, true);
  console.log('ok   denial, and the earlier turn as history');

  await turn('allow_always');
  const from = events.length;
  send('session:prompt', { sessionId: session.id, text: 'Again' });
  await until((m) => m.type === 'acp:prompt_finished', from);
  assert.ok(!events.slice(from).some((m) => m.type === 'acp:permission_request'));
  console.log('ok   "Always allow" lasts the chat');

  const other = send('session:new', { backend: 'local', mode: 'code', cwd: home });
  session.id = (await until((m) => m.reqId === other)).session.id;
  const stopped = await turn(null);
  assert.equal(stopped.finished.stopReason, 'cancelled');
  await until((m) => m.type === 'acp:permission_resolved' && m.rpcId === stopped.asked.permission.rpcId);
  console.log('ok   Stop ends the run and clears its approval');
  console.log('all passed');
} finally {
  clearTimeout(deadline);
  server.kill();
  fs.rmSync(home, { recursive: true, force: true });
}
