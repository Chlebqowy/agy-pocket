#!/usr/bin/env node
// Tests bridge/telemetry.mjs across Claude, Antigravity, Gemini CLI, and Codex transcript formats.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { scanUsageAnalytics, telemetryCategorize } from '../bridge/telemetry.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'naron-telemetry-'));
try {
  // 1. Claude transcript (with duplicate message.id chunks & 5m/1h cache split)
  const claudeDir = path.join(tmp, 'claude', '-home-user-app');
  fs.mkdirSync(claudeDir, { recursive: true });
  fs.writeFileSync(path.join(claudeDir, 'sess-c1.jsonl'), [
    JSON.stringify({ type: 'ai-title', sessionId: 'sess-c1', aiTitle: 'Fix build', cwd: '/home/user/app' }),
    JSON.stringify({
      type: 'assistant',
      timestamp: '2026-12-13T10:00:00Z',
      sessionId: 'sess-c1',
      cwd: '/home/user/app',
      message: {
        id: 'msg-1',
        model: 'claude-sonnet-5-5',
        usage: {
          input_tokens: 1000,
          output_tokens: 100,
          cache_creation_input_tokens: 500,
          cache_read_input_tokens: 2000,
          cache_creation: { ephemeral_5m_input_tokens: 300, ephemeral_1h_input_tokens: 200 },
        },
      },
    }),
    // Second chunk for same message.id with larger output_tokens
    JSON.stringify({
      type: 'assistant',
      timestamp: '2026-12-13T10:00:05Z',
      sessionId: 'sess-c1',
      cwd: '/home/user/app',
      message: {
        id: 'msg-1',
        model: 'claude-sonnet-5-5',
        usage: {
          input_tokens: 1000,
          output_tokens: 450,
          cache_creation_input_tokens: 500,
          cache_read_input_tokens: 2000,
          cache_creation: { ephemeral_5m_input_tokens: 300, ephemeral_1h_input_tokens: 200 },
        },
      },
    }),
  ].join('\n'));

  // 2. Antigravity transcript
  const agyDir = path.join(tmp, 'agy', 'conv-a1', '.system_generated', 'logs');
  fs.mkdirSync(agyDir, { recursive: true });
  fs.writeFileSync(path.join(agyDir, 'transcript.jsonl'), [
    JSON.stringify({ step_index: 0, type: 'USER_INPUT', content: '<USER_REQUEST>\nAudit usage\n</USER_REQUEST>' }),
    JSON.stringify({
      step_index: 1,
      type: 'PLANNER_RESPONSE',
      created_at: '2026-12-13T11:00:00Z',
      model: 'gemini-4-neon-high',
      input_tokens: 5000,
      cache_read_tokens: 12000,
      output_tokens: 600,
      tool_calls: [{ name: 'search_web', args: { query: 'test' } }, { name: 'read_file', args: { Path: '/home/user/app/src/lib.rs' } }],
    }),
  ].join('\n'));

  // 3. Gemini CLI transcript
  const gemDir = path.join(tmp, 'gemini', 'myproj', 'chats');
  fs.mkdirSync(gemDir, { recursive: true });
  fs.writeFileSync(path.join(gemDir, 'session-1.json'), JSON.stringify({
    sessionId: 'gem-1',
    summary: 'Gemini chat',
    messages: [
      {
        id: 'g-m1',
        type: 'gemini',
        timestamp: '2026-12-13T12:00:00Z',
        model: 'gemini-3-pro',
        tokens: { input: 3000, cached: 1000, tool: 200, output: 400, thoughts: 150 },
      },
    ],
  }));

  // 4. Codex rollout transcript (cumulative deltas)
  const codexDir = path.join(tmp, 'codex', '2026', '12', '13');
  fs.mkdirSync(codexDir, { recursive: true });
  fs.writeFileSync(path.join(codexDir, 'rollout-2026-12-13.jsonl'), [
    JSON.stringify({ type: 'session_meta', payload: { id: 'codex-1', cwd: '/home/user/app' } }),
    JSON.stringify({ type: 'turn_context', payload: { model: 'gpt-5.4' } }),
    JSON.stringify({ type: 'event_msg', payload: { type: 'user_message', message: 'Check tests' } }),
    JSON.stringify({
      type: 'event_msg',
      timestamp: '2026-12-13T13:00:00Z',
      payload: {
        type: 'token_count',
        info: {
          total_token_usage: { input_tokens: 4000, cached_input_tokens: 1500, output_tokens: 500, reasoning_output_tokens: 100 },
        },
      },
    }),
    JSON.stringify({
      type: 'event_msg',
      timestamp: '2026-12-13T13:01:00Z',
      payload: {
        type: 'token_count',
        info: {
          total_token_usage: { input_tokens: 6000, cached_input_tokens: 2500, output_tokens: 800, reasoning_output_tokens: 200 },
        },
      },
    }),
  ].join('\n'));

  // 5. Subagents: a Claude subagent file with .meta.json, an Antigravity child conversation
  // started with invoke_subagent, and a Codex thread spawned from another rollout.
  const subDir = path.join(claudeDir, 'sess-c1', 'subagents');
  fs.mkdirSync(subDir, { recursive: true });
  fs.writeFileSync(path.join(subDir, 'agent-a1.meta.json'), JSON.stringify({ agentType: 'general-purpose', description: 'Review: server code', spawnDepth: 1 }));
  fs.writeFileSync(path.join(subDir, 'agent-a1.jsonl'), JSON.stringify({
    type: 'assistant',
    timestamp: '2026-12-13T10:01:00Z',
    sessionId: 'sess-c1',
    cwd: '/home/user/app',
    message: { id: 'msg-sub', model: 'claude-sonnet-5-5', usage: { input_tokens: 10, output_tokens: 5 } },
  }));
  const parentConv = '11111111-2222-3333-4444-555555555555';
  const childConv = 'aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee';
  for (const id of [parentConv, childConv]) fs.mkdirSync(path.join(tmp, 'agy', id, '.system_generated', 'logs'), { recursive: true });
  fs.writeFileSync(path.join(tmp, 'agy', parentConv, '.system_generated', 'logs', 'transcript.jsonl'), [
    JSON.stringify({ step_index: 0, type: 'USER_INPUT', content: 'Parent task' }),
    JSON.stringify({
      step_index: 1, type: 'PLANNER_RESPONSE', created_at: '2026-12-13T11:30:00Z', model: 'gemini-4-neon', input_tokens: 100, output_tokens: 10,
      tool_calls: [{ name: 'invoke_subagent', args: { TypeName: '"research"', Role: '"find: callers"' } }],
    }),
    JSON.stringify({ step_index: 2, type: 'GENERIC', content: `Subagent started with conversationId: ${childConv}` }),
  ].join('\n'));
  fs.writeFileSync(path.join(tmp, 'agy', childConv, '.system_generated', 'logs', 'transcript.jsonl'), JSON.stringify({
    step_index: 1, type: 'PLANNER_RESPONSE', created_at: '2026-12-13T11:31:00Z', model: 'gemini-4-neon', input_tokens: 50, output_tokens: 5,
  }));
  fs.writeFileSync(path.join(codexDir, 'rollout-2026-12-13-sub.jsonl'), [
    JSON.stringify({ type: 'session_meta', payload: { id: 'codex-2', cwd: '/home/user/app', agent_nickname: 'Test: fixtures', source: { subagent: { thread_spawn: { parent_thread_id: 'codex-1' } } } } }),
    JSON.stringify({ type: 'turn_context', payload: { model: 'gpt-5.4' } }),
    JSON.stringify({ type: 'event_msg', timestamp: '2026-12-13T13:05:00Z', payload: { type: 'token_count', info: { total_token_usage: { input_tokens: 700, cached_input_tokens: 0, output_tokens: 70, reasoning_output_tokens: 0 } } } }),
  ].join('\n'));

  const res = scanUsageAnalytics({
    claudeRoot: path.join(tmp, 'claude'),
    agyRoots: [path.join(tmp, 'agy')],
    geminiRoot: path.join(tmp, 'gemini'),
    codexRoots: [path.join(tmp, 'codex')],
  });

  // Two Claude transcripts (the metadata sidecar is not a transcript),
  // three Antigravity conversations, one Gemini session and two Codex rollouts.
  assert.equal(res.files, 2 + 3 + 1 + 2);
  assert.equal(res.badFiles, 0);
  assert.equal(res.badLines, 0);
  assert.equal(res.calls.length, 9);

  const claude = res.calls.find((c) => c.provider === 'claude');
  assert.equal(claude.outputTokens, 450);
  assert.equal(claude.cacheWrite5mTokens, 300);
  assert.equal(claude.cacheWrite1hTokens, 200);
  assert.equal(claude.title, 'Fix build');
  console.log('ok   Claude transcripts deduplicate by message.id and split 5m/1h cache writes');

  const agy = res.calls.find((c) => c.provider === 'agy' && c.title === 'Audit usage');
  assert.equal(agy.title, 'Audit usage');
  assert.equal(agy.webSearches, 1);
  assert.equal(agy.cacheReadTokens, 12000);
  console.log('ok   Antigravity transcripts parse tokens, title, and web searches');

  const gem = res.calls.find((c) => c.provider === 'gemini');
  assert.equal(gem.inputTokens, 2200); // (3000 - 1000) + 200
  assert.equal(gem.cacheReadTokens, 1000);
  assert.equal(gem.outputTokens, 550); // 400 + 150 thoughts
  console.log('ok   Gemini CLI transcripts parse cached, tool, and thought tokens');

  const agentOf = (c) => res.agents[c.agent];
  const rollouts = res.calls.filter((c) => c.provider === 'codex');
  assert.equal(rollouts.length, 3);
  const codex = rollouts.filter((c) => !agentOf(c).sub);
  assert.equal(codex.length, 2);
  assert.equal(codex[0].inputTokens, 2500); // 4000 - 1500
  assert.equal(codex[1].inputTokens, 1000); // 2000 - 1000
  assert.equal(codex[1].cacheReadTokens, 1000);
  console.log('ok   Codex rollout transcripts compute per-call counter deltas');

  const sub = res.calls.find((c) => c.provider === 'claude' && agentOf(c).sub);
  assert.deepEqual([agentOf(sub).category, agentOf(sub).categorySource, agentOf(sub).depth], ['review', 'tag', 1]);
  assert.equal(agentOf(claude).category, 'main thread');
  const agyChild = res.calls.find((c) => c.provider === 'agy' && agentOf(c).sub);
  assert.deepEqual([agentOf(agyChild).type, agentOf(agyChild).category], ['research', 'find']);
  assert.equal(agyChild.sessionId, parentConv);
  assert.equal(agyChild.title, 'Parent task');
  const codexSub = res.calls.find((c) => c.provider === 'codex' && agentOf(c).sub);
  assert.deepEqual([codexSub.inputTokens, codexSub.outputTokens], [700, 70]);
  assert.equal(codexSub.sessionId, 'codex-1');
  assert.equal(agentOf(codexSub).category, 'test');
  assert.equal(codexSub.title, 'Check tests');
  console.log('ok   Subagents are classified and merged into their parent session');

  assert.deepEqual(telemetryCategorize('[Review] server', 'x'), ['review', 'tag']);
  assert.deepEqual(telemetryCategorize('Fix the build', 'x'), ['fix', 'keyword']);
  assert.deepEqual(telemetryCategorize('Client code', 'Explore'), ['Explore', 'agent type']);
  assert.deepEqual(telemetryCategorize('Kite classes', 'general-purpose'), ['untagged', 'agent type']);
  assert.equal(telemetryCategorize('Look at this: the thing', 'x')[1], 'keyword');
  console.log('ok   Categories follow the tag, keyword, agent type order');
  console.log('all passed');
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}
