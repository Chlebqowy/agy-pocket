import {
  AgentBackend,
  ChatMessage,
  ConnectionState,
  PermissionRequest,
  SessionMeta,
  StepItem,
  SystemVersionInfo,
  TargetKind,
  ViewTab,
  WindowUsageLimits,
} from '../types';

export interface DemoSnapshot {
  connectionState: ConnectionState;
  errorText?: string;
  activeTarget: TargetKind;
  tab: ViewTab;
  sessions: SessionMeta[];
  activeSessionId: string;
  messages: ChatMessage[];
  steps: StepItem[];
  pendingPermission: PermissionRequest | null;
  isStreaming: boolean;
  tuiLines: string[];
  backend?: AgentBackend;
  open?: 'drawer' | 'settings';
  editingFile?: string;
  editorMode?: 'visual' | 'tui';
  visualContent?: string;
  limitsByBackend?: Record<AgentBackend, WindowUsageLimits | null>;
  versionInfo?: SystemVersionInfo;
  agentAvailable?: Record<AgentBackend, boolean>;
  /** `&perf=stream`: profiling scenario (long chat + a simulated token stream, see App.tsx) */
  perfStream?: boolean;
}

const now = Date.now();

const sampleVersionInfo: SystemVersionInfo = {
  appVersion: '1.2.0',
  appBuildTag: '1.2.0-demo',
  bridgeVersion: '1.2.0',
  bridgeBuildTag: '1.2.0-demo',
  hostKind: 'termux',
  nodeVersion: 'v22.14.0',
  termuxVersion: '0.118.1',
  termuxSetupVersion: '1.2.0',
  agents: {
    agy: { installed: true, version: '2.4.1' },
    claude: { installed: true, version: '2.1.112' },
    codex: { installed: true, version: '0.25.0' },
    local: { installed: false, version: null },
  },
  editors: {
    micro: '2.0.14',
  },
};

const sampleSessions: SessionMeta[] = [
  {
    id: 'sess-metrics',
    title: 'Fix SQLite lock contention in metrics collector',
    cwd: '/data/data/com.termux/files/home/projects/metrics-collector-service',
    mode: 'auto',
    model: 'gemini-4-neon',
    createdAt: now - 1000 * 60 * 42,
    updatedAt: now - 1000 * 18,
  },
  {
    id: 'sess-dsp',
    title: 'Add SIMD filter pass to audio DSP loop',
    cwd: '/data/data/com.termux/files/home/projects/audio-dsp-engine',
    mode: 'plan',
    model: 'opus',
    backend: 'claude',
    createdAt: now - 1000 * 60 * 190,
    updatedAt: now - 1000 * 60 * 115,
  },
  {
    id: 'sess-dotfiles',
    title: 'Sync workspace keybindings across monitors',
    cwd: '/data/data/com.termux/files/home/projects/dotfiles',
    mode: 'accept-edits',
    model: 'gemini-3-flash',
    createdAt: now - 1000 * 60 * 640,
    updatedAt: now - 1000 * 60 * 520,
  },
];

const sampleSteps: StepItem[] = [
  { id: '1', title: 'Inspect SQLite WAL pragma and busy timeout', status: 'completed' },
  { id: '2', title: 'Batch metric inserts inside a single transaction', status: 'in_progress' },
  { id: '3', title: 'Run concurrency stress test with 1,234,567 rows', status: 'pending' },
];

const sampleMessages: ChatMessage[] = [
  {
    id: 'm1',
    role: 'user',
    text: 'The metrics collector drops writes when two workers finish together. Can you switch it to WAL mode and batch inserts?',
    timestamp: now - 1000 * 95,
  },
  {
    id: 'm2',
    role: 'assistant',
    thinking:
      'Checking src/db/writer.rs first to see how connections are opened. If busy_timeout is unset, concurrent writers fail immediately with SQLITE_BUSY. Enabling PRAGMA journal_mode=WAL and batching per 250ms tick will fix contention.',
    toolCalls: [
      {
        id: 'tc-1',
        title: 'Read src/db/writer.rs',
        kind: 'read',
        status: 'completed',
        input: 'path: src/db/writer.rs (lines 1-92)',
        output: 'Opened Connection::open(path) without WAL pragma or busy_timeout.',
      },
      {
        id: 'tc-2',
        title: 'Edit src/db/writer.rs',
        kind: 'edit',
        status: 'completed',
        input: 'Enable WAL mode, synchronous=NORMAL, busy_timeout(5000ms), and transactional flush.',
        output: 'Updated 24 lines in src/db/writer.rs',
      },
      {
        id: 'tc-sub',
        title: 'Sub-agent (Explore): find other writers of the metrics table',
        kind: 'agent',
        status: 'completed',
        input: '{"description":"find other writers of the metrics table","subagent_type":"Explore"}',
        agentText: 'Only src/db/writer.rs and src/bin/backfill.rs write to `metrics`; backfill already uses one transaction.',
      },
      { id: 'tc-sub-1', parentId: 'tc-sub', title: 'Grep: INSERT INTO metrics in src', status: 'completed', output: '2 files' },
      { id: 'tc-sub-2', parentId: 'tc-sub', title: 'Glob: src/**/*.rs', status: 'completed', output: '14 files' },
    ],
    text: 'I enabled **WAL mode** and a `5000 ms` busy timeout on connection open, and wrapped the collector flush in a single transaction:\n\n```rust\nconn.execute_batch("\n  PRAGMA journal_mode = WAL;\n  PRAGMA synchronous = NORMAL;\n  PRAGMA busy_timeout = 5000;\n")?;\n```\n\nNext I can run `cargo test --release` to verify concurrent writers across 1,234,567 rows.',
    timestamp: now - 1000 * 24,
  },
];

const sampleVisualRust = `// SQLite WAL batch writer for metrics-collector
use rusqlite::{params, Connection, Result};
use std::time::{Duration, Instant};

pub const DEFAULT_BUSY_TIMEOUT_MS: u64 = 5000;
pub const MAX_BATCH_ROWS: usize = 2048;

#[derive(Debug, Clone)]
pub struct MetricRow {
  pub session_id: String,
  pub timestamp_ms: i64,
  pub input_tokens: u64,
  pub output_tokens: u64,
}

pub fn open_writer(path: &str) -> Result<Connection> {
  let conn = Connection::open(path)?;
  conn.execute_batch("
    PRAGMA journal_mode = WAL;
    PRAGMA synchronous = NORMAL;
    PRAGMA busy_timeout = 5000;
    PRAGMA temp_store = MEMORY;
  ")?;
  Ok(conn)
}

pub fn flush_batch(conn: &mut Connection, rows: &[MetricRow]) -> Result<Duration> {
  let started = Instant::now();
  let tx = conn.transaction()?;
  {
    let mut stmt = tx.prepare_cached(
      "INSERT INTO metrics (session_id, ts, in_tok, out_tok) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for row in rows.iter().take(MAX_BATCH_ROWS) {
      stmt.execute(params![row.session_id, row.timestamp_ms, row.input_tokens, row.output_tokens])?;
    }
  }
  tx.commit()?;
  Ok(started.elapsed())
}
`;

export function getDemoSnapshotFromHash(): DemoSnapshot | null {
  const hash = window.location.hash || '';
  const match = hash.match(/state=([a-z_-]+)/i);
  if (!match) return null;
  const snap = buildSnapshot(match[1].toLowerCase());
  const agent = hash.match(/agent=(agy|claude|codex|local)/i)?.[1];
  if (agent) snap.backend = agent.toLowerCase() as AgentBackend;
  const open = hash.match(/open=(drawer|settings)/i)?.[1];
  if (open) snap.open = open.toLowerCase() as 'drawer' | 'settings';
  const target = hash.match(/target=(phone|pc)/i)?.[1];
  if (target) snap.activeTarget = target.toLowerCase() as TargetKind;
  // Local LLM only runs on the PC
  if (snap.backend === 'local') snap.activeTarget = 'pc';

  const unavailMatch = hash.match(/unavailable=([a-z,]+)/i)?.[1];
  if (unavailMatch) {
    const avail: Record<AgentBackend, boolean> = {
      agy: true,
      claude: true,
      codex: true,
      local: true,
    };
    for (const part of unavailMatch.toLowerCase().split(',')) {
      if (part === 'agy' || part === 'claude' || part === 'codex' || part === 'local') {
        avail[part] = false;
      }
    }
    snap.agentAvailable = avail;
  }

  if (/perf=stream/i.test(hash)) {
    // Repeatable profiling load: ~80 messages of history, then App.tsx streams tokens into a
    // new assistant message (identical input before and after an optimisation).
    const base = snap.messages.length ? snap.messages : sampleMessages;
    const history: ChatMessage[] = [];
    for (let i = 0; history.length < 80; i++) {
      for (const m of base) history.push({ ...m, id: `${m.id}-p${i}`, streaming: false });
    }
    snap.messages = history.slice(0, 80);
    snap.isStreaming = true;
    snap.perfStream = true;
  }

  if (!snap.versionInfo) {
    snap.versionInfo =
      snap.activeTarget === 'pc'
        ? {
            ...sampleVersionInfo,
            hostKind: 'pc',
            termuxVersion: null,
            termuxSetupVersion: 'win32/x64',
            agents: {
              ...sampleVersionInfo.agents,
              local: { installed: true, version: 'ollama 0.6.2 · coder 0.2.0' },
            },
          }
        : sampleVersionInfo;
  }
  return snap;
}

function buildSnapshot(state: string): DemoSnapshot {
  if (state === 'empty') {
    return {
      connectionState: 'connected',
      activeTarget: 'phone',
      tab: 'chat',
      sessions: [],
      activeSessionId: '',
      messages: [],
      steps: [],
      pendingPermission: null,
      isStreaming: false,
      tuiLines: [],
    };
  }

  if (state === 'loading') {
    return {
      connectionState: 'starting_termux',
      activeTarget: 'phone',
      tab: 'chat',
      sessions: sampleSessions,
      activeSessionId: sampleSessions[0].id,
      messages: [],
      steps: [],
      pendingPermission: null,
      isStreaming: false,
      tuiLines: [],
    };
  }

  if (state === 'error') {
    return {
      connectionState: 'error',
      errorText:
        'Could not reach agy-pocket bridge at http://127.0.0.1:8787. Start Termux or run ~/.agy-pocket/start-bridge.sh, then retry.',
      activeTarget: 'phone',
      tab: 'chat',
      sessions: sampleSessions,
      activeSessionId: sampleSessions[0].id,
      messages: sampleMessages,
      steps: [],
      pendingPermission: null,
      isStreaming: false,
      tuiLines: [],
    };
  }

  if (state === 'permission') {
    return {
      connectionState: 'connected',
      activeTarget: 'pc',
      tab: 'chat',
      sessions: sampleSessions,
      activeSessionId: sampleSessions[0].id,
      messages: sampleMessages,
      steps: sampleSteps,
      pendingPermission: {
        rpcId: 42,
        sessionId: sampleSessions[0].id,
        toolCall: {
          toolCallId: 'tc-3',
          title: 'Run shell command: cargo test --release --test sqlite_concurrency',
          kind: 'execute',
          rawInput: { command: 'cargo test --release --test sqlite_concurrency' },
        },
        options: [
          { optionId: 'allow_once', name: 'Allow once', kind: 'allow_once' },
          { optionId: 'allow_always', name: 'Always allow', kind: 'allow_always' },
          { optionId: 'reject_once', name: 'Deny', kind: 'reject_once' },
        ],
        createdAt: now,
      },
      isStreaming: true,
      tuiLines: [],
    };
  }

  if (state === 'tui') {
    return {
      connectionState: 'connected',
      activeTarget: 'phone',
      tab: 'tui',
      sessions: sampleSessions,
      activeSessionId: sampleSessions[0].id,
      messages: sampleMessages,
      steps: sampleSteps,
      pendingPermission: null,
      isStreaming: false,
      tuiLines: [
        'agy v2.4.1  ·  workspace: ~/projects/metrics-collector  ·  model: gemini-4-neon',
        '────────────────────────────────────────────────────────────────────────',
        '● Connected to Antigravity ACP session (Termux arm64)',
        '> cargo test --release --test sqlite_concurrency',
        '   Compiling metrics-collector v0.4.2',
        '    Finished `release` profile in 3.41s',
        '     Running tests/sqlite_concurrency.rs',
        'test concurrent_wal_writers ... ok (1,234,567 rows in 1.84s)',
        '',
        '› _',
      ],
    };
  }

  if (state === 'launching') {
    return {
      connectionState: 'connected',
      activeTarget: 'pc',
      tab: 'chat',
      backend: 'local',
      sessions: sampleSessions,
      activeSessionId: sampleSessions[0].id,
      messages: [
        {
          id: 'l1',
          role: 'user',
          text: 'Write a function that dedupes metric rows by (session, ts).',
          timestamp: now - 1000 * 4,
        },
        {
          id: 'l2',
          role: 'assistant',
          backend: 'local',
          text: '',
          timestamp: now - 1000 * 3,
          streaming: true,
          phase: 'launching',
        },
      ],
      steps: [],
      pendingPermission: null,
      isStreaming: true,
      tuiLines: [],
    };
  }

  if (state === 'question') {
    return {
      connectionState: 'connected',
      activeTarget: 'phone',
      tab: 'chat',
      backend: 'claude',
      sessions: sampleSessions,
      activeSessionId: sampleSessions[0].id,
      messages: sampleMessages,
      steps: sampleSteps,
      isStreaming: true,
      tuiLines: [],
      pendingPermission: {
        rpcId: 'demo-q',
        sessionId: sampleSessions[0].id,
        kind: 'question',
        toolCall: { title: 'Claude has a question' },
        options: [],
        createdAt: now,
        questions: [
          {
            question: 'Which storage engine should the collector use?',
            header: 'Storage',
            options: [
              { label: 'SQLite WAL', description: 'Keep the current file, enable WAL + batching' },
              { label: 'DuckDB', description: 'Columnar, better for the analytics queries' },
            ],
          },
          {
            question: 'Which checks should run after the change?',
            header: 'Checks',
            multiSelect: true,
            options: [{ label: 'cargo test' }, { label: 'clippy' }, { label: 'bench' }],
          },
        ],
      },
    };
  }

  if (state === 'shell') {
    return {
      connectionState: 'connected',
      activeTarget: 'phone',
      tab: 'shell',
      sessions: sampleSessions,
      activeSessionId: sampleSessions[0].id,
      messages: sampleMessages,
      steps: sampleSteps,
      pendingPermission: null,
      isStreaming: false,
      tuiLines: [
        '[32m~/projects/metrics-collector[0m $ git status -sb',
        '## main...origin/main',
        ' M src/db/writer.rs',
        '[32m~/projects/metrics-collector[0m $ ls',
        'Cargo.lock  Cargo.toml  README.md  src  tests',
        '[32m~/projects/metrics-collector[0m $ _',
      ],
    };
  }

  if (state === 'editor-home') {
    return {
      connectionState: 'connected',
      activeTarget: 'phone',
      tab: 'editor',
      sessions: sampleSessions,
      activeSessionId: sampleSessions[0].id,
      messages: sampleMessages,
      steps: sampleSteps,
      pendingPermission: null,
      isStreaming: false,
      tuiLines: [],
    };
  }

  if (state === 'limit' || state === 'warn') {
    const hit = state === 'limit';
    return {
      connectionState: 'connected',
      activeTarget: 'phone',
      tab: 'chat',
      backend: 'claude',
      sessions: sampleSessions.map((x, i) =>
        i === 0
          ? {
              ...x,
              backend: 'claude' as const,
              model: 'claude-opus-5-5',
              usage: {
                inputTokens: 48210,
                outputTokens: 2210,
                cacheReadTokens: 40100,
                contextWindow: 200000,
                totalInputTokens: 61200,
                totalOutputTokens: 9400,
                totalCacheReadTokens: 310000,
                turns: 7,
              },
            }
          : x
      ),
      activeSessionId: sampleSessions[0].id,
      messages: sampleMessages,
      steps: sampleSteps,
      pendingPermission: null,
      isStreaming: false,
      tuiLines: [],
      limitsByBackend: {
        agy: null,
        claude: {
          pct5h: hit ? 1 : 0.93,
          pct7d: hit ? 0.71 : 0.64,
          exact: true,
          resets5hAt: now + (hit ? 72 : 95) * 60_000,
          resets7dAt: now + 3 * 86_400_000,
          limitHit: hit,
          limitResetsAt: hit ? now + 72 * 60_000 : null,
          limitMessage: hit ? 'Claude usage limit reached' : '',
        },
        codex: null,
        local: null,
      },
    };
  }

  if (state === 'visual') {
    return {
      connectionState: 'connected',
      activeTarget: 'phone',
      tab: 'editor',
      sessions: sampleSessions,
      activeSessionId: sampleSessions[0].id,
      messages: sampleMessages,
      steps: sampleSteps,
      pendingPermission: null,
      isStreaming: false,
      tuiLines: [],
      editingFile: '/data/data/com.termux/files/home/projects/metrics-collector/src/db/writer.rs',
      editorMode: 'visual',
      visualContent: sampleVisualRust,
    };
  }

  // default: populated
  return {
    connectionState: 'connected',
    activeTarget: 'phone',
    tab: 'chat',
    sessions: sampleSessions,
    activeSessionId: sampleSessions[0].id,
    messages: sampleMessages,
    steps: sampleSteps,
    pendingPermission: null,
    isStreaming: false,
    tuiLines: [],
    limitsByBackend: {
      agy: {
        pct5h: 0,
        pct7d: 0,
        tokens5h: 482100,
        tokens7d: 3240000,
        turns5h: 14,
        turns7d: 82,
        tokensOnly: true,
        exact: false,
      },
      claude: null,
      codex: null,
      local: null,
    },
  };
}
