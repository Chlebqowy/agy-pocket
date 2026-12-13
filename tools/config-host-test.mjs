#!/usr/bin/env node
// Tests bridge/config-host.mjs against a temporary bare Git repo.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { pushAppConfig, pullAppConfig } from '../bridge/config-host.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'naron-config-host-'));
try {
  const bare = path.join(tmp, 'remote.git');
  const stateDir = path.join(tmp, 'state');
  fs.mkdirSync(stateDir, { recursive: true });
  execFileSync('git', ['init', '--bare', '-q', bare]);

  // 1. Reject main/master/invalid branch names
  for (const bad of ['', 'main', 'master', '-bad', 'a..b']) {
    const r = pushAppConfig({ stateDir, repoUrl: bare, branch: bad, content: '{"theme":"laptop"}' });
    assert.equal(r.ok, false, `expected branch ${JSON.stringify(bad)} to be rejected`);
  }
  console.log('ok   rejects reserved and invalid branch names');

  // 2. Pull before any upload reports clear error
  const emptyPull = pullAppConfig({ stateDir, repoUrl: bare, branch: 'naron-config' });
  assert.equal(emptyPull.ok, false);
  assert.match(emptyPull.message, /upload first/i);
  console.log('ok   pull on missing branch prompts to upload first');

  // 3. Push portable settings
  const payload = JSON.stringify({ theme: 'laptop', font: 'geometric', shortcuts: { 'Ctrl+B': 'F8' } });
  const push1 = pushAppConfig({ stateDir, repoUrl: bare, branch: 'naron-config', content: payload });
  assert.equal(push1.ok, true, push1.message);
  assert.match(push1.message, /naron-config/);
  console.log('ok   pushes portable settings to dedicated branch');

  // 4. Second identical push is a clean no-op
  const push2 = pushAppConfig({ stateDir, repoUrl: bare, branch: 'naron-config', content: payload });
  assert.equal(push2.ok, true, push2.message);
  assert.match(push2.message, /already has/i);
  console.log('ok   unchanged push reports up-to-date');

  // 5. Pull returns the saved JSON
  const pulled = pullAppConfig({ stateDir, repoUrl: bare, branch: 'naron-config' });
  assert.equal(pulled.ok, true, pulled.message);
  const parsed = JSON.parse(pulled.content);
  assert.equal(parsed.theme, 'laptop');
  assert.equal(parsed.font, 'geometric');
  assert.equal(parsed.shortcuts['Ctrl+B'], 'F8');
  console.log('ok   pull downloads valid portable settings');

  // 6. Malformed JSON rejected on push
  const badJson = pushAppConfig({ stateDir, repoUrl: bare, branch: 'naron-config', content: '{not json' });
  assert.equal(badJson.ok, false);
  console.log('ok   rejects malformed JSON on push');
  console.log('all passed');
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}
