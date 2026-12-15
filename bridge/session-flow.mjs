// Session flow: pause and unpause of all work, resend, rollover handoffs and the resume of turns
// an interruption cut off. It is the bridge side of Acrux's `/pause`, `/unpause`, `/resend`,
// `/rollover` and Autoresume (`src/orbit/checkpoint.rs`, `engine.rs`). The helpers hold no bridge
// state, so `tools/session-flow-test.mjs` can run them without a bridge or an agent.
// APK build: server.mjs inlines this file, so keep every top-level name unique (`flow…`).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const FLOW_RECENT_EVENTS = 8;
const FLOW_SNIPPET_CHARS = 600;

/** Where `/handoff` writes and `/pickup` reads, on the machine that runs the agent (as on Acrux). */
export function flowHandoffDir(home = os.homedir()) {
  return path.join(home, '.gemini', 'handoffs');
}

/** The newest `.md` in `dir` not older than `sinceMs`, or null. */
export function flowLatestHandoff(dir, sinceMs = 0) {
  let best = null;
  let bestTime = -1;
  let names = [];
  try { names = fs.readdirSync(dir); } catch { return null; }
  for (const name of names) {
    if (!name.endsWith('.md')) continue;
    const file = path.join(dir, name);
    let stat;
    try { stat = fs.statSync(file); } catch { continue; }
    if (!stat.isFile() || stat.mtimeMs < sinceMs || stat.mtimeMs <= bestTime) continue;
    best = file;
    bestTime = stat.mtimeMs;
  }
  return best;
}

/** What the transcript says about the session, for the pause handoff. */
export function flowSummarize(events) {
  const recent = [];
  let steps = [];
  const tools = [];
  let reply = '';
  const flushReply = () => {
    if (reply.trim()) recent.push({ role: 'assistant', text: reply.trim().slice(0, FLOW_SNIPPET_CHARS) });
    reply = '';
  };
  for (const event of Array.isArray(events) ? events : []) {
    const update = event?.update;
    switch (update?.sessionUpdate) {
      case 'user_message':
        flushReply();
        recent.push({ role: 'user', text: String(update.content?.text ?? '') });
        break;
      case 'agent_message_chunk':
        reply += String(update.content?.text ?? '');
        break;
      case 'plan':
        if (Array.isArray(update.entries)) steps = update.entries.map((e) => ({ content: String(e.content ?? ''), status: String(e.status ?? 'pending') }));
        break;
      case 'tool_call':
        tools.push({ title: String(update.title ?? 'tool'), status: String(update.status ?? '') });
        break;
      default:
    }
  }
  flushReply();
  return { recent: recent.slice(-FLOW_RECENT_EVENTS), steps, tools: tools.slice(-6) };
}

/** The Markdown a paused session leaves behind for `/pickup`. */
export function flowRenderPause(savedAt, entry) {
  const mark = (status) => (status === 'completed' ? '[x]' : status === 'in_progress' ? '[-]' : '[ ]');
  let md = `# Naron Paused Session Snapshot\n\nSaved at: \`${savedAt}\`\n\n`;
  md += `## ${entry.backend} (\`${entry.id}\`)\n- Workspace: \`${entry.cwd}\`\n- Model: \`${entry.model || ''}\` · Mode: \`${entry.mode || ''}\` · Effort: \`${entry.effort || ''}\`\n`;
  if (entry.steps?.length) {
    md += '\n### Steps\n';
    for (const s of entry.steps) md += `- ${mark(s.status)} ${s.content}\n`;
  }
  if (entry.tools?.length) {
    md += '\n### Recent Tool Calls\n';
    for (const t of entry.tools) md += `- \`${t.title}\` — ${t.status}\n`;
  }
  if (entry.queued?.length) {
    md += '\n### Messages that were still queued\n';
    for (const q of entry.queued) md += `- ${q}\n`;
  }
  if (entry.recent?.length) {
    md += '\n### Recent Conversation Context\n';
    for (const m of entry.recent) md += `**${m.role}:** ${m.text}\n\n`;
  }
  return md;
}

function flowWriteAtomic(file, text) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  const tmp = `${file}.${process.pid}.tmp`;
  fs.writeFileSync(tmp, text, 'utf8');
  fs.renameSync(tmp, file);
}

/** The settings and the pause checkpoint, in one small file in the bridge's state directory. */
export function flowLoadState(file) {
  try {
    const parsed = JSON.parse(fs.readFileSync(file, 'utf8'));
    return {
      autoresume: parsed?.autoresume === true,
      pause: parsed?.pause && Array.isArray(parsed.pause.sessions) ? parsed.pause : null,
    };
  } catch {
    return { autoresume: false, pause: null };
  }
}

export function flowSaveState(file, state) {
  flowWriteAtomic(file, JSON.stringify({ autoresume: state.autoresume === true, pause: state.pause || null }, null, 2));
}

/**
 * Writes one handoff per paused session (a second pause in the same second never replaces an
 * earlier handoff: the name carries a counter) and returns the checkpoint to keep.
 */
export function flowWritePause(dir, entries, now = new Date()) {
  fs.mkdirSync(dir, { recursive: true });
  const savedAt = now.toISOString().slice(0, 19).replace('T', ' ');
  const prefix = now.toISOString().slice(0, 19).replace(/[-:]/g, '').replace('T', '-');
  const sessions = entries.map((entry, index) => {
    let file;
    for (let n = index; ; n += 1) {
      file = path.join(dir, `${prefix}-${n}-naron-paused.md`);
      try {
        fs.writeFileSync(file, flowRenderPause(savedAt, entry), { encoding: 'utf8', flag: 'wx' });
        break;
      } catch (err) {
        if (err?.code !== 'EEXIST') throw err;
      }
    }
    return { id: entry.id, backend: entry.backend, handoff: file, queued: entry.queued || [] };
  });
  return { savedAt, sessions };
}

/** What a resumed session is asked, as on Acrux (`/pickup <file> ...`). */
export function flowResumePrompt(handoff) {
  return handoff
    ? `/pickup ${handoff} Resume the paused work, including any interrupted steps, skills, and subagents.`
    : 'Resume the paused work from where we stopped, including any interrupted steps, skills, and subagents.';
}
