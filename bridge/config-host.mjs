import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { spawnSync } from 'node:child_process';

const CONFIG_HOST_FILE = 'naron-settings.json';
const MAX_CONFIG_HOST_BYTES = 256 * 1024;

function runConfigHostGit(dir, args) {
  const res = spawnSync('git', args, {
    cwd: dir,
    encoding: 'utf8',
    env: { ...process.env, GIT_TERMINAL_PROMPT: '0' },
    windowsHide: true,
    timeout: 120_000,
  });
  const text = `${res.stdout || ''}${res.stderr || ''}`.trim();
  if (res.error) throw new Error(`git ${args[0]}: ${res.error.message}`);
  if (res.status !== 0) throw new Error(`git ${args[0]}: ${text || `exit ${res.status}`}`);
  return text;
}

function resolveConfigHostRepo(repoUrl, fallbackRepoUrl) {
  const direct = String(repoUrl || '').trim();
  if (direct) return direct;
  const fallback = String(fallbackRepoUrl || '').trim();
  if (fallback) return fallback;
  const claudeDir = path.join(os.homedir(), '.claude');
  try {
    const origin = runConfigHostGit(claudeDir, ['remote', 'get-url', 'origin']);
    if (origin) return origin;
  } catch {}
  throw new Error('Enter a repository: ~/.claude has no origin');
}

function validateConfigHostBranch(rawBranch) {
  const branch = String(rawBranch || '').trim();
  if (
    !branch
    || branch.startsWith('-')
    || branch === 'main'
    || branch === 'master'
    || /[\s~^:?*\[\\]|\.\.|@\{/.test(branch)
  ) {
    throw new Error('Use a branch of its own, such as naron-config');
  }
  return branch;
}

function checkoutConfigHostRepo(stateDir, repoUrl, fallbackRepoUrl, rawBranch) {
  const branch = validateConfigHostBranch(rawBranch);
  const remote = resolveConfigHostRepo(repoUrl, fallbackRepoUrl);
  const dir = path.join(stateDir, 'config-host-repo');
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  runConfigHostGit(dir, ['init', '-q']);
  runConfigHostGit(dir, ['remote', 'add', 'origin', remote]);
  const ls = runConfigHostGit(dir, ['ls-remote', '--heads', 'origin', branch]);
  const exists = ls.length > 0;
  if (exists) {
    runConfigHostGit(dir, ['fetch', '-q', '--depth', '1', 'origin', branch]);
    runConfigHostGit(dir, ['checkout', '-q', '-b', branch, 'FETCH_HEAD']);
  } else {
    runConfigHostGit(dir, ['checkout', '-q', '--orphan', branch]);
  }
  return { dir, branch, exists };
}

function ensureConfigHostIdentity(dir) {
  const hasName = spawnSync('git', ['config', '--get', 'user.name'], { cwd: dir, encoding: 'utf8', windowsHide: true });
  if (hasName.status !== 0 || !String(hasName.stdout || '').trim()) {
    runConfigHostGit(dir, ['config', 'user.name', 'Naron']);
  }
  const hasEmail = spawnSync('git', ['config', '--get', 'user.email'], { cwd: dir, encoding: 'utf8', windowsHide: true });
  if (hasEmail.status !== 0 || !String(hasEmail.stdout || '').trim()) {
    runConfigHostGit(dir, ['config', 'user.email', 'naron@local']);
  }
}

export function pushAppConfig({ stateDir, repoUrl = '', fallbackRepoUrl = '', branch = 'naron-config', content = '' } = {}) {
  try {
    if (typeof content !== 'string' || !content.trim()) {
      return { ok: false, message: 'No portable settings payload provided.' };
    }
    if (Buffer.byteLength(content, 'utf8') > MAX_CONFIG_HOST_BYTES) {
      return { ok: false, message: 'Settings payload is too large to upload.' };
    }
    let parsed;
    try {
      parsed = JSON.parse(content);
    } catch (err) {
      return { ok: false, message: `Invalid settings JSON: ${err.message}` };
    }
    const { dir, branch: cleanBranch } = checkoutConfigHostRepo(stateDir, repoUrl, fallbackRepoUrl, branch);
    const formatted = `${JSON.stringify(parsed, null, 2)}\n`;
    fs.writeFileSync(path.join(dir, CONFIG_HOST_FILE), formatted, 'utf8');
    runConfigHostGit(dir, ['add', '-A']);
    if (!runConfigHostGit(dir, ['status', '--porcelain'])) {
      return { ok: true, message: 'The repository already has this config.' };
    }
    ensureConfigHostIdentity(dir);
    runConfigHostGit(dir, ['commit', '-q', '-m', 'Naron config']);
    runConfigHostGit(dir, ['push', '-q', 'origin', `HEAD:${cleanBranch}`]);
    return { ok: true, message: `Uploaded to branch ${cleanBranch}.` };
  } catch (err) {
    return { ok: false, message: err?.message || String(err) };
  }
}

export function pullAppConfig({ stateDir, repoUrl = '', fallbackRepoUrl = '', branch = 'naron-config' } = {}) {
  try {
    const { dir, exists } = checkoutConfigHostRepo(stateDir, repoUrl, fallbackRepoUrl, branch);
    const file = path.join(dir, CONFIG_HOST_FILE);
    if (!exists || !fs.existsSync(file)) {
      return { ok: false, message: 'That branch holds no Naron config yet: upload first.' };
    }
    const content = fs.readFileSync(file, 'utf8');
    try {
      JSON.parse(content);
    } catch (err) {
      return { ok: false, message: `Invalid ${CONFIG_HOST_FILE}: ${err.message}` };
    }
    return { ok: true, message: 'Downloaded and applied.', content };
  } catch (err) {
    return { ok: false, message: err?.message || String(err) };
  }
}
