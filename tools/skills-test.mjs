// Acrux-compatible agent skill discovery and its correlated WebSocket reply.
//   node tools/skills-test.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { discoverSkillsIn } from '../bridge/skills.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.join(here, '..');
const base = fs.mkdtempSync(path.join(os.tmpdir(), 'naron-skills-discovery-'));
const home = path.join(base, 'home');
const cwd = path.join(base, 'project');
fs.mkdirSync(home, { recursive: true });
fs.mkdirSync(cwd, { recursive: true });
const write = (file, text) => {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text, 'utf8');
};
const skill = (folder, text) => write(path.join(folder, 'SKILL.md'), text);
let server;
let ws;
let output = '';

try {
  skill(path.join(home, '.claude/skills/ship'), '---\nname: ship\ndescription: user one\n---\n');
  skill(path.join(cwd, '.claude/skills/ship'), '\uFEFF---\r\nname: "ship"\r\ndescription: >\r\n  Ship it.\r\n\tNow.\r\n---\r\n');
  skill(path.join(home, '.claude/skills/bare'), 'no front matter');
  skill(path.join(home, '.claude/skills/single'), "---\nname: 'single'\ndescription: |\n  First line.\n  Second line.\n---\n");
  skill(path.join(home, '.claude/skills/.hidden'), '---\nname: hidden\n---\n');
  write(path.join(home, '.claude/skills/not-a-skill/readme.md'), 'not a skill');

  const claude = discoverSkillsIn('claude', home, cwd);
  assert.deepEqual(claude.map((s) => s.name), ['bare', 'ship', 'single']);
  assert.deepEqual(claude[0], {
    name: 'bare',
    description: '',
    path: path.join(home, '.claude/skills/bare/SKILL.md'),
    project: false,
  });
  assert.equal(claude[1].description, 'Ship it. Now.');
  assert.equal(claude[1].project, true);
  assert.equal(claude[1].path, path.join(cwd, '.claude/skills/ship/SKILL.md'));
  assert.equal(claude[2].description, 'First line. Second line.');
  console.log('ok   Claude project precedence, BOM, quotes, continuations, and visible folders');

  skill(path.join(cwd, '.codex/skills/shared'), '---\nname: shared\ndescription: project codex\n---\n');
  skill(path.join(cwd, '.agents/skills/shared'), '---\nname: shared\ndescription: project agents\n---\n');
  skill(path.join(home, '.agents/skills/agent-user'), '---\nname: agent-user\n---\n');
  skill(path.join(home, '.codex/skills/.system/imagegen'), '---\nname: "imagegen"\n---\n');
  const codex = discoverSkillsIn('codex', home, cwd);
  assert.deepEqual(codex.map((s) => s.name), ['agent-user', 'imagegen', 'shared']);
  assert.equal(codex[1].project, false);
  assert.equal(codex[2].description, 'project codex');
  assert.equal(codex[2].path, path.join(cwd, '.codex/skills/shared/SKILL.md'));
  console.log('ok   Codex root order and late .system skills');

  skill(path.join(cwd, '.agents/skills/shared'), '---\nname: shared\ndescription: agy project\n---\n');
  skill(path.join(cwd, '.agent/skills/secondary'), '---\nname: secondary\n---\n');
  skill(path.join(home, '.gemini/config/skills/configured'), '---\nname: configured\n---\n');
  skill(path.join(home, '.gemini/antigravity-cli/skills/cli'), '---\nname: cli\n---\n');
  skill(path.join(home, '.gemini/antigravity-cli/builtin/skills/builtin'), '---\nname: builtin\n---\n');
  skill(path.join(home, '.gemini/config/plugins/zeta/skills/configured'), '---\nname: configured\ndescription: duplicate\n---\n');
  skill(path.join(home, '.gemini/config/plugins/alpha/skills/plugin'), '---\nname: plugin\n---\n');
  skill(path.join(home, '.gemini/config/plugins/.hidden/skills/hidden-plugin'), '---\nname: hidden-plugin\n---\n');
  const agy = discoverSkillsIn('agy', home, cwd);
  assert.deepEqual(agy.map((s) => s.name), ['builtin', 'cli', 'configured', 'plugin', 'secondary', 'shared']);
  assert.equal(agy.find((s) => s.name === 'configured').description, '');
  assert.equal(agy.find((s) => s.name === 'shared').project, true);
  assert.deepEqual(discoverSkillsIn('kimi', home, cwd), []);
  assert.deepEqual(discoverSkillsIn('local', home, cwd), []);
  console.log('ok   agy roots and plugins, dedupe, sorting, and empty kimi/local');

  const gradle = fs.readFileSync(path.join(root, 'android/app/build.gradle.kts'), 'utf8');
  const setup = fs.readFileSync(path.join(root, 'bridge/termux-setup.sh'), 'utf8');
  const source = fs.readFileSync(path.join(root, 'bridge/server.mjs'), 'utf8');
  assert.ok(gradle.includes('"skills.mjs"') && gradle.includes('src.resolve("skills.mjs")'));
  assert.ok(setup.includes('server.mjs skills.mjs'));
  assert.ok(source.includes("'skills.mjs',"));
  console.log('ok   APK bundle, Termux setup, and update file lists');

  const port = await new Promise((resolve) => {
    const listener = net.createServer();
    listener.listen(0, '127.0.0.1', () => {
      const value = listener.address().port;
      listener.close(() => resolve(value));
    });
  });
  server = spawn(process.execPath, [path.join(root, 'bridge/server.mjs'), '--host', '127.0.0.1', '--port', String(port), '--workspace', cwd], {
    cwd: path.join(root, 'bridge'),
    env: {
      ...process.env,
      HOME: home,
      USERPROFILE: home,
      APPDATA: path.join(home, 'AppData/Roaming'),
      LOCALAPPDATA: path.join(home, 'AppData/Local'),
      XDG_CONFIG_HOME: path.join(home, '.config'),
      XDG_DATA_HOME: path.join(home, '.local/share'),
      XDG_STATE_HOME: path.join(home, '.local/state'),
      AGY_BIN: path.join(home, 'missing-agy'),
      CLAUDE_BIN: path.join(home, 'missing-claude'),
      CODEX_BIN: path.join(home, 'missing-codex'),
      KIMI_BIN: path.join(home, 'missing-kimi'),
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  server.stdout.on('data', (chunk) => { output += chunk; });
  server.stderr.on('data', (chunk) => { output += chunk; });
  for (let attempt = 0; attempt < 100; attempt++) {
    try {
      if ((await fetch(`http://127.0.0.1:${port}/health`)).ok) break;
    } catch {}
    if (attempt === 99) throw new Error(`bridge did not start\n${output}`);
    await new Promise((resolve) => setTimeout(resolve, 100));
  }

  ws = new WebSocket(`ws://127.0.0.1:${port}/ws`);
  const events = [];
  const waiters = [];
  ws.addEventListener('message', ({ data }) => {
    const event = JSON.parse(data);
    events.push(event);
    for (const waiter of [...waiters]) {
      if (!waiter.predicate(event)) continue;
      clearTimeout(waiter.timer);
      waiters.splice(waiters.indexOf(waiter), 1);
      waiter.resolve(event);
    }
  });
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  const waitFor = (predicate) => {
    const existing = events.find(predicate);
    if (existing) return Promise.resolve(existing);
    return new Promise((resolve, reject) => {
      const waiter = { predicate, resolve };
      waiter.timer = setTimeout(() => {
        waiters.splice(waiters.indexOf(waiter), 1);
        reject(new Error('timed out waiting for skills reply'));
      }, 8000);
      waiters.push(waiter);
    });
  };
  ws.send(JSON.stringify({ type: 'skills:list', requestId: 'skills-request', backend: 'claude', cwd }));
  const reply = await waitFor((event) => event.reqId === 'skills-request');
  assert.equal(reply.type, 'skills:list');
  assert.equal(reply.requestId, 'skills-request');
  assert.deepEqual(reply.skills, claude);
  ws.send(JSON.stringify({ type: 'skills:list', requestId: 'skills-error', backend: 'claude', cwd: null }));
  const error = await waitFor((event) => event.reqId === 'skills-error');
  assert.equal(error.type, 'bridge:error');
  assert.equal(typeof error.message, 'string');
  console.log('ok   skills:list response fields and standard correlated bridge:error');
  console.log('all skills bridge tests passed');
} catch (error) {
  console.error(error.stack || error);
  if (output) console.error(output);
  process.exitCode = 1;
} finally {
  try { ws?.close(); } catch {}
  if (server) {
    server.kill('SIGTERM');
    await new Promise((resolve) => {
      const timer = setTimeout(resolve, 2000);
      server.once('exit', () => { clearTimeout(timer); resolve(); });
    });
  }
  fs.rmSync(base, { recursive: true, force: true });
}
