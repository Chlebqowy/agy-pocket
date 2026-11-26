import {
  AgentBackend,
  ChatMessage,
  ConnectionState,
  PermissionRequest,
  SessionMeta,
  StepItem,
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
}

const now = Date.now();

const sampleSessions: SessionMeta[] = [
  {
    id: 'sess-telemetry',
    title: 'Fix SQLite lock contention in telemetry-ui collector',
    cwd: '/data/data/com.termux/files/home/projects/telemetry-ui-v2-analytics-collector',
    mode: 'auto',
    model: 'gemini-4-neon',
    createdAt: now - 1000 * 60 * 42,
    updatedAt: now - 1000 * 18,
  },
  {
    id: 'sess-bytebeat',
    title: 'Add SIMD filter pass to BytebeatSynth DSP loop',
    cwd: '/data/data/com.termux/files/home/projects/BytebeatSynth',
    mode: 'plan',
    model: 'opus',
    backend: 'claude',
    createdAt: now - 1000 * 60 * 190,
    updatedAt: now - 1000 * 60 * 115,
  },
  {
    id: 'sess-dotfiles',
    title: 'Sync GlazeWM workspace keybindings across monitors',
    cwd: '/data/data/com.termux/files/home/projects/dotfiles',
    mode: 'accept-edits',
    model: 'gemini-3-flash',
    createdAt: now - 1000 * 60 * 640,
    updatedAt: now - 1000 * 60 * 520,
  },
];

const sampleSteps: StepItem[] = [
  { id: '1', title: 'Inspect SQLite WAL pragma and busy timeout', status: 'completed' },
  { id: '2', title: 'Batch telemetry inserts inside a single transaction', status: 'in_progress' },
  { id: '3', title: 'Run concurrency stress test with 1,234,567 rows', status: 'pending' },
];

const sampleMessages: ChatMessage[] = [
  {
    id: 'm1',
    role: 'user',
    text: 'The telemetry-ui collector drops writes when two subagents finish together. Can you switch it to WAL mode and batch inserts?',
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
    ],
    text: 'I enabled **WAL mode** and a `5000 ms` busy timeout on connection open, and wrapped the collector flush in a single transaction:\n\n```rust\nconn.execute_batch("\n  PRAGMA journal_mode = WAL;\n  PRAGMA synchronous = NORMAL;\n  PRAGMA busy_timeout = 5000;\n")?;\n```\n\nNext I can run `cargo test --release` to verify concurrent writers across 1,234,567 rows.',
    timestamp: now - 1000 * 24,
  },
];

export function getDemoSnapshotFromHash(): DemoSnapshot | null {
  const hash = window.location.hash || '';
  const match = hash.match(/state=([a-z_]+)/i);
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
        'agy v2.4.1  ·  workspace: ~/projects/telemetry-ui  ·  model: gemini-4-neon',
        '────────────────────────────────────────────────────────────────────────',
        '● Connected to Antigravity ACP session (Termux arm64)',
        '> cargo test --release --test sqlite_concurrency',
        '   Compiling telemetry-ui v0.4.2',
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
          text: 'Write a function that dedupes the telemetry rows by (session, ts).',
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

  if (state === 'visual') {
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
      tuiLines: [],
      editingFile: '/data/data/com.termux/files/home/projects/telemetry-ui/src/db/writer.rs',
      editorMode: 'visual',
      visualContent: `// SQLite WAL batch writer for telemetry-ui\nuse rusqlite::{Connection, Result};\n\npub fn open_writer(path: &str) -> Result<Connection> {\n  let conn = Connection::open(path)?;\n  conn.execute_batch("\n    PRAGMA journal_mode = WAL;\n    PRAGMA synchronous = NORMAL;\n    PRAGMA busy_timeout = 5000;\n  ")?;\n  Ok(conn)\n}\n`,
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
