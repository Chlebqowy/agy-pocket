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
const BRIDGE_VERSION = '0.3.1';
const ORBIT_RUNTIME_NOTE =
  '[Orbit runtime] You are running inside Orbit (mobile/PC bridge UI). Orbit intercepts these client commands: /cd <path>, /rename <title>, /new, /clear, /halt, /theme, /backend, /model, /mode, /effort, /tui, /cloud, /sync, /rc, /login, /reconnect, /update-bridge, /run <cmd> (or !<cmd>). Keep mobile replies concise when helpful.';

// CLI / env configuration
function parseArgs(argv) {
  const args = {
    host: process.env.AGY_POCKET_HOST || '127.0.0.1',
    port: Number(process.env.AGY_POCKET_PORT || 8787),
    token: process.env.AGY_POCKET_TOKEN || '',
    agyBin: process.env.AGY_BIN || 'agy',
    claudeBin: process.env.CLAUDE_BIN || 'claude',
    codexBin: process.env.CODEX_BIN || 'codex',
    ollamaUrl: process.env.OLLAMA_URL || 'http://127.0.0.1:11434',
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

const CODEX_DEFAULT_MODELS = [
  { id: 'o4-mini', name: 'o4-mini' },
  { id: 'o3', name: 'o3' },
  { id: 'gpt-5-codex', name: 'GPT-5 Codex' },
];

const LOCAL_DEFAULT_MODELS = [
  { id: 'gemma4:12b', name: 'Gemma 4 12B (Ollama)' },
  { id: 'coder', name: 'Qwen2.5-Coder 14B (coder)' },
];

const isTermuxEnv = Boolean(process.env.TERMUX_VERSION || (process.env.PREFIX || '').includes('com.termux'));

let cachedLocalModels = [...LOCAL_DEFAULT_MODELS];

async function probeLocalLlm() {
  if (isTermuxEnv) {
    return { available: false, ollamaUp: false, coderAvailable: false, models: [], error: { message: 'Local LLM is only available on PC.', hint: 'Switch target to PC to use Ollama or local coder.' } };
  }
  const coderBin = process.platform === 'win32' ? 'coder.cmd' : 'coder';
  const coderAvailable = checkCliStatus(coderBin, ['--help']).available;
  let ollamaUp = false;
  const models = [];

  try {
    const ctrl = new AbortController();
    const t = setTimeout(() => ctrl.abort(), 1500);
    const resp = await fetch(`${config.ollamaUrl.replace(/\/+$/, '')}/api/tags`, { signal: ctrl.signal });
    clearTimeout(t);
    if (resp.ok) {
      ollamaUp = true;
      const data = await resp.json();
      if (Array.isArray(data?.models)) {
        for (const m of data.models) {
          if (m?.name) models.push({ id: m.name, name: `${m.name} (Ollama)` });
        }
      }
    }
  } catch {}

  const ollamaInstalled = ollamaUp || checkCliStatus('ollama', ['--version']).available;
  if (coderAvailable && !models.some((m) => m.id === 'coder')) {
    models.push({ id: 'coder', name: 'Qwen2.5-Coder 14B (coder)' });
  }
  if (models.length === 0 && (ollamaInstalled || coderAvailable)) {
    models.push(...LOCAL_DEFAULT_MODELS);
  }
  if (models.length > 0) cachedLocalModels = models;

  const available = ollamaInstalled || coderAvailable;
  return {
    available,
    ollamaUp,
    coderAvailable,
    models: available ? cachedLocalModels : [],
    error: available
      ? null
      : {
          message: 'Neither Ollama nor local `coder` was found on this PC.',
          hint: 'Start Ollama (`ollama serve`) or ensure `coder` is on PATH on your PC.',
        },
  };
}

async function ensureOllamaRunning() {
  const base = config.ollamaUrl.replace(/\/+$/, '');
  const ping = async () => {
    try {
      const ctrl = new AbortController();
      const t = setTimeout(() => ctrl.abort(), 800);
      const r = await fetch(`${base}/api/tags`, { signal: ctrl.signal });
      clearTimeout(t);
      return r.ok;
    } catch {
      return false;
    }
  };
  if (await ping()) return true;
  try {
    const child = spawn('ollama', ['serve'], {
      detached: true,
      stdio: 'ignore',
      windowsHide: true,
    });
    child.unref();
  } catch {
    return false;
  }
  for (let i = 0; i < 20; i++) {
    await new Promise((r) => setTimeout(r, 200));
    if (await ping()) return true;
  }
  return false;
}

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
let cachedClaudeSupportsAppendPrompt = null;
function detectClaudeHelpFlags() {
  if (cachedClaudePermFlag !== null && cachedClaudeSupportsAppendPrompt !== null) return;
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
    cachedClaudeSupportsAppendPrompt = out.includes('--append-system-prompt');
  } catch {
    cachedClaudePermFlag = [];
    cachedClaudeSupportsAppendPrompt = false;
  }
}

function detectClaudePermArgs() {
  detectClaudeHelpFlags();
  return cachedClaudePermFlag;
}

function detectClaudeAppendPromptArgs() {
  detectClaudeHelpFlags();
  return cachedClaudeSupportsAppendPrompt ? ['--append-system-prompt', ORBIT_RUNTIME_NOTE] : [];
}

function mapClaudePermissionMode(mode) {
  if (mode === 'plan') return 'plan';
  if (mode === 'accept-edits' || mode === 'acceptEdits') return 'acceptEdits';
  if (mode === 'auto') return 'auto';
  return 'default';
}

// ---------------------------------------------------------------------------
// Rolling 5h / 7d local transcript usage estimator (100% local, zero OAuth scraping)
// ---------------------------------------------------------------------------
const AGY_CAP_5H = 25_000_000;
const AGY_CAP_7D = 200_000_000;
const CLAUDE_CAP_5H = 19_200_000;
const CLAUDE_CAP_7D = 150_000_000;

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
    return { tokens5h: 0, tokens7d: 0, turns5h: 0, turns7d: 0 };
  }
  const now = Date.now();
  const maxAgeMs = 7 * 86400 * 1000;
  let sum5h = 0;
  let sum7d = 0;
  let turns5h = 0;
  let turns7d = 0;

  for (const entry of entries) {
    if (!entry.isDirectory()) continue;
    const p = path.join(root, entry.name, '.system_generated', 'logs', 'transcript.jsonl');
    try {
      const st = fs.statSync(p);
      if (!st.isFile() || now - st.mtimeMs > maxAgeMs) continue;
      const raw = fs.readFileSync(p, 'utf8');
      const seenSteps = new Set();
      for (const line of raw.split('\n')) {
        if (!line.includes('PLANNER_RESPONSE') && !line.includes('output_tokens')) continue;
        let v;
        try {
          v = JSON.parse(line);
        } catch {
          continue;
        }
        if (typeof v.step_index === 'number') {
          if (seenSteps.has(v.step_index)) continue;
          seenSteps.add(v.step_index);
        }
        const tsStr = v?.created_at || v?.timestamp;
        const ts = tsStr ? Date.parse(tsStr) : NaN;
        if (!Number.isFinite(ts) || ts < cutoff7d) continue;
        const inp = typeof v.input_tokens === 'number' ? v.input_tokens : findNumberDeep(v, 'input_tokens');
        const out = typeof v.output_tokens === 'number' ? v.output_tokens : findNumberDeep(v, 'output_tokens');
        const cacheRead = typeof v.cache_read_tokens === 'number' ? v.cache_read_tokens : findNumberDeep(v, 'cache_read_tokens');
        // Count actual tokens (uncached input + output + 10% cache-read weight); do not fabricate quota %
        const weighted = inp + out + Math.floor(cacheRead / 10);
        if (weighted <= 0) continue;
        sum7d += weighted;
        turns7d++;
        if (ts >= cutoff5h) {
          sum5h += weighted;
          turns5h++;
        }
      }
    } catch {}
  }
  return { tokens5h: sum5h, tokens7d: sum7d, turns5h, turns7d };
}

let lastLimitsSnapshot = null;
async function scanUsageLimits() {
  const now = Date.now();
  const cutoff5h = now - 5 * 3600 * 1000;
  const cutoff7d = now - 7 * 86400 * 1000;
  const clamp01 = (n) => Math.max(0, Math.min(1, n));

  const agyTok = scanAgyTranscripts(cutoff5h, cutoff7d);
  const claudeTok = scanClaudeTranscripts(cutoff5h, cutoff7d);

  const snapshot = {
    agy: {
      pct5h: 0,
      pct7d: 0,
      tokens5h: agyTok.tokens5h,
      tokens7d: agyTok.tokens7d,
      turns5h: agyTok.turns5h,
      turns7d: agyTok.turns7d,
      tokensOnly: true,
      exact: false,
    },
    claude: {
      pct5h: clamp01(claudeTok.tokens5h / CLAUDE_CAP_5H),
      pct7d: clamp01(claudeTok.tokens7d / CLAUDE_CAP_7D),
      tokens5h: claudeTok.tokens5h,
      tokens7d: claudeTok.tokens7d,
      tokensOnly: false,
      exact: false,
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
    fs.writeFileSync(path.join(geminiDir, 'GEMINI.md'), content, 'utf8');
    const strayClaude = path.join(geminiDir, 'CLAUDE.md');
    if (fs.existsSync(strayClaude)) {
      try { fs.unlinkSync(strayClaude); } catch {}
    }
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

const SETUP_AGENTS = ['claude', 'gemini', 'codex'];

function getSetupAgentDir(agentKey) {
  const home = os.homedir();
  if (agentKey === 'gemini') return path.join(home, '.gemini');
  if (agentKey === 'codex') return path.join(home, '.codex');
  return path.join(home, '.claude');
}

function normalizeSetupTargets({ baseAgent, targets, branch = 'main', geminiBranch = 'gemini', syncGemini = true } = {}) {
  const validBase = SETUP_AGENTS.includes(baseAgent) ? baseAgent : 'claude';
  const raw = targets && typeof targets === 'object' ? targets : {};
  const defaults = {
    claude: { enabled: true, branch: String(branch || 'main').trim() || 'main' },
    gemini: { enabled: syncGemini !== false, branch: String(geminiBranch || 'gemini').trim() || 'gemini' },
    codex: { enabled: false, branch: 'codex' },
  };
  const out = {};
  for (const k of SETUP_AGENTS) {
    const t = raw[k];
    out[k] = {
      enabled: typeof t?.enabled === 'boolean' ? t.enabled : defaults[k].enabled,
      branch: String(t?.branch || defaults[k].branch).trim() || defaults[k].branch,
    };
  }
  return { baseAgent: validBase, targets: out };
}

const GEMINI_ALLOWLIST_GITIGNORE = `# Allow-list for Gemini / Antigravity setup branch.
# Never tracked: antigravity-cli/brain transcripts, installation_id, logs, sandbox, handoffs, caches.
/*
!/.gitignore
!/GEMINI.md
!/sync-from-claude.ps1
!/installed-tools.md
!/projects-index.md
!/guides/
!/config/
/config/*
!/config/plugins/
/config/plugins/*
!/config/plugins/claude-setup/
`;

const CODEX_ALLOWLIST_GITIGNORE = `# Allow-list for OpenAI Codex setup branch.
# Never tracked: auth.json, sessions, history, logs, caches.
/*
!/.gitignore
!/AGENTS.md
!/instructions.md
!/config.toml
!/rules/
!/skills/
`;

const CLAUDE_ALLOWLIST_GITIGNORE = `# Allow-list for Claude Code setup branch.
# Never tracked: credentials, history, projects, sessions, caches.
.credentials.json
history.jsonl
projects/
sessions/
todos/
debug/
cache/
file-history/
shell-snapshots/
`;

function getAllowlistGitignore(agentKey) {
  if (agentKey === 'gemini') return GEMINI_ALLOWLIST_GITIGNORE;
  if (agentKey === 'codex') return CODEX_ALLOWLIST_GITIGNORE;
  return CLAUDE_ALLOWLIST_GITIGNORE;
}

function runGeminiTransform(geminiDir) {
  const ps1 = path.join(geminiDir, 'sync-from-claude.ps1');
  if (fs.existsSync(ps1)) {
    const exe = process.platform === 'win32' ? 'powershell.exe' : 'pwsh';
    const args =
      process.platform === 'win32'
        ? ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', ps1]
        : ['-NoProfile', '-NonInteractive', '-File', ps1];
    const r = spawnSync(exe, args, { timeout: 30000, stdio: 'pipe', encoding: 'utf8' });
    if (!r.error && r.status === 0) return { via: exe, ok: true };
  }
  const m = mirrorClaudeToGemini();
  return { via: 'js-mirror', ok: true, copied: m.copied };
}

function getCanonicalInstructionsFilename(agentKey) {
  if (agentKey === 'gemini') return 'GEMINI.md';
  if (agentKey === 'codex') return 'AGENTS.md';
  return 'CLAUDE.md';
}

function rewriteAgentDirPaths(text, fromAgent, toAgent) {
  if (fromAgent === toAgent) return text;
  const home = os.homedir();
  const homeFwd = home.replace(/\\/g, '/');
  return String(text || '')
    .replaceAll(`${home}\\.${fromAgent}`, `${home}\\.${toAgent}`)
    .replaceAll(`${homeFwd}/.${fromAgent}`, `${homeFwd}/.${toAgent}`)
    .replaceAll(`~/.${fromAgent}`, `~/.${toAgent}`);
}

function mirrorBaseInstructionsToTarget(baseAgent, targetAgent) {
  const baseDir = getSetupAgentDir(baseAgent);
  const targetDir = getSetupAgentDir(targetAgent);
  if (!fs.existsSync(baseDir) || !fs.existsSync(targetDir)) return { copied: 0 };

  const baseCanonical = getCanonicalInstructionsFilename(baseAgent);
  const targetCanonical = getCanonicalInstructionsFilename(targetAgent);

  if (baseAgent === 'claude' && targetAgent === 'gemini') {
    const res = runGeminiTransform(targetDir);
    // Ensure canonical ~/.gemini/GEMINI.md exists even if an external sync script only wrote rules/AGENTS.md
    const claudeMd = path.join(baseDir, 'CLAUDE.md');
    const geminiMd = path.join(targetDir, 'GEMINI.md');
    if (fs.existsSync(claudeMd)) {
      const header = '<!-- Auto-synced from ~/.claude/CLAUDE.md by Orbit bridge -->\n\n';
      const cleaned = fs.readFileSync(claudeMd, 'utf8').replace(/^<!-- Auto-synced from .*?-->\s*/s, '');
      fs.writeFileSync(geminiMd, header + rewriteAgentDirPaths(cleaned, 'claude', 'gemini'), 'utf8');
    }
    const strayBase = path.join(targetDir, 'CLAUDE.md');
    if (fs.existsSync(strayBase)) {
      try { fs.unlinkSync(strayBase); } catch {}
    }
    return res;
  }

  const readBaseInstructions = () => {
    const candidates =
      baseAgent === 'claude'
        ? [path.join(baseDir, 'CLAUDE.md')]
        : baseAgent === 'codex'
          ? [path.join(baseDir, 'AGENTS.md'), path.join(baseDir, 'instructions.md')]
          : [
              path.join(baseDir, 'GEMINI.md'),
              path.join(baseDir, 'config', 'plugins', 'claude-setup', 'rules', 'AGENTS.md'),
              path.join(baseDir, 'AGENTS.md'),
            ];
    for (const p of candidates) {
      if (fs.existsSync(p)) {
        try { return fs.readFileSync(p, 'utf8'); } catch {}
      }
    }
    return '';
  };

  const body = readBaseInstructions();
  if (!body.trim()) return { copied: 0 };
  const dstPath = path.join(targetDir, targetCanonical);
  try {
    fs.mkdirSync(path.dirname(dstPath), { recursive: true });
    const header = `<!-- Auto-synced from ~/.${baseAgent}/${baseCanonical} by Orbit bridge -->\n\n`;
    const cleaned = body.replace(/^<!-- Auto-synced from .*?-->\s*/s, '');
    const rewritten = rewriteAgentDirPaths(cleaned, baseAgent, targetAgent);
    fs.writeFileSync(dstPath, header + rewritten, 'utf8');
    // Remove duplicate base-named instruction file inherited from git branch fork/merge
    if (baseCanonical !== targetCanonical) {
      const strayBase = path.join(targetDir, baseCanonical);
      if (fs.existsSync(strayBase)) {
        try { fs.unlinkSync(strayBase); } catch {}
      }
    }
    return { copied: 1 };
  } catch {
    return { copied: 0 };
  }
}

function syncForkedTargetBranch({
  targetAgent,
  baseAgent = 'claude',
  repoUrl = '',
  baseBranch = 'main',
  targetBranch = 'gemini',
  allowCreateDir = false,
}) {
  const targetDir = getSetupAgentDir(targetAgent);
  const baseDir = getSetupAgentDir(baseAgent);
  if (!fs.existsSync(targetDir)) {
    if (!allowCreateDir) {
      return { ok: true, skipped: true, log: `skipped (~/.${targetAgent} not present on this host)` };
    }
    fs.mkdirSync(targetDir, { recursive: true });
  }

  const bBranch = String(baseBranch || 'main').trim() || 'main';
  const tBranch = String(targetBranch || targetAgent).trim() || targetAgent;
  let remote = String(repoUrl || '').trim();
  if (!remote && fs.existsSync(path.join(baseDir, '.git'))) {
    remote = (runGit(['remote', 'get-url', 'origin'], baseDir).stdout || '').trim();
  }
  if (!remote && fs.existsSync(path.join(targetDir, '.git'))) {
    remote = (runGit(['remote', 'get-url', 'origin'], targetDir).stdout || '').trim();
  }

  const logs = [];
  if (!fs.existsSync(path.join(targetDir, '.git'))) {
    if (!remote) return { ok: true, skipped: true, log: `No setup repo URL configured for ~/.${targetAgent}.` };
    runGit(['init', '-b', tBranch], targetDir);
    runGit(['remote', 'add', 'origin', remote], targetDir);
    runGit(['fetch', 'origin'], targetDir);
    const hasTarget = runGit(['rev-parse', '--verify', `origin/${tBranch}`], targetDir).status === 0;
    const hasBase = runGit(['rev-parse', '--verify', `origin/${bBranch}`], targetDir).status === 0;
    if (hasTarget) {
      runGit(['reset', '--soft', `origin/${tBranch}`], targetDir);
      runGit(['reset'], targetDir);
    } else if (hasBase) {
      runGit(['reset', '--soft', `origin/${bBranch}`], targetDir);
      runGit(['reset'], targetDir);
    }
    const giPath = path.join(targetDir, '.gitignore');
    if (!fs.existsSync(giPath)) {
      fs.writeFileSync(giPath, getAllowlistGitignore(targetAgent), 'utf8');
    }
    logs.push(`Bootstrapped ~/.${targetAgent} on branch ${tBranch}`);
  } else if (remote) {
    const cur = (runGit(['remote', 'get-url', 'origin'], targetDir).stdout || '').trim();
    if (!cur) runGit(['remote', 'add', 'origin', remote], targetDir);
    else if (cur !== remote) runGit(['remote', 'set-url', 'origin', remote], targetDir);
  }

  // 1. Run cross-agent transform from base -> target (if base exists locally)
  mirrorBaseInstructionsToTarget(baseAgent, targetAgent);

  // 2. Fetch origin (both base and target branch)
  runGit(['fetch', 'origin'], targetDir);

  // 3. Pull any target-branch edits from other machines
  runGit(['pull', '--rebase', '--autostash', 'origin', tBranch], targetDir);

  // 4. Auto-update forked branch from base branch (-X ours keeps target .gitignore/edits)
  const behind = runGit(['rev-list', '--count', `HEAD..origin/${bBranch}`], targetDir);
  let merged = false;
  if (behind.status === 0 && Number((behind.stdout || '').trim()) > 0) {
    const m = runGit(
      ['merge', '--no-edit', '-X', 'ours', '-m', `Auto-update ${tBranch} from ${baseAgent} (${bBranch})`, `origin/${bBranch}`],
      targetDir
    );
    if (m.status === 0) {
      merged = true;
      mirrorBaseInstructionsToTarget(baseAgent, targetAgent);
    } else {
      runGit(['merge', '--abort'], targetDir);
    }
  }

  // 5. Commit & push target allow-listed files
  runGit(['add', '-A'], targetDir);
  const diff = runGit(['diff', '--cached', '--quiet'], targetDir);
  let committed = false;
  if (diff.status !== 0) {
    const cm = runGit(['commit', '-m', `Auto-sync ${targetAgent} setup (${os.hostname()})`], targetDir);
    if (cm.status !== 0) {
      return { ok: false, log: `${targetAgent} commit failed: ${(cm.stderr || cm.stdout || '').trim()}` };
    }
    committed = true;
  }
  const ps = runGit(['push', '-u', 'origin', `HEAD:${tBranch}`], targetDir);
  if (ps.status !== 0) {
    return { ok: false, log: `${targetAgent} push failed: ${(ps.stderr || ps.stdout || '').trim()}` };
  }
  logs.push(
    merged && committed
      ? `merged ${bBranch} + pushed to origin/${tBranch}`
      : merged
        ? `merged ${bBranch} into origin/${tBranch}`
        : committed
          ? `pushed new changes to origin/${tBranch}`
          : `up to date with origin/${tBranch}`
  );
  return { ok: true, log: logs.join(' · ') };
}

function syncSetupRepo({
  action,
  repoUrl,
  branch = 'main',
  geminiBranch = 'gemini',
  syncGemini = true,
  baseAgent = 'claude',
  targets = null,
  message = '',
}) {
  const home = os.homedir();
  const norm = normalizeSetupTargets({ baseAgent, targets, branch, geminiBranch, syncGemini });
  const baseKey = norm.baseAgent;
  const baseTarget = norm.targets[baseKey];
  const baseDir = getSetupAgentDir(baseKey);
  const baseBranch = baseTarget.branch;
  const secondaryAgents = SETUP_AGENTS.filter((k) => k !== baseKey);
  const logs = [];
  const log = (line) => logs.push(line);

  const cleanRepo = String(repoUrl || '').trim();

  if (action === 'status') {
    log(`Base agent: ${baseKey} (~/.${baseKey}, branch ${baseBranch})`);
    let anyInit = false;
    let anyDirty = false;
    let primaryRemote = '';
    for (const k of SETUP_AGENTS) {
      const t = norm.targets[k];
      const dir = getSetupAgentDir(k);
      if (!t.enabled) {
        log(`[${k}] disabled (skipped)`);
        continue;
      }
      if (!fs.existsSync(dir)) {
        log(`[${k}] ~/.${k} not present on this host (will skip cleanly)`);
        continue;
      }
      if (!fs.existsSync(path.join(dir, '.git'))) {
        log(`[${k}] ~/.${k} is not linked to git yet (branch: ${t.branch})`);
        continue;
      }
      anyInit = true;
      const rem = (runGit(['remote', 'get-url', 'origin'], dir).stdout || '').trim();
      const br = (runGit(['branch', '--show-current'], dir).stdout || '').trim();
      const st = (runGit(['status', '--short'], dir).stdout || '').trim();
      if (k === baseKey) primaryRemote = rem;
      if (st) anyDirty = true;
      log(`[${k}] ${br || '(detached)'} · ${rem || '(no origin)'}${st ? `\n${st}` : ' · clean'}`);
    }
    return {
      ok: true,
      initialized: anyInit,
      remote: primaryRemote,
      branch: baseBranch,
      dirty: anyDirty,
      log: logs.join('\n'),
    };
  }

  if (!cleanRepo) {
    return { ok: false, log: 'Set a Git repository URL in Settings -> Setup Sync first.' };
  }

  const syncSecondaryTargets = () => {
    let secOk = true;
    for (const k of secondaryAgents) {
      const t = norm.targets[k];
      if (!t.enabled) {
        log(`[${k}] skipped (disabled)`);
        continue;
      }
      const res = syncForkedTargetBranch({
        targetAgent: k,
        baseAgent: baseKey,
        repoUrl: cleanRepo,
        baseBranch,
        targetBranch: t.branch,
        allowCreateDir: false,
      });
      log(`[${k}] ${res.log}`);
      if (!res.ok) secOk = false;
    }
    return secOk;
  };

  if (action === 'pull') {
    if (!baseTarget.enabled) {
      log(`[${baseKey}] base target disabled (skipping base pull)`);
    } else {
      fs.mkdirSync(baseDir, { recursive: true });
      const hasGit = fs.existsSync(path.join(baseDir, '.git'));
      if (!hasGit) {
        const tmpClone = path.join(os.tmpdir(), `orbit-setup-sync-${Date.now()}`);
        log(`[${baseKey}] Cloning ${cleanRepo} (branch: ${baseBranch})...`);
        const cl = runGit(['clone', '--branch', baseBranch, '--single-branch', cleanRepo, tmpClone], home);
        if (cl.status !== 0) {
          try { fs.rmSync(tmpClone, { recursive: true, force: true }); } catch {}
          return { ok: false, log: `${logs.join('\n')}\n${(cl.stderr || cl.stdout || 'git clone failed').trim()}` };
        }
        const copyRecursive = (src, dst) => {
          fs.mkdirSync(dst, { recursive: true });
          for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
            const s = path.join(src, entry.name);
            const d = path.join(dst, entry.name);
            if (entry.isDirectory()) copyRecursive(s, d);
            else fs.copyFileSync(s, d);
          }
        };
        copyRecursive(tmpClone, baseDir);
        try { fs.rmSync(tmpClone, { recursive: true, force: true }); } catch {}
        log(`[${baseKey}] Linked ~/.${baseKey} to repository and applied files.`);
      } else {
        const curRemote = (runGit(['remote', 'get-url', 'origin'], baseDir).stdout || '').trim();
        if (curRemote !== cleanRepo) {
          log(`[${baseKey}] Updating origin remote -> ${cleanRepo}`);
          if (curRemote) runGit(['remote', 'set-url', 'origin', cleanRepo], baseDir);
          else runGit(['remote', 'add', 'origin', cleanRepo], baseDir);
        }
        log(`[${baseKey}] Fetching origin/${baseBranch}...`);
        const ft = runGit(['fetch', 'origin', baseBranch], baseDir);
        if (ft.status !== 0) {
          return { ok: false, log: `${logs.join('\n')}\n${(ft.stderr || ft.stdout || 'git fetch failed').trim()}` };
        }
        const curBranch = (runGit(['branch', '--show-current'], baseDir).stdout || '').trim();
        if (curBranch !== baseBranch) {
          log(`[${baseKey}] Switching branch -> ${baseBranch}`);
          const co = runGit(['checkout', '-B', baseBranch, `origin/${baseBranch}`], baseDir);
          if (co.status !== 0) {
            return { ok: false, log: `${logs.join('\n')}\n${(co.stderr || co.stdout || 'git checkout failed').trim()}` };
          }
        } else {
          const pl = runGit(['pull', '--ff-only', 'origin', baseBranch], baseDir);
          if (pl.status !== 0) {
            return { ok: false, log: `${logs.join('\n')}\n${(pl.stderr || pl.stdout || 'git pull failed').trim()}` };
          }
          if ((pl.stdout || '').trim()) log(`[${baseKey}] ${pl.stdout.trim()}`);
        }
      }
    }
    const secOk = syncSecondaryTargets();
    log('Pull & sync complete.');
    return { ok: secOk, log: logs.join('\n') };
  }

  if (action === 'push') {
    if (baseTarget.enabled) {
      if (!fs.existsSync(baseDir)) {
        log(`[${baseKey}] skipped (~/.${baseKey} not present on this host)`);
      } else {
        if (!fs.existsSync(path.join(baseDir, '.git'))) {
          runGit(['init', '-b', baseBranch], baseDir);
          runGit(['remote', 'add', 'origin', cleanRepo], baseDir);
          const giPath = path.join(baseDir, '.gitignore');
          if (!fs.existsSync(giPath)) {
            fs.writeFileSync(giPath, getAllowlistGitignore(baseKey), 'utf8');
          }
          log(`[${baseKey}] Initialized ~/.${baseKey} on branch ${baseBranch}.`);
        }
        const curRemote = (runGit(['remote', 'get-url', 'origin'], baseDir).stdout || '').trim();
        if (curRemote !== cleanRepo) {
          log(`[${baseKey}] Updating origin remote -> ${cleanRepo}`);
          if (curRemote) runGit(['remote', 'set-url', 'origin', cleanRepo], baseDir);
          else runGit(['remote', 'add', 'origin', cleanRepo], baseDir);
        }
        runGit(['add', '-A'], baseDir);
        const diff = runGit(['diff', '--cached', '--quiet'], baseDir);
        if (diff.status === 0) {
          log(`[${baseKey}] No staged changes to commit.`);
        } else {
          const msg = String(message || `Sync ${baseKey} setup from Orbit`).trim();
          const cm = runGit(['commit', '-m', msg], baseDir);
          if (cm.status !== 0) {
            return { ok: false, log: `${logs.join('\n')}\n${(cm.stderr || cm.stdout || 'git commit failed').trim()}` };
          }
          log(`[${baseKey}] ${(cm.stdout || 'Committed changes.').trim()}`);
        }
        log(`[${baseKey}] Pushing to origin/${baseBranch}...`);
        const ps = runGit(['push', '-u', 'origin', `HEAD:${baseBranch}`], baseDir);
        if (ps.status !== 0) {
          return { ok: false, log: `${logs.join('\n')}\n${(ps.stderr || ps.stdout || 'git push failed').trim()}` };
        }
        if ((ps.stderr || '').trim()) log(`[${baseKey}] ${ps.stderr.trim()}`);
      }
    } else {
      log(`[${baseKey}] base target disabled (skipped)`);
    }
    const secOk = syncSecondaryTargets();
    log('Push complete.');
    return { ok: secOk, log: logs.join('\n') };
  }

  return { ok: false, log: `Unknown sync action: ${action}` };
}

function sanitizeGitBranchName(raw) {
  const s = String(raw || '').trim();
  if (!s || s.length > 120) return '';
  if (!/^[a-zA-Z0-9._/-]+$/.test(s) || s.includes('..') || s.startsWith('-') || s.startsWith('/') || s.endsWith('/')) {
    return '';
  }
  return s;
}

function listMergeConflicts(dir) {
  const r = runGit(['diff', '--name-only', '--diff-filter=U'], dir);
  return String(r.stdout || '')
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
}

function syncPeerBranch({
  repoUrl = '',
  baseAgent = 'claude',
  baseBranch = 'main',
  otherBranch = '',
  direction = 'bidirectional',
  targets = null,
}) {
  const norm = normalizeSetupTargets({ baseAgent, targets, branch: baseBranch });
  const baseKey = norm.baseAgent;
  const baseDir = getSetupAgentDir(baseKey);
  const bBranch = sanitizeGitBranchName(baseBranch || norm.targets[baseKey]?.branch || 'main') || 'main';
  const oBranch = sanitizeGitBranchName(otherBranch);
  const dirMode =
    direction === 'pull-into-base' || direction === 'push-to-other' ? direction : 'bidirectional';

  if (!oBranch) {
    return { ok: false, log: 'Enter a valid target branch name to sync with (e.g. main-laptop).' };
  }
  if (oBranch === bBranch) {
    return { ok: false, log: `Target branch '${oBranch}' is the same as the base branch '${bBranch}'.` };
  }
  if (!fs.existsSync(path.join(baseDir, '.git'))) {
    return { ok: false, log: `~/.${baseKey} is not linked to a Git repository yet. Run Pull or Push first.` };
  }

  const logs = [];
  const log = (line) => logs.push(line);
  const cleanRepo = String(repoUrl || '').trim();
  if (cleanRepo) {
    const curRemote = (runGit(['remote', 'get-url', 'origin'], baseDir).stdout || '').trim();
    if (!curRemote) runGit(['remote', 'add', 'origin', cleanRepo], baseDir);
    else if (curRemote !== cleanRepo) runGit(['remote', 'set-url', 'origin', cleanRepo], baseDir);
  }

  log(`Syncing ${baseKey} (${bBranch}) ↔ ${oBranch} [${dirMode}]…`);
  runGit(['fetch', 'origin', bBranch], baseDir);
  runGit(['fetch', 'origin', oBranch], baseDir);

  const hasRemoteOther = runGit(['rev-parse', '--verify', `origin/${oBranch}`], baseDir).status === 0;
  const hasRemoteBase = runGit(['rev-parse', '--verify', `origin/${bBranch}`], baseDir).status === 0;

  // Ensure local base branch is checked out and clean/synced with origin/baseBranch
  const curBranch = (runGit(['branch', '--show-current'], baseDir).stdout || '').trim();
  if (curBranch !== bBranch) {
    const co = runGit(hasRemoteBase ? ['checkout', '-B', bBranch, `origin/${bBranch}`] : ['checkout', '-B', bBranch], baseDir);
    if (co.status !== 0) {
      return { ok: false, log: `${logs.join('\n')}\nFailed to checkout ${bBranch}: ${(co.stderr || co.stdout || '').trim()}` };
    }
  } else if (hasRemoteBase) {
    runGit(['pull', '--rebase', '--autostash', 'origin', bBranch], baseDir);
  }

  // Commit any local dirty changes on baseBranch before merging so we don't lose work
  runGit(['add', '-A'], baseDir);
  if (runGit(['diff', '--cached', '--quiet'], baseDir).status !== 0) {
    runGit(['commit', '-m', `Pre-branch-sync snapshot (${os.hostname()})`], baseDir);
  }

  // Step 1: Pull origin/<otherBranch> into <baseBranch>
  if (dirMode === 'pull-into-base' || dirMode === 'bidirectional') {
    if (!hasRemoteOther) {
      if (dirMode === 'pull-into-base') {
        return { ok: false, log: `${logs.join('\n')}\nRemote branch 'origin/${oBranch}' was not found.` };
      }
      log(`Remote branch 'origin/${oBranch}' does not exist yet — will create it from ${bBranch}.`);
    } else {
      const m = runGit(
        ['merge', '--no-edit', '-m', `Sync ${oBranch} into ${bBranch} (Orbit)`, `origin/${oBranch}`],
        baseDir
      );
      if (m.status !== 0) {
        const conflicts = listMergeConflicts(baseDir);
        runGit(['merge', '--abort'], baseDir);
        return {
          ok: false,
          conflicts,
          log: `${logs.join('\n')}\nMerge conflict pulling origin/${oBranch} into ${bBranch} (merge aborted cleanly).\n${
            conflicts.length > 0 ? `Conflicting files:\n- ${conflicts.join('\n- ')}` : (m.stderr || m.stdout || '').trim()
          }`,
        };
      }
      log(`Merged origin/${oBranch} into ${bBranch}.`);
      const pb = runGit(['push', '-u', 'origin', `HEAD:${bBranch}`], baseDir);
      if (pb.status !== 0) {
        return { ok: false, log: `${logs.join('\n')}\nPush to origin/${bBranch} failed: ${(pb.stderr || pb.stdout || '').trim()}` };
      }
      log(`Pushed updated ${bBranch} to origin/${bBranch}.`);
    }
  }

  // Step 2: Push/merge <baseBranch> into <otherBranch>
  if (dirMode === 'push-to-other' || dirMode === 'bidirectional') {
    const coOther = runGit(
      hasRemoteOther ? ['checkout', '-B', oBranch, `origin/${oBranch}`] : ['checkout', '-B', oBranch, bBranch],
      baseDir
    );
    if (coOther.status !== 0) {
      runGit(['checkout', bBranch], baseDir);
      return { ok: false, log: `${logs.join('\n')}\nFailed to checkout ${oBranch}: ${(coOther.stderr || coOther.stdout || '').trim()}` };
    }
    if (hasRemoteOther) {
      const m2 = runGit(['merge', '--no-edit', '-m', `Sync ${bBranch} into ${oBranch} (Orbit)`, bBranch], baseDir);
      if (m2.status !== 0) {
        const conflicts = listMergeConflicts(baseDir);
        runGit(['merge', '--abort'], baseDir);
        runGit(['checkout', bBranch], baseDir);
        return {
          ok: false,
          conflicts,
          log: `${logs.join('\n')}\nMerge conflict pushing ${bBranch} into ${oBranch} (merge aborted cleanly).\n${
            conflicts.length > 0 ? `Conflicting files:\n- ${conflicts.join('\n- ')}` : (m2.stderr || m2.stdout || '').trim()
          }`,
        };
      }
      log(`Merged ${bBranch} into ${oBranch}.`);
    } else {
      log(`Created branch ${oBranch} from ${bBranch}.`);
    }
    const po = runGit(['push', '-u', 'origin', `HEAD:${oBranch}`], baseDir);
    runGit(['checkout', bBranch], baseDir);
    if (po.status !== 0) {
      return { ok: false, log: `${logs.join('\n')}\nPush to origin/${oBranch} failed: ${(po.stderr || po.stdout || '').trim()}` };
    }
    log(`Pushed updated ${oBranch} to origin/${oBranch} (back on ${bBranch}).`);
  }

  // Step 3: Refresh enabled secondary forked targets when baseBranch changed
  if (dirMode !== 'push-to-other') {
    for (const k of SETUP_AGENTS) {
      if (k === baseKey) continue;
      const t = norm.targets[k];
      if (!t?.enabled) continue;
      const g = syncForkedTargetBranch({
        targetAgent: k,
        baseAgent: baseKey,
        repoUrl: cleanRepo,
        baseBranch: bBranch,
        targetBranch: t.branch,
        allowCreateDir: false,
      });
      if (!g.skipped) log(`[${k}] ${g.log}`);
    }
  }

  log('Branch sync complete.');
  return { ok: true, log: logs.join('\n') };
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
    this.auxProcs = new Map(); // sessionId -> { kill: () => void } for Codex / Local LLM
    this._loadSessions();
  }

  shutdownAllClaude() {
    for (const [, client] of this.claudeClients) {
      try { client.proc?.kill('SIGTERM'); } catch {}
    }
    this.claudeClients.clear();
    for (const [, aux] of this.auxProcs) {
      try { aux.kill(); } catch {}
    }
    this.auxProcs.clear();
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
          backend: ['claude', 'codex', 'local'].includes(s.backend) ? s.backend : 'agy',
          claudeSessionId: s.claudeSessionId || null,
          codexThreadId: s.codexThreadId || null,
          localHistory: Array.isArray(s.localHistory) ? s.localHistory.slice(-60) : [],
          title: s.title || 'Session',
          customTitle: Boolean(s.customTitle),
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
          _needsAgyLoad: !['claude', 'codex', 'local'].includes(s.backend),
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
        .map(({ _needsAgyLoad, _orbitContextSent, ...s }) => ({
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
    if (payload?.type === 'acp:prompt_finished' && payload.sessionId) {
      try { autoSaveSessionToCloud(payload.sessionId); } catch {}
    }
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
      clientInfo: { name: 'agy-pocket', version: BRIDGE_VERSION },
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
        customTitle: Boolean(title),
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

    if (backend === 'codex') {
      const sessionId = `codex-${crypto.randomUUID()}`;
      const session = {
        id: sessionId,
        backend: 'codex',
        codexThreadId: null,
        title: title || path.basename(resolvedCwd) || 'Codex session',
        customTitle: Boolean(title),
        cwd: resolvedCwd,
        mode: mode && ['workspace-write', 'read-only', 'danger-full-access'].includes(mode) ? mode : 'workspace-write',
        effort: effort || 'medium',
        availableModes: [
          { id: 'workspace-write', name: 'Workspace Write' },
          { id: 'read-only', name: 'Read Only' },
          { id: 'danger-full-access', name: 'Full Access' },
        ],
        model: model || 'o4-mini',
        availableModels: CODEX_DEFAULT_MODELS,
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

    if (backend === 'local') {
      if (isTermuxEnv) {
        throw new Error('Local LLM is only available on the PC target.');
      }
      const sessionId = `local-${crypto.randomUUID()}`;
      const session = {
        id: sessionId,
        backend: 'local',
        localHistory: [],
        title: title || path.basename(resolvedCwd) || 'Local LLM',
        customTitle: Boolean(title),
        cwd: resolvedCwd,
        mode: mode === 'coder-verify' ? 'coder-verify' : 'chat',
        effort: effort || 'medium',
        availableModes: [
          { id: 'chat', name: 'Ollama Chat' },
          { id: 'coder-verify', name: 'Coder Verified' },
        ],
        model: model || cachedLocalModels[0]?.id || 'gemma4:12b',
        availableModels: cachedLocalModels,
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
      customTitle: Boolean(title),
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
      ...detectClaudeAppendPromptArgs(),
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
        const useInlineNote = detectClaudeAppendPromptArgs().length === 0 && !session._orbitContextSent && !session.claudeSessionId;
        const promptContent = useInlineNote ? `${ORBIT_RUNTIME_NOTE}\n\n${text}` : text;
        session._orbitContextSent = true;
        this._sendClaudeJson(client, {
          type: 'user',
          message: {
            role: 'user',
            content: promptContent,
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
    if (
      !session.customTitle &&
      (session.title === path.basename(session.cwd) ||
        session.title === 'New session' ||
        session.title === 'Claude session' ||
        session.title === 'Codex session' ||
        session.title === 'Local LLM')
    ) {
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
    if (session.backend === 'codex') {
      return this._sendCodexPrompt(session, text);
    }
    if (session.backend === 'local') {
      return this._sendLocalPrompt(session, text);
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
    const acpPromptText = !session._orbitContextSent ? `${ORBIT_RUNTIME_NOTE}\n\n${text}` : text;
    session._orbitContextSent = true;
    const res = await this.request('session/prompt', {
      sessionId,
      prompt: [{ type: 'text', text: acpPromptText }],
    }, 600000);
    this._saveSessionsNow();
    this.broadcast({ type: 'acp:prompt_finished', sessionId, stopReason: res?.stopReason || 'end_turn' });
    scanUsageLimits(false)
      .then((limits) => this.broadcast({ type: 'usage:limits', limits }))
      .catch(() => {});
    return res;
  }

  async _sendCodexPrompt(session, text) {
    const prev = this.auxProcs.get(session.id);
    if (prev) {
      try { prev.kill(); } catch {}
      this.auxProcs.delete(session.id);
    }

    const modeMap = {
      suggest: 'read-only',
      'read-only': 'read-only',
      'auto-edit': 'workspace-write',
      'workspace-write': 'workspace-write',
      'full-auto': 'danger-full-access',
      'danger-full-access': 'danger-full-access',
    };
    const sandboxMode = modeMap[session.mode] || 'workspace-write';
    const args = ['exec'];
    if (session.codexThreadId) {
      args.push('resume', session.codexThreadId);
    }
    args.push('--json', '--sandbox', sandboxMode);
    if (session.model && session.model !== 'default') {
      args.push('-m', session.model);
    }
    const codexPromptText = !session._orbitContextSent && !session.codexThreadId
      ? `${ORBIT_RUNTIME_NOTE}\n\n${text}`
      : text;
    session._orbitContextSent = true;
    args.push(codexPromptText);

    this.broadcast({ type: 'acp:prompt_started', sessionId: session.id, text });

    const pushUpdate = (update) => {
      session.updatedAt = Date.now();
      session.events.push({ ts: Date.now(), update });
      if (session.events.length > 1500) session.events.shift();
      this._scheduleSaveSessions();
      this.broadcast({ type: 'acp:update', sessionId: session.id, update });
    };

    return new Promise((resolve, reject) => {
      const proc = spawn(config.codexBin, args, {
        cwd: session.cwd,
        stdio: ['ignore', 'pipe', 'pipe'],
        env: { ...process.env },
        shell: process.platform === 'win32',
      });
      this.auxProcs.set(session.id, { kill: () => { try { proc.kill('SIGTERM'); } catch {} } });

      let buf = '';
      let stderrText = '';
      let turnError = null;
      const startedAt = Date.now();

      proc.stdout.setEncoding('utf8');
      proc.stdout.on('data', (chunk) => {
        buf += chunk;
        let idx;
        while ((idx = buf.indexOf('\n')) !== -1) {
          const line = buf.slice(0, idx).trim();
          buf = buf.slice(idx + 1);
          if (!line) continue;
          let ev;
          try { ev = JSON.parse(line); } catch { continue; }

          if (ev.type === 'thread.started' && ev.thread_id) {
            session.codexThreadId = ev.thread_id;
            this._saveSessionsNow();
          } else if (ev.type === 'item.started' || ev.type === 'item.updated' || ev.type === 'item.completed') {
            const item = ev.item;
            if (!item) continue;
            if (item.type === 'agent_message' && ev.type === 'item.completed' && item.text) {
              pushUpdate({ sessionUpdate: 'agent_message_chunk', content: { text: item.text } });
            } else if (item.type === 'reasoning' && ev.type === 'item.completed' && item.text) {
              pushUpdate({ sessionUpdate: 'agent_thought_chunk', content: { text: item.text } });
            } else if (item.type === 'command_execution') {
              const status =
                ev.type === 'item.completed'
                  ? (item.exit_code === 0 || item.exit_code == null ? 'completed' : 'failed')
                  : 'in_progress';
              pushUpdate({
                sessionUpdate: ev.type === 'item.started' ? 'tool_call' : 'tool_call_update',
                toolCallId: item.id || 'cmd',
                title: item.command || 'shell',
                kind: 'execute',
                status,
                rawInput: { command: item.command },
                rawOutput: item.aggregated_output || undefined,
              });
            } else if (item.type === 'file_change' && Array.isArray(item.changes)) {
              for (const ch of item.changes) {
                pushUpdate({
                  sessionUpdate: ev.type === 'item.started' ? 'tool_call' : 'tool_call_update',
                  toolCallId: `${item.id || 'fc'}-${ch.path || ''}`,
                  title: `Edit ${ch.path || 'file'}`,
                  kind: 'edit',
                  status: ev.type === 'item.completed' ? 'completed' : 'in_progress',
                  rawInput: { file_path: ch.path },
                });
              }
            }
          } else if (ev.type === 'turn.completed' && ev.usage) {
            const u = ev.usage;
            const usage = {
              inputTokens: Number(u.input_tokens || 0) + Number(u.cached_input_tokens || 0),
              outputTokens: Number(u.output_tokens || 0),
              cacheReadTokens: Number(u.cached_input_tokens || 0),
              costUsd: null,
              contextWindow: 200_000,
              durationMs: Date.now() - startedAt,
            };
            session.usage = usage;
            this._saveSessionsNow();
            this.broadcast({ type: 'session:usage', sessionId: session.id, usage });
          } else if (ev.type === 'error' || ev.type === 'turn.failed') {
            turnError = ev.message || ev.error?.message || 'Codex turn failed';
          }
        }
      });

      proc.stderr.setEncoding('utf8');
      proc.stderr.on('data', (c) => { stderrText += c; });

      proc.on('error', (err) => {
        this.auxProcs.delete(session.id);
        this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: 'error' });
        reject(new Error(`Failed to run '${config.codexBin}': ${err.message}`));
      });

      proc.on('close', (code) => {
        this.auxProcs.delete(session.id);
        const ok = code === 0 && !turnError;
        this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: ok ? 'end_turn' : 'error' });
        if (ok) resolve({ stopReason: 'end_turn' });
        else reject(new Error(turnError || stderrText.trim() || `codex exited with code ${code}`));
      });
    });
  }

  async _sendLocalPrompt(session, text) {
    if (isTermuxEnv) {
      throw new Error('Local LLM is only available when connected to PC.');
    }
    const prev = this.auxProcs.get(session.id);
    if (prev) {
      try { prev.kill(); } catch {}
      this.auxProcs.delete(session.id);
    }

    if (!Array.isArray(session.localHistory)) session.localHistory = [];
    session.localHistory.push({ role: 'user', content: text });
    if (session.localHistory.length > 60) session.localHistory = session.localHistory.slice(-60);
    this._saveSessionsNow();

    this.broadcast({ type: 'acp:prompt_started', sessionId: session.id, text });

    const pushUpdate = (update) => {
      session.updatedAt = Date.now();
      session.events.push({ ts: Date.now(), update });
      if (session.events.length > 1500) session.events.shift();
      this._scheduleSaveSessions();
      this.broadcast({ type: 'acp:update', sessionId: session.id, update });
    };

    const startedAt = Date.now();

    // Mode 1: code / coder-verify (or explicit `coder` / `qwen2.5-coder-14b` model) -> local Qwen2.5-Coder-14B CLI
    if (
      session.mode === 'code' ||
      session.mode === 'coder-verify' ||
      session.model === 'coder' ||
      session.model === 'qwen2.5-coder-14b'
    ) {
      this.broadcast({ type: 'acp:phase', sessionId: session.id, phase: 'launching' });
      const coderBin = process.platform === 'win32' ? 'coder.cmd' : 'coder';
      const coderPrompt = !session._orbitContextSent ? `${ORBIT_RUNTIME_NOTE}\n\n${text}` : text;
      session._orbitContextSent = true;
      return new Promise((resolve, reject) => {
        const proc = spawn(coderBin, ['ask', coderPrompt, '--raw'], {
          cwd: session.cwd,
          stdio: ['ignore', 'pipe', 'pipe'],
          env: { ...process.env },
          shell: process.platform === 'win32',
        });
        this.auxProcs.set(session.id, { kill: () => { try { proc.kill('SIGTERM'); } catch {} } });
        let out = '';
        let err = '';
        let switchedToThinking = false;
        proc.stdout.setEncoding('utf8');
        proc.stdout.on('data', (c) => {
          if (!switchedToThinking) {
            switchedToThinking = true;
            this.broadcast({ type: 'acp:phase', sessionId: session.id, phase: 'thinking' });
          }
          out += c;
          pushUpdate({ sessionUpdate: 'agent_message_chunk', content: { text: c } });
        });
        proc.stderr.setEncoding('utf8');
        proc.stderr.on('data', (c) => { err += c; });
        proc.on('error', (e) => {
          this.auxProcs.delete(session.id);
          this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: 'error' });
          reject(new Error(`Failed to run '${coderBin}': ${e.message}`));
        });
        proc.on('close', (code) => {
          this.auxProcs.delete(session.id);
          const durationMs = Date.now() - startedAt;
          if (code === 0 && out.trim()) {
            session.localHistory.push({ role: 'assistant', content: out.trim() });
            const approxTokens = Math.max(1, Math.round(out.length / 4));
            const usage = {
              inputTokens: Math.round(text.length / 4),
              outputTokens: approxTokens,
              tokensPerSec: Number((approxTokens / Math.max(0.1, durationMs / 1000)).toFixed(1)),
              durationMs,
              contextWindow: 32768,
            };
            session.usage = usage;
            this._saveSessionsNow();
            this.broadcast({ type: 'session:usage', sessionId: session.id, usage });
            this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: 'end_turn' });
            resolve({ stopReason: 'end_turn' });
          } else {
            this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: 'error' });
            reject(new Error(err.trim() || `coder exited with code ${code}`));
          }
        });
      });
    }

    // Mode 2: Ollama streaming /api/chat
    this.broadcast({ type: 'acp:phase', sessionId: session.id, phase: 'launching' });
    const ok = await ensureOllamaRunning();
    if (!ok) {
      this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: 'error' });
      throw new Error(`Could not connect to Ollama at ${config.ollamaUrl}. Start Ollama (\`ollama serve\`) or switch to \`code\` mode.`);
    }

    this.broadcast({ type: 'acp:phase', sessionId: session.id, phase: 'thinking' });
    const ctrl = new AbortController();
    this.auxProcs.set(session.id, { kill: () => ctrl.abort() });

    let model = session.model || 'gemma4:12b';
    if (model === 'gemma-4') {
      const found = cachedLocalModels.find((m) => /^gemma4/i.test(m.id));
      model = found ? found.id : 'gemma4:12b';
    }
    const messages = [
      {
        role: 'system',
        content: `You are a helpful, concise local coding & research assistant running on the user's PC GPU.\n${ORBIT_RUNTIME_NOTE}`,
      },
      ...session.localHistory,
    ];

    try {
      const resp = await fetch(`${config.ollamaUrl.replace(/\/+$/, '')}/api/chat`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ model, messages, stream: true, keep_alive: '30m' }),
        signal: ctrl.signal,
      });
      if (!resp.ok || !resp.body) {
        const bodyTxt = await resp.text().catch(() => '');
        throw new Error(`Ollama error (${resp.status}): ${bodyTxt || resp.statusText}`);
      }

      const reader = resp.body.getReader();
      const decoder = new TextDecoder('utf-8');
      let buf = '';
      let fullReply = '';
      let finalStats = null;

      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        buf += decoder.decode(value, { stream: true });
        let idx;
        while ((idx = buf.indexOf('\n')) !== -1) {
          const line = buf.slice(0, idx).trim();
          buf = buf.slice(idx + 1);
          if (!line) continue;
          let v;
          try { v = JSON.parse(line); } catch { continue; }
          if (v.error) throw new Error(String(v.error));
          if (v.message?.thinking) {
            pushUpdate({ sessionUpdate: 'agent_thought_chunk', content: { text: v.message.thinking } });
          }
          if (v.message?.content) {
            fullReply += v.message.content;
            pushUpdate({ sessionUpdate: 'agent_message_chunk', content: { text: v.message.content } });
          }
          if (v.done) finalStats = v;
        }
      }

      session.localHistory.push({ role: 'assistant', content: fullReply });
      const evalCount = Number(finalStats?.eval_count || Math.round(fullReply.length / 4));
      const evalDurationNs = Number(finalStats?.eval_duration || 0);
      const durationMs = Date.now() - startedAt;
      const tps = evalDurationNs > 0
        ? Number((evalCount / (evalDurationNs / 1e9)).toFixed(1))
        : Number((evalCount / Math.max(0.1, durationMs / 1000)).toFixed(1));
      const usage = {
        inputTokens: Number(finalStats?.prompt_eval_count || 0),
        outputTokens: evalCount,
        tokensPerSec: tps,
        durationMs,
        contextWindow: 32768,
      };
      session.usage = usage;
      this._saveSessionsNow();
      this.broadcast({ type: 'session:usage', sessionId: session.id, usage });
      this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: 'end_turn' });
      return { stopReason: 'end_turn' };
    } catch (err) {
      this.broadcast({ type: 'acp:prompt_finished', sessionId: session.id, stopReason: 'error' });
      throw err;
    } finally {
      this.auxProcs.delete(session.id);
    }
  }

  async cancelPrompt(sessionId) {
    const aux = this.auxProcs.get(sessionId);
    if (aux) {
      try { aux.kill(); } catch {}
      this.auxProcs.delete(sessionId);
      return;
    }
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
    if (effectiveBackend === 'claude' || effectiveBackend === 'codex' || effectiveBackend === 'local') {
      if (s) s.mode = modeId;
      if (effectiveBackend === 'claude') {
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
    if (effectiveBackend === 'claude' || effectiveBackend === 'codex' || effectiveBackend === 'local') {
      if (s) s.model = modelId;
      if (effectiveBackend === 'claude') {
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

  _sessionMeta(session) {
    const { events, _needsAgyLoad, _orbitContextSent, ...meta } = session;
    return { ...meta, eventCount: Array.isArray(events) ? events.length : 0 };
  }

  renameSession(sessionId, rawTitle) {
    const session = this.sessions.get(sessionId);
    if (!session) throw new Error(`Session '${sessionId}' not found`);
    const cleanTitle = String(rawTitle ?? '').replace(/\s+/g, ' ').trim().slice(0, 80);
    if (!cleanTitle) throw new Error('Session title cannot be empty');
    session.title = cleanTitle;
    session.customTitle = true;
    session.updatedAt = Date.now();
    this._saveSessionsNow();
    this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });
    return this._sessionMeta(session);
  }

  async setCwd(sessionId, rawPath, { createNew = false, backend = 'agy' } = {}) {
    const existing = sessionId ? this.sessions.get(sessionId) : null;
    const baseCwd = existing?.cwd || config.workspaceRoot;
    const resolvedDir = resolveUserDirPath(rawPath, baseCwd);
    if (!resolvedDir || !fs.existsSync(resolvedDir) || !fs.statSync(resolvedDir).isDirectory()) {
      throw new Error(`Directory not found: ${rawPath}`);
    }
    if (existing && !createNew) {
      const oldBase = path.basename(existing.cwd || '');
      existing.cwd = resolvedDir;
      if (!existing.customTitle && (existing.title === oldBase || existing.title === 'New session')) {
        existing.title = path.basename(resolvedDir) || existing.title;
      }
      existing.updatedAt = Date.now();
      // Reset persistent Claude worker so the next turn launches inside the new working directory
      const claudeClient = this.claudeClients.get(existing.id);
      if (claudeClient) {
        try { claudeClient.proc?.kill('SIGTERM'); } catch {}
        this.claudeClients.delete(existing.id);
      }
      if (!['claude', 'codex', 'local'].includes(existing.backend)) {
        existing._needsAgyLoad = true;
      }
      this._saveSessionsNow();
      this.broadcast({ type: 'sessions:list', sessions: this.listSessions() });
      return { session: this._sessionMeta(existing), cwd: resolvedDir };
    }
    const created = await this.createSession({ cwd: resolvedDir, backend });
    return { session: this._sessionMeta(created), cwd: resolvedDir };
  }

  listSessions() {
    return Array.from(this.sessions.values())
      .map((s) => this._sessionMeta(s))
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

function resolveUserDirPath(rawPath, baseCwd) {
  const s = String(rawPath || '').trim();
  if (!s) return path.resolve(baseCwd || config.workspaceRoot || os.homedir());
  if (s === '~') return os.homedir();
  if (s.startsWith('~/') || s.startsWith('~\\')) {
    return path.resolve(os.homedir(), s.slice(2));
  }
  if (path.isAbsolute(s)) return path.resolve(s);
  return path.resolve(baseCwd || config.workspaceRoot || os.homedir(), s);
}

function listDirectories(rawPath, baseCwd) {
  const cwd = resolveUserDirPath(rawPath, baseCwd);
  const home = os.homedir();
  try {
    if (!fs.existsSync(cwd)) {
      return { cwd, path: cwd, parent: null, home, dirs: [], error: `Directory not found: ${cwd}` };
    }
    const st = fs.statSync(cwd);
    if (!st.isDirectory()) {
      return { cwd, path: cwd, parent: path.dirname(cwd), home, dirs: [], error: `Not a directory: ${cwd}` };
    }
    const parentCandidate = path.dirname(cwd);
    const parent = parentCandidate && parentCandidate !== cwd ? parentCandidate : null;
    const entries = fs.readdirSync(cwd, { withFileTypes: true });
    const dirs = entries
      .filter((d) => {
        if (!d.isDirectory()) return false;
        if (d.name === '.' || d.name === '..' || d.name === 'node_modules' || d.name === '.git') return false;
        return true;
      })
      .sort((a, b) => {
        const aHidden = a.name.startsWith('.') ? 1 : 0;
        const bHidden = b.name.startsWith('.') ? 1 : 0;
        if (aHidden !== bHidden) return aHidden - bHidden;
        return a.name.localeCompare(b.name, undefined, { sensitivity: 'base' });
      })
      .slice(0, 120)
      .map((d) => ({ name: d.name, path: path.join(cwd, d.name) }));
    return { cwd, path: cwd, parent, home, dirs };
  } catch (err) {
    return { cwd, path: cwd, parent: null, home, dirs: [], error: err?.message || 'Could not list directory' };
  }
}

function getOrbitConfigPath() {
  return path.join(os.homedir(), '.config', 'agy-pocket', 'config.json');
}

function readOrbitConfig() {
  try {
    const p = getOrbitConfigPath();
    if (fs.existsSync(p)) {
      const parsed = JSON.parse(fs.readFileSync(p, 'utf8'));
      if (parsed && typeof parsed === 'object') return parsed;
    }
  } catch {}
  return {};
}

function writeOrbitConfig(patch) {
  try {
    const p = getOrbitConfigPath();
    fs.mkdirSync(path.dirname(p), { recursive: true });
    const cur = readOrbitConfig();
    const next = { ...cur, ...patch };
    fs.writeFileSync(p, JSON.stringify(next, null, 2) + '\n', 'utf8');
    return next;
  } catch {
    return readOrbitConfig();
  }
}

function getEffectiveSyncDefaults() {
  const cfg = readOrbitConfig();
  const home = os.homedir();
  let cloudRepoUrl = String(cfg.cloudRepoUrl || '').trim();
  if (!cloudRepoUrl && fs.existsSync(path.join(home, '.orbit-cloud', '.git'))) {
    cloudRepoUrl = (runGit(['remote', 'get-url', 'origin'], path.join(home, '.orbit-cloud')).stdout || '').trim();
  }
  let setupRepoUrl = String(cfg.setupRepoUrl || '').trim();
  if (!setupRepoUrl && fs.existsSync(path.join(home, '.claude', '.git'))) {
    setupRepoUrl = (runGit(['remote', 'get-url', 'origin'], path.join(home, '.claude')).stdout || '').trim();
  }
  const normSetup = normalizeSetupTargets({
    baseAgent: cfg.setupBaseAgent,
    targets: cfg.setupTargets,
    branch: cfg.claudeBranch || 'main',
    geminiBranch: cfg.geminiBranch || 'gemini',
    syncGemini: cfg.syncGemini !== false,
  });
  const cloudLocations = Array.isArray(cfg.cloudLocations) ? cfg.cloudLocations : [];
  return {
    autoSyncCloud: cfg.autoSyncCloud === true || (cfg.autoSyncCloud === undefined && Boolean(cloudRepoUrl)),
    autoSyncAgentSetup: cfg.autoSyncAgentSetup === true || (cfg.autoSyncAgentSetup === undefined && Boolean(setupRepoUrl)),
    cloudRepoUrl,
    cloudBranch: String(cfg.cloudBranch || 'main').trim() || 'main',
    cloudLocations,
    activeCloudLocationId: String(cfg.activeCloudLocationId || 'primary'),
    setupRepoUrl,
    claudeBranch: normSetup.targets.claude.branch,
    geminiBranch: normSetup.targets.gemini.branch,
    setupBaseAgent: normSetup.baseAgent,
    setupTargets: normSetup.targets,
  };
}

let syncInFlight = false;
let turnAutoSyncTimer = null;

function syncAllConfigured(overrides = {}) {
  if (syncInFlight) {
    return { ok: true, summary: 'Sync already in progress', details: '', conversations: listCloudConversations() };
  }
  syncInFlight = true;
  try {
    const d = { ...getEffectiveSyncDefaults(), ...overrides };
    const parts = [];
    const details = [];
    let allOk = true;

    // 1. Orbit Cloud conversations (primary + any enabled autoSync locations)
    const locs = getConfiguredCloudLocations(d);
    const autoLocs = locs.filter((l) => l.enabled !== false && l.repoUrl && (l.autoSync ?? d.autoSyncCloud));
    for (const loc of autoLocs) {
      const r = syncCloudConversations({
        action: 'sync',
        repoUrl: loc.repoUrl,
        branch: loc.branch,
        locationId: loc.id,
        localPath: loc.localPath,
        name: loc.name,
      });
      parts.push(r.ok ? `cloud(${loc.name}) ✓` : `cloud(${loc.name}) ×`);
      if (!r.ok) allOk = false;
      details.push(`[cloud:${loc.name}] ${(r.log || '').split('\n')[0] || 'ok'}`);
    }

    // 2. Agent setup sync (configurable baseAgent + optional targets; skips absent directories cleanly)
    if (d.autoSyncAgentSetup && d.setupRepoUrl) {
      const norm = normalizeSetupTargets({
        baseAgent: d.setupBaseAgent,
        targets: d.setupTargets,
        branch: d.claudeBranch,
        geminiBranch: d.geminiBranch,
      });
      const baseKey = norm.baseAgent;
      const baseTarget = norm.targets[baseKey];
      const baseDir = getSetupAgentDir(baseKey);
      if (baseTarget.enabled && fs.existsSync(path.join(baseDir, '.git'))) {
        runGit(['pull', '--rebase', '--autostash', 'origin', baseTarget.branch], baseDir);
        runGit(['add', '-A'], baseDir);
        const diff = runGit(['diff', '--cached', '--quiet'], baseDir);
        let committed = false;
        if (diff.status !== 0) {
          const cm = runGit(['commit', '-m', `Auto-sync ${baseKey} setup (${os.hostname()})`], baseDir);
          if (cm.status === 0) committed = true;
        }
        const ps = runGit(['push', 'origin', baseTarget.branch], baseDir);
        const cOk = ps.status === 0;
        parts.push(cOk ? `${baseKey} ✓` : `${baseKey} ×`);
        if (!cOk) allOk = false;
        details.push(`[${baseKey}] ${cOk ? (committed ? `pushed to origin/${baseTarget.branch}` : `up to date with origin/${baseTarget.branch}`) : (ps.stderr || ps.stdout || 'push failed').split('\n')[0]}`);
      }
      for (const k of SETUP_AGENTS) {
        if (k === baseKey) continue;
        const t = norm.targets[k];
        if (!t.enabled) continue;
        const g = syncForkedTargetBranch({
          targetAgent: k,
          baseAgent: baseKey,
          repoUrl: d.setupRepoUrl,
          baseBranch: baseTarget.branch,
          targetBranch: t.branch,
          allowCreateDir: false,
        });
        if (!g.skipped) {
          parts.push(g.ok ? `${k} ✓` : `${k} ×`);
          if (!g.ok) allOk = false;
          details.push(`[${k}] ${g.log}`);
        }
      }
    }

    const summary = parts.length > 0 ? `Synced: ${parts.join(' · ')}` : '';
    return { ok: allOk, summary, details: details.join('\n'), conversations: listCloudConversations() };
  } finally {
    syncInFlight = false;
  }
}

function autoSaveSessionToCloud(sessionId) {
  const d = getEffectiveSyncDefaults();
  const locs = getConfiguredCloudLocations(d);
  const activeLoc = locs.find((l) => l.id === d.activeCloudLocationId) || locs[0];
  if (!activeLoc || (!d.autoSyncCloud && !activeLoc.autoSync) || !activeLoc.repoUrl) return;
  const s = acp.sessions.get(sessionId);
  if (!s || !Array.isArray(s.events) || s.events.length === 0) return;
  // Convert recorded ACP events to clean CloudMessage[] schema
  const messages = [];
  for (const ev of s.events) {
    const u = ev?.update;
    if (!u) continue;
    const kind = u.sessionUpdate || u.type;
    if (kind === 'user_message') {
      const txt = u.content?.text ?? u.text ?? '';
      if (txt) messages.push({ role: 'user', text: txt, timestamp: ev.ts || Date.now() });
    } else if (kind === 'agent_message_chunk') {
      const chunk = u.content?.text ?? u.text ?? '';
      if (!chunk) continue;
      const last = messages[messages.length - 1];
      if (last && last.role === 'assistant') last.text += chunk;
      else messages.push({ role: 'assistant', backend: s.backend || 'agy', text: chunk, timestamp: ev.ts || Date.now() });
    } else if (kind === 'agent_thought_chunk') {
      const chunk = u.content?.text ?? u.text ?? '';
      if (!chunk) continue;
      const last = messages[messages.length - 1];
      if (last && last.role === 'assistant') last.thinking = (last.thinking || '') + chunk;
      else messages.push({ role: 'assistant', backend: s.backend || 'agy', text: '', thinking: chunk, timestamp: ev.ts || Date.now() });
    }
  }
  if (messages.length === 0) return;
  saveCloudConversation({
    id: s.id,
    title: s.title,
    backend: s.backend || 'agy',
    cwd: s.cwd || config.workspaceRoot,
    messages,
    locationId: activeLoc.id,
    name: activeLoc.name,
    localPath: activeLoc.localPath,
    repoUrl: activeLoc.repoUrl,
    branch: activeLoc.branch,
    autoPush: false,
  });
  if (turnAutoSyncTimer) clearTimeout(turnAutoSyncTimer);
  turnAutoSyncTimer = setTimeout(() => {
    turnAutoSyncTimer = null;
    const rep = syncAllConfigured();
    if (rep.summary) acp.broadcast({ type: 'sync:auto_report', ...rep });
  }, 25_000);
}

function getChezmoiThemePath() {
  return path.join(os.homedir(), '.config', 'agy-pocket', 'theme.css');
}

function hasChezmoiTheme() {
  try {
    const cfg = readOrbitConfig();
    const enabledByConfig =
      Boolean(cfg.enableChezmoiTheme) || process.env.ORBIT_CHEZMOI_THEME === '1';
    if (!enabledByConfig) return false;
    return fs.existsSync(getChezmoiThemePath()) && fs.statSync(getChezmoiThemePath()).isFile();
  } catch {
    return false;
  }
}

const CLOUD_ROOT = path.join(os.homedir(), '.orbit-cloud');
const CLOUD_LOCATIONS_ROOT = path.join(os.homedir(), '.orbit-cloud-locations');

function safeCloudId(raw) {
  return String(raw || '').replace(/[^a-zA-Z0-9._-]/g, '_').slice(0, 96) || `conv-${Date.now()}`;
}

function resolveCloudLocation(opt = {}) {
  const rawId = String(opt.locationId || opt.id || 'primary').trim();
  const id = safeCloudId(rawId || 'primary');
  const name = String(opt.name || opt.locationName || (id === 'primary' ? 'Primary' : rawId)).trim() || 'Primary';
  const customLocal = String(opt.localPath || '').trim();
  const rootDir = customLocal
    ? resolveUserDirPath(customLocal, os.homedir())
    : id === 'primary'
      ? CLOUD_ROOT
      : path.join(CLOUD_LOCATIONS_ROOT, id);
  const convDir = path.join(rootDir, 'conversations');
  const repoUrl = String(opt.repoUrl || '').trim();
  const branch = String(opt.branch || 'main').trim() || 'main';
  return { id, name, rootDir, convDir, localPath: customLocal || undefined, repoUrl, branch };
}

function getConfiguredCloudLocations(defaultsObj = null) {
  const cfg = defaultsObj || readOrbitConfig();
  const saved = Array.isArray(cfg.cloudLocations) ? cfg.cloudLocations : [];
  const out = [];
  const seen = new Set();
  for (const raw of saved) {
    if (!raw || typeof raw !== 'object') continue;
    const loc = resolveCloudLocation(raw);
    if (seen.has(loc.id)) continue;
    seen.add(loc.id);
    out.push({
      ...loc,
      enabled: raw.enabled !== false,
      autoSync: typeof raw.autoSync === 'boolean' ? raw.autoSync : undefined,
    });
  }
  if (out.length === 0) {
    const primaryRepo = String(cfg.cloudRepoUrl || '').trim();
    const primaryBranch = String(cfg.cloudBranch || 'main').trim() || 'main';
    out.push({
      ...resolveCloudLocation({ id: 'primary', name: 'Primary', repoUrl: primaryRepo, branch: primaryBranch }),
      enabled: true,
      autoSync: cfg.autoSyncCloud === true,
    });
  }
  return out;
}

function runGitIn(dir, args) {
  const res = spawnSync('git', args, {
    cwd: dir,
    encoding: 'utf8',
    timeout: 60000,
    env: { ...process.env, GIT_TERMINAL_PROMPT: '0' },
  });
  return {
    ok: !res.error && res.status === 0,
    out: `${res.stdout || ''}${res.stderr || ''}`.trim(),
    status: res.status,
  };
}

function listCloudConversations(filterLocationId = '') {
  try {
    const locs = getConfiguredCloudLocations();
    const seenRoots = new Set();
    const out = [];
    for (const loc of locs) {
      if (filterLocationId && loc.id !== safeCloudId(filterLocationId)) continue;
      if (seenRoots.has(loc.rootDir)) continue;
      seenRoots.add(loc.rootDir);
      if (!fs.existsSync(loc.convDir)) continue;
      const files = fs.readdirSync(loc.convDir).filter((f) => f.endsWith('.json'));
      for (const f of files) {
        try {
          const raw = fs.readFileSync(path.join(loc.convDir, f), 'utf8');
          const c = JSON.parse(raw);
          if (!c || typeof c !== 'object') continue;
          out.push({
            id: String(c.id || f.replace(/\.json$/, '')),
            title: String(c.title || 'Untitled conversation'),
            backend: ['agy', 'claude', 'codex', 'local'].includes(c.backend) ? c.backend : 'agy',
            cwd: c.cwd || '',
            sourceHost: c.sourceHost || '',
            locationId: loc.id,
            locationName: loc.name,
            createdAt: Number(c.createdAt || Date.now()),
            updatedAt: Number(c.updatedAt || Date.now()),
            messageCount: Array.isArray(c.messages) ? c.messages.length : 0,
          });
        } catch {}
      }
    }
    return out.sort((a, b) => b.updatedAt - a.updatedAt);
  } catch {
    return [];
  }
}

function initCloudRepo(opt = {}) {
  const loc = resolveCloudLocation(opt);
  const logs = [];
  fs.mkdirSync(loc.convDir, { recursive: true });

  const gitDir = path.join(loc.rootDir, '.git');
  if (!fs.existsSync(gitDir)) {
    const initRes = runGitIn(loc.rootDir, ['init', '-b', loc.branch]);
    if (!initRes.ok) {
      runGitIn(loc.rootDir, ['init']);
      runGitIn(loc.rootDir, ['checkout', '-B', loc.branch]);
    }
    logs.push(`Initialized git repo at ${loc.rootDir} (branch: ${loc.branch})`);
  } else {
    logs.push(`Repository already exists at ${loc.rootDir}`);
  }

  const readmePath = path.join(loc.rootDir, 'README.md');
  if (!fs.existsSync(readmePath)) {
    fs.writeFileSync(
      readmePath,
      `# Orbit Cloud Conversations (${loc.name})\n\nSynced Orbit conversation snapshots are stored in \`conversations/\`.\n`,
      'utf8'
    );
  }
  const keepPath = path.join(loc.convDir, '.gitkeep');
  if (fs.readdirSync(loc.convDir).length === 0) {
    fs.writeFileSync(keepPath, '', 'utf8');
  }

  if (loc.repoUrl) {
    const cur = runGitIn(loc.rootDir, ['remote', 'get-url', 'origin']);
    if (!cur.ok) {
      runGitIn(loc.rootDir, ['remote', 'add', 'origin', loc.repoUrl]);
      logs.push(`Added remote origin -> ${loc.repoUrl}`);
    } else if (cur.out !== loc.repoUrl) {
      runGitIn(loc.rootDir, ['remote', 'set-url', 'origin', loc.repoUrl]);
      logs.push(`Updated remote origin -> ${loc.repoUrl}`);
    }
  }

  runGitIn(loc.rootDir, ['add', 'README.md', 'conversations']);
  const hasHead = runGitIn(loc.rootDir, ['rev-parse', '--verify', 'HEAD']).ok;
  const diff = runGitIn(loc.rootDir, ['diff', '--cached', '--quiet']);
  if (!hasHead || !diff.ok) {
    const cm = runGitIn(loc.rootDir, ['commit', '-m', `Initialize Orbit cloud conversations (${loc.name})`]);
    if (cm.ok) logs.push('Created initial commit.');
    else if (cm.out) logs.push(`Commit note: ${cm.out}`);
  }

  let pushOk = true;
  if (loc.repoUrl) {
    const ps = runGitIn(loc.rootDir, ['push', '-u', 'origin', `HEAD:${loc.branch}`]);
    if (ps.ok) {
      logs.push(`Pushed to origin/${loc.branch}.`);
    } else {
      pushOk = false;
      logs.push(`Local repo ready, but push to origin/${loc.branch} failed: ${ps.out || 'check remote URL & credentials'}`);
    }
  }

  return {
    ok: pushOk,
    location: { id: loc.id, name: loc.name, rootDir: loc.rootDir, branch: loc.branch, repoUrl: loc.repoUrl },
    log: logs.filter(Boolean).join('\n'),
    conversations: listCloudConversations(),
  };
}

function ensureCloudRepo(opt = {}) {
  const loc = resolveCloudLocation(opt);
  const logs = [];
  fs.mkdirSync(loc.rootDir, { recursive: true });
  const gitDir = path.join(loc.rootDir, '.git');
  if (!fs.existsSync(gitDir)) {
    if (loc.repoUrl) {
      const entries = fs.readdirSync(loc.rootDir);
      if (entries.length === 0) {
        const cl = runGitIn(path.dirname(loc.rootDir), ['clone', '--branch', loc.branch, loc.repoUrl, loc.rootDir]);
        logs.push(cl.out || (cl.ok ? `Cloned ${loc.repoUrl}` : 'Clone failed'));
        if (!cl.ok) {
          const cl2 = runGitIn(path.dirname(loc.rootDir), ['clone', loc.repoUrl, loc.rootDir]);
          logs.push(cl2.out);
          if (!cl2.ok) {
            runGitIn(loc.rootDir, ['init', '-b', loc.branch]);
            runGitIn(loc.rootDir, ['remote', 'add', 'origin', loc.repoUrl]);
          }
        }
      } else {
        runGitIn(loc.rootDir, ['init', '-b', loc.branch]);
        runGitIn(loc.rootDir, ['remote', 'add', 'origin', loc.repoUrl]);
      }
    } else {
      runGitIn(loc.rootDir, ['init', '-b', loc.branch]);
    }
  } else if (loc.repoUrl) {
    const cur = runGitIn(loc.rootDir, ['remote', 'get-url', 'origin']);
    if (!cur.ok) runGitIn(loc.rootDir, ['remote', 'add', 'origin', loc.repoUrl]);
    else if (cur.out !== loc.repoUrl) runGitIn(loc.rootDir, ['remote', 'set-url', 'origin', loc.repoUrl]);
  }
  fs.mkdirSync(loc.convDir, { recursive: true });
  return { loc, log: logs.filter(Boolean).join('\n') };
}

function syncCloudConversations(opt = {}) {
  const action = opt.action || 'sync';
  const logs = [];
  const { loc, log: initLog } = ensureCloudRepo(opt);
  if (initLog) logs.push(initLog);

  if (action === 'status') {
    const st = runGitIn(loc.rootDir, ['status', '-sb']);
    if (st.out) logs.push(`[${loc.name}] ${st.out}`);
    return { ok: true, log: logs.join('\n') || `[${loc.name}] Cloud store ready.`, conversations: listCloudConversations() };
  }

  if (!loc.repoUrl) {
    return {
      ok: false,
      log: `Set a Git repository URL for "${loc.name}" in Settings -> Cloud Conversations first.`,
      conversations: listCloudConversations(),
    };
  }

  const add = runGitIn(loc.rootDir, ['add', 'conversations']);
  if (add.out) logs.push(add.out);
  const diff = runGitIn(loc.rootDir, ['diff', '--cached', '--quiet']);
  if (!diff.ok) {
    const cm = runGitIn(loc.rootDir, ['commit', '-m', `orbit cloud sync (${os.hostname()})`]);
    if (cm.out) logs.push(cm.out);
  }

  const pull = runGitIn(loc.rootDir, ['pull', '--rebase', '--autostash', 'origin', loc.branch]);
  if (pull.out) logs.push(pull.out);

  const push = runGitIn(loc.rootDir, ['push', '-u', 'origin', `HEAD:${loc.branch}`]);
  if (push.out) logs.push(push.out);

  return {
    ok: push.ok,
    log: logs.filter(Boolean).join('\n') || (push.ok ? `Synced "${loc.name}".` : `Cloud sync failed for "${loc.name}".`),
    conversations: listCloudConversations(),
  };
}

function saveCloudConversation({
  id,
  title,
  backend = 'agy',
  cwd = '',
  messages = [],
  repoUrl = '',
  branch = 'main',
  locationId = 'primary',
  name = '',
  localPath = '',
  autoPush = false,
}) {
  const loc = resolveCloudLocation({ locationId, name, localPath, repoUrl, branch });
  fs.mkdirSync(loc.convDir, { recursive: true });
  const safeId = safeCloudId(id);
  const filePath = path.join(loc.convDir, `${safeId}.json`);
  const now = Date.now();
  let createdAt = now;
  try {
    if (fs.existsSync(filePath)) {
      const prev = JSON.parse(fs.readFileSync(filePath, 'utf8'));
      if (prev?.createdAt) createdAt = Number(prev.createdAt);
    }
  } catch {}
  const payload = {
    version: 1,
    id: safeId,
    title: String(title || 'Untitled conversation').slice(0, 120),
    backend: ['agy', 'claude', 'codex', 'local'].includes(backend) ? backend : 'agy',
    cwd: String(cwd || ''),
    sourceHost: os.hostname(),
    locationId: loc.id,
    locationName: loc.name,
    createdAt,
    updatedAt: now,
    messages: Array.isArray(messages)
      ? messages.slice(-500).map((m) => ({
          role: m.role || 'assistant',
          backend: m.backend,
          text: String(m.text || ''),
          thinking: m.thinking ? String(m.thinking) : undefined,
          timestamp: Number(m.timestamp || now),
        }))
      : [],
  };
  fs.writeFileSync(filePath, JSON.stringify(payload, null, 2));
  let syncRes = null;
  if (autoPush && loc.repoUrl) {
    syncRes = syncCloudConversations({
      action: 'sync',
      repoUrl: loc.repoUrl,
      branch: loc.branch,
      locationId: loc.id,
      name: loc.name,
      localPath: loc.localPath,
    });
  }
  return {
    ok: syncRes ? syncRes.ok : true,
    conversation: payload,
    conversations: listCloudConversations(),
    log: syncRes?.log || `Saved cloud conversation ${safeId} (${loc.name})`,
  };
}

function loadCloudConversation(id, locationOpt = null) {
  const safeId = safeCloudId(id);
  const locs = locationOpt && (locationOpt.locationId || locationOpt.localPath)
    ? [resolveCloudLocation(locationOpt), ...getConfiguredCloudLocations()]
    : getConfiguredCloudLocations();
  for (const loc of locs) {
    const filePath = path.join(loc.convDir, `${safeId}.json`);
    if (fs.existsSync(filePath)) {
      try {
        const parsed = JSON.parse(fs.readFileSync(filePath, 'utf8'));
        return { ...parsed, locationId: loc.id, locationName: loc.name };
      } catch {}
    }
  }
  return null;
}

function checkAuthStatus() {
  const home = os.homedir();
  const hasFile = (...segs) => {
    try {
      return fs.existsSync(path.join(home, ...segs));
    } catch {
      return false;
    }
  };
  let claudeAuthed = Boolean(process.env.ANTHROPIC_API_KEY) || hasFile('.claude', '.credentials.json');
  if (!claudeAuthed) {
    try {
      const r = spawnSync(config.claudeBin, ['auth', 'status'], {
        timeout: 4000,
        encoding: 'utf8',
        stdio: 'pipe',
        env: { ...process.env, DISABLE_AUTOUPDATER: '1' },
      });
      if (r.status === 0 && r.stdout) {
        const parsed = JSON.parse(r.stdout);
        claudeAuthed = Boolean(parsed?.loggedIn);
      }
    } catch {}
  }
  return {
    agy: Boolean(process.env.GEMINI_API_KEY) || hasFile('.gemini', 'antigravity-cli'),
    claude: claudeAuthed,
    codex: Boolean(process.env.OPENAI_API_KEY) || hasFile('.codex', 'auth.json'),
    local: true,
  };
}

function getLocalLanIps() {
  const out = [];
  try {
    const nets = os.networkInterfaces();
    for (const addrs of Object.values(nets)) {
      for (const a of addrs || []) {
        if (a.family === 'IPv4' && !a.internal && !a.address.startsWith('169.254.')) {
          out.push(a.address);
        }
      }
    }
  } catch {}
  return out;
}

const activeAuthProcs = new Map();
let activeClaudeRc = { proc: null, running: false, url: '', log: '' };

function getClaudeRcStatus() {
  return {
    available: !isTermuxEnv,
    running: activeClaudeRc.running,
    url: activeClaudeRc.url,
    log: activeClaudeRc.log,
  };
}

function getPairingInfo() {
  const ips = getLocalLanIps();
  const isLan = config.host === '0.0.0.0' || config.host === '::';
  const primaryHost = isLan && ips.length > 0 ? ips[0] : config.host === '0.0.0.0' ? '127.0.0.1' : config.host;
  const primaryUrl = `http://${primaryHost}:${config.port}`;
  const kind = isTermuxEnv ? 'phone' : 'pc';
  const label = os.hostname() || (kind === 'phone' ? 'Phone' : 'PC');
  const qs = new URLSearchParams({ url: primaryUrl, kind, label });
  if (config.token) qs.set('token', config.token);
  return {
    host: config.host,
    port: config.port,
    isLan,
    ips,
    token: config.token,
    kind,
    label,
    primaryUrl,
    pairingUri: `orbit://pair?${qs.toString()}`,
  };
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

  if (u.pathname === '/chezmoi-theme.css') {
    const tp = getChezmoiThemePath();
    if (hasChezmoiTheme() && fs.existsSync(tp) && fs.statSync(tp).isFile()) {
      res.writeHead(200, { 'Content-Type': 'text/css; charset=utf-8', 'Cache-Control': 'no-cache' });
      fs.createReadStream(tp).pipe(res);
    } else {
      res.writeHead(404, { 'Content-Type': 'text/css; charset=utf-8' });
      res.end('/* chezmoi theme disabled or not present on this host */\n');
    }
    return;
  }

  if (u.pathname === '/health') {
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({
      ok: true,
      name: 'agy-pocket-bridge',
      version: BRIDGE_VERSION,
      host: os.hostname(),
      platform: process.platform,
      arch: process.arch,
      agyBin: config.agyBin,
      agyAvailable,
      chezmoiAvailable: hasChezmoiTheme(),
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

let cachedEditorInfo = null;
let cachedEditorAt = 0;

function detectEditors(force = false) {
  const now = Date.now();
  if (!force && cachedEditorInfo && now - cachedEditorAt < 60_000) {
    return cachedEditorInfo;
  }
  const candidates = ['micro', 'nano', 'nvim', 'vim', 'vi', 'hx', 'emacs'];
  if (process.platform === 'win32') {
    const detected = candidates.filter((c) => checkCliStatus(c, ['--version']).available);
    const envEd = (process.env.VISUAL || process.env.EDITOR || '').trim();
    const resolved = envEd || detected[0] || 'micro';
    const source = process.env.VISUAL ? '$VISUAL' : process.env.EDITOR ? '$EDITOR' : 'fallback';
    cachedEditorInfo = { resolved, source, detected };
    cachedEditorAt = now;
    return cachedEditorInfo;
  }
  const bashBin = process.env.PREFIX ? path.join(process.env.PREFIX, 'bin', 'bash') : 'bash';
  const probeScript = [
    '[ -f "$HOME/.profile" ] && . "$HOME/.profile" >/dev/null 2>&1 || true',
    '[ -f "$HOME/.bashrc" ] && . "$HOME/.bashrc" >/dev/null 2>&1 || true',
    'printf "VISUAL=%s\\n" "${VISUAL:-}"',
    'printf "EDITOR=%s\\n" "${EDITOR:-}"',
    'printf "GIT=%s\\n" "$(git config --global core.editor 2>/dev/null || true)"',
    'FOUND=""',
    `for c in ${candidates.join(' ')}; do if command -v "$c" >/dev/null 2>&1; then FOUND="$FOUND $c"; fi; done`,
    'printf "FOUND=%s\\n" "$FOUND"',
  ].join('; ');
  const res = spawnSync(bashBin, ['-c', probeScript], {
    encoding: 'utf8',
    timeout: 4000,
    env: { ...process.env, TERM: 'xterm-256color' },
  });
  const out = String(res.stdout || '');
  const getField = (k) => {
    const m = out.match(new RegExp(`^${k}=(.*)$`, 'm'));
    return m ? m[1].trim() : '';
  };
  const visual = getField('VISUAL');
  const editor = getField('EDITOR');
  const gitEd = getField('GIT');
  const detected = getField('FOUND').split(/\s+/).filter(Boolean);
  let resolved = '';
  let source = 'fallback';
  if (visual) {
    resolved = visual;
    source = '$VISUAL';
  } else if (editor) {
    resolved = editor;
    source = '$EDITOR';
  } else if (gitEd) {
    resolved = gitEd;
    source = 'git core.editor';
  } else if (detected.length > 0) {
    resolved = detected[0];
    source = 'fallback';
  } else {
    resolved = 'micro';
    source = 'auto-install';
  }
  cachedEditorInfo = { resolved, source, detected };
  cachedEditorAt = now;
  return cachedEditorInfo;
}

function sanitizeEditorCmd(raw) {
  const s = String(raw || '').trim();
  if (!s || s.toLowerCase() === 'auto') return '';
  if (!/^[a-zA-Z0-9._/+ -]{1,80}$/.test(s)) return '';
  return s;
}

function getBridgeBuildTag() {
  try {
    const p = path.join(__dirname, 'bridge-version.txt');
    if (fs.existsSync(p)) {
      const s = fs.readFileSync(p, 'utf8').trim();
      if (s) return s;
    }
  } catch {}
  return BRIDGE_VERSION;
}

function probeCliVersionAsync(bin, args = ['--version'], timeoutMs = 2500) {
  return new Promise((resolve) => {
    let stdout = '';
    let stderr = '';
    let settled = false;
    const finish = (ok) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve({ ok, stdout: stdout.trim(), stderr: stderr.trim() });
    };
    let proc;
    try {
      proc = spawn(bin, args, {
        stdio: ['ignore', 'pipe', 'pipe'],
        env: { ...process.env, DISABLE_AUTOUPDATER: '1' },
        shell: process.platform === 'win32' && /\.cmd$/i.test(bin),
        windowsHide: true,
      });
    } catch {
      finish(false);
      return;
    }
    const timer = setTimeout(() => {
      try { proc.kill('SIGTERM'); } catch {}
      finish(false);
    }, timeoutMs);
    proc.stdout?.setEncoding('utf8');
    proc.stderr?.setEncoding('utf8');
    proc.stdout?.on('data', (c) => { stdout += c; });
    proc.stderr?.on('data', (c) => { stderr += c; });
    proc.on('error', () => finish(false));
    proc.on('close', (code) => finish(code === 0));
  });
}

function extractVersionString(raw) {
  const clean = String(raw || '')
    .replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, '')
    .trim();
  if (!clean) return null;
  const semver = clean.match(/\bv?(\d+\.\d+(?:\.\d+)?(?:-[0-9A-Za-z.-]+)?)\b/);
  if (semver) return semver[1];
  const firstLine = clean.split(/\r?\n/).map((l) => l.trim()).find(Boolean) || '';
  if (!firstLine) return null;
  return firstLine.slice(0, 48);
}

let cachedVersionInfo = null;
let cachedVersionAt = 0;
let versionProbePromise = null;

function getBaselineVersionInfo(availHints = {}) {
  return {
    bridgeVersion: BRIDGE_VERSION,
    bridgeBuildTag: getBridgeBuildTag(),
    hostKind: isTermuxEnv ? 'termux' : 'pc',
    nodeVersion: process.version,
    termuxVersion: process.env.TERMUX_VERSION || null,
    termuxSetupVersion: isTermuxEnv ? getBridgeBuildTag() : `${process.platform}/${process.arch}`,
    agents: {
      agy: {
        installed: Boolean(availHints.agy ?? cachedVersionInfo?.agents?.agy?.installed ?? agyAvailable),
        version: cachedVersionInfo?.agents?.agy?.version ?? acp.agentInfo?.version ?? null,
      },
      claude: {
        installed: Boolean(availHints.claude ?? cachedVersionInfo?.agents?.claude?.installed ?? false),
        version: cachedVersionInfo?.agents?.claude?.version ?? null,
      },
      codex: {
        installed: Boolean(availHints.codex ?? cachedVersionInfo?.agents?.codex?.installed ?? false),
        version: cachedVersionInfo?.agents?.codex?.version ?? null,
      },
      local: isTermuxEnv
        ? { installed: false, version: null }
        : {
            installed: Boolean(availHints.local ?? cachedVersionInfo?.agents?.local?.installed ?? false),
            version: cachedVersionInfo?.agents?.local?.version ?? null,
          },
    },
    editors: {
      micro: cachedVersionInfo?.editors?.micro ?? null,
    },
  };
}

function collectVersionInfo(force = false) {
  const now = Date.now();
  if (!force && cachedVersionInfo && now - cachedVersionAt < 300_000) {
    return Promise.resolve(cachedVersionInfo);
  }
  if (versionProbePromise && !force) return versionProbePromise;

  const coderBin = process.platform === 'win32' ? 'coder.cmd' : 'coder';
  const task = Promise.all([
    probeCliVersionAsync(config.agyBin, ['--version']),
    probeCliVersionAsync(config.claudeBin, ['--version']),
    probeCliVersionAsync(config.codexBin, ['--version']),
    probeCliVersionAsync('micro', ['--version']),
    isTermuxEnv ? Promise.resolve({ ok: false, stdout: '', stderr: '' }) : probeCliVersionAsync('ollama', ['--version']),
    isTermuxEnv ? Promise.resolve({ ok: false, stdout: '', stderr: '' }) : probeCliVersionAsync(coderBin, ['--version']),
  ]).then(([agyRes, claudeRes, codexRes, microRes, ollamaRes, coderRes]) => {
    const agyVer = agyRes.ok ? extractVersionString(agyRes.stdout || agyRes.stderr) : (acp.agentInfo?.version || null);
    const agyInstalled = agyRes.ok || checkAgyAvailable(config.agyBin);
    const claudeVer = claudeRes.ok ? extractVersionString(claudeRes.stdout || claudeRes.stderr) : null;
    const codexVer = codexRes.ok ? extractVersionString(codexRes.stdout || codexRes.stderr) : null;
    const microVer = microRes.ok ? extractVersionString(microRes.stdout || microRes.stderr) : null;

    let localInstalled = false;
    let localVer = null;
    if (!isTermuxEnv) {
      const parts = [];
      if (ollamaRes.ok) {
        const ov = extractVersionString(ollamaRes.stdout || ollamaRes.stderr);
        parts.push(ov ? `ollama ${ov}` : 'ollama');
      }
      if (coderRes.ok) {
        const cv = extractVersionString(coderRes.stdout || coderRes.stderr);
        parts.push(cv ? `coder ${cv}` : 'coder');
      }
      localInstalled = parts.length > 0;
      localVer = parts.length > 0 ? parts.join(' · ') : null;
    }

    cachedVersionInfo = {
      bridgeVersion: BRIDGE_VERSION,
      bridgeBuildTag: getBridgeBuildTag(),
      hostKind: isTermuxEnv ? 'termux' : 'pc',
      nodeVersion: process.version,
      termuxVersion: process.env.TERMUX_VERSION || null,
      termuxSetupVersion: isTermuxEnv ? getBridgeBuildTag() : `${process.platform}/${process.arch}`,
      agents: {
        agy: { installed: agyInstalled, version: agyVer },
        claude: { installed: claudeRes.ok, version: claudeVer },
        codex: { installed: codexRes.ok, version: codexVer },
        local: { installed: localInstalled, version: localVer },
      },
      editors: {
        micro: microVer,
      },
    };
    cachedVersionAt = Date.now();
    return cachedVersionInfo;
  }).finally(() => {
    versionProbePromise = null;
  });

  versionProbePromise = task;
  return task;
}

wssAcp.on('connection', (ws) => {
  acp.clients.add(ws);
  const agyStatus = checkCliStatus(config.agyBin, ['--help']);
  const claudeStatus = checkCliStatus(config.claudeBin, ['--version']);
  const codexStatus = checkCliStatus(config.codexBin, ['--version']);
  const currentAvailable = agyStatus.available;
  const claudeAvailable = claudeStatus.available;
  const codexAvailable = codexStatus.available;
  const initialAgyError =
    acp.lastAgyError ||
    (!currentAvailable
      ? acp._classifyAgyError(agyStatus.errorMessage || `'${config.agyBin}' was not found on PATH (ENOENT)`, agyStatus.stderr)
      : null);
  const initialClaudeError = buildClaudeError(claudeStatus);
  const initialCodexError = !codexAvailable
    ? {
        message: codexStatus.errorMessage || `'${config.codexBin}' was not found on PATH (ENOENT)`,
        stderr: (codexStatus.stderr || '').slice(-400),
        hint: 'Tap "Install Codex CLI" below (or run `npm install -g @openai/codex`), then sign in with `/login` (`codex login`).',
      }
    : null;
  ws.send(JSON.stringify({
    type: 'bridge:hello',
    version: BRIDGE_VERSION,
    bridgeBuildTag: getBridgeBuildTag(),
    versionInfo: cachedVersionInfo || getBaselineVersionInfo({
      agy: currentAvailable,
      claude: claudeAvailable,
      codex: codexAvailable,
      local: !isTermuxEnv,
    }),
    host: os.hostname(),
    platform: process.platform,
    chezmoiAvailable: hasChezmoiTheme(),
    authStatus: checkAuthStatus(),
    pairing: getPairingInfo(),
    claudeRc: getClaudeRcStatus(),
    editorInfo: detectEditors(),
    syncDefaults: getEffectiveSyncDefaults(),
    agyAvailable: currentAvailable,
    claudeAvailable,
    codexAvailable,
    localAvailable: !isTermuxEnv,
    agyError: initialAgyError,
    claudeError: initialClaudeError,
    codexError: initialCodexError,
    acpRunning: Boolean(acp.proc && acp.initialized),
    workspaceRoot: config.workspaceRoot,
    sessions: acp.listSessions(),
    pendingPermissions: Array.from(acp.pendingPermissions.values()),
    usageLimits: lastLimitsSnapshot,
    availableModelsByBackend: {
      agy: currentAvailable ? cachedAgyModels : [],
      claude: claudeAvailable ? CLAUDE_DEFAULT_MODELS : [],
      codex: codexAvailable ? CODEX_DEFAULT_MODELS : [],
      local: !isTermuxEnv ? cachedLocalModels : [],
    },
  }));
  if (!isTermuxEnv) {
    probeLocalLlm()
      .then((info) => {
        if (ws.readyState === 1) {
          ws.send(JSON.stringify({
            type: 'local:status',
            available: info.available,
            ollamaUp: info.ollamaUp,
            coderAvailable: info.coderAvailable,
            models: info.models,
            error: info.error,
          }));
        }
      })
      .catch(() => {});
  }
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
  collectVersionInfo(false)
    .then((versionInfo) => {
      if (ws.readyState === 1) ws.send(JSON.stringify({ type: 'bridge:versions', versionInfo }));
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
        case 'session:rename': {
          const session = acp.renameSession(msg.sessionId, msg.title);
          reply({ type: 'session:renamed', session });
          break;
        }
        case 'session:set_cwd': {
          const res = await acp.setCwd(msg.sessionId, msg.cwd, {
            createNew: Boolean(msg.createNew),
            backend: msg.backend || 'agy',
          });
          reply({ type: 'session:cwd_updated', session: res.session, cwd: res.cwd });
          break;
        }
        case 'fs:list_dirs': {
          const listing = listDirectories(msg.path, msg.baseCwd || config.workspaceRoot);
          reply({ type: 'fs:dirs', ...listing });
          break;
        }
        case 'versions:refresh': {
          const versionInfo = await collectVersionInfo(true);
          acp.broadcast({ type: 'bridge:versions', versionInfo });
          reply({ type: 'bridge:versions', versionInfo });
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
        case 'setup:install_codex': {
          const script = path.join(__dirname, 'install-codex.sh');
          acp.broadcast({ type: 'setup:started', target: 'codex' });
          const cmd = process.platform === 'win32'
            ? ['npm', ['install', '-g', '@openai/codex']]
            : fs.existsSync(script)
              ? ['bash', [script]]
              : ['npm', ['install', '-g', '@openai/codex']];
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
            const codexStatus = checkCliStatus(config.codexBin, ['--version']);
            const nowAvailable = codexStatus.available;
            acp.broadcast({
              type: 'bridge:codex_error',
              error: ok && nowAvailable
                ? null
                : {
                    message: codexStatus.errorMessage || `Codex install exited with code ${code}`,
                    stderr: (codexStatus.stderr || '').slice(-400),
                    hint: isTermuxEnv
                      ? 'On Android Termux, @openai/codex native binaries may be unsupported — connect to a PC bridge for Codex, or check the install log above.'
                      : 'Verify npm global bin is on PATH, then run `codex login`.',
                  },
            });
            if (nowAvailable) {
              acp.broadcast({ type: 'models:list', backend: 'codex', models: CODEX_DEFAULT_MODELS });
            }
            acp.broadcast({
              type: 'setup:done',
              target: 'codex',
              ok: ok && nowAvailable,
              exitCode: code,
              codexAvailable: nowAvailable,
            });
            collectVersionInfo(true).then((versionInfo) => acp.broadcast({ type: 'bridge:versions', versionInfo })).catch(() => {});
          });
          reply({ type: 'setup:accepted' });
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
            collectVersionInfo(true).then((versionInfo) => acp.broadcast({ type: 'bridge:versions', versionInfo })).catch(() => {});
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
            collectVersionInfo(true).then((versionInfo) => acp.broadcast({ type: 'bridge:versions', versionInfo })).catch(() => {});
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
        case 'file:read': {
          const full = resolveUserFilePath(msg.path, msg.cwd || config.workspaceRoot);
          if (!full || !fs.existsSync(full)) {
            reply({ type: 'bridge:error', message: `File not found: ${msg.path}` });
            break;
          }
          const st = fs.statSync(full);
          if (!st.isFile()) {
            reply({ type: 'bridge:error', message: `Not a regular file: ${msg.path}` });
            break;
          }
          if (st.size > 2 * 1024 * 1024) {
            reply({ type: 'bridge:error', message: `File too large for visual editor (${Math.round(st.size / 1024)} KB, max 2 MB)` });
            break;
          }
          const content = fs.readFileSync(full, 'utf8');
          reply({ type: 'file:content', path: full, content, size: st.size, mtimeMs: st.mtimeMs });
          break;
        }
        case 'file:write': {
          const full = resolveUserFilePath(msg.path, msg.cwd || config.workspaceRoot);
          if (!full) {
            reply({ type: 'bridge:error', message: `Invalid file path: ${msg.path}` });
            break;
          }
          const text = typeof msg.content === 'string' ? msg.content : '';
          if (Buffer.byteLength(text, 'utf8') > 4 * 1024 * 1024) {
            reply({ type: 'bridge:error', message: 'File content exceeds 4 MB safety limit.' });
            break;
          }
          fs.mkdirSync(path.dirname(full), { recursive: true });
          fs.writeFileSync(full, text, 'utf8');
          const st = fs.statSync(full);
          reply({ type: 'file:saved', path: full, bytes: st.size, mtimeMs: st.mtimeMs });
          break;
        }
        case 'bridge:update_files': {
          // Allow the updated Orbit Android APK to push its bundled bridge scripts directly to Termux
          // and automatically re-run termux-setup.sh + restart the bridge.
          if (process.platform === 'win32') {
            reply({ type: 'bridge:error', message: 'bridge:update_files is only for Android Termux.' });
            break;
          }
          const allowed = new Set([
            'package.json',
            'server.mjs',
            'pty-helper.py',
            'termux-setup.sh',
            'install-agy.sh',
            'install-claude.sh',
            'install-codex.sh',
            'bridge-version.txt',
          ]);
          const filesObj = msg.files && typeof msg.files === 'object' ? msg.files : null;
          if (!filesObj) {
            reply({ type: 'bridge:error', message: 'Missing files map in bridge:update_files' });
            break;
          }
          const stagingDir = path.join(os.homedir(), '.agy-pocket', 'bridge-update');
          fs.mkdirSync(stagingDir, { recursive: true });
          let written = 0;
          for (const [name, b64] of Object.entries(filesObj)) {
            if (!allowed.has(name) || typeof b64 !== 'string') continue;
            const buf = Buffer.from(b64, 'base64');
            const dst = path.join(stagingDir, name);
            fs.writeFileSync(dst, buf);
            if (name.endsWith('.sh') || name.endsWith('.py')) {
              try { fs.chmodSync(dst, 0o755); } catch {}
            }
            written++;
          }
          if (written === 0) {
            reply({ type: 'bridge:error', message: 'No valid bridge files provided.' });
            break;
          }
          const setupScript = path.join(stagingDir, 'termux-setup.sh');
          if (!fs.existsSync(setupScript)) {
            // Fall back to copying straight into __dirname and restarting
            for (const name of fs.readdirSync(stagingDir)) {
              fs.copyFileSync(path.join(stagingDir, name), path.join(__dirname, name));
            }
          }
          reply({ type: 'bridge:update_started', written, buildTag: String(msg.buildTag || '') });
          const bashBin = process.env.PREFIX ? path.join(process.env.PREFIX, 'bin', 'bash') : 'bash';
          setTimeout(() => {
            if (fs.existsSync(setupScript)) {
              const child = spawn(bashBin, [setupScript], {
                detached: true,
                stdio: 'ignore',
                env: { ...process.env },
              });
              child.unref();
            } else {
              const startScript = path.join(os.homedir(), '.agy-pocket', 'start-bridge.sh');
              const child = spawn(bashBin, [startScript, '--restart'], {
                detached: true,
                stdio: 'ignore',
              });
              child.unref();
            }
            process.exit(0);
          }, 250);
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
            geminiBranch: msg.geminiBranch || 'gemini',
            syncGemini: msg.syncGemini !== false,
            baseAgent: msg.baseAgent || 'claude',
            targets: msg.targets || null,
            message: msg.message,
          });
          reply({ type: 'sync:result', action, ...res });
          break;
        }
        case 'sync:merge_branch': {
          const res = syncPeerBranch({
            repoUrl: msg.repoUrl || '',
            baseAgent: msg.baseAgent || 'claude',
            baseBranch: msg.baseBranch || msg.branch || 'main',
            otherBranch: msg.otherBranch || '',
            direction: msg.direction || 'bidirectional',
            targets: msg.targets || null,
          });
          reply({ type: 'sync:branch_result', direction: msg.direction || 'bidirectional', otherBranch: msg.otherBranch || '', ...res });
          break;
        }
        case 'sync:configure': {
          const saved = writeOrbitConfig({
            ...(typeof msg.autoSyncCloud === 'boolean' ? { autoSyncCloud: msg.autoSyncCloud } : {}),
            ...(typeof msg.autoSyncAgentSetup === 'boolean' ? { autoSyncAgentSetup: msg.autoSyncAgentSetup } : {}),
            ...(typeof msg.cloudRepoUrl === 'string' ? { cloudRepoUrl: msg.cloudRepoUrl.trim() } : {}),
            ...(typeof msg.cloudBranch === 'string' ? { cloudBranch: msg.cloudBranch.trim() || 'main' } : {}),
            ...(Array.isArray(msg.cloudLocations) ? { cloudLocations: msg.cloudLocations } : {}),
            ...(typeof msg.activeCloudLocationId === 'string' ? { activeCloudLocationId: msg.activeCloudLocationId.trim() || 'primary' } : {}),
            ...(typeof msg.setupRepoUrl === 'string' ? { setupRepoUrl: msg.setupRepoUrl.trim() } : {}),
            ...(typeof msg.claudeBranch === 'string' ? { claudeBranch: msg.claudeBranch.trim() || 'main' } : {}),
            ...(typeof msg.geminiBranch === 'string' ? { geminiBranch: msg.geminiBranch.trim() || 'gemini' } : {}),
            ...(typeof msg.syncGemini === 'boolean' ? { syncGemini: msg.syncGemini } : {}),
            ...(typeof msg.setupBaseAgent === 'string' && SETUP_AGENTS.includes(msg.setupBaseAgent) ? { setupBaseAgent: msg.setupBaseAgent } : {}),
            ...(msg.setupTargets && typeof msg.setupTargets === 'object' ? { setupTargets: msg.setupTargets } : {}),
          });
          reply({ type: 'sync:configured', ok: true, syncDefaults: getEffectiveSyncDefaults(), config: saved });
          break;
        }
        case 'sync:all': {
          const rep = syncAllConfigured();
          if (rep.summary) acp.broadcast({ type: 'sync:auto_report', ...rep });
          reply({ type: 'sync:all_result', ...rep });
          break;
        }
        case 'cloud:init': {
          const res = initCloudRepo({
            locationId: msg.locationId || msg.id || 'primary',
            name: msg.name || '',
            repoUrl: msg.repoUrl || '',
            branch: msg.branch || 'main',
            localPath: msg.localPath || '',
          });
          reply({ type: 'cloud:inited', ...res });
          break;
        }
        case 'cloud:status':
        case 'cloud:sync': {
          const action = msg.type.split(':')[1];
          const res = syncCloudConversations({
            action,
            repoUrl: msg.repoUrl || '',
            branch: msg.branch || 'main',
            locationId: msg.locationId || 'primary',
            name: msg.name || '',
            localPath: msg.localPath || '',
          });
          reply({ type: 'cloud:result', action, ...res });
          break;
        }
        case 'cloud:list': {
          reply({ type: 'cloud:list', ok: true, conversations: listCloudConversations(msg.locationId || '') });
          break;
        }
        case 'cloud:save': {
          const res = saveCloudConversation({
            id: msg.id || msg.sessionId,
            title: msg.title,
            backend: msg.backend || 'agy',
            cwd: msg.cwd || config.workspaceRoot,
            messages: msg.messages || [],
            repoUrl: msg.repoUrl || '',
            branch: msg.branch || 'main',
            locationId: msg.locationId || 'primary',
            name: msg.name || '',
            localPath: msg.localPath || '',
            autoPush: Boolean(msg.autoPush),
          });
          reply({ type: 'cloud:saved', ...res });
          break;
        }
        case 'cloud:load': {
          const conv = loadCloudConversation(msg.id, {
            locationId: msg.locationId || '',
            localPath: msg.localPath || '',
          });
          if (!conv) {
            reply({ type: 'bridge:error', message: `Cloud conversation '${msg.id}' not found` });
          } else {
            reply({ type: 'cloud:loaded', ok: true, conversation: conv });
          }
          break;
        }
        case 'auth:status': {
          reply({ type: 'auth:status', authStatus: checkAuthStatus() });
          break;
        }
        case 'auth:start': {
          const b = msg.backend === 'claude' ? 'claude' : msg.backend === 'codex' ? 'codex' : 'agy';
          const prev = activeAuthProcs.get(b);
          if (prev) {
            try { prev.kill(); } catch {}
            activeAuthProcs.delete(b);
          }
          const cmdSpec =
            b === 'claude'
              ? [config.claudeBin, ['auth', 'login']]
              : b === 'codex'
                ? [config.codexBin, ['login']]
                : [config.agyBin, ['acp', '--login']];

          acp.broadcast({ type: 'auth:started', backend: b, command: `${cmdSpec[0]} ${cmdSpec[1].join(' ')}` });
          const seenUrls = new Set();
          const emitCleanText = (rawText) => {
            const clean = rawText
              .replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, '')
              .replace(/\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g, '');
            if (clean) acp.broadcast({ type: 'auth:log', backend: b, text: clean });
            const matches = clean.match(/https?:\/\/[^\s"'<>)\]]+/g) || [];
            for (const u of matches) {
              const trimmedUrl = u.replace(/[.,;:]+$/, '');
              if (!seenUrls.has(trimmedUrl)) {
                seenUrls.add(trimmedUrl);
                acp.broadcast({ type: 'auth:url', backend: b, url: trimmedUrl });
              }
            }
          };

          const helperPath = path.join(__dirname, 'pty-helper.py');
          const usePty = process.platform !== 'win32' && fs.existsSync(helperPath);

          if (usePty) {
            const proc = spawn('python3', [helperPath, cmdSpec[0], ...cmdSpec[1]], {
              cwd: config.workspaceRoot,
              stdio: ['pipe', 'pipe', 'pipe'],
              env: {
                ...process.env,
                DISABLE_AUTOUPDATER: '1',
                BROWSER: 'echo',
                AGY_POCKET_CWD: config.workspaceRoot,
                AGY_POCKET_COLS: '400',
                AGY_POCKET_ROWS: '28',
              },
            });
            activeAuthProcs.set(b, {
              kill: () => { try { proc.kill('SIGTERM'); } catch {} },
              sendInput: (txt) => {
                if (proc.stdin && proc.stdin.writable) {
                  proc.stdin.write(JSON.stringify({ type: 'input', data: `${txt}\r` }) + '\n');
                  return true;
                }
                return false;
              },
            });
            let buf = '';
            let finished = false;
            const finish = (code) => {
              if (finished) return;
              finished = true;
              activeAuthProcs.delete(b);
              acp.broadcast({ type: 'auth:done', backend: b, ok: code === 0, exitCode: code, authStatus: checkAuthStatus() });
            };
            proc.stdout.setEncoding('utf8');
            proc.stdout.on('data', (chunk) => {
              buf += chunk;
              let idx;
              while ((idx = buf.indexOf('\n')) !== -1) {
                const line = buf.slice(0, idx).trim();
                buf = buf.slice(idx + 1);
                if (!line) continue;
                try {
                  const parsed = JSON.parse(line);
                  if (parsed.type === 'output' && parsed.data) {
                    emitCleanText(Buffer.from(parsed.data, 'base64').toString('utf8'));
                  } else if (parsed.type === 'exit') {
                    finish(Number(parsed.code ?? 0));
                  }
                } catch {}
              }
            });
            proc.stderr.on('data', (c) => emitCleanText(c.toString('utf8')));
            proc.on('error', (err) => {
              emitCleanText(`\nFailed to start auth PTY: ${err.message}\n`);
              finish(1);
            });
            proc.on('close', (code) => finish(Number(code ?? 0)));
          } else {
            const proc = spawn(cmdSpec[0], cmdSpec[1], {
              cwd: config.workspaceRoot,
              stdio: ['pipe', 'pipe', 'pipe'],
              env: { ...process.env, DISABLE_AUTOUPDATER: '1', BROWSER: 'echo' },
              shell: process.platform === 'win32',
            });
            activeAuthProcs.set(b, {
              kill: () => { try { proc.kill('SIGTERM'); } catch {} },
              sendInput: (txt) => {
                if (proc.stdin && proc.stdin.writable) {
                  proc.stdin.write(`${txt}\n`);
                  return true;
                }
                return false;
              },
            });
            proc.stdout.on('data', (c) => emitCleanText(c.toString('utf8')));
            proc.stderr.on('data', (c) => emitCleanText(c.toString('utf8')));
            proc.on('error', (err) => {
              activeAuthProcs.delete(b);
              emitCleanText(`\nFailed to start auth: ${err.message}\n`);
              acp.broadcast({ type: 'auth:done', backend: b, ok: false, authStatus: checkAuthStatus() });
            });
            proc.on('close', (code) => {
              activeAuthProcs.delete(b);
              acp.broadcast({ type: 'auth:done', backend: b, ok: code === 0, exitCode: code, authStatus: checkAuthStatus() });
            });
          }
          reply({ type: 'auth:accepted', backend: b });
          break;
        }
        case 'auth:input': {
          const b = msg.backend === 'claude' ? 'claude' : msg.backend === 'codex' ? 'codex' : 'agy';
          const entry = activeAuthProcs.get(b);
          if (entry && entry.sendInput(String(msg.text ?? ''))) {
            reply({ type: 'auth:input_ack', ok: true });
          } else {
            reply({ type: 'bridge:error', message: `No active ${b} auth session awaiting input` });
          }
          break;
        }
        case 'auth:cancel': {
          const b = msg.backend === 'claude' ? 'claude' : msg.backend === 'codex' ? 'codex' : 'agy';
          const entry = activeAuthProcs.get(b);
          if (entry) {
            try { entry.kill(); } catch {}
            activeAuthProcs.delete(b);
          }
          reply({ type: 'auth:cancelled', backend: b });
          break;
        }
        case 'claude:rc_status': {
          reply({ type: 'claude:rc_status', rc: getClaudeRcStatus() });
          break;
        }
        case 'claude:rc_stop': {
          if (activeClaudeRc.proc) {
            try { activeClaudeRc.proc.kill('SIGTERM'); } catch {}
          }
          activeClaudeRc = { proc: null, running: false, url: '', log: activeClaudeRc.log };
          const rc = getClaudeRcStatus();
          acp.broadcast({ type: 'claude:rc_status', rc });
          reply({ type: 'claude:rc_status', rc });
          break;
        }
        case 'claude:rc_start': {
          if (isTermuxEnv) {
            reply({ type: 'bridge:error', message: 'Claude Remote Control (`claude rc`) is only available on PC.' });
            break;
          }
          if (activeClaudeRc.proc) {
            try { activeClaudeRc.proc.kill('SIGTERM'); } catch {}
          }
          const cwd = msg.cwd || config.workspaceRoot;
          activeClaudeRc = { proc: null, running: true, url: '', log: 'Starting `claude remote-control`…\n' };
          acp.broadcast({ type: 'claude:rc_status', rc: getClaudeRcStatus() });
          const proc = spawn(config.claudeBin, ['remote-control'], {
            cwd,
            stdio: ['ignore', 'pipe', 'pipe'],
            env: { ...process.env, DISABLE_AUTOUPDATER: '1' },
            shell: process.platform === 'win32',
          });
          activeClaudeRc.proc = proc;
          const onRcChunk = (chunk) => {
            const clean = chunk.toString('utf8').replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, '');
            if (!clean) return;
            activeClaudeRc.log = (activeClaudeRc.log + clean).slice(-5000);
            const urlMatch = clean.match(/https?:\/\/[^\s"'<>)\]]+/);
            if (urlMatch && !activeClaudeRc.url) {
              activeClaudeRc.url = urlMatch[0].replace(/[.,;:]+$/, '');
            }
            acp.broadcast({ type: 'claude:rc_status', rc: getClaudeRcStatus() });
          };
          proc.stdout.on('data', onRcChunk);
          proc.stderr.on('data', onRcChunk);
          proc.on('error', (err) => {
            activeClaudeRc.running = false;
            activeClaudeRc.proc = null;
            activeClaudeRc.log += `\nFailed to launch claude remote-control: ${err.message}\n`;
            acp.broadcast({ type: 'claude:rc_status', rc: getClaudeRcStatus() });
          });
          proc.on('close', (code) => {
            if (activeClaudeRc.proc === proc) {
              activeClaudeRc.running = false;
              activeClaudeRc.proc = null;
              activeClaudeRc.log += `\n[claude remote-control exited with code ${code}]\n`;
              acp.broadcast({ type: 'claude:rc_status', rc: getClaudeRcStatus() });
            }
          });
          reply({ type: 'claude:rc_status', rc: getClaudeRcStatus() });
          break;
        }
        case 'bridge:pairing_info': {
          reply({ type: 'bridge:pairing_info', pairing: getPairingInfo() });
          break;
        }
        case 'bridge:enable_lan': {
          const tokenFile = path.join(os.homedir(), '.agy-pocket', 'lan.token');
          let tok = config.token;
          if (!tok) {
            try {
              if (fs.existsSync(tokenFile)) tok = fs.readFileSync(tokenFile, 'utf8').trim();
            } catch {}
          }
          if (!tok) {
            tok = crypto.randomBytes(12).toString('hex');
            try {
              fs.mkdirSync(path.dirname(tokenFile), { recursive: true });
              fs.writeFileSync(tokenFile, tok, { mode: 0o600 });
            } catch {}
          }
          const ips = getLocalLanIps();
          const hostIp = ips[0] || '127.0.0.1';
          const url = `http://${hostIp}:${config.port}`;
          const kind = isTermuxEnv ? 'phone' : 'pc';
          const label = os.hostname() || (kind === 'phone' ? 'Phone' : 'PC');
          const qs = new URLSearchParams({ url, token: tok, kind, label });
          reply({
            type: 'bridge:lan_enabling',
            pairing: {
              host: '0.0.0.0',
              port: config.port,
              isLan: true,
              ips,
              token: tok,
              kind,
              label,
              primaryUrl: url,
              pairingUri: `orbit://pair?${qs.toString()}`,
            },
          });
          const startScript = path.join(os.homedir(), '.agy-pocket', 'start-bridge.sh');
          setTimeout(() => {
            try { acp.proc?.kill('SIGTERM'); } catch {}
            acp.shutdownAllClaude();
            server.close(() => {});
            const bashBin = process.env.PREFIX ? path.join(process.env.PREFIX, 'bin', 'bash') : 'bash';
            if (process.platform !== 'win32' && fs.existsSync(startScript)) {
              const child = spawn(bashBin, [startScript, '--lan', '--port', String(config.port), '--token', tok], {
                detached: true,
                stdio: 'ignore',
              });
              child.unref();
            } else {
              const nextArgs = [
                process.argv[1],
                '--lan',
                '--port',
                String(config.port),
                '--token',
                tok,
                '--workspace',
                config.workspaceRoot,
              ];
              const child = spawn(process.execPath, nextArgs, { detached: true, stdio: 'ignore' });
              child.unref();
            }
            process.exit(0);
          }, 300);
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
  const rawBackend = u.searchParams.get('backend');
  const backend = rawBackend === 'claude' ? 'claude' : rawBackend === 'codex' ? 'codex' : 'agy';
  const cmdKind = u.searchParams.get('cmd') || '';
  const fileParam = u.searchParams.get('file') || '';
  const requestedEditor = sanitizeEditorCmd(u.searchParams.get('editor') || '');
  const tuiBin = backend === 'claude' ? config.claudeBin : backend === 'codex' ? config.codexBin : config.agyBin;

  if (process.platform === 'win32') {
    ws.send(JSON.stringify({
      type: 'tui:output',
      data: Buffer.from(
        `\r\n\x1b[33m[Orbit]\x1b[0m Raw PTY TUI (${cmdKind === 'editor' || cmdKind === 'micro' ? (requestedEditor || 'editor') : tuiBin}) on Windows requires ConPTY (use Termux/Linux for native PTY, or open in the default app).\r\n`
      ).toString('base64'),
    }));
    return;
  }

  const helperPath = path.join(__dirname, 'pty-helper.py');
  let ptyArgs;
  if ((cmdKind === 'editor' || cmdKind === 'micro') && fileParam) {
    const resolvedFile = resolveUserFilePath(fileParam, cwd);
    const bashBin = process.env.PREFIX ? path.join(process.env.PREFIX, 'bin', 'bash') : 'bash';
    const edInfo = detectEditors(false);
    const chosenLabel = requestedEditor || edInfo.resolved || 'micro';
    if (ws.readyState === 1) {
      ws.send(JSON.stringify({
        type: 'tui:meta',
        editor: chosenLabel,
        file: resolvedFile,
      }));
    }
    const editorLaunchParts = [
      '[ -f "$HOME/.profile" ] && . "$HOME/.profile" >/dev/null 2>&1 || true',
      '[ -f "$HOME/.bashrc" ] && . "$HOME/.bashrc" >/dev/null 2>&1 || true',
    ];
    if (requestedEditor) {
      const binOnly = requestedEditor.split(/\s+/)[0];
      editorLaunchParts.push(
        `if command -v ${JSON.stringify(binOnly)} >/dev/null 2>&1; then ED=${JSON.stringify(requestedEditor)}; else ED=""; fi`
      );
    } else {
      editorLaunchParts.push('ED="${VISUAL:-${EDITOR:-}}"');
    }
    editorLaunchParts.push(
      'if [ -z "$ED" ]; then ED="$(git config --global core.editor 2>/dev/null || true)"; fi',
      'if [ -z "$ED" ]; then for cand in micro nano nvim vim vi; do if command -v "$cand" >/dev/null 2>&1; then ED="$cand"; break; fi; done; fi',
      'if [ -z "$ED" ]; then echo "Installing micro editor..."; pkg install -y micro || apt-get install -y micro; ED="micro"; fi',
      'exec $ED "$1"'
    );
    ptyArgs = [helperPath, bashBin, '-c', editorLaunchParts.join('; '), '--', resolvedFile];
  } else {
    ptyArgs = [helperPath, tuiBin];
  }
  const ptyProc = spawn('python3', ptyArgs, {
    stdio: ['pipe', 'pipe', 'pipe'],
    env: {
      ...process.env,
      TERM: 'xterm-256color',
      COLORTERM: 'truecolor',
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
          ws.send(JSON.stringify({ ...parsed, type: `tui:${parsed.type}` }));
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
  collectVersionInfo(true).catch(() => {});
  setInterval(() => {
    if (acp.clients.size > 0) {
      scanUsageLimits(false)
        .then((limits) => acp.broadcast({ type: 'usage:limits', limits }))
        .catch(() => {});
    }
  }, 60_000).unref();

  // Automatic background Git sync (startup ~2.5s + every 5 minutes)
  setTimeout(() => {
    const rep = syncAllConfigured();
    if (rep.summary) {
      console.log(`[agy-pocket] startup sync: ${rep.summary}`);
      acp.broadcast({ type: 'sync:auto_report', ...rep });
    }
  }, 2500).unref();
  setInterval(() => {
    const rep = syncAllConfigured();
    if (rep.summary) acp.broadcast({ type: 'sync:auto_report', ...rep });
  }, 5 * 60_000).unref();
});
