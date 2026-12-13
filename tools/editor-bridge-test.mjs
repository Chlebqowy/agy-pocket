// The bridge gives the editor the host's micro config and each file as git's HEAD has it.
//   node tools/editor-bridge-test.mjs
import assert from 'node:assert/strict';
import { execFile, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { isUtf8 } from 'node:buffer';
import { fileURLToPath } from 'node:url';

const source = fs.readFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'bridge', 'server.mjs'), 'utf8');
const cut = (name) => {
  const start = source.indexOf(`function ${name}(`);
  assert.ok(start >= 0, name);
  return source.slice(start, source.indexOf('\n}\n', start) + 3);
};
const { readMicroConfig, gitHeadContent } = new Function('fs', 'path', 'os', 'execFile', 'isUtf8', `
  ${cut('readMicroConfig')}
  ${cut('gitHeadContent')}
  return { readMicroConfig, gitHeadContent };
`)(fs, path, os, execFile, isUtf8);

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'naron-editor-'));
try {
  process.env.MICRO_CONFIG_HOME = path.join(dir, 'micro');
  process.env.HOME = dir;
  fs.mkdirSync(process.env.MICRO_CONFIG_HOME);
  fs.writeFileSync(path.join(process.env.MICRO_CONFIG_HOME, 'settings.json'), '{"tabsize": 2}');
  assert.equal(readMicroConfig('settings.json'), '{"tabsize": 2}');
  assert.equal(readMicroConfig('bindings.json'), null);
  console.log('ok   micro config, or null');

  const git = (...args) => execFileSync('git', ['-C', dir, '-c', 'user.name=t', '-c', 'user.email=t@localhost', ...args]);
  const file = path.join(dir, "it's here.txt");
  fs.writeFileSync(file, 'one\n');
  assert.equal(await gitHeadContent(file), null);
  git('init', '-q');
  git('add', '.');
  git('commit', '-qm', 'x', '--no-gpg-sign');
  fs.writeFileSync(file, 'two\n');
  assert.equal(await gitHeadContent(file), 'one\n');
  assert.equal(await gitHeadContent(path.join(dir, 'untracked')), null);
  console.log('ok   the committed text, or null');
} finally {
  fs.rmSync(dir, { recursive: true, force: true });
}
console.log('all passed');
