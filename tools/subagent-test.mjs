// Test agy subagent normalization, transcript conversationId linking, child nesting, and
// completion detection against an isolated temp HOME.
//   node tools/subagent-test.mjs
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const src = fs.readFileSync(path.join(here, '..', 'bridge', 'server.mjs'), 'utf8');
const startMarker = '// --- agy subagent normalization ---';
const endMarker = '// --- end agy subagent normalization ---';
const a = src.indexOf(startMarker);
const b = src.indexOf(endMarker);
assert.ok(a > 0 && b > a, 'agy subagent normalization markers not found');
const body = src.slice(a, b);

function instantiate(homeDir) {
  const fakeOs = { ...os, homedir: () => homeDir };
  return new Function(
    'fs', 'path', 'os',
    `${body}\nreturn {
      agySubagentTitle, isAgySubagentLaunch, ensureAgySubagentState,
      syncAgySubagentTranscript, normalizeAgyUpdate, finishAgySubagentsForTurn, agyTranscriptPath
    };`,
  )(fs, path, fakeOs);
}

const home = fs.mkdtempSync(path.join(os.tmpdir(), 'orbit-subagent-'));
let failures = 0;
const step = (name, fn) => {
  try { fn(); console.log(`ok   ${name}`); }
  catch (e) { failures++; console.log(`FAIL ${name}\n     ${e.stack || e.message}`); }
};

try {
  const mod = instantiate(home);
  const sessionId = '5d0b2e7c-4ec1-42f9-89bf-e64eb40ecf80';
  const transcriptPath = mod.agyTranscriptPath(sessionId);
  fs.mkdirSync(path.dirname(transcriptPath), { recursive: true });

  step('agySubagentTitle formats Role, TypeName, and Prompt fallbacks', () => {
    assert.equal(
      mod.agySubagentTitle({ Role: 'Celestial Core Logo Designer', TypeName: 'svg-logo-designer' }),
      'Sub-agent (svg-logo-designer): Celestial Core Logo Designer',
    );
    assert.equal(
      mod.agySubagentTitle({ Role: 'Helper', TypeName: 'self' }),
      'Sub-agent: Helper',
    );
    assert.equal(
      mod.agySubagentTitle({ Prompt: 'Scan the repository for TODOs\nSecond line' }),
      'Sub-agent: Scan the repository for TODOs',
    );
  });

  step('invoke_subagent stays in_progress after launch, nests <uuid>: calls, and finishes on SYSTEM_MESSAGE', () => {
    // Seed an older turn's line before our live turn starts so seekEnd skips it.
    fs.writeFileSync(
      transcriptPath,
      JSON.stringify({
        step_index: 1,
        type: 'GENERIC',
        content: 'Created the following subagent:\n{\n  "conversationId": "00000000-0000-0000-0000-000000000001"\n}',
      }) + '\n',
    );

    const session = { id: sessionId };
    mod.ensureAgySubagentState(session, { seekEnd: true });
    const extras = [];
    const emitExtra = (u) => extras.push(u);

    // 1. Launch two subagents in parallel; agy marks launch RPC completed immediately.
    const u1 = mod.normalizeAgyUpdate(session, {
      sessionUpdate: 'tool_call',
      toolCallId: 'call_1',
      name: 'invoke_subagent',
      kind: 'other',
      title: 'Run invoke_subagent',
      status: 'in_progress',
      rawInput: { Role: 'Logo 1', TypeName: 'svg-designer' },
    }, emitExtra);
    assert.equal(u1.kind, 'agent');
    assert.equal(u1.title, 'Sub-agent (svg-designer): Logo 1');
    assert.equal(u1.status, 'in_progress');

    const u1Done = mod.normalizeAgyUpdate(session, {
      sessionUpdate: 'tool_call_update',
      toolCallId: 'call_1',
      name: 'invoke_subagent',
      kind: 'other',
      title: 'Run invoke_subagent',
      status: 'completed',
      rawInput: { Role: 'Logo 1', TypeName: 'svg-designer' },
    }, emitExtra);
    assert.equal(u1Done.status, 'in_progress', 'launch completion keeps subagent active');

    const u2 = mod.normalizeAgyUpdate(session, {
      sessionUpdate: 'tool_call',
      toolCallId: 'call_2',
      name: 'invoke_subagent',
      kind: 'other',
      title: 'Run invoke_subagent',
      status: 'in_progress',
      rawInput: { Role: 'Logo 2', TypeName: 'svg-designer' },
    }, emitExtra);
    assert.equal(u2.title, 'Sub-agent (svg-designer): Logo 2');

    // 2. Transcript records both spawned conversationIds.
    const conv1 = '3edddb05-f4f9-460e-89e1-13d4487c8dd6';
    const conv2 = 'bff70e12-5ae6-4198-96fb-2b44d8f65494';
    fs.appendFileSync(
      transcriptPath,
      JSON.stringify({ step_index: 20, type: 'GENERIC', content: `Created the following subagent:\n{\n  "conversationId": "${conv1}"\n}` }) + '\n' +
      JSON.stringify({ step_index: 21, type: 'GENERIC', content: `Created the following subagent:\n{\n  "conversationId": "${conv2}"\n}` }) + '\n',
    );

    // 3. Child tool call with <conv2>: prefix attaches to call_2.
    const child = mod.normalizeAgyUpdate(session, {
      sessionUpdate: 'tool_call',
      toolCallId: `${conv2}:call_99`,
      name: 'write_file',
      kind: 'edit',
      title: 'Write logo2.svg',
      status: 'in_progress',
    }, emitExtra);
    assert.equal(child.parentToolCallId, 'call_2');

    // 4. conv1 finishes and posts SYSTEM_MESSAGE reply -> emits subagent_message + completed for call_1 only.
    fs.appendFileSync(
      transcriptPath,
      JSON.stringify({
        step_index: 24,
        type: 'SYSTEM_MESSAGE',
        content: `<SYSTEM_MESSAGE>\n[Message] timestamp=2026-12-03T17:52:52Z sender=${conv1} priority=MESSAGE_PRIORITY_HIGH content=Created Logo 1 cleanly.\n</SYSTEM_MESSAGE>`,
      }) + '\n',
    );
    mod.normalizeAgyUpdate(session, { sessionUpdate: 'usage_update', used: 100 }, emitExtra);
    assert.ok(extras.some((e) => e.sessionUpdate === 'subagent_message' && e.parentToolCallId === 'call_1' && e.content.text === 'Created Logo 1 cleanly.'));
    assert.ok(extras.some((e) => e.sessionUpdate === 'tool_call_update' && e.toolCallId === 'call_1' && e.status === 'completed'));
    assert.ok(!extras.some((e) => e.toolCallId === 'call_2' && e.status === 'completed'), 'call_2 still active');

    // 5. Turn finishes -> remaining active call_2 is finalized cleanly.
    mod.finishAgySubagentsForTurn(session, 'end_turn', emitExtra);
    assert.ok(extras.some((e) => e.sessionUpdate === 'tool_call_update' && e.toolCallId === 'call_2' && e.status === 'completed'));
  });

  step('unmapped <uuid>: child call creates a synthetic subagent parent card', () => {
    const session = { id: 'no-transcript-session' };
    const extras = [];
    const conv = '11111111-2222-3333-4444-555555555555';
    const child = mod.normalizeAgyUpdate(session, {
      sessionUpdate: 'tool_call',
      toolCallId: `${conv}:call_7`,
      title: 'Run ls',
      status: 'in_progress',
    }, (u) => extras.push(u));
    assert.equal(child.parentToolCallId, `subagent:${conv}`);
    assert.equal(extras.length, 1);
    assert.equal(extras[0].kind, 'agent');
    assert.equal(extras[0].toolCallId, `subagent:${conv}`);
  });
} finally {
  fs.rmSync(home, { recursive: true, force: true });
}

if (failures > 0) process.exit(1);
console.log('All agy subagent normalization tests passed.');
