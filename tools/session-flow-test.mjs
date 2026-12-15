// Tests bridge/session-flow.mjs: the pause handoffs and checkpoint, the pickup prompts, resend and the
// resume rules for interrupted turns. No bridge or agent runs.
//   node tools/session-flow-test.mjs
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';
import {
  flowLatestHandoff, flowSummarize, flowRenderPause, flowLoadState, flowSaveState, flowWritePause, flowResumePrompt,
} from '../bridge/session-flow.mjs';

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'naron-flow-'));
let failures = 0;
const step = (name, fn) => {
  try { fn(); console.log(`ok   ${name}`); } catch (e) { failures++; console.log(`FAIL ${name}\n     ${e.stack || e.message}`); }
};

const events = [
  { ts: 1, update: { sessionUpdate: 'user_message', content: { text: 'fix the build' } } },
  { ts: 2, update: { sessionUpdate: 'agent_message_chunk', content: { text: 'Looking ' } } },
  { ts: 3, update: { sessionUpdate: 'agent_message_chunk', content: { text: 'now.' } } },
  { ts: 4, update: { sessionUpdate: 'tool_call', title: 'Bash', status: 'in_progress' } },
  { ts: 5, update: { sessionUpdate: 'plan', entries: [{ content: 'Find the error', status: 'completed' }, { content: 'Fix it', status: 'in_progress' }] } },
];

try {
  step('flowSummarize keeps recent messages, steps and tools', () => {
    const s = flowSummarize(events);
    assert.deepEqual(s.recent, [{ role: 'user', text: 'fix the build' }, { role: 'assistant', text: 'Looking now.' }]);
    assert.equal(s.steps.length, 2);
    assert.deepEqual(s.tools, [{ title: 'Bash', status: 'in_progress' }]);
    assert.deepEqual(flowSummarize(null), { recent: [], steps: [], tools: [] });
  });

  step('flowRenderPause lists steps, tools, queued texts and context', () => {
    const md = flowRenderPause('2026-01-01 00:00:00', { id: 'claude-1', backend: 'claude', cwd: '/w', queued: ['next'], ...flowSummarize(events) });
    for (const part of ['claude-1', '[x] Find the error', '[-] Fix it', '`Bash`', '- next', '**user:** fix the build']) assert.ok(md.includes(part), part);
  });

  step('flowWritePause writes one handoff per session and never overwrites', () => {
    const handoffs = path.join(dir, 'handoffs');
    const now = new Date('2026-01-01T10:00:00Z');
    const a = flowWritePause(handoffs, [{ id: 'a', backend: 'agy', cwd: '/w' }, { id: 'b', backend: 'claude', cwd: '/w', queued: ['q'] }], now);
    const b = flowWritePause(handoffs, [{ id: 'c', backend: 'codex', cwd: '/w' }], now);
    const files = [...a.sessions, ...b.sessions].map((s) => s.handoff);
    assert.equal(new Set(files).size, 3);
    assert.ok(files.every((f) => fs.existsSync(f) && f.endsWith('-naron-paused.md')));
    assert.deepEqual(a.sessions[1].queued, ['q']);
    assert.equal(flowLatestHandoff(handoffs) !== null, true);
    assert.equal(flowLatestHandoff(handoffs, Date.now() + 60_000), null);
    assert.equal(flowLatestHandoff(path.join(dir, 'missing')), null);
  });

  step('the state file round-trips and survives garbage', () => {
    const file = path.join(dir, 'state', 'session-flow.json');
    assert.deepEqual(flowLoadState(file), { autoresume: false, pause: null });
    const pause = { savedAt: 'x', sessions: [{ id: 'a', handoff: '/h.md', queued: [] }] };
    flowSaveState(file, { autoresume: true, pause });
    assert.deepEqual(flowLoadState(file), { autoresume: true, pause });
    fs.writeFileSync(file, '{nope');
    assert.deepEqual(flowLoadState(file), { autoresume: false, pause: null });
  });

  step('flowResumePrompt picks the handoff up, or just resumes', () => {
    assert.ok(flowResumePrompt('/h.md').startsWith('/pickup /h.md Resume the paused work'));
    assert.ok(!flowResumePrompt('').startsWith('/'));
  });
} finally {
  fs.rmSync(dir, { recursive: true, force: true });
}
if (failures) process.exit(1);
console.log('all passed');
