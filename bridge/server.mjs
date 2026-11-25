#!/usr/bin/env node
/**
 * agy-pocket bridge server
 *
 * Runs identically in Termux (Android) and on PC (Windows / Linux / macOS).
 * - Manages `agy acp` (Agent Client Protocol JSON-RPC 2.0 over stdio) sessions.
 * - Bridges structured ACP events + permission requests over WebSocket to the mobile GUI.
 * - Spawns an optional Raw TUI PTY (`agy`) over WebSocket for full terminal fallback.
 * - Serves the built web UI from ../web/dist for direct browser/PWA access.
 */

import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import crypto from 'node:crypto';
import { spawn, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { WebSocketServer } from 'ws';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const WEB_DIST = path.resolve(__dirname, '../web/dist');

// CLI / env configuration
function parseArgs(argv) {
  const args = {
    host: process.env.AGY_POCKET_HOST || '127.0.0.1',
    port: Number(process.env.AGY_POCKET_PORT || 8787),
    token: process.env.AGY_POCKET_TOKEN || '',
    agyBin: process.env.AGY_BIN || 'agy',
    claudeBin: process.env.CLAUDE_BIN || 'claude',
    workspaceRoot: process.env.AGY_POCKET_WORKSPACE || os.homedir(),
  };
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--host' && argv[i + 1]) args.host = argv[++i];
    else if (a === '--port' && argv[i + 1]) args.port = Number(argv[++i]);
    else if (a === '--token' && argv[i + 1]) args.token = argv[++i];
    else if (a === '--agy' && argv[i + 1]) args.agyBin = argv[++i];
    else if (a === '--workspace' && argv[i + 1]) args.workspaceRoot = argv[++i];
    else if (a === '--lan') args.host = '0.0.0.0';
  }
  return args;
}

const config = parseArgs(process.argv);

function checkCliStatus(bin, args = ['--help']) {
  try {
    const res = spawnSync(bin, args, {
      timeout: 5000,
      stdio: 'pipe',
      encoding: 'utf8',
      env: { ...process.env, DISABLE_AUTOUPDATER: '1' },
    });
    const stderr = String(res.stderr || '').trim();
    const stdout = String(res.stdout || '').trim();
    if (res.error) {
      return { available: false, status: null, stderr, stdout, errorMessage: res.error.message };
    }
    if (res.status !== 0) {
      return {
        available: false,
        status: res.status,
        stderr,
        stdout,
        errorMessage: stderr || stdout || `'${bin}' exited with code ${res.status}`,
      };
    }
    return { available: true, status: 0, stderr, stdout, errorMessage: '' };
  } catch (err) {
    return { available: false, status: null, stderr: '', stdout: '', errorMessage: err?.message || String(err) };
  }
}

function checkAgyAvailable(bin) {
  return checkCliStatus(bin, ['--help']).available;
}

function buildClaudeError(statusObj) {
  if (!statusObj || statusObj.available) return null;
  const combined = `${statusObj.errorMessage || ''}\n${statusObj.stderr || ''}`.toLowerCase();
  let hint = 'Tap "Install Claude Code" below to install the Termux-compatible Claude Code CLI.';
  if (combined.includes('native binary')) {
    hint = 'Latest @anthropic-ai/claude-code requires a Linux native binary unsupported on Termux. Tap "Install Claude Code" to install the compatible pure-JS version (2.1.112).';
  }
  return {
    message: statusObj.errorMessage || `'${config.claudeBin}' is not available`,
    stderr: (statusObj.stderr || '').slice(-600),
    hint,
  };
}

const agyAvailable = checkAgyAvailable(config.agyBin);

const CLAUDE_DEFAULT_MODELS = [
  { id: 'opus', name: 'Claude Opus (latest)' },
  { id: 'sonnet', name: 'Claude Sonnet (latest)' },
  { id: 'haiku', name: 'Claude Haiku (latest)' },
];

let cachedAgyModels = [];
let cachedAgyModelsAt = 0;

function fetchAgyModels(force = false) {
  return new Promise((resolve) => {
    if (!force && cachedAgyModels.length > 0 && Date.now() - cachedAgyModelsAt < 300_000) {
      resolve(cachedAgyModels);
      return;
    }
    const proc = spawn(config.agyBin, ['models'], {
      stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env },
    });
    let out = '';
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      const models = [];
      for (const line of out.split(/\r?\n/)) {
        const trimmed = line.trim();
        if (!trimmed || !trimmed.includes('\t')) continue;
        const [id, ...rest] = trimmed.split('\t');
        const label = rest.join(' ').trim();
        if (id && label && !id.includes(' ')) {
          models.push({ id: id.trim(), name: label });
        }
      }
      if (models.length > 0) {
        cachedAgyModels = models;
        cachedAgyModelsAt = Date.now();
      }
      resolve(cachedAgyModels);
    };
    const timer = setTimeout(() => {
      try { proc.kill('SIGTERM'); } catch {}
      finish();
    }, 8000);
    proc.stdout.setEncoding('utf8');
    proc.stdout.on('data', (c) => { out += c; });
    proc.on('error', () => finish());
    proc.on('close', () => finish());
  });
}

let cachedClaudePermFlag = null;
function detectClaudePermArgs() {
  if (cachedClaudePermFlag !== null) return cachedClaudePermFlag;
  try {
    const res = spawnSync(config.claudeBin, ['--help'], {
      timeout: 5000,
      stdio: 'pipe',
      encoding: 'utf8',
      env: { ...process.env, DISABLE_AUTOUPDATER: '1' },
    });
    const out = `${res.stdout || ''}\n${res.stderr || ''}`;
    if (out.includes('--permission-prompts')) {
      cachedClaudePermFlag = ['--permission-prompts', 'host'];
    } else if (out.includes('--permission-prompt-tool')) {
      cachedClaudePermFlag = ['--permission-prompt-tool', 'stdio'];
    } else {
      cachedClaudePermFlag = [];
    }
  } catch {
    cachedClaudePermFlag = [];
  }
  return cachedClaudePermFlag;
}

function mapClaudePermissionMode(mode) {
  if (mode === 'plan') return 'plan';
  if (mode === 'accept-edits' || mode === 'acceptEdits') return 'acceptEdits';
  if (mode === 'auto') return 'auto';
  return 'default';
}

// ---------------------------------------------------------------------------
// Rolling 5h / 7d usage scanner (ported from Orbit Deck agytui/src/usage.rs)
// ---------------------------------------------------------------------------
const AGY_CAP_5H = 25_000_000;
const AGY_CAP_7D = 200_000_000;
const CLAUDE_CAP_5H = 19_200_000;
const CLAUDE_CAP_7D = 150_000_000;

let claudeOauthUsageCache = null; // { fetchedAt, pct5h, pct7d }

function readClaudeOauthToken() {
  try {
    const p = path.join(os.homedir(), '.claude', '.credentials.json');
    if (!fs.existsSync(p)) return null;
    const v = JSON.parse(fs.readFileSync(p, 'utf8'));
    const tok = String(v?.claudeAiOauth?.accessToken || '').trim();
    return tok || null;
  } catch {
    return null;
  }
}

function parseClaudeOauthUsage(body) {
  try {
    const v = typeof body === 'string' ? JSON.parse(body) : body;
    const clamp01 = (n) => Math.max(0, Math.min(1, n));
    let p5 =
      typeof v?.five_hour?.utilization === 'number'
        ? clamp01(v.five_hour.utilization / 100)
        : null;
    let p7 =
      typeof v?.seven_day?.utilization === 'number'
        ? clamp01(v.seven_day.utilization / 100)
        : null;

    if ((p5 === null || p7 === null) && Array.isArray(v?.limits)) {
      for (const item of v.limits) {
        const kind = String(item?.kind || '');
        if (typeof item?.percent === 'number') {
          const norm = clamp01(item.percent / 100);
          if (kind === 'session' && p5 === null) p5 = norm;
          else if ((kind === 'weekly_all' || kind === 'weekly') && p7 === null) p7 = norm;
        }
      }
    }

    if (p5 === null && p7 === null) return null;
    return { pct5h: p5 ?? 0, pct7d: p7 ?? 0 };
  } catch {
    return null;
  }
}

async function fetchClaudeOauthUsage(force = false) {
  const now = Date.now();
  if (!force && claudeOauthUsageCache && now - claudeOauthUsageCache.fetchedAt < 60_000) {
    return { pct5h: claudeOauthUsageCache.pct5h, pct7d: claudeOauthUsageCache.pct7d };
  }
  const token = readClaudeOauthToken();
  if (!token) return null;

  try {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 5000);
    const resp = await fetch('https://api.anthropic.com/api/oauth/usage', {
      headers: {
        Authorization: `Bearer ${token}`,
        'anthropic-beta': 'oauth-2025-04-20',
        'User-Agent': 'claude-code/2.1.0',
      },
      signal: ctrl.signal,
    });
    clearTimeout(timer);
    if (resp.ok) {
      const text = await resp.text();
      const parsed = parseClaudeOauthUsage(text);
      if (parsed) {
        claudeOauthUsageCache = { fetchedAt: Date.now(), ...parsed };
        return parsed;
      }
    }
  } catch {}

  if (claudeOauthUsageCache && now - claudeOauthUsageCache.fetchedAt < 600_000) {
    return { pct5h: claudeOauthUsageCache.pct5h, pct7d: claudeOauthUsageCache.pct7d };
  }
  return null;
}

function collectRecentJsonl(dir, out, maxAgeMs) {
  let entries;
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return;
  }
  const now = Date.now();
  for (const entry of entries) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      collectRecentJsonl(p, out, maxAgeMs);
    } else if (entry.name.endsWith('.jsonl')) {
      try {
        const st = fs.statSync(p);
        if (now - st.mtimeMs <= maxAgeMs) out.push(p);
      } catch {}
    }
  }
}

function scanClaudeTranscripts(cutoff5h, cutoff7d) {
  const root = path.join(os.homedir(), '.claude', 'projects');
  if (!fs.existsSync(root)) return { tokens5h: 0, tokens7d: 0 };
  const files = [];
  collectRecentJsonl(root, files, 7 * 86400 * 1000);
  const seenIds = new Set();
  let sum5h = 0;
  let sum7d = 0;

  for (const file of files) {
    let raw;
    try {
      raw = fs.readFileSync(file, 'utf8');
    } catch {
      continue;
    }
    for (const line of raw.split('\n')) {
      if (!line.includes('"usage"')) continue;
      let v;
      try {
        v = JSON.parse(line);
      } catch {
        continue;
      }
      const ts = v?.timestamp ? Date.parse(v.timestamp) : NaN;
      if (!Number.isFinite(ts) || ts < cutoff7d) continue;
      const mid = v?.message?.id;
      if (typeof mid === 'string') {
        if (seenIds.has(mid)) continue;
        seenIds.add(mid);
      }
      const u = v?.message?.usage;
      if (!u || typeof u !== 'object') continue;
      const inp = Number(u.input_tokens || 0);
      const out = Number(u.output_tokens || 0);
      const cacheCreate = Number(u.cache_creation_input_tokens || 0);
      const cacheRead = Math.floor(Number(u.cache_read_input_tokens || 0) / 10);
      const weighted = inp + out + cacheCreate + cacheRead;
      sum7d += weighted;
      if (ts >= cutoff5h) sum5h += weighted;
    }
  }
  return { tokens5h: sum5h, tokens7d: sum7d };
}

function findNumberDeep(obj, key) {
  if (!obj || typeof obj !== 'object') return 0;
  if (typeof obj[key] === 'number') return obj[key];
  for (const val of Object.values(obj)) {
    if (val && typeof val === 'object') {
      const n = findNumberDeep(val, key);
      if (n > 0) return n;
    }
  }
  return 0;
}

function scanAgyTranscripts(cutoff5h, cutoff7d) {
  const root = path.join(os.homedir(), '.gemini', 'antigravity-cli', 'brain');
  let entries;
  try {
    entries = fs.readdirSync(root, { withFileTypes: true });
  } catch {
    return { tokens5h: 0, tokens7d: 0 };
  }
  const now = Date.now();
  const maxAgeMs = 7 * 86400 * 1000;
  let sum5h = 0;
  let sum7d = 0;

  for (const entry of entries) {
    if (!entry.isDirectory()) continue;
    const p = path.join(root, entry.name, '.system_generated', 'logs', 'transcript.jsonl');
    try {
      const st = fs.statSync(p);
      if (!st.isFile() || now - st.mtimeMs > maxAgeMs) continue;
      const raw = fs.readFileSync(p, 'utf8');
      for (const line of raw.split('\n')) {
        if (!line.includes('PLANNER_RESPONSE') && !line.includes('output_tokens')) continue;
        let v;
        try {
          v = JSON.parse(line);
        } catch {
          continue;
        }
        const tsStr = v?.created_at || v?.timestamp;
        const ts = tsStr ? Date.parse(tsStr) : NaN;
        if (!Number.isFinite(ts) || ts < cutoff7d) continue;
        const inp = findNumberDeep(v, 'input_tokens');
        const out = findNumberDeep(v, 'output_tokens');
        const cacheRead = Math.floor(findNumberDeep(v, 'cache_read_tokens') / 10);
        const weighted = inp + out + cacheRead;
        sum7d += weighted;
        if (ts >= cutoff5h) sum5h += weighted;
      }
    } catch {}
  }
  return { tokens5h: sum5h, tokens7d: sum7d };
}

let lastLimitsSnapshot = null;
async function scanUsageLimits(force = false) {
  const now = Date.now();
  const cutoff5h = now - 5 * 3600 * 1000;
  const cutoff7d = now - 7 * 86400 * 1000;
  const clamp01 = (n) => Math.max(0, Math.min(1, n));

  const agyTok = scanAgyTranscripts(cutoff5h, cutoff7d);
  const claudeExact = await fetchClaudeOauthUsage(force);
  const claudeTok = claudeExact ? { tokens5h: 0, tokens7d: 0 } : scanClaudeTranscripts(cutoff5h, cutoff7d);

  const snapshot = {
    agy: {
      pct5h: clamp01(agyTok.tokens5h / AGY_CAP_5H),
      pct7d: clamp01(agyTok.tokens7d / AGY_CAP_7D),
      tokens5h: agyTok.tokens5h,
      tokens7d: agyTok.tokens7d,
      exact: false,
    },
    claude: {
      pct5h: claudeExact ? claudeExact.pct5h : clamp01(claudeTok.tokens5h / CLAUDE_CAP_5H),
      pct7d: claudeExact ? claudeExact.pct7d : clamp01(claudeTok.tokens7d / CLAUDE_CAP_7D),
      tokens5h: claudeTok.tokens5h,
      tokens7d: claudeTok.tokens7d,
      exact: Boolean(claudeExact),
    },
    updatedAt: now,
  };
  lastLimitsSnapshot = snapshot;
  return snapshot;
}

// Run a shell command or agy CLI subcommand and capture stdout/stderr
function runCapturedCommand({ kind = 'shell', command = '', args = [], cwd = config.workspaceRoot, timeoutMs = 60000 }) {
  return new Promise((resolve) => {
    const resolvedCwd = cwd && fs.existsSync(cwd) ? cwd : config.workspaceRoot;
    const startedAt = Date.now();
    let bin;
    let spawnArgs;
    if (kind === 'agy') {
      bin = config.agyBin;
      spawnArgs = Array.isArray(args) ? args.map(String) : [];
    } else {
      if (process.platform === 'win32') {
        bin = 'powershell.exe';
        spawnArgs = ['-NoProfile', '-Command', String(command || '')];
      } else {
        bin = process.env.PREFIX ? path.join(process.env.PREFIX, 'bin', 'bash') : 'bash';
        spawnArgs = ['-lc', String(command || '')];
      }
    }

    const proc = spawn(bin, spawnArgs, {
      cwd: resolvedCwd,
      stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env, DISABLE_AUTOUPDATER: '1' },
    });

    let stdout = '';
    let stderr = '';
    let finished = false;
    const finish = (exitCode, timedOut = false) => {
      if (finished) return;
      finished = true;
      clearTimeout(timer);
      resolve({
        stdout: stdout.slice(-32000),
        stderr: stderr.slice(-16000),
        exitCode,
        timedOut,
        durationMs: Date.now() - startedAt,
        cwd: resolvedCwd,
      });
    };

    const timer = setTimeout(() => {
      try { proc.kill('SIGTERM'); } catch {}
      stderr += `\n[Timed out after ${Math.round(timeoutMs / 1000)}s]`;
      finish(124, true);
    }, timeoutMs);

    proc.stdout.setEncoding('utf8');
    proc.stdout.on('data', (c) => { stdout += c; });
    proc.stderr.setEncoding('utf8');
    proc.stderr.on('data', (c) => { stderr += c; });
    proc.on('error', (err) => {
      stderr += err.message;
      finish(1);
    });
    proc.on('close', (code) => finish(code ?? 0));
  });
}

// Cross-platform mirror of ~/.claude setup into ~/.gemini/config/plugins/claude-setup
function mirrorClaudeToGemini() {
  const home = os.homedir();
  const claudeDir = path.join(home, '.claude');
  const geminiDir = path.join(home, '.gemini');
  const pluginDir = path.join(geminiDir, 'config', 'plugins', 'claude-setup');
  if (!fs.existsSync(claudeDir)) return { copied: 0, skipped: '~/.claude does not exist' };

  const homeFwd = home.replace(/\\/g, '/');
  const pluginRelFwd = '.gemini/config/plugins/claude-setup';
  const rewrite = (text) =>
    text
      .replaceAll(`${home}\\.claude\\skills\\`, `${home}\\.gemini\\config\\plugins\\claude-setup\\skills\\`)
      .replaceAll(`${homeFwd}/.claude/skills/`, `${homeFwd}/${pluginRelFwd}/skills/`)
      .replaceAll('~/.claude/skills/', `~/${pluginRelFwd}/skills/`)
      .replaceAll(`${home}\\.claude\\agents\\`, `${home}\\.gemini\\config\\plugins\\claude-setup\\agents\\`)
      .replaceAll(`${homeFwd}/.claude/agents/`, `${homeFwd}/${pluginRelFwd}/agents/`)
      .replaceAll('~/.claude/agents/', `~/${pluginRelFwd}/agents/`)
      .replaceAll(`${home}\\.claude\\hooks\\`, `${home}\\.gemini\\config\\plugins\\claude-setup\\hooks\\`)
      .replaceAll(`${homeFwd}/.claude/hooks/`, `${homeFwd}/${pluginRelFwd}/hooks/`)
      .replaceAll('~/.claude/hooks/', `~/${pluginRelFwd}/hooks/`)
      .replaceAll(`${home}\\.claude`, `${home}\\.gemini`)
      .replaceAll(`${homeFwd}/.claude`, `${homeFwd}/.gemini`)
      .replaceAll('~/.claude', '~/.gemini');

  const isTextFile = (p) => /\.(md|txt|json|toml|yaml|yml|sh|ps1|py|js|mjs|ts)$/i.test(p);
  let copied = 0;

  const copyFileRewritten = (src, dst) => {
    fs.mkdirSync(path.dirname(dst), { recursive: true });
    if (isTextFile(src)) {
      const content = fs.readFileSync(src, 'utf8');
      fs.writeFileSync(dst, rewrite(content), 'utf8');
    } else {
      fs.copyFileSync(src, dst);
    }
    copied++;
  };

  const copyTree = (srcDir, dstDir, skipNames = new Set()) => {
    if (!fs.existsSync(srcDir)) return;
    for (const entry of fs.readdirSync(srcDir, { withFileTypes: true })) {
      if (skipNames.has(entry.name)) continue;
      const src = path.join(srcDir, entry.name);
      const dst = path.join(dstDir, entry.name);
      if (entry.isDirectory()) copyTree(src, dst);
      else if (entry.isFile()) copyFileRewritten(src, dst);
    }
  };

  fs.mkdirSync(pluginDir, { recursive: true });
  const claudeMd = path.join(claudeDir, 'CLAUDE.md');
  if (fs.existsSync(claudeMd)) {
    const header = '<!-- Auto-synced from ~/.claude/CLAUDE.md by Orbit bridge -->\n\n';
    const content = header + rewrite(fs.readFileSync(claudeMd, 'utf8'));
    const rulesDir = path.join(pluginDir, 'rules');
    fs.mkdirSync(rulesDir, { recursive: true });
    fs.writeFileSync(path.join(rulesDir, 'AGENTS.md'), content, 'utf8');
    copied++;
  }
  const installedTools = path.join(claudeDir, 'installed-tools.md');
  if (fs.existsSync(installedTools)) {
    copyFileRewritten(installedTools, path.join(geminiDir, 'installed-tools.md'));
  }
  copyTree(path.join(claudeDir, 'guides'), path.join(geminiDir, 'guides'));
  copyTree(path.join(claudeDir, 'agents'), path.join(pluginDir, 'agents'));
  copyTree(path.join(claudeDir, 'skills'), path.join(pluginDir, 'skills'), new Set(['synced']));
  copyTree(path.join(claudeDir, 'hooks'), path.join(pluginDir, 'hooks'));

  fs.writeFileSync(
    path.join(pluginDir, 'plugin.json'),
    JSON.stringify({
      name: 'claude-setup',
      version: '1.0.0',
      description: 'Synced from ~/.claude by Orbit bridge',
    }, null, 2),
    'utf8'
  );
  return { copied };
}

function runGit(args, cwd) {
  return spawnSync('git', args, {
    cwd,
    encoding: 'utf8',
    timeout: 60000,
    env: { ...process.env, GIT_TERMINAL_PROMPT: '0' },
  });
}

function syncSetupRepo({ action, repoUrl, branch = 'main', syncGemini = true, message = '' }) {
  const home = os.homedir();
  const claudeDir = path.join(home, '.claude');
  const logs = [];
  const log = (line) => logs.push(line);

  const cleanRepo = String(repoUrl || '').trim();
  const cleanBranch = String(branch || 'main').trim() || 'main';
  fs.mkdirSync(claudeDir, { recursive: true });

  const hasGit = fs.existsSync(path.join(claudeDir, '.git'));

  if (action === 'status') {
    if (!hasGit) {
      return {
        ok: true,
        initialized: false,
        remote: '',
        branch: '',
        dirty: false,
        log: '~/.claude is not yet linked to a git repository. Click "Pull & Apply" to link and sync.',
      };
    }
    const rem = runGit(['remote', 'get-url', 'origin'], claudeDir);
    const br = runGit(['branch', '--show-current'], claudeDir);
    const st = runGit(['status', '--short'], claudeDir);
    const remote = (rem.stdout || '').trim();
    const curBranch = (br.stdout || '').trim();
    const statusOut = (st.stdout || '').trim();
    log(`Repo:   ${remote || '(no origin)'}`);
    log(`Branch: ${curBranch || '(detached)'}`);
    log(statusOut ? `Changes:\n${statusOut}` : 'Working tree clean.');
    return {
      ok: true,
      initialized: true,
      remote,
      branch: curBranch,
      dirty: Boolean(statusOut),
      log: logs.join('\n'),
    };
  }

  if (!cleanRepo) {
    return { ok: false, log: 'Set a Git repository URL in Settings -> Setup Sync first.' };
  }

  if (action === 'pull') {
    if (!hasGit) {
      const tmpClone = path.join(os.tmpdir(), `orbit-setup-sync-${Date.now()}`);
      log(`Cloning ${cleanRepo} (branch: ${cleanBranch})...`);
      const cl = runGit(['clone', '--branch', cleanBranch, '--single-branch', cleanRepo, tmpClone], home);
      if (cl.status !== 0) {
        try { fs.rmSync(tmpClone, { recursive: true, force: true }); } catch {}
        return { ok: false, log: `${logs.join('\n')}\n${(cl.stderr || cl.stdout || 'git clone failed').trim()}` };
      }
      // Copy .git and tracked files into ~/.claude without wiping credentials/history/sessions
      const copyRecursive = (src, dst) => {
        fs.mkdirSync(dst, { recursive: true });
        for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
          const s = path.join(src, entry.name);
          const d = path.join(dst, entry.name);
          if (entry.isDirectory()) copyRecursive(s, d);
          else fs.copyFileSync(s, d);
        }
      };
      copyRecursive(tmpClone, claudeDir);
      try { fs.rmSync(tmpClone, { recursive: true, force: true }); } catch {}
      log('Linked ~/.claude to repository and applied files.');
    } else {
      const curRemote = (runGit(['remote', 'get-url', 'origin'], claudeDir).stdout || '').trim();
      if (curRemote !== cleanRepo) {
        log(`Updating origin remote -> ${cleanRepo}`);
        if (curRemote) runGit(['remote', 'set-url', 'origin', cleanRepo], claudeDir);
        else runGit(['remote', 'add', 'origin', cleanRepo], claudeDir);
      }
      log(`Fetching origin/${cleanBranch}...`);
      const ft = runGit(['fetch', 'origin', cleanBranch], claudeDir);
      if (ft.status !== 0) {
        return { ok: false, log: `${logs.join('\n')}\n${(ft.stderr || ft.stdout || 'git fetch failed').trim()}` };
      }
      const curBranch = (runGit(['branch', '--show-current'], claudeDir).stdout || '').trim();
      if (curBranch !== cleanBranch) {
        log(`Switching branch -> ${cleanBranch}`);
        const co = runGit(['checkout', '-B', cleanBranch, `origin/${cleanBranch}`], claudeDir);
        if (co.status !== 0) {
          return { ok: false, log: `${logs.join('\n')}\n${(co.stderr || co.stdout || 'git checkout failed').trim()}` };
        }
      } else {
        const pl = runGit(['pull', '--ff-only', 'origin', cleanBranch], claudeDir);
        if (pl.status !== 0) {
          return { ok: false, log: `${logs.join('\n')}\n${(pl.stderr || pl.stdout || 'git pull failed').trim()}` };
        }
        if ((pl.stdout || '').trim()) log(pl.stdout.trim());
      }
    }

    if (syncGemini) {
      const mirrored = mirrorClaudeToGemini();
      log(`Mirrored ${mirrored.copied} file(s) from ~/.claude -> ~/.gemini/config/plugins/claude-setup.`);
    }
    log('Pull & sync complete.');
    return { ok: true, log: logs.join('\n') };
  }

  if (action === 'push') {
    if (!hasGit) {
      return { ok: false, log: '~/.claude is not a git repo yet. Run "Pull & Apply" first to link it.' };
    }
    const curRemote = (runGit(['remote', 'get-url', 'origin'], claudeDir).stdout || '').trim();
    if (curRemote !== cleanRepo) {
      log(`Updating origin remote -> ${cleanRepo}`);
      if (curRemote) runGit(['remote', 'set-url', 'origin', cleanRepo], claudeDir);
      else runGit(['remote', 'add', 'origin', cleanRepo], claudeDir);
    }
    runGit(['add', '-A'], claudeDir);
    const diff = runGit(['diff', '--cached', '--quiet'], claudeDir);
    if (diff.status === 0) {
      log('No staged changes to commit.');
    } else {
      const msg = String(message || 'Sync Claude & Gemini setup from Orbit').trim();
      const cm = runGit(['commit', '-m', msg], claudeDir);
      if (cm.status !== 0) {
        return { ok: false, log: `${logs.join('\n')}\n${(cm.stderr || cm.stdout || 'git commit failed').trim()}` };
      }
      log((cm.stdout || 'Committed changes.').trim());
    }
    log(`Pushing to origin/${cleanBranch}...`);
    const ps = runGit(['push', '-u', 'origin', `HEAD:${cleanBranch}`], claudeDir);
    if (ps.status !== 0) {
      return { ok: false, log: `${logs.join('\n')}\n${(ps.stderr || ps.stdout || 'git push failed').trim()}` };
    }
    if ((ps.stderr || '').trim()) log(ps.stderr.trim());
    log('Push complete.');
    return { ok: true, log: logs.join('\n') };
  }

  return { ok: false, log: `Unknown sync action: ${action}` };
}

// Persistent ACP client manager
class AcpManager {
  constructor(agyBin) {
    this.agyBin = agyBin;
    this.proc = null;
    this.buffer = '';
    this.nextId = 1;
    this.pending = new Map(); // id -> { resolve, reject, timer }
    this.pendingPermissions = new Map(); // rpcId -> { sessionId, params, createdAt }
    this.sessions = new Map(); // sessionId -> { id, title, cwd, mode, model, createdAt, updatedAt, events[] }
    this.sessionsFile = path.join(os.homedir(), '.agy-pocket', 'sessions.json');
    this._saveTimer = null;
    this.initialized = false;
    this.agentInfo = null;
    this.agentCapabilities = null;
    this.clients = new Set(); // WebSocket clients
    this.stderrTail = [];
    this.lastAgyError = null;
    this.claudeClients = new Map(); // sessionId -> persistent Claude stream-json process state
    this._loadSessions();
  }

  shutdownAllClaude() {
    for (const [, client] of this.claudeClients) {
      try { client.proc?.kill('SIGTERM'); } catch {}
    }
    this.claudeClients.clear();
  }

  _loadSessions() {
    try {
      if (!fs.existsSync(this.sessionsFile)) return;
      const raw = fs.readFileSync(this.sessionsFile, 'utf8');
      const parsed = JSON.parse(raw);
      const list = Array.isArray(parsed?.sessions) ? parsed.sessions : Array.isArray(parsed) ? parsed : [];
      for (const s of list) {
        if (!s || !s.id) continue;
        this.sessions.set(s.id, {
          id: String(s.id),
          backend: s.backend === 'claude' ? 'claude' : 'agy',
          claudeSessionId: s.claudeSessionId || null,
          title: s.title || 'Session',
          cwd: s.cwd || config.workspaceRoot,
          mode: s.mode || 'auto',
          effort: s.effort || 'medium',
          availableModes: Array.isArray(s.availableModes) ? s.availableModes : [],
          model: s.model || '',
          availableModels: Array.isArray(s.availableModels) ? s.availableModels : [],
          usage: s.usage || null,
          createdAt: Number(s.createdAt) || Date.now(),
          updatedAt: Number(s.updatedAt) || Date.now(),
          events: Array.isArray(s.events) ? s.events.slice(-200) : [],
          _needsAgyLoad: s.backend !== 'claude',
        });
      }
      if (this.sessions.size > 0) {
        console.log(`[agy-pocket] restored ${this.sessions.size} saved session(s) from ${this.sessionsFile}`);
      }
    } catch (err) {
      console.error(`[agy-pocket] failed to load saved sessions: ${err?.message || err}`);
    }
  }

  _saveSessionsNow() {
    if (this._saveTimer) {
      clearTimeout(this._saveTimer);
      this._saveTimer = null;
    }
    try {
      fs.mkdirSync(path.dirname(this.sessionsFile), { recursive: true });
      const ordered = Array.from(this.sessions.values())
        .sort((a, b) => (b.updatedAt || 0) - (a.updatedAt || 0))
        .slice(0, 100)
        .map(({ _needsAgyLoad, ...s }) => ({
          ...s,
          events: Array.isArray(s.events) ? s.events.slice(-200) : [],
        }));
      const tmp = `${this.sessionsFile}.tmp`;
      fs.writeFileSync(tmp, JSON.stringify({ version: 1, savedAt: Date.now(), sessions: ordered }, null, 2), 'utf8');
      fs.renameSync(tmp, this.sessionsFile);
    } catch (err) {
      console.error(`[agy-pocket] failed to save sessions: ${err?.message || err}`);
    }
  }

  _scheduleSaveSessions() {
    if (this._saveTimer) return;
    this._saveTimer = setTimeout(() => {
      this._saveTimer = null;
      this._saveSessionsNow();
    }, 300);
  }

  _classifyAgyError(message, stderrText = '') {
    const combined = `${message}\n${stderrText}`.toLowerCase();
    let hint = 'Check ~/.agy-pocket/bridge.log in Termux or run `agy acp --help` manually to inspect.';
    if (combined.includes('enoent') || combined.includes('not found')) {
      hint = 'The `agy` binary was not found on PATH. Install it in Termux and restart ~/.agy-pocket/start-bridge.sh.';
    } else if (combined.includes('ld-linux') || combined.includes('glibc')) {
      hint = 'Missing Termux glibc loader. Install glibc via Termux pacman (`gpkg` repo) and re-run the agy installer.';
    } else if (combined.includes('login') || combined.includes('unauth') || combined.includes('credential')) {
      hint = 'Antigravity is not authenticated. Run `agy acp --login` inside Termux, then retry.';
    }
    return {
      message,
      stderr: stderrText.trim().slice(-600),
      hint,
      timestamp: Date.now(),
    };
  }

  broadcast(payload) {
    const raw = JSON.stringify(payload);
    for (const ws of this.clients) {
      if (ws.readyState === 1) ws.send(raw);
    }
  }

  async ensureStarted() {
    if (this.proc && !this.proc.killed && this.initialized) return;
    if (this.proc && !this.proc.killed) {
      await this.initialize();
      return;
    }

    this.initialized = false;
    this.stderrTail = [];
    const proc = spawn(this.agyBin, ['acp', '--stdio'], {
      stdio: ['pipe', 'pipe', 'pipe'],
      env: { ...process.env },
    });
    this.proc = proc;

    proc.stdout.setEncoding('utf8');
    proc.stdout.on('data', (chunk) => this._onStdout(chunk));

    proc.stderr.setEncoding('utf8');
    proc.stderr.on('data', (chunk) => {
      const line = chunk.trim();
      if (line) {
        this.stderrTail.push(line);
        if (this.stderrTail.length > 15) this.stderrTail.shift();
        this.broadcast({ type: 'bridge:log', level: 'stderr', text: line });
      }
    });

    proc.on('error', (err) => {
      const agyErr = this._classifyAgyError(
        `Failed to start '${this.agyBin} acp': ${err.message}`,
        this.stderrTail.join('\n')
      );
      this.lastAgyError = agyErr;
      this.broadcast({ type: 'bridge:agy_error', error: agyErr });
      this.broadcast({
        type: 'bridge:error',
        message: agyErr.message,
      });
      this._rejectAll(err);
      this.proc = null;
      this.initialized = false;
    });

    proc.on('exit', (code, signal) => {
      if (code !== 0) {
        const agyErr = this._classifyAgyError(
          `'${this.agyBin} acp' exited unexpectedly (code ${code ?? signal})`,
          this.stderrTail.join('\n')
        );
        this.lastAgyError = agyErr;
        this.broadcast({ type: 'bridge:agy_error', error: agyErr });
      }
      this.broadcast({
        type: 'bridge:status',
        acpRunning: false,
        exitCode: code,
        signal,
      });
      this._rejectAll(new Error(`agy acp exited (${code ?? signal})`));
      this.proc = null;
      this.initialized = false;
    });

    await this.initialize();
    this.lastAgyError = null;
    this.broadcast({ type: 'bridge:agy_error', error: null });
    this.broadcast({
      type: 'bridge:status',
      acpRunning: true,
      agentInfo: this.agentInfo,
      capabilities: this.agentCapabilities,
    });
  }

  _rejectAll(err) {
    for (const [, p] of this.pending) {
      clearTimeout(p.timer);
      p.reject(err);
    }
    this.pending.clear();
  }

  _onStdout(chunk) {
    this.buffer += chunk;
    let idx;
    while ((idx = this.buffer.indexOf('\n')) !== -1) {
      const line = this.buffer.slice(0, idx).trim();
      this.buffer = this.buffer.slice(idx + 1);
      if (!line) continue;
      try {
        const msg = JSON.parse(line);
        this._handleRpcMessage(msg);
      } catch {
        this.broadcast({ type: 'bridge:log', level: 'stdout', text: line });
      }
    }
  }

  _handleRpcMessage(msg) {
    // Response to our request
    if (msg.id !== undefined && !msg.method) {
      const entry = this.pending.get(msg.id);
      if (entry) {
        clearTimeout(entry.timer);
        this.pending.delete(msg.id);
        if (msg.error) entry.reject(new Error(msg.error.message || JSON.stringify(msg.error)));
        else entry.resolve(msg.result);
      }
      return;
    }

    // Server-initiated request (e.g. session/request_permission)
    if (msg.id !== undefined && msg.method) {
      if (msg.method === 'session/request_permission') {
        const perm = {
          rpcId: msg.id,
          sessionId: msg.params?.sessionId || '',
          toolCall: msg.params?.toolCall || {},
          options: msg.params?.options || [],
          createdAt: Date.now(),
        };
        this.pendingPermissions.set(String(msg.id), perm);
        this.broadcast({ type: 'acp:permission_request', permission: perm });
        return;
      }
      // Unsupported client capability request -> polite JSON-RPC error
      this._sendRaw({
        jsonrpc: '2.0',
        id: msg.id,
        error: { code: -32601, message: `Method not implemented by agy-pocket bridge: ${msg.method}` },
      });
      return;
    }

    // Notification (e.g. session/update)
    if (msg.method === 'session/update') {
      const sessionId = msg.params?.sessionId;
      const update = msg.params?.update || msg.params;
      if (sessionId && this.sessions.has(sessionId)) {
        const s = this.sessions.get(sessionId);
        s.updatedAt = Date.now();
        s.events.push({ ts: Date.now(), update });
        if (s.events.length > 1500) s.events.shift();
        this._scheduleSaveSessions();
      }
      this.broadcast({ type: 'acp:update', sessionId, update });
    } else if (msg.method) {
      this.broadcast({ type: 'acp:notification', method: msg.method, params: msg.params });
    }
  }

  _sendRaw(obj) {
    if (!this.proc || !this.proc.stdin.writable) {
      throw new Error('agy acp process is not running');
    }
    this.proc.stdin.write(JSON.stringify(obj) + '\n');
  }

  request(method, params = {}, timeoutMs = 120000) {
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`ACP request '${method}' timed out after ${timeoutMs}ms`));
      }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      try {
        this._sendRaw({ jsonrpc: '2.0', id, method, params });
      } catch (err) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(err);
      }
    });
  }

  async initialize() {
    const res = await this.request('initialize', {
      protocolVersion: 1,
      clientCapabilities: {
        fs: { readTextFile: false, writeTextFile: false },
        terminal: false,
      },
      clientInfo: { name: 'agy-pocket', version: '0.1.0' },
    }, 15000);
    this.initialized = true;
    this.agentInfo = res?.agentInfo || { name: 'Antigravity', version: '2.0' };
    this.agentCapabilities = res?.agentCapabilities || {};
    return res;
  }

  async createSession({ cwd, title, backend = 'agy', mode = 'auto', model = '', effort = 'medium' }) {
    const resolvedCwd = cwd && fs.existsSync(cwd) ? cwd : config.workspaceRoot;

    if (backend === 'claude') {
      const sessionId = `claude-${crypto.randomUUID()}`;
      const session = {
        id: sessionId,
        backend: 'claude',
        claudeSessionId: null,
        title: title || path.basename(resolvedCwd) || 'Claude session',
        cwd: resolvedCwd,
        mode: mode || 'auto',
        effort: effort || 'medium',
        availableModes: [
          { id: 'auto', name: 'Auto' },
          { id: 'accept-edits', name: 'Accept edits' },
          { id: 'plan', name: 'Plan' },
        ],
        model: model || 'sonnet',
        availableModels: [
          { id: 'sonnet', name: 'Claude Sonnet' },
          { id: 'opus', name: 'Claude Opus' },
          { id: 'haiku', name: 'Claude Haiku' },
        ],
        usage: null,
        createdAt: Date.now(),
        updatedAt: Date.now(),
        events: [],
      };
      this.sessions.set(sessionId, session);
      this._saveSessionsNow();
      this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });
      return session;
    }

    await this.ensureStarted();
    const res = await this.request('session/new', {
      cwd: resolvedCwd,
      mcpServers: [],
    }, 30000);
    const sessionId = res?.sessionId || crypto.randomUUID();
    const session = {
      id: sessionId,
      backend: 'agy',
      title: title || path.basename(resolvedCwd) || 'New session',
      cwd: resolvedCwd,
      mode: res?.modes?.currentModeId || mode || 'auto',
      effort: effort || 'medium',
      availableModes: res?.modes?.availableModes || [],
      model: model || res?.models?.currentModelId || '',
      availableModels: res?.models?.availableModels || [],
      usage: null,
      createdAt: Date.now(),
      updatedAt: Date.now(),
      events: [],
    };
    this.sessions.set(sessionId, session);
    this._saveSessionsNow();
    this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });
    return session;
  }

  _sendClaudeJson(client, obj) {
    if (!client?.proc || !client.proc.stdin?.writable) {
      throw new Error('Claude Code stdin is closed');
    }
    client.proc.stdin.write(JSON.stringify(obj) + '\n');
  }

  _ensureClaudeClient(session) {
    const existing = this.claudeClients.get(session.id);
    if (existing && existing.alive && existing.proc && !existing.proc.killed && existing.proc.stdin?.writable) {
      return existing;
    }

    const args = [
      '-p',
      '--verbose',
      '--input-format', 'stream-json',
      '--output-format', 'stream-json',
      '--include-partial-messages',
      ...detectClaudePermArgs(),
    ];
    if (session.claudeSessionId) {
      args.push('--resume', session.claudeSessionId);
    }
    if (session.model) {
      args.push('--model', session.model);
    }
    if (session.effort && session.effort !== 'medium') {
      args.push('--effort', session.effort);
    }
    const permMode = mapClaudePermissionMode(session.mode);
    if (permMode && permMode !== 'default') {
      args.push('--permission-mode', permMode);
    }

    const proc = spawn(config.claudeBin, args, {
      cwd: session.cwd,
      stdio: ['pipe', 'pipe', 'pipe'],
      env: { ...process.env, DISABLE_AUTOUPDATER: '1' },
    });

    const client = {
      sessionId: session.id,
      proc,
      buf: '',
      stderrTail: [],
      sawStreamDeltas: false,
      nextReqId: 1,
      pendingTurn: null,
      alive: true,
    };
    this.claudeClients.set(session.id, client);

    const pushClaudeUpdate = (update) => {
      session.updatedAt = Date.now();
      session.events.push({ ts: Date.now(), update });
      if (session.events.length > 1500) session.events.shift();
      this._scheduleSaveSessions();
      this.broadcast({ type: 'acp:update', sessionId: session.id, update });
    };

    proc.stdout.setEncoding('utf8');
    proc.stdout.on('data', (chunk) => {
      client.buf += chunk;
      let idx;
      while ((idx = client.buf.indexOf('\n')) !== -1) {
        const line = client.buf.slice(0, idx).trim();
        client.buf = client.buf.slice(idx + 1);
        if (!line) continue;
        let ev;
        try {
          ev = JSON.parse(line);
        } catch {
          continue;
        }

        if (ev.session_id && session.claudeSessionId !== ev.session_id) {
          session.claudeSessionId = ev.session_id;
          this._saveSessionsNow();
        }

        if (ev.type === 'system' && ev.subtype === 'init') {
          if (ev.model) session.model = ev.model;
          if (ev.permissionMode) session.mode = ev.permissionMode;
          this._saveSessionsNow();
          continue;
        }

        if (ev.type === 'stream_event') {
          const inner = ev.event;
          if (inner?.type === 'content_block_delta' && inner.delta) {
            if (inner.delta.type === 'text_delta' && inner.delta.text) {
              client.sawStreamDeltas = true;
              pushClaudeUpdate({ sessionUpdate: 'agent_message_chunk', content: { text: inner.delta.text } });
            } else if (inner.delta.type === 'thinking_delta' && inner.delta.thinking) {
              client.sawStreamDeltas = true;
              pushClaudeUpdate({ sessionUpdate: 'agent_thought_chunk', content: { text: inner.delta.thinking } });
            }
          }
          continue;
        }

        if (ev.type === 'assistant' && Array.isArray(ev.message?.content)) {
          const streamed = client.sawStreamDeltas;
          client.sawStreamDeltas = false;
          for (const block of ev.message.content) {
            if (block.type === 'text' && block.text && !streamed) {
              pushClaudeUpdate({ sessionUpdate: 'agent_message_chunk', content: { text: block.text } });
            } else if (block.type === 'thinking' && block.thinking && !streamed) {
              pushClaudeUpdate({ sessionUpdate: 'agent_thought_chunk', content: { text: block.thinking } });
            } else if (block.type === 'tool_use') {
              if (block.name === 'TodoWrite' && Array.isArray(block.input?.todos)) {
                pushClaudeUpdate({
                  sessionUpdate: 'plan',
                  entries: block.input.todos.map((t) => ({
                    content: t.content || t.title || 'Step',
                    status: t.status || 'pending',
                  })),
                });
              }
              pushClaudeUpdate({
                sessionUpdate: 'tool_call',
                toolCallId: block.id || String(Date.now()),
                title: block.name || 'Tool call',
                status: 'in_progress',
                rawInput: block.input,
              });
            }
          }
          continue;
        }

        if (ev.type === 'user' && Array.isArray(ev.message?.content)) {
          for (const block of ev.message.content) {
            if (block.type === 'tool_result' && block.tool_use_id) {
              pushClaudeUpdate({
                sessionUpdate: 'tool_call_update',
                toolCallId: block.tool_use_id,
                status: block.is_error ? 'failed' : 'completed',
                rawOutput: block.content,
              });
            }
          }
          continue;
        }

        if (ev.type === 'control_request' && ev.request?.subtype === 'can_use_tool') {
          const reqId = ev.request_id || `claude_req_${Date.now()}`;
          const toolName = ev.request.tool_name || 'Tool';
          const inputVal = ev.request.input || {};
          const summary = inputVal.command || inputVal.file_path || inputVal.path || toolName;
          const perm = {
            rpcId: reqId,
            sessionId: session.id,
            backend: 'claude',
            rawInputObj: inputVal,
            toolCall: {
              toolCallId: toolName,
              title: `${toolName}: ${summary}`,
              rawInput: inputVal,
            },
            options: [
              { optionId: 'allow_once', name: 'Allow once', kind: 'allow_once' },
              { optionId: 'allow_always', name: 'Always allow', kind: 'allow_always' },
              { optionId: 'reject_once', name: 'Deny', kind: 'reject_once' },
            ],
            createdAt: Date.now(),
          };
          this.pendingPermissions.set(String(reqId), perm);
          this.broadcast({ type: 'acp:permission_request', permission: perm });
          continue;
        }

        if (ev.type === 'result') {
          client.sawStreamDeltas = false;
          const u = ev.usage || {};
          const modelEntries = ev.modelUsage ? Object.values(ev.modelUsage) : [];
          const firstModel = modelEntries[0] || {};
          const usage = {
            inputTokens: (u.input_tokens || 0) + (u.cache_read_input_tokens || 0) + (u.cache_creation_input_tokens || 0),
            outputTokens: u.output_tokens || 0,
            cacheReadTokens: u.cache_read_input_tokens || 0,
            costUsd: typeof ev.total_cost_usd === 'number' ? ev.total_cost_usd : null,
            contextWindow: firstModel.contextWindow || null,
            durationMs: ev.duration_ms || null,
          };
          session.usage = usage;
          this._saveSessionsNow();
          this.broadcast({ type: 'session:usage', sessionId: session.id, usage });
          scanUsageLimits(true)
            .then((limits) => this.broadcast({ type: 'usage:limits', limits }))
            .catch(() => {});

          const isErr = Boolean(ev.is_error);
          this.broadcast({
            type: 'acp:prompt_finished',
            sessionId: session.id,
            stopReason: isErr ? 'error' : 'end_turn',
          });
          if (client.pendingTurn) {
            const turn = client.pendingTurn;
            client.pendingTurn = null;
            if (isErr) {
              const errMsg = String(ev.result || client.stderrTail.join('\n') || 'Claude turn failed');
              if (/\/login|invalid api key|not logged in|authenticat|oauth/i.test(errMsg)) {
                turn.reject(new Error(`${errMsg}\n\nClaude Code isn't signed in. Type /login (opens the TUI tab) to sign in, then retry.`));
              } else {
                turn.reject(new Error(errMsg));
              }
            } else {
              turn.resolve({ stopReason: 'end_turn' });
            }
          }
        }
      }
    });

    proc.stderr.setEncoding('utf8');
    proc.stderr.on('data', (chunk) => {
      const line = chunk.trim();
      if (line) {
        client.stderrTail.push(line);
        if (client.stderrTail.length > 20) client.stderrTail.shift();
      }
    });

    proc.on('error', (err) => {
      client.alive = false;
      this.claudeClients.delete(session.id);
      const stderrText = client.stderrTail.join('\n');
      const claudeErr = buildClaudeError({ available: false, errorMessage: err.message, stderr: stderrText });
      this.broadcast({ type: 'bridge:claude_error', error: claudeErr });
      this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: 'error' });
      if (client.pendingTurn) {
        const turn = client.pendingTurn;
        client.pendingTurn = null;
        turn.reject(new Error(`Failed to run '${config.claudeBin}': ${err.message}`));
      }
    });

    proc.on('close', (code) => {
      client.alive = false;
      if (this.claudeClients.get(session.id) === client) {
        this.claudeClients.delete(session.id);
      }
      const stderrText = client.stderrTail.join('\n').trim();
      if (client.pendingTurn) {
        const turn = client.pendingTurn;
        client.pendingTurn = null;
        this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: code === 0 ? 'end_turn' : 'error' });
        if (code === 0) {
          turn.resolve({ stopReason: 'end_turn' });
        } else {
          const errText = stderrText || `claude exited with code ${code}`;
          if (/native binary|enoent|not found/i.test(errText)) {
            this.broadcast({
              type: 'bridge:claude_error',
              error: buildClaudeError({ available: false, errorMessage: errText, stderr: stderrText }),
            });
          }
          if (/\/login|invalid api key|not logged in|authenticat|oauth/i.test(errText)) {
            turn.reject(new Error(`${errText}\n\nClaude Code isn't signed in. Type /login (opens the TUI tab) to sign in, then retry.`));
          } else {
            turn.reject(new Error(errText));
          }
        }
      }
    });

    return client;
  }

  async _sendClaudePrompt(session, text) {
    const client = this._ensureClaudeClient(session);
    client.sawStreamDeltas = false;
    client.stderrTail = [];
    this.broadcast({ type: 'acp:prompt_started', sessionId: session.id, text });

    return new Promise((resolve, reject) => {
      client.pendingTurn = { resolve, reject };
      try {
        this._sendClaudeJson(client, {
          type: 'user',
          message: {
            role: 'user',
            content: text,
          },
        });
      } catch (err) {
        client.pendingTurn = null;
        this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: 'error' });
        reject(err);
      }
    });
  }

  async sendPrompt({ sessionId, text, backend = 'agy' }) {
    let session = this.sessions.get(sessionId);
    if (!session) {
      session = await this.createSession({ cwd: config.workspaceRoot, backend });
      sessionId = session.id;
    }
    if (session.title === path.basename(session.cwd) || session.title === 'New session' || session.title === 'Claude session') {
      session.title = text.slice(0, 48).replace(/\s+/g, ' ').trim() || session.title;
    }
    session.updatedAt = Date.now();
    session.events.push({ ts: Date.now(), update: { sessionUpdate: 'user_message', content: { text } } });
    if (session.events.length > 1500) session.events.shift();
    this._saveSessionsNow();
    this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });

    if (session.backend === 'claude') {
      return this._sendClaudePrompt(session, text);
    }

    await this.ensureStarted();
    if (session._needsAgyLoad) {
      try {
        await this.request('session/load', { sessionId, cwd: session.cwd, mcpServers: [] }, 30000);
      } catch {
        // Fallback: start a fresh ACP session under the existing metadata if agy doesn't recognize the old ID
        const fresh = await this.request('session/new', { cwd: session.cwd, mcpServers: [] }, 30000);
        if (fresh?.sessionId && fresh.sessionId !== sessionId) {
          this.sessions.delete(sessionId);
          session.id = fresh.sessionId;
          sessionId = fresh.sessionId;
          this.sessions.set(sessionId, session);
          this._saveSessionsNow();
          this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });
        }
      }
      session._needsAgyLoad = false;
    }
    this.broadcast({ type: 'acp:prompt_started', sessionId, text });
    const res = await this.request('session/prompt', {
      sessionId,
      prompt: [{ type: 'text', text }],
    }, 600000);
    this._saveSessionsNow();
    this.broadcast({ type: 'acp:prompt_finished', sessionId, stopReason: res?.stopReason || 'end_turn' });
    scanUsageLimits(false)
      .then((limits) => this.broadcast({ type: 'usage:limits', limits }))
      .catch(() => {});
    return res;
  }

  async cancelPrompt(sessionId) {
    const client = this.claudeClients.get(sessionId);
    if (client && client.alive) {
      try {
        const id = client.nextReqId++;
        this._sendClaudeJson(client, {
          type: 'control_request',
          request_id: `req_${id}`,
          request: { subtype: 'interrupt' },
        });
      } catch {
        try { client.proc?.kill('SIGTERM'); } catch {}
        this.claudeClients.delete(sessionId);
      }
      return;
    }
    if (!this.proc) return;
    this._sendRaw({ jsonrpc: '2.0', method: 'session/cancel', params: { sessionId } });
  }

  async setMode(sessionId, modeId, backend = 'agy') {
    const s = this.sessions.get(sessionId);
    const effectiveBackend = s?.backend || backend;
    if (effectiveBackend === 'claude') {
      if (s) s.mode = modeId;
      const client = this.claudeClients.get(sessionId);
      if (client && client.alive) {
        try {
          const id = client.nextReqId++;
          this._sendClaudeJson(client, {
            type: 'control_request',
            request_id: `req_${id}`,
            request: { subtype: 'set_permission_mode', mode: mapClaudePermissionMode(modeId) },
          });
        } catch {}
      }
      this._saveSessionsNow();
      this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });
      return { ok: true };
    }
    await this.ensureStarted();
    const res = await this.request('session/set_mode', { sessionId, modeId }, 15000);
    if (s) s.mode = modeId;
    this._saveSessionsNow();
    this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });
    return res;
  }

  async setModel(sessionId, modelId, backend = 'agy') {
    const s = this.sessions.get(sessionId);
    const effectiveBackend = s?.backend || backend;
    if (effectiveBackend === 'claude') {
      if (s) s.model = modelId;
      const client = this.claudeClients.get(sessionId);
      if (client && client.alive) {
        try {
          const id = client.nextReqId++;
          this._sendClaudeJson(client, {
            type: 'control_request',
            request_id: `req_${id}`,
            request: { subtype: 'set_model', model: modelId },
          });
        } catch {}
      }
      this._saveSessionsNow();
      this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });
      return { ok: true };
    }
    await this.ensureStarted();
    const res = await this.request('session/set_model', { sessionId, modelId }, 15000);
    if (s) s.model = modelId;
    this._saveSessionsNow();
    this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });
    return res;
  }

  async setEffort(sessionId, effort) {
    const s = this.sessions.get(sessionId);
    if (s) s.effort = effort;
    this._saveSessionsNow();
    this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });
    return { ok: true };
  }

  respondPermission(rpcId, optionId, cancelled = false) {
    const key = String(rpcId);
    const perm = this.pendingPermissions.get(key);
    if (!perm) return false;
    this.pendingPermissions.delete(key);

    if (perm.backend === 'claude') {
      const client = this.claudeClients.get(perm.sessionId);
      const allow = !cancelled && (optionId === 'allow_once' || optionId === 'allow_always');
      if (client && client.alive) {
        try {
          this._sendClaudeJson(client, {
            type: 'control_response',
            response: {
              subtype: 'success',
              request_id: String(perm.rpcId),
              response: allow
                ? { behavior: 'allow', updatedInput: perm.rawInputObj || {} }
                : { behavior: 'deny', message: 'Denied by user in Orbit' },
            },
          });
        } catch {}
      }
      this.broadcast({ type: 'acp:permission_resolved', rpcId: perm.rpcId, outcome: allow ? 'allowed' : 'denied' });
      return true;
    }

    const outcome = cancelled
      ? { outcome: 'cancelled' }
      : { outcome: 'selected', optionId };
    this._sendRaw({
      jsonrpc: '2.0',
      id: perm.rpcId,
      result: { outcome },
    });
    this.broadcast({ type: 'acp:permission_resolved', rpcId: perm.rpcId, outcome });
    return true;
  }

  listSessions() {
    return Array.from(this.sessions.values())
      .map(({ events, _needsAgyLoad, ...meta }) => ({ ...meta, eventCount: events.length }))
      .sort((a, b) => b.updatedAt - a.updatedAt);
  }
}

const acp = new AcpManager(config.agyBin);

// Auth helper
function isAuthorized(req) {
  if (!config.token) return true;
  const auth = req.headers.authorization || '';
  if (auth === `Bearer ${config.token}`) return true;
  try {
    const u = new URL(req.url, `http://${req.headers.host || 'localhost'}`);
    if (u.searchParams.get('token') === config.token) return true;
  } catch {}
  return false;
}

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.htm': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.ts': 'text/plain; charset=utf-8',
  '.tsx': 'text/plain; charset=utf-8',
  '.jsx': 'text/plain; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.md': 'text/markdown; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8',
  '.py': 'text/x-python; charset=utf-8',
  '.rs': 'text/plain; charset=utf-8',
  '.sh': 'text/x-shellscript; charset=utf-8',
  '.ps1': 'text/plain; charset=utf-8',
  '.yaml': 'text/yaml; charset=utf-8',
  '.yml': 'text/yaml; charset=utf-8',
  '.toml': 'text/plain; charset=utf-8',
  '.xml': 'application/xml; charset=utf-8',
  '.csv': 'text/csv; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.gif': 'image/gif',
  '.webp': 'image/webp',
  '.ico': 'image/x-icon',
  '.pdf': 'application/pdf',
  '.mp3': 'audio/mpeg',
  '.wav': 'audio/wav',
  '.ogg': 'audio/ogg',
  '.mp4': 'video/mp4',
  '.zip': 'application/zip',
  '.webmanifest': 'application/manifest+json',
};

function resolveUserFilePath(rawPath, cwd) {
  let p = String(rawPath || '').trim();
  if (!p) return '';
  if (p.startsWith('file://')) {
    try {
      p = fileURLToPath(p.split('#')[0]);
    } catch {
      p = p.replace(/^file:\/+/i, process.platform === 'win32' ? '' : '/').split('#')[0];
    }
  } else {
    p = p.split('#')[0];
  }
  if (p === '~' || p.startsWith('~/') || p.startsWith('~\\')) {
    p = path.join(os.homedir(), p.slice(2));
  }
  if (!path.isAbsolute(p)) {
    p = path.resolve(cwd || config.workspaceRoot, p);
  }
  return p;
}

const server = http.createServer((req, res) => {
  res.setHeader('Access-Control-Allow-Origin', '*');
  res.setHeader('Access-Control-Allow-Headers', 'Authorization, Content-Type');
  res.setHeader('Access-Control-Allow-Methods', 'GET, POST, OPTIONS');

  if (req.method === 'OPTIONS') {
    res.writeHead(204);
    res.end();
    return;
  }

  const u = new URL(req.url || '/', `http://${req.headers.host || 'localhost'}`);

  if (u.pathname === '/health') {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({
      ok: true,
      name: 'agy-pocket-bridge',
      version: '0.1.0',
      host: os.hostname(),
      platform: process.platform,
      arch: process.arch,
      agyBin: config.agyBin,
      agyAvailable,
      acpRunning: Boolean(acp.proc && acp.initialized),
      workspaceRoot: config.workspaceRoot,
      authRequired: Boolean(config.token),
      sessionCount: acp.sessions.size,
    }));
    return;
  }

  if (u.pathname.startsWith('/api/')) {
    if (!isAuthorized(req)) {
      res.writeHead(401, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ error: 'Unauthorized: invalid or missing bridge token' }));
      return;
    }

    if (u.pathname === '/api/sessions') {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ sessions: acp.listSessions() }));
      return;
    }

    if (u.pathname === '/api/file') {
      const rawPath = u.searchParams.get('path') || '';
      const cwdParam = u.searchParams.get('cwd') || config.workspaceRoot;
      const full = resolveUserFilePath(rawPath, cwdParam);
      if (!full || !fs.existsSync(full) || !fs.statSync(full).isFile()) {
        res.writeHead(404, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ error: `File not found: ${rawPath}` }));
        return;
      }
      const ext = path.extname(full).toLowerCase();
      const mime = MIME[ext] || 'text/plain; charset=utf-8';
      const baseName = path.basename(full).replace(/"/g, '');
      res.writeHead(200, {
        'Content-Type': mime,
        'Content-Disposition': `inline; filename="${baseName}"`,
      });
      fs.createReadStream(full).pipe(res);
      return;
    }

    if (u.pathname === '/api/workspaces') {
      const root = u.searchParams.get('root') || config.workspaceRoot;
      let dirs = [];
      try {
        dirs = fs.readdirSync(root, { withFileTypes: true })
          .filter((d) => d.isDirectory() && !d.name.startsWith('.'))
          .slice(0, 60)
          .map((d) => ({ name: d.name, path: path.join(root, d.name) }));
      } catch {}
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ root, dirs }));
      return;
    }

    res.writeHead(404, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ error: 'Not found' }));
    return;
  }

  // Static web UI from ../web/dist
  if (fs.existsSync(WEB_DIST)) {
    let rel = u.pathname === '/' ? '/index.html' : u.pathname;
    const safePath = path.normalize(rel).replace(/^(\.\.[/\\])+/, '');
    let full = path.join(WEB_DIST, safePath);
    if (!fs.existsSync(full) || fs.statSync(full).isDirectory()) {
      full = path.join(WEB_DIST, 'index.html');
    }
    const ext = path.extname(full);
    res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
    fs.createReadStream(full).pipe(res);
    return;
  }

  res.writeHead(200, { 'Content-Type': 'text/plain' });
  res.end('agy-pocket bridge is running. Build web/ first or open the Android app.');
});

// WebSocket servers: /ws (ACP structured) and /ws/tui (Raw TUI PTY)
const wssAcp = new WebSocketServer({ noServer: true });
const wssTui = new WebSocketServer({ noServer: true });

server.on('upgrade', (req, socket, head) => {
  if (!isAuthorized(req)) {
    socket.write('HTTP/1.1 401 Unauthorized\r\n\r\n');
    socket.destroy();
    return;
  }
  const u = new URL(req.url || '/', `http://${req.headers.host || 'localhost'}`);
  if (u.pathname === '/ws') {
    wssAcp.handleUpgrade(req, socket, head, (ws) => wssAcp.emit('connection', ws, req));
  } else if (u.pathname === '/ws/tui') {
    wssTui.handleUpgrade(req, socket, head, (ws) => wssTui.emit('connection', ws, req));
  } else {
    socket.destroy();
  }
});

wssAcp.on('connection', (ws) => {
  acp.clients.add(ws);
  const agyStatus = checkCliStatus(config.agyBin, ['--help']);
  const claudeStatus = checkCliStatus(config.claudeBin, ['--version']);
  const currentAvailable = agyStatus.available;
  const claudeAvailable = claudeStatus.available;
  const initialAgyError =
    acp.lastAgyError ||
    (!currentAvailable
      ? acp._classifyAgyError(agyStatus.errorMessage || `'${config.agyBin}' was not found on PATH (ENOENT)`, agyStatus.stderr)
      : null);
  const initialClaudeError = buildClaudeError(claudeStatus);
  ws.send(JSON.stringify({
    type: 'bridge:hello',
    host: os.hostname(),
    platform: process.platform,
    agyAvailable: currentAvailable,
    claudeAvailable,
    agyError: initialAgyError,
    claudeError: initialClaudeError,
    acpRunning: Boolean(acp.proc && acp.initialized),
    workspaceRoot: config.workspaceRoot,
    sessions: acp.listSessions(),
    pendingPermissions: Array.from(acp.pendingPermissions.values()),
    usageLimits: lastLimitsSnapshot,
    availableModelsByBackend: {
      agy: currentAvailable ? cachedAgyModels : [],
      claude: claudeAvailable ? CLAUDE_DEFAULT_MODELS : [],
    },
  }));
  if (currentAvailable) {
    fetchAgyModels(false)
      .then((models) => {
        if (models.length > 0 && ws.readyState === 1) {
          ws.send(JSON.stringify({ type: 'models:list', backend: 'agy', models }));
        }
      })
      .catch(() => {});
  }
  scanUsageLimits(false)
    .then((limits) => {
      if (ws.readyState === 1) ws.send(JSON.stringify({ type: 'usage:limits', limits }));
    })
    .catch(() => {});

  ws.on('message', async (raw) => {
    let msg;
    try {
      msg = JSON.parse(raw.toString('utf8'));
    } catch {
      return;
    }
    const reqId = msg.reqId;
    const reply = (payload) => {
      if (ws.readyState === 1) ws.send(JSON.stringify({ reqId, ...payload }));
    };

    try {
      switch (msg.type) {
        case 'session:new': {
          const session = await acp.createSession({
            cwd: msg.cwd,
            title: msg.title,
            backend: msg.backend || 'agy',
            mode: msg.mode,
            model: msg.model,
            effort: msg.effort,
          });
          reply({ type: 'session:created', session });
          break;
        }
        case 'session:prompt': {
          const res = await acp.sendPrompt({ sessionId: msg.sessionId, text: msg.text, backend: msg.backend || 'agy' });
          reply({ type: 'session:prompt_result', result: res });
          break;
        }
        case 'session:cancel': {
          await acp.cancelPrompt(msg.sessionId);
          reply({ type: 'session:cancelled', sessionId: msg.sessionId });
          break;
        }
        case 'session:set_mode': {
          await acp.setMode(msg.sessionId, msg.modeId, msg.backend || 'agy');
          reply({ type: 'session:mode_updated', modeId: msg.modeId });
          break;
        }
        case 'session:set_model': {
          await acp.setModel(msg.sessionId, msg.modelId, msg.backend || 'agy');
          reply({ type: 'session:model_updated', modelId: msg.modelId });
          break;
        }
        case 'session:set_effort': {
          await acp.setEffort(msg.sessionId, msg.effort);
          reply({ type: 'session:effort_updated', effort: msg.effort });
          break;
        }
        case 'permission:respond': {
          const ok = acp.respondPermission(msg.rpcId, msg.optionId, Boolean(msg.cancelled));
          reply({ type: 'permission:ack', ok });
          break;
        }
        case 'session:history': {
          const s = acp.sessions.get(msg.sessionId);
          reply({ type: 'session:history', sessionId: msg.sessionId, events: s ? s.events : [] });
          break;
        }
        case 'usage:refresh': {
          const limits = await scanUsageLimits(true);
          acp.broadcast({ type: 'usage:limits', limits });
          reply({ type: 'usage:limits', limits });
          break;
        }
        case 'bridge:restart': {
          reply({ type: 'bridge:restarting' });
          acp.broadcast({ type: 'bridge:restarting' });
          const startScript = path.join(os.homedir(), '.agy-pocket', 'start-bridge.sh');
          setTimeout(() => {
            try { acp.proc?.kill('SIGTERM'); } catch {}
            acp.shutdownAllClaude();
            server.close(() => {});
            const bashBin = process.env.PREFIX
              ? path.join(process.env.PREFIX, 'bin', 'bash')
              : 'bash';
            if (process.platform !== 'win32' && fs.existsSync(startScript)) {
              const child = spawn(bashBin, [startScript, '--restart'], {
                detached: true,
                stdio: 'ignore',
              });
              child.unref();
            } else {
              const child = spawn(process.execPath, process.argv.slice(1), {
                detached: true,
                stdio: 'ignore',
              });
              child.unref();
            }
            process.exit(0);
          }, 250);
          break;
        }
        case 'bridge:run_setup': {
          if (process.platform === 'win32') {
            reply({ type: 'bridge:error', message: 'termux-setup.sh is only for Android Termux.' });
            break;
          }
          const candidates = [
            '/sdcard/agy-pocket-bridge/termux-setup.sh',
            path.join(__dirname, 'termux-setup.sh'),
          ];
          const setupScript = candidates.find((p) => fs.existsSync(p));
          if (!setupScript) {
            reply({
              type: 'bridge:error',
              message: 'termux-setup.sh not found in /sdcard/agy-pocket-bridge/ or ~/.agy-pocket/bridge/. Run it once in Termux first.',
            });
            break;
          }
          reply({ type: 'bridge:setup_started', script: setupScript });
          acp.broadcast({ type: 'bridge:restarting', reason: 'termux-setup' });
          setTimeout(() => {
            try { acp.proc?.kill('SIGTERM'); } catch {}
            acp.shutdownAllClaude();
            server.close(() => {});
            const bashBin = process.env.PREFIX
              ? path.join(process.env.PREFIX, 'bin', 'bash')
              : 'bash';
            const setupLog = path.join(os.homedir(), '.agy-pocket', 'setup.log');
            let outFd = 'ignore';
            try {
              fs.mkdirSync(path.dirname(setupLog), { recursive: true });
              outFd = fs.openSync(setupLog, 'w');
            } catch {}
            const child = spawn(bashBin, [setupScript], {
              detached: true,
              stdio: ['ignore', outFd, outFd],
              env: { ...process.env },
            });
            child.unref();
            process.exit(0);
          }, 250);
          break;
        }
        case 'setup:install_claude': {
          const script = path.join(__dirname, 'install-claude.sh');
          acp.broadcast({ type: 'setup:started', target: 'claude' });
          const cmd = process.platform === 'win32'
            ? ['npm', ['install', '-g', '@anthropic-ai/claude-code']]
            : ['bash', [script]];
          const proc = spawn(cmd[0], cmd[1], {
            stdio: ['ignore', 'pipe', 'pipe'],
            env: { ...process.env },
            shell: process.platform === 'win32',
          });
          const emitChunk = (chunk) => {
            const text = chunk.toString('utf8');
            if (text) acp.broadcast({ type: 'setup:log', text });
          };
          proc.stdout.on('data', emitChunk);
          proc.stderr.on('data', emitChunk);
          proc.on('close', (code) => {
            const ok = code === 0;
            const claudeStatus = checkCliStatus(config.claudeBin, ['--version']);
            const nowAvailable = claudeStatus.available;
            acp.broadcast({
              type: 'bridge:claude_error',
              error: ok && nowAvailable ? null : buildClaudeError(
                !nowAvailable ? claudeStatus : { available: false, errorMessage: `Claude Code install exited with code ${code}`, stderr: '' }
              ),
            });
            acp.broadcast({ type: 'setup:done', target: 'claude', ok: ok && nowAvailable, exitCode: code, claudeAvailable: nowAvailable });
          });
          reply({ type: 'setup:accepted' });
          break;
        }
        case 'setup:install_agy': {
          if (process.platform === 'win32') {
            reply({ type: 'bridge:error', message: 'Automated Termux glibc + agy setup is only for Android Termux.' });
            break;
          }
          const script = path.join(__dirname, 'install-agy.sh');
          if (!fs.existsSync(script)) {
            reply({ type: 'bridge:error', message: 'install-agy.sh not found in bridge directory.' });
            break;
          }
          acp.broadcast({ type: 'setup:started' });
          const proc = spawn('bash', [script], {
            stdio: ['ignore', 'pipe', 'pipe'],
            env: { ...process.env },
          });
          const emitChunk = (chunk) => {
            const text = chunk.toString('utf8');
            if (text) acp.broadcast({ type: 'setup:log', text });
          };
          proc.stdout.on('data', emitChunk);
          proc.stderr.on('data', emitChunk);
          proc.on('close', (code) => {
            const ok = code === 0;
            const nowAvailable = checkAgyAvailable(config.agyBin);
            if (ok && nowAvailable) {
              acp.lastAgyError = null;
              acp.broadcast({ type: 'bridge:agy_error', error: null });
              fetchAgyModels(true)
                .then((models) => {
                  if (models.length > 0) {
                    acp.broadcast({ type: 'models:list', backend: 'agy', models });
                  }
                })
                .catch(() => {});
            } else {
              const errObj = acp._classifyAgyError(`agy setup exited with code ${code}`);
              acp.lastAgyError = errObj;
              acp.broadcast({ type: 'bridge:agy_error', error: errObj });
            }
            acp.broadcast({ type: 'setup:done', ok, exitCode: code, agyAvailable: nowAvailable });
          });
          reply({ type: 'setup:accepted' });
          break;
        }
        case 'file:open': {
          const full = resolveUserFilePath(msg.path, msg.cwd || config.workspaceRoot);
          if (!full || !fs.existsSync(full)) {
            reply({ type: 'bridge:error', message: `File not found: ${msg.path}` });
            break;
          }
          if (process.platform === 'win32') {
            spawn('cmd.exe', ['/c', 'start', '', full], { detached: true, stdio: 'ignore' }).unref();
          } else {
            const opener = checkCliStatus('termux-open', ['--help']).available ? 'termux-open' : 'xdg-open';
            spawn(opener, [full], { detached: true, stdio: 'ignore' }).unref();
          }
          reply({ type: 'file:opened', path: full });
          break;
        }
        case 'cmd:exec': {
          const result = await runCapturedCommand({
            kind: msg.kind === 'agy' ? 'agy' : 'shell',
            command: msg.command || '',
            args: Array.isArray(msg.args) ? msg.args : [],
            cwd: msg.cwd || config.workspaceRoot,
            timeoutMs: Number(msg.timeoutMs) || 60000,
          });
          reply({ type: 'cmd:result', result });
          break;
        }
        case 'sync:status':
        case 'sync:pull':
        case 'sync:push': {
          const action = msg.type.split(':')[1];
          const res = syncSetupRepo({
            action,
            repoUrl: msg.repoUrl,
            branch: msg.branch,
            syncGemini: msg.syncGemini !== false,
            message: msg.message,
          });
          reply({ type: 'sync:result', action, ...res });
          break;
        }
        default:
          reply({ type: 'bridge:error', message: `Unknown message type: ${msg.type}` });
      }
    } catch (err) {
      reply({ type: 'bridge:error', message: err?.message || String(err) });
    }
  });

  ws.on('close', () => {
    acp.clients.delete(ws);
  });
});

// Raw TUI PTY WebSocket
wssTui.on('connection', (ws, req) => {
  const u = new URL(req.url || '/', `http://${req.headers.host || 'localhost'}`);
  const cwd = u.searchParams.get('cwd') || config.workspaceRoot;
  const cols = u.searchParams.get('cols') || '80';
  const rows = u.searchParams.get('rows') || '28';
  const backend = u.searchParams.get('backend') === 'claude' ? 'claude' : 'agy';
  const cmdKind = u.searchParams.get('cmd') || '';
  const fileParam = u.searchParams.get('file') || '';
  const tuiBin = backend === 'claude' ? config.claudeBin : config.agyBin;

  if (process.platform === 'win32') {
    ws.send(JSON.stringify({
      type: 'tui:output',
      data: Buffer.from(
        `\r\n\x1b[33m[Orbit]\x1b[0m Raw PTY TUI (${cmdKind === 'micro' ? 'micro' : tuiBin}) on Windows requires ConPTY (use Termux/Linux for native PTY, or open in the default app).\r\n`
      ).toString('base64'),
    }));
    return;
  }

  const helperPath = path.join(__dirname, 'pty-helper.py');
  let ptyArgs;
  if ((cmdKind === 'editor' || cmdKind === 'micro') && fileParam) {
    const resolvedFile = resolveUserFilePath(fileParam, cwd);
    const bashBin = process.env.PREFIX ? path.join(process.env.PREFIX, 'bin', 'bash') : 'bash';
    const editorLaunch = [
      '[ -f "$HOME/.profile" ] && . "$HOME/.profile" >/dev/null 2>&1 || true',
      '[ -f "$HOME/.bashrc" ] && . "$HOME/.bashrc" >/dev/null 2>&1 || true',
      'ED="${VISUAL:-${EDITOR:-}}"',
      'if [ -z "$ED" ]; then ED="$(git config --global core.editor 2>/dev/null || true)"; fi',
      'if [ -z "$ED" ]; then for cand in micro nano vim vi; do if command -v "$cand" >/dev/null 2>&1; then ED="$cand"; break; fi; done; fi',
      'if [ -z "$ED" ]; then echo "Installing micro editor..."; pkg install -y micro || apt-get install -y micro; ED="micro"; fi',
      'exec $ED "$1"',
    ].join('; ');
    ptyArgs = [helperPath, bashBin, '-c', editorLaunch, '--', resolvedFile];
  } else {
    ptyArgs = [helperPath, tuiBin];
  }
  const ptyProc = spawn('python3', ptyArgs, {
    stdio: ['pipe', 'pipe', 'pipe'],
    env: {
      ...process.env,
      DISABLE_AUTOUPDATER: '1',
      AGY_POCKET_CWD: cwd,
      AGY_POCKET_COLS: String(cols),
      AGY_POCKET_ROWS: String(rows),
    },
  });

  let buf = '';
  ptyProc.stdout.setEncoding('utf8');
  ptyProc.stdout.on('data', (chunk) => {
    buf += chunk;
    let idx;
    while ((idx = buf.indexOf('\n')) !== -1) {
      const line = buf.slice(0, idx).trim();
      buf = buf.slice(idx + 1);
      if (!line) continue;
      try {
        const parsed = JSON.parse(line);
        if (ws.readyState === 1) {
          ws.send(JSON.stringify({ type: `tui:${parsed.type}`, ...parsed }));
        }
      } catch {}
    }
  });

  ptyProc.stderr.setEncoding('utf8');
  ptyProc.stderr.on('data', (chunk) => {
    if (ws.readyState === 1) {
      ws.send(JSON.stringify({ type: 'tui:output', data: Buffer.from(chunk).toString('base64') }));
    }
  });

  ws.on('message', (raw) => {
    try {
      const msg = JSON.parse(raw.toString('utf8'));
      if (ptyProc.stdin.writable) {
        ptyProc.stdin.write(JSON.stringify(msg) + '\n');
      }
    } catch {}
  });

  ws.on('close', () => {
    try { ptyProc.kill('SIGTERM'); } catch {}
  });
});

server.listen(config.port, config.host, () => {
  console.log(`[agy-pocket] bridge listening on http://${config.host}:${config.port}`);
  console.log(`[agy-pocket] agy binary: ${config.agyBin} (available: ${agyAvailable})`);
  console.log(`[agy-pocket] workspace root: ${config.workspaceRoot}`);
  if (config.token) console.log(`[agy-pocket] bearer token auth: enabled`);
  scanUsageLimits(false).catch(() => {});
  setInterval(() => {
    if (acp.clients.size > 0) {
      scanUsageLimits(false)
        .then((limits) => acp.broadcast({ type: 'usage:limits', limits }))
        .catch(() => {});
    }
  }, 60_000).unref();
});
