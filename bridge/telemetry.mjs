import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';

function telemetryParseTs(raw) {
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    return raw > 1e12 ? Math.floor(raw / 1000) : Math.floor(raw);
  }
  if (typeof raw !== 'string' || !raw.trim()) return null;
  const ms = Date.parse(raw);
  return Number.isFinite(ms) ? Math.floor(ms / 1000) : null;
}

function telemetryNonNeg(v) {
  const n = Number(v);
  return Number.isFinite(n) && n > 0 ? Math.floor(n) : 0;
}

function telemetryCleanTitle(raw) {
  let s = String(raw || '');
  const tagStart = s.indexOf('<USER_REQUEST>');
  if (tagStart !== -1) s = s.slice(tagStart + '<USER_REQUEST>'.length);
  const tagEnd = s.indexOf('</USER_REQUEST>');
  if (tagEnd !== -1) s = s.slice(0, tagEnd);
  for (const line of s.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    if (trimmed.startsWith('[Acrux runtime]') || trimmed.startsWith('[Naron runtime]')) continue;
    return trimmed.slice(0, 120);
  }
  return '';
}

function telemetryCollectFiles(root, predicate, counters, skipDirs = new Set()) {
  const out = [];
  if (!root || !fs.existsSync(root)) return out;
  const walk = (dir) => {
    let entries;
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true });
    } catch {
      counters.badFiles += 1;
      return;
    }
    for (const entry of entries) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        if (skipDirs.has(entry.name)) continue;
        walk(full);
      } else if (entry.isFile() && predicate(full, entry.name)) {
        out.push(full);
      }
    }
  };
  walk(root);
  out.sort();
  return out;
}

function telemetryScanClaude(root, calls, counters) {
  if (!root || !fs.existsSync(root)) return;
  const skip = new Set(['tool-results', 'memory', '.system_generated']);
  const files = telemetryCollectFiles(root, (_full, name) => name.endsWith('.jsonl'), counters, skip);
  counters.files += files.length;

  const dirProject = new Map();
  const sessionTitle = new Map();
  const byMsg = new Map();
  const claudeCalls = [];

  for (const file of files) {
    const rel = path.relative(root, file);
    const projectDir = rel.split(path.sep)[0] || '';
    const isSub = path.basename(path.dirname(file)) === 'subagents';
    const stem = path.basename(file, '.jsonl');
    const parentSid = isSub ? path.basename(path.dirname(path.dirname(file))) : stem;

    let raw;
    try {
      raw = fs.readFileSync(file, 'utf8');
    } catch {
      counters.badFiles += 1;
      continue;
    }
    for (const line of raw.split('\n')) {
      const trimmed = line.trim();
      if (!trimmed) continue;
      if (!trimmed.includes('"usage"') && !trimmed.includes('"ai-title"') && !trimmed.includes('"agent-name"')) {
        continue;
      }
      let obj;
      try {
        obj = JSON.parse(trimmed);
      } catch {
        counters.badLines += 1;
        continue;
      }
      const sid = typeof obj.sessionId === 'string' && obj.sessionId ? obj.sessionId : parentSid;
      if (typeof obj.cwd === 'string' && obj.cwd && projectDir && !dirProject.has(projectDir)) {
        dirProject.set(projectDir, obj.cwd);
      }
      if (!isSub && (obj.type === 'ai-title' || obj.type === 'agent-name')) {
        const title = String(obj.aiTitle || obj.agentName || '').trim();
        if (title) sessionTitle.set(sid, title.slice(0, 120));
        continue;
      }
      if (obj.type !== 'assistant') continue;
      const msg = obj.message;
      const u = msg && msg.usage;
      if (!msg || !u || typeof u !== 'object') continue;
      const model = typeof msg.model === 'string' ? msg.model : '';
      if (!model || model.startsWith('<')) continue;
      const ts = telemetryParseTs(obj.timestamp);
      if (ts === null) continue;

      const totalWrite = telemetryNonNeg(u.cache_creation_input_tokens);
      const cc = u.cache_creation && typeof u.cache_creation === 'object' ? u.cache_creation : null;
      const hasSplit = cc && (cc.ephemeral_5m_input_tokens !== undefined || cc.ephemeral_1h_input_tokens !== undefined);
      const write5m = hasSplit ? telemetryNonNeg(cc.ephemeral_5m_input_tokens) : totalWrite;
      const write1h = hasSplit ? telemetryNonNeg(cc.ephemeral_1h_input_tokens) : 0;
      const inputTokens = telemetryNonNeg(u.input_tokens);
      const cacheReadTokens = telemetryNonNeg(u.cache_read_input_tokens);
      const outputTokens = telemetryNonNeg(u.output_tokens);
      const thinkingTokens = telemetryNonNeg(u.output_tokens_details?.thinking_tokens);
      const webSearches = telemetryNonNeg(u.server_tool_use?.web_search_requests);
      const fast = u.speed === 'fast';

      const rec = {
        timestamp: ts,
        provider: 'claude',
        project: (typeof obj.cwd === 'string' && obj.cwd) || dirProject.get(projectDir) || projectDir,
        sessionId: sid,
        title: sessionTitle.get(sid) || '',
        model,
        inputTokens,
        cacheWrite5mTokens: write5m,
        cacheWrite1hTokens: write1h,
        cacheReadTokens,
        outputTokens,
        thinkingTokens,
        webSearches,
        fast,
        _projectDir: projectDir,
      };
      const mid = typeof msg.id === 'string' ? msg.id : '';
      if (mid && byMsg.has(mid)) {
        const prev = claudeCalls[byMsg.get(mid)];
        prev.inputTokens = Math.max(prev.inputTokens, rec.inputTokens);
        prev.cacheWrite5mTokens = Math.max(prev.cacheWrite5mTokens, rec.cacheWrite5mTokens);
        prev.cacheWrite1hTokens = Math.max(prev.cacheWrite1hTokens, rec.cacheWrite1hTokens);
        prev.cacheReadTokens = Math.max(prev.cacheReadTokens, rec.cacheReadTokens);
        prev.outputTokens = Math.max(prev.outputTokens, rec.outputTokens);
        prev.thinkingTokens = Math.max(prev.thinkingTokens, rec.thinkingTokens);
        prev.webSearches = Math.max(prev.webSearches, rec.webSearches);
      } else {
        if (mid) byMsg.set(mid, claudeCalls.length);
        claudeCalls.push(rec);
      }
    }
  }

  for (const rec of claudeCalls) {
    if (rec._projectDir && dirProject.has(rec._projectDir) && rec.project === rec._projectDir) {
      rec.project = dirProject.get(rec._projectDir);
    }
    if (!rec.title && sessionTitle.has(rec.sessionId)) {
      rec.title = sessionTitle.get(rec.sessionId);
    }
    delete rec._projectDir;
    calls.push(rec);
  }
}

function telemetryScanAgy(roots, calls, counters) {
  const seenConvs = new Set();
  for (const root of roots) {
    if (!root || !fs.existsSync(root)) continue;
    let entries;
    try {
      entries = fs.readdirSync(root, { withFileTypes: true });
    } catch {
      counters.badFiles += 1;
      continue;
    }
    for (const entry of entries) {
      if (!entry.isDirectory()) continue;
      const convId = entry.name;
      if (seenConvs.has(convId)) continue;
      const transcript = path.join(root, convId, '.system_generated', 'logs', 'transcript.jsonl');
      if (!fs.existsSync(transcript)) continue;
      seenConvs.add(convId);
      counters.files += 1;

      let raw;
      try {
        raw = fs.readFileSync(transcript, 'utf8');
      } catch {
        counters.badFiles += 1;
        continue;
      }
      let title = '';
      let project = '';
      const convCalls = [];
      const seenSteps = new Set();
      for (const line of raw.split('\n')) {
        const trimmed = line.trim();
        if (!trimmed) continue;
        const wantTitle = !title && trimmed.includes('"USER_INPUT"');
        const isPlanner = trimmed.includes('"PLANNER_RESPONSE"');
        if (!wantTitle && !isPlanner) continue;
        let obj;
        try {
          obj = JSON.parse(trimmed);
        } catch {
          counters.badLines += 1;
          continue;
        }
        if (obj.type === 'USER_INPUT' && !title && typeof obj.content === 'string') {
          title = telemetryCleanTitle(obj.content);
          continue;
        }
        if (obj.type !== 'PLANNER_RESPONSE') continue;
        let webSearches = 0;
        if (Array.isArray(obj.tool_calls)) {
          for (const tc of obj.tool_calls) {
            if (tc?.name === 'search_web') webSearches += 1;
            if (!project && tc?.args && typeof tc.args === 'object') {
              for (const k of ['Path', 'Cwd', 'TargetFile', 'AbsolutePath', 'SearchPath', 'DirectoryPath']) {
                const v = tc.args[k];
                if (typeof v === 'string' && v.trim()) {
                  const clean = v.replace(/^"|"$/g, '');
                  const dir = path.extname(clean) ? path.dirname(clean) : clean;
                  if (dir && dir !== '.') {
                    project = dir;
                    break;
                  }
                }
              }
            }
          }
        }
        const model = typeof obj.model === 'string' ? obj.model : '';
        if (!model || model.startsWith('<')) continue;
        if (obj.input_tokens === undefined && obj.output_tokens === undefined && obj.cache_read_tokens === undefined) {
          continue;
        }
        const ts = telemetryParseTs(obj.created_at);
        if (ts === null) continue;
        if (typeof obj.step_index === 'number') {
          if (seenSteps.has(obj.step_index)) continue;
          seenSteps.add(obj.step_index);
        }
        const inputTokens = telemetryNonNeg(obj.input_tokens);
        const cacheReadTokens = telemetryNonNeg(obj.cache_read_tokens);
        const outputTokens = telemetryNonNeg(obj.output_tokens);
        const thinkingTokens = telemetryNonNeg(obj.thinking_tokens);
        if (inputTokens === 0 && cacheReadTokens === 0 && outputTokens === 0) continue;
        convCalls.push({
          timestamp: ts,
          provider: 'agy',
          project: '',
          sessionId: convId,
          title: '',
          model,
          inputTokens,
          cacheWrite5mTokens: 0,
          cacheWrite1hTokens: 0,
          cacheReadTokens,
          outputTokens,
          thinkingTokens,
          webSearches,
          fast: false,
        });
      }
      for (const rec of convCalls) {
        rec.project = project;
        rec.title = title;
        calls.push(rec);
      }
    }
  }
}

function telemetryScanGemini(root, calls, counters) {
  if (!root || !fs.existsSync(root)) return;
  const files = telemetryCollectFiles(
    root,
    (full, name) => {
      if (!name.startsWith('session-') || (!name.endsWith('.json') && !name.endsWith('.jsonl'))) return false;
      const rel = path.relative(root, path.dirname(full));
      return rel.split(path.sep).includes('chats');
    },
    counters,
  );
  const seenSessions = new Set();
  for (const file of files.reverse()) {
    counters.files += 1;
    let raw;
    try {
      raw = fs.readFileSync(file, 'utf8');
    } catch {
      counters.badFiles += 1;
      continue;
    }
    const parts = path.relative(root, file).split(path.sep);
    const chatsIdx = parts.indexOf('chats');
    const project = chatsIdx > 0 ? parts[chatsIdx - 1] : '';
    let sessionId = '';
    let title = '';
    const byMsg = new Map();

    const applyMessage = (row) => {
      if (!row || typeof row !== 'object') return;
      if (row.type === 'user' && !title) {
        const c = row.content;
        const text = typeof c === 'string'
          ? c
          : Array.isArray(c) ? c.find((p) => typeof p?.text === 'string')?.text : '';
        if (text) title = telemetryCleanTitle(text);
      }
      if (row.type !== 'gemini' || !row.tokens || typeof row.tokens !== 'object') return;
      const id = typeof row.id === 'string' ? row.id : '';
      const ts = telemetryParseTs(row.timestamp);
      if (!id || ts === null) return;
      const tok = row.tokens;
      const rawIn = telemetryNonNeg(tok.input);
      const cached = Math.min(telemetryNonNeg(tok.cached), rawIn);
      const tool = telemetryNonNeg(tok.tool);
      const thinking = telemetryNonNeg(tok.thoughts);
      const output = telemetryNonNeg(tok.output) + thinking;
      const input = (rawIn - cached) + tool;
      if (input === 0 && cached === 0 && output === 0) return;
      byMsg.set(id, {
        timestamp: ts,
        provider: 'gemini',
        project,
        sessionId: '',
        title: '',
        model: typeof row.model === 'string' && row.model ? row.model : 'Unknown Gemini model',
        inputTokens: input,
        cacheWrite5mTokens: 0,
        cacheWrite1hTokens: 0,
        cacheReadTokens: cached,
        outputTokens: output,
        thinkingTokens: thinking,
        webSearches: 0,
        fast: false,
      });
    };

    const applyValue = (val) => {
      if (!val || typeof val !== 'object') return;
      const meta = val.$set && typeof val.$set === 'object' ? val.$set : val;
      if (typeof meta.sessionId === 'string' && meta.sessionId) sessionId = meta.sessionId;
      if (typeof meta.summary === 'string' && meta.summary.trim()) title = meta.summary.trim().slice(0, 120);
      if (Array.isArray(meta.messages)) {
        for (const row of meta.messages) applyMessage(row);
      } else {
        applyMessage(val);
      }
    };

    if (file.endsWith('.json')) {
      try {
        applyValue(JSON.parse(raw));
      } catch {
        counters.badLines += 1;
        continue;
      }
    } else {
      for (const line of raw.split('\n')) {
        const trimmed = line.trim();
        if (!trimmed) continue;
        try {
          applyValue(JSON.parse(trimmed));
        } catch {
          counters.badLines += 1;
        }
      }
    }
    if (!sessionId || seenSessions.has(sessionId)) continue;
    seenSessions.add(sessionId);
    for (const rec of byMsg.values()) {
      rec.sessionId = sessionId;
      rec.title = title;
      calls.push(rec);
    }
  }
}

function telemetryScanCodex(roots, calls, counters) {
  const seenSessions = new Set();
  for (const root of roots) {
    if (!root || !fs.existsSync(root)) continue;
    const files = telemetryCollectFiles(
      root,
      (_full, name) => name.startsWith('rollout-') && name.endsWith('.jsonl'),
      counters,
    );
    for (const file of files) {
      counters.files += 1;
      let raw;
      try {
        raw = fs.readFileSync(file, 'utf8');
      } catch {
        counters.badFiles += 1;
        continue;
      }
      let sessionId = '';
      let project = '';
      let title = '';
      let model = '';
      let prev = { input: 0, cached: 0, output: 0, reasoning: 0 };
      const fileCalls = [];

      for (const line of raw.split('\n')) {
        const trimmed = line.trim();
        if (!trimmed) continue;
        let ev;
        try {
          ev = JSON.parse(trimmed);
        } catch {
          counters.badLines += 1;
          continue;
        }
        const p = ev.payload || {};
        if (ev.type === 'session_meta') {
          if (typeof p.id === 'string' && p.id) sessionId = p.id;
          if (typeof p.cwd === 'string') project = p.cwd;
          if (typeof p.agent_nickname === 'string' && p.agent_nickname) title = p.agent_nickname;
        } else if (ev.type === 'turn_context') {
          if (typeof p.model === 'string' && p.model) model = p.model;
        } else if (ev.type === 'event_msg') {
          if (p.type === 'user_message' && !title && typeof p.message === 'string') {
            title = telemetryCleanTitle(p.message);
          } else if (p.type === 'token_count' && p.info && typeof p.info === 'object') {
            const tu = p.info.total_token_usage;
            if (!tu || typeof tu !== 'object') continue;
            const total = {
              input: telemetryNonNeg(tu.input_tokens),
              cached: telemetryNonNeg(tu.cached_input_tokens),
              output: telemetryNonNeg(tu.output_tokens),
              reasoning: telemetryNonNeg(tu.reasoning_output_tokens),
            };
            if (
              total.input === prev.input
              && total.cached === prev.cached
              && total.output === prev.output
              && total.reasoning === prev.reasoning
            ) {
              continue;
            }
            let delta = null;
            if (
              total.input >= prev.input
              && total.cached >= prev.cached
              && total.output >= prev.output
              && total.reasoning >= prev.reasoning
            ) {
              delta = {
                input: total.input - prev.input,
                cached: total.cached - prev.cached,
                output: total.output - prev.output,
                reasoning: total.reasoning - prev.reasoning,
              };
            } else if (p.info.last_token_usage && typeof p.info.last_token_usage === 'object') {
              const lu = p.info.last_token_usage;
              delta = {
                input: telemetryNonNeg(lu.input_tokens),
                cached: telemetryNonNeg(lu.cached_input_tokens),
                output: telemetryNonNeg(lu.output_tokens),
                reasoning: telemetryNonNeg(lu.reasoning_output_tokens),
              };
            }
            prev = total;
            const ts = telemetryParseTs(ev.timestamp);
            if (!delta || ts === null) continue;
            const read = Math.min(delta.cached, delta.input);
            const input = delta.input - read;
            const output = delta.output;
            const thinking = Math.min(delta.reasoning, output);
            if (input === 0 && read === 0 && output === 0) continue;
            const callModel = (typeof p.model === 'string' && p.model) || model || 'Unknown Codex model';
            fileCalls.push({
              timestamp: ts,
              provider: 'codex',
              project: '',
              sessionId: '',
              title: '',
              model: callModel,
              inputTokens: input,
              cacheWrite5mTokens: 0,
              cacheWrite1hTokens: 0,
              cacheReadTokens: read,
              outputTokens: output,
              thinkingTokens: thinking,
              webSearches: 0,
              fast: false,
            });
          }
        }
      }
      if (!sessionId || seenSessions.has(sessionId)) continue;
      seenSessions.add(sessionId);
      for (const rec of fileCalls) {
        rec.sessionId = sessionId;
        rec.project = project;
        rec.title = title;
        calls.push(rec);
      }
    }
  }
}

export function scanUsageAnalytics(roots = null) {
  const home = os.homedir();
  const cfg = roots || {
    claudeRoot: path.join(home, '.claude', 'projects'),
    agyRoots: [
      path.join(home, '.gemini', 'antigravity-cli', 'brain'),
      path.join(home, '.gemini', 'antigravity', 'brain'),
    ],
    geminiRoot: path.join(home, '.gemini', 'tmp'),
    codexRoots: [
      path.join(home, '.codex', 'sessions'),
      path.join(home, '.codex', 'archived_sessions'),
    ],
  };
  const calls = [];
  const counters = { files: 0, badLines: 0, badFiles: 0 };
  telemetryScanClaude(cfg.claudeRoot, calls, counters);
  telemetryScanAgy(cfg.agyRoots || [], calls, counters);
  telemetryScanGemini(cfg.geminiRoot, calls, counters);
  telemetryScanCodex(cfg.codexRoots || [], calls, counters);
  calls.sort((a, b) => a.timestamp - b.timestamp);
  return {
    calls,
    files: counters.files,
    badLines: counters.badLines,
    badFiles: counters.badFiles,
  };
}
