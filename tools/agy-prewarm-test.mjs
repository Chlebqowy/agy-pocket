// The bridge warms `agy acp` for returning users and never initializes one process twice.
//   node tools/agy-prewarm-test.mjs
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const home = fs.mkdtempSync(path.join(os.tmpdir(), 'naron-prewarm-'));
const calls = path.join(home, 'calls.log');
const fake = path.join(home, 'agy');
fs.writeFileSync(fake, `#!${process.execPath}
const fs = require('node:fs');
if (process.argv[2] !== 'acp') { console.log('agy 1.0.0'); process.exit(0); }
let buffer = '';
process.stdin.on('data', (chunk) => {
  buffer += chunk;
  const lines = buffer.split('\\n');
  buffer = lines.pop();
  for (const line of lines.filter(Boolean)) {
    const msg = JSON.parse(line);
    fs.appendFileSync(${JSON.stringify(calls)}, msg.method + '\\n');
    const result = msg.method === 'session/new' ? { sessionId: 'agy-' + Date.now() + msg.id } : {};
    setTimeout(() => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: msg.id, result }) + '\\n'), 300);
  }
});
`, { mode: 0o755 });

const env = { PATH: process.env.PATH, HOME: home, XDG_CONFIG_HOME: `${home}/c`, XDG_STATE_HOME: `${home}/s`, XDG_DATA_HOME: `${home}/d` };
const port = 20000 + (process.pid % 20000);
const count = (method) => (fs.existsSync(calls) ? fs.readFileSync(calls, 'utf8').split('\n').filter((l) => l === method).length : 0);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let server;

async function start() {
  server = spawn(process.execPath, [path.join(root, 'bridge', 'server.mjs'), '--host', '127.0.0.1', '--port', String(port), '--workspace', home, '--agy', fake], { env, stdio: 'ignore' });
  for (let i = 0; i < 100; i++) {
    await sleep(100);
    const ws = await new Promise((r) => { const s = new WebSocket(`ws://127.0.0.1:${port}/ws`); s.onopen = () => r(s); s.onerror = () => r(null); });
    if (ws) return ws;
  }
  throw new Error('bridge did not start');
}
const create = (ws, id) => new Promise((resolve) => {
  ws.addEventListener('message', (e) => { const m = JSON.parse(e.data); if (m.reqId === id) resolve(m); });
  ws.send(JSON.stringify({ reqId: id, type: 'session:new', backend: 'agy', cwd: home }));
});

try {
  let ws = await start();
  await sleep(800);
  assert.equal(count('initialize'), 0, 'no agy chats yet: nothing to warm');
  await Promise.all([create(ws, 1), create(ws, 2)]);
  assert.equal(count('initialize'), 1);
  console.log('ok   concurrent new chats share one start');

  await sleep(1500); // sessions.json is saved after a delay
  ws.close();
  server.kill();
  await sleep(500);
  fs.rmSync(calls, { force: true });
  ws = await start();
  await sleep(1500);
  assert.equal(count('initialize'), 1, 'a returning user finds agy running');
  assert.equal(count('session/new'), 0, 'warming creates no chat');
  console.log('ok   agy is warm on connect');
  ws.close();
  console.log('all passed');
} finally {
  server?.kill();
  fs.rmSync(home, { recursive: true, force: true });
}
