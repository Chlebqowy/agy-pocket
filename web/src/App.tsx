import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { BridgeClient } from './api/bridgeClient';
import { getDemoSnapshotFromHash } from './api/demoStates';
import { AGENTS, agentsFor, isAgentBackend, nextAgent } from './agents';
import { AgyCliError, ChatView } from './components/ChatView';
import { Composer } from './components/Composer';
import { Drawer } from './components/Drawer';
import {
  ChatIcon,
  LaptopIcon,
  MenuIcon,
  OrbitMark,
  PhoneIcon,
  TerminalIcon,
} from './components/Icons';
import { SettingsSheet } from './components/SettingsSheet';
import { TuiView } from './components/TuiView';
import {
  AgentBackend,
  BridgeTarget,
  ChatMessage,
  ConnectionState,
  PermissionRequest,
  SessionMeta,
  SessionUsage,
  StepItem,
  SyncConfig,
  TargetKind,
  ViewTab,
  WindowUsageLimits,
} from './types';

const STORAGE_TARGETS = 'agy-pocket.targets.v1';
const STORAGE_ACTIVE = 'agy-pocket.activeTarget.v1';
const STORAGE_THEME = 'agy-pocket.theme.v1';
const STORAGE_BACKEND = 'agy-pocket.backend.v1';
const STORAGE_SYNC = 'agy-pocket.sync.v1';

const DEFAULT_SYNC_CONFIG: SyncConfig = {
  enabled: false,
  repoUrl: 'https://github.com/Chlebqowy/claude-setup.git',
  branch: 'main',
  syncGemini: true,
};

function loadSyncConfig(): SyncConfig {
  try {
    const raw = localStorage.getItem(STORAGE_SYNC);
    if (raw) {
      return { ...DEFAULT_SYNC_CONFIG, ...JSON.parse(raw) };
    }
  } catch {}
  return DEFAULT_SYNC_CONFIG;
}

const DEFAULT_TARGETS: Record<TargetKind, BridgeTarget> = {
  phone: {
    id: 'phone',
    label: 'Phone',
    url: 'http://127.0.0.1:8787',
    token: '',
    defaultWorkspace: '/data/data/com.termux/files/home',
  },
  pc: {
    id: 'pc',
    label: 'PC',
    url: 'http://192.168.1.100:8787',
    token: '',
    defaultWorkspace: 'C:\\Users\\Chlebqowy\\Projects',
  },
};

function loadTargets(): Record<TargetKind, BridgeTarget> {
  try {
    const raw = localStorage.getItem(STORAGE_TARGETS);
    if (raw) {
      const parsed = JSON.parse(raw);
      return {
        phone: { ...DEFAULT_TARGETS.phone, ...(parsed.phone || {}) },
        pc: { ...DEFAULT_TARGETS.pc, ...(parsed.pc || {}) },
      };
    }
  } catch {}
  return DEFAULT_TARGETS;
}

function loadActiveTarget(): TargetKind {
  try {
    const v = localStorage.getItem(STORAGE_ACTIVE);
    if (v === 'pc' || v === 'phone') return v;
  } catch {}
  return 'phone';
}

export type ThemeMode = 'dark' | 'light' | 'chezmoi';

export function nextTheme(m: ThemeMode): ThemeMode {
  return m === 'dark' ? 'light' : m === 'light' ? 'chezmoi' : 'dark';
}

export const App: React.FC = () => {
  const demo = useMemo(() => getDemoSnapshotFromHash(), []);

  const [targets, setTargets] = useState<Record<TargetKind, BridgeTarget>>(loadTargets);
  const [syncConfig, setSyncConfig] = useState<SyncConfig>(loadSyncConfig);
  const [syncBusy, setSyncBusy] = useState(false);
  const [syncLog, setSyncLog] = useState('');
  const [themeMode, setThemeMode] = useState<ThemeMode>(() => {
    const fromHash = window.location.hash.match(/theme=(light|chezmoi|dark)/)?.[1];
    if (fromHash) return fromHash as ThemeMode;
    try {
      const saved = localStorage.getItem(STORAGE_THEME);
      if (saved === 'light' || saved === 'dark' || saved === 'chezmoi') return saved;
    } catch {}
    return 'dark';
  });

  useEffect(() => {
    document.documentElement.dataset.theme = themeMode;
    try {
      localStorage.setItem(STORAGE_THEME, themeMode);
    } catch {}
  }, [themeMode]);
  const [activeTarget, setActiveTarget] = useState<TargetKind>(
    demo?.activeTarget ?? loadActiveTarget()
  );
  const [activeBackend, setActiveBackend] = useState<AgentBackend>(() => {
    if (demo?.backend) return demo.backend;
    try {
      const saved = localStorage.getItem(STORAGE_BACKEND);
      if (isAgentBackend(saved)) return saved;
    } catch {}
    return 'agy';
  });
  const [connectionState, setConnectionState] = useState<ConnectionState>(
    demo?.connectionState ?? 'disconnected'
  );
  const [errorText, setErrorText] = useState<string | undefined>(demo?.errorText);
  const [agyError, setAgyError] = useState<AgyCliError | null>(null);
  const [claudeError, setClaudeError] = useState<AgyCliError | null>(null);
  const [agentAvailable, setAgentAvailable] = useState<Record<AgentBackend, boolean>>({
    agy: true,
    claude: true,
    codex: true,
    local: true,
  });
  const [modelsByBackend, setModelsByBackend] = useState<
    Record<AgentBackend, Array<{ modelId?: string; id?: string; name?: string }>>
  >({
    agy: [],
    claude: [],
    codex: [],
    local: [],
  });
  const [setupRunning, setSetupRunning] = useState(false);
  const [setupLogs, setSetupLogs] = useState('');
  const [modePref, setModePref] = useState<string>('auto');
  const [effortPref, setEffortPref] = useState<string>('medium');
  const [modelPrefs, setModelPrefs] = useState<Record<AgentBackend, string>>({
    agy: 'gemini-4-neon',
    claude: 'opus',
    codex: 'default',
    local: 'qwen2.5-coder-14b',
  });
  const [usageByBackend, setUsageByBackend] = useState<Record<AgentBackend, SessionUsage | null>>({
    agy: null,
    claude: null,
    codex: null,
    local: null,
  });
  const [limitsByBackend, setLimitsByBackend] = useState<
    Record<AgentBackend, WindowUsageLimits | null>
  >({
    agy: null,
    claude: null,
    codex: null,
    local: null,
  });
  const [tab, setTab] = useState<ViewTab>(demo?.tab ?? 'chat');
  const [drawerOpen, setDrawerOpen] = useState(demo?.open === 'drawer');
  const [settingsOpen, setSettingsOpen] = useState(demo?.open === 'settings');
  const [prefill, setPrefill] = useState<{ text: string; nonce: number } | null>(null);

  useEffect(() => {
    document.documentElement.dataset.agent = activeBackend;
  }, [activeBackend]);

  // Phone <-> PC shifts the backdrop hue (animated in CSS)
  useEffect(() => {
    document.documentElement.dataset.target = activeTarget;
  }, [activeTarget]);

  const [sessions, setSessions] = useState<SessionMeta[]>(demo?.sessions ?? []);
  const [activeSessionId, setActiveSessionId] = useState<string>(demo?.activeSessionId ?? '');
  const [messages, setMessages] = useState<ChatMessage[]>(demo?.messages ?? []);
  const [steps, setSteps] = useState<StepItem[]>(demo?.steps ?? []);
  const [pendingPermission, setPendingPermission] = useState<PermissionRequest | null>(
    demo?.pendingPermission ?? null
  );
  const [isStreaming, setIsStreaming] = useState<boolean>(demo?.isStreaming ?? false);
  const agent = AGENTS[activeBackend];
  /** agy/claude have a raw TUI; other agents fall back to agy there until supported */
  const tuiBackend: 'agy' | 'claude' = activeBackend === 'claude' ? 'claude' : 'agy';

  // Drives the "aurora edge" effect on top bar, drawer, composer and settings:
  // still while idle, flowing while the agent is working.
  useEffect(() => {
    document.documentElement.dataset.busy = isStreaming ? 'true' : 'false';
  }, [isStreaming]);

  const launching = messages.some((m) => m.streaming && m.phase === 'launching');
  useEffect(() => {
    document.documentElement.dataset.phase = launching ? 'launching' : '';
  }, [launching]);
  const [tuiLines, setTuiLines] = useState<string[]>(demo?.tuiLines ?? []);
  const [editingFile, setEditingFile] = useState<string | null>(null);
  const [toast, setToast] = useState<string>('');

  const clientRef = useRef<BridgeClient | null>(null);
  const activeSession = useMemo(
    () => sessions.find((s) => s.id === activeSessionId) || null,
    [sessions, activeSessionId]
  );

  const showToast = useCallback((text: string) => {
    setToast(text);
    window.setTimeout(() => setToast((cur) => (cur === text ? '' : cur)), 4000);
  }, []);

  const applyAcpUpdate = useCallback((update: any, backendHint?: AgentBackend) => {
    if (!update || typeof update !== 'object') return;
    const kind = update.sessionUpdate || update.type;

    if (kind === 'user_message') {
      const text = update.content?.text ?? update.text ?? '';
      if (!text) return;
      setMessages((prev) => [
        ...prev.map((m, i) => (i === prev.length - 1 ? { ...m, streaming: false } : m)),
        { id: `u-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`, role: 'user', text, timestamp: Date.now() },
      ]);
      return;
    }

    if (kind === 'agent_message_chunk') {
      const chunk = update.content?.text ?? update.text ?? '';
      if (!chunk) return;
      setMessages((prev) => {
        const last = prev[prev.length - 1];
        if (last && last.role === 'assistant' && last.streaming) {
          return [...prev.slice(0, -1), { ...last, text: last.text + chunk }];
        }
        return [
          ...prev,
          {
            id: `a-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
            role: 'assistant',
            backend: backendHint,
            text: chunk,
            timestamp: Date.now(),
            streaming: true,
          },
        ];
      });
      return;
    }

    if (kind === 'agent_thought_chunk') {
      const chunk = update.content?.text ?? update.text ?? '';
      if (!chunk) return;
      setMessages((prev) => {
        const last = prev[prev.length - 1];
        if (last && last.role === 'assistant' && last.streaming) {
          return [
            ...prev.slice(0, -1),
            { ...last, thinking: (last.thinking || '') + chunk },
          ];
        }
        return [
          ...prev,
          {
            id: `a-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
            role: 'assistant',
            backend: backendHint,
            text: '',
            thinking: chunk,
            timestamp: Date.now(),
            streaming: true,
          },
        ];
      });
      return;
    }

    if (kind === 'tool_call' || kind === 'tool_call_update') {
      const id = String(update.toolCallId || update.id || Date.now());
      const title = update.title || update.name || 'Tool call';
      const status = (update.status || 'in_progress') as any;
      const input =
        update.rawInput != null
          ? typeof update.rawInput === 'string'
            ? update.rawInput
            : JSON.stringify(update.rawInput, null, 2)
          : undefined;
      const output =
        update.rawOutput != null
          ? typeof update.rawOutput === 'string'
            ? update.rawOutput
            : JSON.stringify(update.rawOutput, null, 2)
          : undefined;

      setMessages((prev) => {
        const last = prev[prev.length - 1];
        const targetMsg: ChatMessage =
          last && last.role === 'assistant' && last.streaming
            ? last
            : { id: `a-${Date.now()}`, role: 'assistant', text: '', timestamp: Date.now(), streaming: true };
        const existing = targetMsg.toolCalls || [];
        const idx = existing.findIndex((t) => t.id === id);
        const nextCalls =
          idx === -1
            ? [...existing, { id, title, kind: update.kind, status, input, output }]
            : existing.map((t, i) =>
                i === idx
                  ? {
                      ...t,
                      title: update.title || t.title,
                      status: update.status || t.status,
                      input: input ?? t.input,
                      output: output ?? t.output,
                    }
                  : t
              );
        const updatedMsg = { ...targetMsg, toolCalls: nextCalls };
        if (last && last.role === 'assistant' && last.streaming) {
          return [...prev.slice(0, -1), updatedMsg];
        }
        return [...prev, updatedMsg];
      });
      return;
    }

    if (kind === 'plan' && Array.isArray(update.entries)) {
      setSteps(
        update.entries.map((e: any, idx: number) => ({
          id: String(idx),
          title: e.content || e.title || 'Step',
          status: e.status || 'pending',
        }))
      );
    }
  }, []);

  const loadSessionHistory = useCallback(
    async (sessionId: string, backendHint?: AgentBackend) => {
      if (!sessionId || demo) return;
      try {
        const res = await clientRef.current?.send('session:history', { sessionId });
        const events = Array.isArray(res?.events) ? res.events : [];
        if (events.length === 0) return;
        setMessages([]);
        setSteps([]);
        for (const ev of events) {
          if (ev?.update) applyAcpUpdate(ev.update, backendHint);
        }
        setMessages((prev) => prev.map((m) => (m.streaming ? { ...m, streaming: false } : m)));
      } catch {}
    },
    [applyAcpUpdate, demo]
  );

  const handleBridgeEvent = useCallback(
    (msg: Record<string, unknown>) => {
      switch (msg.type) {
        case 'bridge:hello': {
          const list = (msg.sessions as SessionMeta[]) || [];
          setSessions(list);
          if (list.length > 0) {
            setActiveSessionId((cur) => {
              const targetId = cur || list[0].id;
              const match = list.find((s) => s.id === targetId);
              // Replay session history when connecting into an existing session with no local messages yet
              setMessages((prev) => {
                if (prev.length === 0 && targetId) {
                  void loadSessionHistory(targetId, match?.backend);
                }
                return prev;
              });
              return targetId;
            });
          }
          const perms = (msg.pendingPermissions as PermissionRequest[]) || [];
          if (perms.length > 0) setPendingPermission(perms[0]);
          setAgyError((msg.agyError as AgyCliError | null) || null);
          setClaudeError((msg.claudeError as AgyCliError | null) || null);
          setAgentAvailable((prev) => ({
            ...prev,
            agy: msg.agyAvailable !== false,
            claude: msg.claudeAvailable !== false,
          }));
          const byBackend = msg.availableModelsByBackend as
            | { agy?: Array<{ modelId?: string; id?: string; name?: string }>; claude?: Array<{ modelId?: string; id?: string; name?: string }> }
            | undefined;
          if (byBackend) {
            setModelsByBackend((prev) => ({
              ...prev,
              agy: Array.isArray(byBackend.agy) ? byBackend.agy : [],
              claude: Array.isArray(byBackend.claude) ? byBackend.claude : [],
            }));
          }
          const limits = msg.usageLimits as
            | { agy?: WindowUsageLimits; claude?: WindowUsageLimits }
            | null
            | undefined;
          if (limits) {
            setLimitsByBackend((prev) => ({
              ...prev,
              agy: limits.agy ?? null,
              claude: limits.claude ?? null,
            }));
          }
          break;
        }
        case 'bridge:agy_error': {
          const err = (msg.error as AgyCliError | null) || null;
          setAgyError(err);
          setAgentAvailable((prev) => ({ ...prev, agy: !err }));
          break;
        }
        case 'bridge:claude_error': {
          const err = (msg.error as AgyCliError | null) || null;
          setClaudeError(err);
          setAgentAvailable((prev) => ({ ...prev, claude: !err }));
          break;
        }
        case 'models:list': {
          const b: AgentBackend = msg.backend === 'claude' ? 'claude' : 'agy';
          const list = Array.isArray(msg.models)
            ? (msg.models as Array<{ modelId?: string; id?: string; name?: string }>)
            : [];
          setModelsByBackend((prev) => ({ ...prev, [b]: list }));
          break;
        }
        case 'session:usage': {
          const sid = String(msg.sessionId || '');
          const b: AgentBackend = sid.startsWith('claude-') ? 'claude' : 'agy';
          setUsageByBackend((prev) => ({ ...prev, [b]: (msg.usage as SessionUsage) || null }));
          break;
        }
        case 'usage:limits': {
          const limits = msg.limits as
            | { agy?: WindowUsageLimits; claude?: WindowUsageLimits }
            | null
            | undefined;
          if (limits) {
            setLimitsByBackend((prev) => ({
              ...prev,
              agy: limits.agy ?? null,
              claude: limits.claude ?? null,
            }));
          }
          break;
        }
        case 'setup:started': {
          setSetupRunning(true);
          setSetupLogs(
            msg.target === 'claude'
              ? 'Installing Claude Code CLI…\n'
              : 'Starting Termux glibc + agy setup…\n'
          );
          break;
        }
        case 'setup:log': {
          setSetupLogs((prev) => (prev + String(msg.text || '')).slice(-6000));
          break;
        }
        case 'setup:done': {
          setSetupRunning(false);
          if (msg.target === 'claude' && typeof msg.claudeAvailable === 'boolean') {
            setAgentAvailable((prev) => ({ ...prev, claude: Boolean(msg.claudeAvailable) }));
          } else if (typeof msg.agyAvailable === 'boolean') {
            setAgentAvailable((prev) => ({ ...prev, agy: Boolean(msg.agyAvailable) }));
          }
          showToast(msg.ok ? 'Setup finished' : `Setup failed (code ${msg.exitCode})`);
          break;
        }
        case 'sessions:list': {
          setSessions((msg.sessions as SessionMeta[]) || []);
          break;
        }
        case 'acp:prompt_started': {
          const text = String(msg.text || '').trim();
          const sid = String(msg.sessionId || '');
          const backendHint: AgentBackend | undefined = sid.startsWith('claude-') ? 'claude' : undefined;
          setIsStreaming(true);
          if (text) {
            setMessages((prev) => {
              // Avoid duplicating a prompt just sent from this mobile client
              const recentUser = [...prev]
                .reverse()
                .find((m) => m.role === 'user');
              if (
                recentUser &&
                recentUser.text.trim() === text &&
                Date.now() - recentUser.timestamp < 10_000
              ) {
                return prev;
              }
              const finalized = prev.map((m, i) =>
                i === prev.length - 1 && m.streaming ? { ...m, streaming: false } : m
              );
              return [
                ...finalized,
                {
                  id: `u-remote-${Date.now()}`,
                  role: 'user',
                  text,
                  timestamp: Date.now(),
                },
                {
                  id: `a-remote-${Date.now() + 1}`,
                  role: 'assistant',
                  backend: backendHint,
                  text: '',
                  timestamp: Date.now(),
                  streaming: true,
                },
              ];
            });
          }
          break;
        }
        case 'acp:update': {
          const sid = String(msg.sessionId || '');
          const backendHint: AgentBackend | undefined = sid.startsWith('claude-') ? 'claude' : undefined;
          applyAcpUpdate(msg.update, backendHint);
          break;
        }
        case 'acp:prompt_finished': {
          setIsStreaming(false);
          setMessages((prev) =>
            prev.map((m, i) => (i === prev.length - 1 ? { ...m, streaming: false } : m))
          );
          break;
        }
        case 'acp:permission_request': {
          setPendingPermission(msg.permission as PermissionRequest);
          break;
        }
        case 'acp:permission_resolved': {
          setPendingPermission((cur) => (cur && cur.rpcId === msg.rpcId ? null : cur));
          break;
        }
        case 'bridge:error': {
          setIsStreaming(false);
          showToast(String(msg.message || 'Bridge error'));
          break;
        }
      }
    },
    [applyAcpUpdate, loadSessionHistory, showToast]
  );

  // Connect whenever target changes (skip in demo hash mode)
  useEffect(() => {
    if (demo) return;
    const target = targets[activeTarget];
    const client = new BridgeClient(
      target,
      (st, err) => {
        setConnectionState(st);
        setErrorText(err);
      },
      handleBridgeEvent,
      (chunk) => {
        setTuiLines((prev) => {
          const combined = (prev.join('\n') + chunk).split('\n');
          return combined.slice(-400);
        });
      }
    );
    clientRef.current = client;
    client.connect(true);
    return () => {
      client.dispose();
      clientRef.current = null;
    };
  }, [activeTarget, targets, demo, handleBridgeEvent]);

  // Attach/detach TUI PTY when tab, agent backend, or micro file switches
  useEffect(() => {
    if (demo) return;
    if (tab === 'tui' && connectionState === 'connected') {
      setTuiLines([]);
      clientRef.current?.connectTui(
        activeSession?.cwd || targets[activeTarget].defaultWorkspace,
        tuiBackend,
        64,
        26,
        editingFile ? { cmd: 'editor', file: editingFile } : undefined
      );
    } else {
      clientRef.current?.disconnectTui();
    }
  }, [tab, connectionState, activeSession?.cwd, activeTarget, activeBackend, editingFile, targets, demo]);

  const handleSelectBackend = (next: AgentBackend) => {
    setActiveBackend(next);
    try {
      localStorage.setItem(STORAGE_BACKEND, next);
    } catch {}
    showToast(
      AGENTS[next].implemented
        ? `Switched agent to ${AGENTS[next].name}`
        : `${AGENTS[next].name}: preview only, not connected yet`
    );
  };

  const handleSelectTarget = (next: TargetKind) => {
    setActiveTarget(next);
    if (!agentsFor(next).some((a) => a.id === activeBackend)) handleSelectBackend('agy');
    try {
      localStorage.setItem(STORAGE_ACTIVE, next);
    } catch {}
  };

  const handleSaveTargets = (next: Record<TargetKind, BridgeTarget>) => {
    setTargets(next);
    try {
      localStorage.setItem(STORAGE_TARGETS, JSON.stringify(next));
    } catch {}
    showToast('Saved settings');
  };

  const handleSaveSyncConfig = (next: SyncConfig) => {
    setSyncConfig(next);
    try {
      localStorage.setItem(STORAGE_SYNC, JSON.stringify(next));
    } catch {}
  };

  const handleRunSync = async (
    action: 'pull' | 'push' | 'status',
    cfg: SyncConfig = syncConfig,
    echoToChat = false
  ) => {
    if (demo) {
      showToast(`Sync ${action} (demo)`);
      return;
    }
    setSyncBusy(true);
    setSyncLog(`Running git ${action} (${cfg.branch || 'main'})…`);
    try {
      const res = await clientRef.current?.send(`sync:${action}`, {
        repoUrl: cfg.repoUrl,
        branch: cfg.branch || 'main',
        syncGemini: cfg.syncGemini,
      });
      const out = String(res?.log || (res?.ok ? 'Done.' : 'Sync failed.'));
      setSyncLog(out);
      showToast(res?.ok ? `Setup sync (${action}) complete` : `Setup sync (${action}) failed`);
      if (echoToChat) {
        setMessages((prev) => [
          ...prev,
          {
            id: `a-${Date.now()}`,
            role: 'assistant',
            text: `\`\`\`text\n${out}\n\`\`\``,
            timestamp: Date.now(),
            error: res?.ok ? undefined : `sync ${action} failed`,
          },
        ]);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Sync failed';
      setSyncLog(msg);
      showToast(msg);
      if (echoToChat) {
        setMessages((prev) => [
          ...prev,
          { id: `a-${Date.now()}`, role: 'assistant', text: '', timestamp: Date.now(), error: msg },
        ]);
      }
    } finally {
      setSyncBusy(false);
    }
  };

  const runBridgeCommand = async (
    label: string,
    payload: { kind: 'shell' | 'agy'; command?: string; args?: string[] }
  ) => {
    const cwd = activeSession?.cwd || targets[activeTarget].defaultWorkspace;
    const userMsg: ChatMessage = {
      id: `u-${Date.now()}`,
      role: 'user',
      text: label,
      timestamp: Date.now(),
    };
    const pendingId = `a-${Date.now() + 1}`;
    setMessages((prev) => [
      ...prev,
      userMsg,
      { id: pendingId, role: 'assistant', text: 'Running…', timestamp: Date.now(), streaming: true },
    ]);
    if (demo) return;
    try {
      const res = await clientRef.current?.send('cmd:exec', { ...payload, cwd });
      const r = res?.result || {};
      const out = [r.stdout, r.stderr].filter((s) => s && String(s).trim()).join('\n').trim();
      const body = out
        ? `\`\`\`text\n${out}\n\`\`\`\n\n*Exit ${r.exitCode ?? 0} · ${r.durationMs ?? 0}ms*`
        : `*Completed with exit ${r.exitCode ?? 0} (no output) · ${r.durationMs ?? 0}ms*`;
      setMessages((prev) =>
        prev.map((m) =>
          m.id === pendingId
            ? { ...m, text: body, streaming: false, error: r.exitCode ? `Exit code ${r.exitCode}` : undefined }
            : m
        )
      );
    } catch (err) {
      const errMsg = err instanceof Error ? err.message : 'Command failed';
      setMessages((prev) =>
        prev.map((m) => (m.id === pendingId ? { ...m, text: '', streaming: false, error: errMsg } : m))
      );
    }
  };

  const handleExecuteCommand = async (raw: string) => {
    const trimmed = raw.trim();
    if (!trimmed) return;

    // Direct shell execution: !cmd
    if (trimmed.startsWith('!')) {
      const shellCmd = trimmed.slice(1).trim();
      if (!shellCmd) return;
      await runBridgeCommand(`!${shellCmd}`, { kind: 'shell', command: shellCmd });
      return;
    }

    const parts = trimmed.split(/\s+/);
    const head = parts[0].toLowerCase();
    const rest = parts.slice(1);
    const restText = trimmed.slice(parts[0].length).trim();

    switch (head) {
      case '/run':
      case '/sh': {
        if (!restText) {
          showToast('Usage: /run <command> or !<command>');
          return;
        }
        await runBridgeCommand(trimmed, { kind: 'shell', command: restText });
        return;
      }
      case '/agy': {
        if (rest.length === 0) {
          if (activeBackend !== 'agy') handleSelectBackend('agy');
          else await runBridgeCommand('/agy help', { kind: 'agy', args: ['help'] });
        } else {
          await runBridgeCommand(trimmed, { kind: 'agy', args: rest });
        }
        return;
      }
      case '/models':
        await runBridgeCommand('/models', { kind: 'agy', args: ['models'] });
        return;
      case '/agents':
        await runBridgeCommand('/agents', { kind: 'agy', args: ['agents'] });
        return;
      case '/mcp':
        await runBridgeCommand(trimmed, { kind: 'agy', args: ['mcp', ...(rest.length ? rest : ['list'])] });
        return;
      case '/plugins':
        await runBridgeCommand(trimmed, { kind: 'agy', args: ['plugins', ...(rest.length ? rest : ['list'])] });
        return;
      case '/new':
        await handleNewSession();
        return;
      case '/clear':
        setMessages([]);
        setSteps([]);
        showToast('Cleared stream');
        return;
      case '/halt':
      case '/stop':
        handleStop();
        showToast('Stopped active turn');
        return;
      case '/theme':
        setThemeMode((m) => nextTheme(m));
        return;
      case '/tui':
        setTab('tui');
        return;
      case '/reconnect':
        handleStartTermux();
        return;
      case '/update-bridge':
      case '/termux-setup':
        handleRunTermuxSetup();
        return;
      case '/backend': {
        const b = (rest[0] || '').toLowerCase();
        if (isAgentBackend(b) && agentsFor(activeTarget).some((a) => a.id === b)) {
          handleSelectBackend(b);
        } else {
          handleSelectBackend(nextAgent(activeBackend, activeTarget));
        }
        return;
      }
      case '/claude': {
        if (activeBackend !== 'claude') handleSelectBackend('claude');
        if (restText) await handleSendPrompt(restText);
        return;
      }
      case '/model': {
        if (restText) await handleChangeModel(restText);
        else showToast('Usage: /model <id> (or tap the model pill)');
        return;
      }
      case '/mode': {
        if (rest[0]) await handleChangeMode(rest[0]);
        else showToast('Usage: /mode auto|accept-edits|plan');
        return;
      }
      case '/auto':
        await handleChangeMode('auto');
        return;
      case '/accept-edits':
        await handleChangeMode('accept-edits');
        return;
      case '/effort': {
        if (rest[0]) await handleChangeEffort(rest[0]);
        else showToast('Usage: /effort low|medium|high|max');
        return;
      }
      case '/login': {
        // Claude Code / agy can't log in from non-interactive (-p / acp) mode: use the real TUI.
        setTab('tui');
        if (activeBackend === 'claude') {
          showToast('Opening Claude Code TUI to sign in…');
          window.setTimeout(() => clientRef.current?.sendTuiInput('/login\r'), 4500);
        } else {
          showToast('Opening Antigravity TUI — follow its sign-in prompt');
        }
        return;
      }
      case '/sync': {
        if (!syncConfig.enabled) {
          showToast('Enable Setup Sync in Settings first');
          setSettingsOpen(true);
          return;
        }
        const sub = (rest[0] || 'pull').toLowerCase();
        const action: 'pull' | 'push' | 'status' =
          sub === 'push' ? 'push' : sub === 'status' ? 'status' : 'pull';
        setMessages((prev) => [
          ...prev,
          { id: `u-${Date.now()}`, role: 'user', text: `/sync ${action}`, timestamp: Date.now() },
        ]);
        await handleRunSync(action, syncConfig, true);
        return;
      }
      default:
        // Forward agent slash commands (/plan, /goal, /compact, /boost, /grill-me, /handoff, /pickup, etc.)
        await handleSendPrompt(trimmed);
    }
  };

  const handleStartTermux = () => {
    if (connectionState === 'connected') {
      showToast('Restarting agy bridge…');
      clientRef.current?.send('bridge:restart').catch(() => {});
      setTimeout(() => clientRef.current?.connect(false), 1400);
      return;
    }
    const started = window.AndroidBridge?.restartTermuxBridge
      ? window.AndroidBridge.restartTermuxBridge()
      : window.AndroidBridge?.startTermuxBridge?.();
    if (started) {
      showToast('Sent start command to Termux');
      setTimeout(() => clientRef.current?.connect(false), 1200);
    } else if (window.AndroidBridge?.openTermux) {
      window.AndroidBridge.copyToClipboard('~/.agy-pocket/start-bridge.sh --restart');
      window.AndroidBridge.openTermux();
      showToast('Copied start command & opened Termux');
    } else {
      showToast('Run ~/.agy-pocket/start-bridge.sh --restart in Termux');
    }
  };

  const handleRunTermuxSetup = () => {
    if (demo) {
      showToast('Running termux-setup.sh (demo)');
      return;
    }
    if (connectionState !== 'connected') {
      showToast('Connect to the Phone bridge first');
      return;
    }
    showToast('Running termux-setup.sh & restarting bridge…');
    clientRef.current
      ?.send('bridge:run_setup')
      .then(() => {
        window.setTimeout(() => clientRef.current?.connect(false), 3500);
      })
      .catch((err) => {
        showToast(err instanceof Error ? err.message : 'Failed to run termux-setup.sh');
      });
  };

  const handleNewSession = async () => {
    if (!agent.implemented) {
      showToast(`${agent.name} isn't connected yet`);
      return;
    }
    if (demo) {
      showToast('Created new session');
      return;
    }
    try {
      const res = await clientRef.current?.send('session:new', {
        cwd: targets[activeTarget].defaultWorkspace,
        backend: activeBackend,
        mode: modePref,
        model: modelPrefs[activeBackend],
        effort: effortPref,
      });
      if (res?.session) {
        setActiveSessionId(res.session.id);
        setMessages([]);
        setSteps([]);
        setUsageByBackend((prev) => ({ ...prev, [activeBackend]: null }));
        showToast(`Started new ${agent.name} session`);
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Failed to create session');
    }
  };

  const handleSendPrompt = async (text: string) => {
    if (!agent.implemented) {
      showToast(`${agent.name} isn't connected yet`);
      return;
    }
    if (text.startsWith('/model ')) {
      const modelId = text.slice(7).trim();
      if (modelId && activeSessionId && !demo) {
        try {
          await clientRef.current?.send('session:set_model', {
            sessionId: activeSessionId,
            modelId,
          });
          showToast(`Model set to ${modelId}`);
        } catch (err) {
          showToast(err instanceof Error ? err.message : 'Failed to set model');
        }
      }
      return;
    }

    const userMsg: ChatMessage = {
      id: `u-${Date.now()}`,
      role: 'user',
      text,
      timestamp: Date.now(),
    };
    const placeholder: ChatMessage = {
      id: `a-${Date.now() + 1}`,
      role: 'assistant',
      backend: activeBackend,
      text: '',
      timestamp: Date.now(),
      streaming: true,
    };
    setMessages((prev) => [...prev, userMsg, placeholder]);
    setIsStreaming(true);

    if (demo) return;

    try {
      let sid = activeSessionId;
      if (!sid) {
        const created = await clientRef.current?.send('session:new', {
          cwd: targets[activeTarget].defaultWorkspace,
          backend: activeBackend,
          mode: modePref,
          model: modelPrefs[activeBackend],
          effort: effortPref,
        });
        sid = created?.session?.id || '';
        setActiveSessionId(sid);
      }
      await clientRef.current?.send('session:prompt', {
        sessionId: sid,
        text,
        backend: activeBackend,
      });
    } catch (err) {
      setIsStreaming(false);
      const errMsg = err instanceof Error ? err.message : 'Prompt failed';
      setMessages((prev) =>
        prev.map((m, i) =>
          i === prev.length - 1 ? { ...m, streaming: false, error: errMsg } : m
        )
      );
    }
  };

  const handleOpenFile = useCallback(
    (filePath: string, mode: 'default' | 'editor') => {
      const cwd = activeSession?.cwd || targets[activeTarget].defaultWorkspace;
      if (mode === 'editor') {
        setEditingFile(filePath);
        setTab('tui');
        showToast(`Opening ${filePath.split(/[\\/]/).pop() || filePath} in Termux editor…`);
        return;
      }
      const target = targets[activeTarget];
      const base = target.url.replace(/\/+$/, '');
      const params = new URLSearchParams({ path: filePath, cwd });
      if (target.token) params.set('token', target.token);
      const downloadUrl = `${base}/api/file?${params.toString()}`;
      const cleanName = filePath.split('#')[0].split(/[\\/]/).pop() || 'file.txt';

      if (window.AndroidBridge?.openRemoteFile) {
        window.AndroidBridge.openRemoteFile(downloadUrl, cleanName, '', target.token || '');
        showToast(`Opening ${cleanName}…`);
      } else {
        clientRef.current?.send('file:open', { path: filePath, cwd }).catch(() => {
          window.open(downloadUrl, '_blank', 'noopener,noreferrer');
        });
      }
    },
    [activeSession?.cwd, activeTarget, targets, showToast]
  );

  const handleStop = () => {
    if (activeSessionId) {
      clientRef.current?.send('session:cancel', { sessionId: activeSessionId }).catch(() => {});
    }
    setIsStreaming(false);
  };

  const handleChangeMode = async (modeId: string) => {
    setModePref(modeId);
    if (!activeSessionId || demo || !agent.implemented) {
      showToast(`Mode: ${modeId}`);
      return;
    }
    try {
      await clientRef.current?.send('session:set_mode', {
        sessionId: activeSessionId,
        modeId,
        backend: activeBackend,
      });
      showToast(`Switched mode to ${modeId}`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Could not switch mode');
    }
  };

  const handleChangeEffort = async (effort: string) => {
    setEffortPref(effort);
    if (!activeSessionId || demo || !agent.implemented) {
      showToast(`Effort: ${effort}`);
      return;
    }
    try {
      await clientRef.current?.send('session:set_effort', {
        sessionId: activeSessionId,
        effort,
      });
      showToast(`Effort set to ${effort}`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Could not set effort');
    }
  };

  const handleChangeModel = async (modelId: string) => {
    setModelPrefs((prev) => ({ ...prev, [activeBackend]: modelId }));
    if (!activeSessionId || demo || !agent.implemented) {
      showToast(`Model: ${modelId}`);
      return;
    }
    try {
      await clientRef.current?.send('session:set_model', {
        sessionId: activeSessionId,
        modelId,
        backend: activeBackend,
      });
      showToast(`Model set to ${modelId}`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Could not set model');
    }
  };

  const handleRespondPermission = (
    rpcId: number | string,
    optionId: string,
    cancelled = false
  ) => {
    setPendingPermission(null);
    if (demo) {
      showToast(cancelled ? 'Denied tool call' : `Approved (${optionId})`);
      return;
    }
    clientRef.current?.send('permission:respond', { rpcId, optionId, cancelled }).catch(() => {});
  };

  const statusChip = (() => {
    const targetName = activeTarget === 'phone' ? 'Phone' : 'PC';
    if (connectionState === 'connected') {
      return { cls: 'chip-completed', state: 'Connected', target: targetName };
    }
    if (connectionState === 'starting_termux') {
      return { cls: 'chip-in_progress', state: 'Starting', target: 'Termux' };
    }
    if (connectionState === 'connecting') {
      return { cls: 'chip-in_progress', state: 'Connecting', target: targetName };
    }
    return { cls: 'chip-failed', state: 'Offline', target: targetName };
  })();

  return (
    <div className="app-shell">
      <div className="backdrop" aria-hidden="true" />
      <Drawer
        open={drawerOpen}
        onClose={() => setDrawerOpen(false)}
        targets={targets}
        activeTarget={activeTarget}
        activeBackend={activeBackend}
        agentAvailable={agentAvailable}
        connectionState={connectionState}
        sessions={sessions}
        activeSessionId={activeSessionId}
        themeMode={themeMode}
        onToggleTheme={setThemeMode}
        onSelectTarget={handleSelectTarget}
        onSelectBackend={handleSelectBackend}
        onSelectSession={(id) => {
          setActiveSessionId(id);
          const match = sessions.find((s) => s.id === id);
          if (match?.backend && match.backend !== activeBackend) {
            setActiveBackend(match.backend);
          }
          setMessages([]);
          setSteps([]);
          void loadSessionHistory(id, match?.backend);
        }}
        onNewSession={handleNewSession}
        onOpenSettings={() => setSettingsOpen(true)}
        onStartTermux={handleStartTermux}
        onRunTermuxSetup={handleRunTermuxSetup}
      />

      <div className="main-column">
        <header className="topbar">
          <button
            type="button"
            className="btn-ghost btn-icon mobile-menu-btn"
            onClick={() => setDrawerOpen(true)}
            aria-label="Open sessions and targets"
          >
            <MenuIcon size={18} />
          </button>

          <OrbitMark size={30} className="topbar-mark" />

          <div className="topbar-title-group">
            <h1 className="topbar-title" title={activeSession?.title || 'New session'}>
              {activeSession?.title || 'New session'}
            </h1>
            <div className="topbar-chips">
              <button
                type="button"
                className={`chip ${statusChip.cls}`}
                onClick={() => setSettingsOpen(true)}
                title="Open settings"
              >
                {activeTarget === 'phone' ? <PhoneIcon size={11} /> : <LaptopIcon size={11} />}
                <span className="chip-state">{statusChip.state} · </span>
                <span>{statusChip.target}</span>
                <span className="chip-state-glyph" aria-hidden="true">
                  {statusChip.cls === 'chip-completed' ? '✓' : statusChip.cls === 'chip-failed' ? '!' : '…'}
                </span>
              </button>
              <button
                type="button"
                className={`chip chip-agent ${
                  connectionState === 'connected' && !agentAvailable[activeBackend]
                    ? 'chip-agent-unavailable'
                    : ''
                }`}
                onClick={() => handleSelectBackend(nextAgent(activeBackend, activeTarget))}
                title={`Agent: ${agent.name}${
                  connectionState === 'connected' && !agentAvailable[activeBackend] ? ' (Unavailable)' : ''
                } (tap to switch)`}
              >
                <span className="agent-dot" aria-hidden="true" />
                <span>{agent.short}</span>
              </button>
            </div>
          </div>

          <div className="segmented segmented-compact" role="tablist" aria-label="View mode">
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'chat'}
              aria-label="Chat"
              className={`seg-btn ${tab === 'chat' ? 'seg-active' : ''}`}
              onClick={() => setTab('chat')}
            >
              <ChatIcon size={14} />
              <span>Chat</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'tui'}
              aria-label="Raw TUI"
              className={`seg-btn ${tab === 'tui' ? 'seg-active' : ''}`}
              onClick={() => setTab('tui')}
            >
              <TerminalIcon size={14} />
              <span>TUI</span>
            </button>
          </div>
        </header>

        {tab === 'chat' ? (
          <>
            <ChatView
              connectionState={connectionState}
              errorText={errorText}
              agyError={activeBackend === 'claude' ? claudeError : agyError}
              activeTarget={activeTarget}
              activeBackend={activeBackend}
              messages={messages}
              steps={steps}
              pendingPermission={pendingPermission}
              isStreaming={isStreaming}
              onRetryConnect={() => clientRef.current?.connect(false)}
              onDismissAgyError={() => {
                if (activeBackend === 'claude') setClaudeError(null);
                else setAgyError(null);
                setSetupLogs('');
              }}
              onRunAgySetup={() => {
                setSetupRunning(true);
                const isClaude = activeBackend === 'claude';
                setSetupLogs(
                  isClaude
                    ? 'Installing Claude Code CLI…\n'
                    : 'Starting Termux glibc + agy setup…\n'
                );
                clientRef.current
                  ?.send(isClaude ? 'setup:install_claude' : 'setup:install_agy')
                  .catch((err) => {
                    setSetupRunning(false);
                    showToast(err instanceof Error ? err.message : 'Failed to start setup');
                  });
              }}
              setupRunning={setupRunning}
              setupLogs={setupLogs}
              onStartTermux={handleStartTermux}
              onNewSession={handleNewSession}
              onSuggest={(text) => setPrefill({ text, nonce: Date.now() })}
              onRespondPermission={handleRespondPermission}
              onOpenFile={handleOpenFile}
            />
            <Composer
              disabled={connectionState !== 'connected' || !agent.implemented}
              disabledReason={
                !agent.implemented
                  ? `${agent.name} isn't connected yet`
                  : connectionState === 'starting_termux'
                    ? 'Starting Termux bridge…'
                    : 'Connect to Phone or PC bridge first'
              }
              isStreaming={isStreaming}
              backend={activeBackend}
              agentUnavailable={connectionState === 'connected' && !agentAvailable[activeBackend]}
              mode={activeSession?.mode || modePref}
              effort={activeSession?.effort || effortPref}
              model={
                activeSession && (activeSession.backend || 'agy') === activeBackend && activeSession.model
                  ? activeSession.model
                  : modelPrefs[activeBackend]
              }
              availableModels={
                activeSession &&
                (activeSession.backend || 'agy') === activeBackend &&
                activeSession.availableModels &&
                activeSession.availableModels.length > 0
                  ? activeSession.availableModels
                  : modelsByBackend[activeBackend]
              }
              usage={
                activeSession && (activeSession.backend || 'agy') === activeBackend
                  ? activeSession.usage || usageByBackend[activeBackend]
                  : usageByBackend[activeBackend]
              }
              usageLimits={limitsByBackend[activeBackend]}
              onRefreshUsage={() => {
                clientRef.current?.send('usage:refresh').catch(() => {});
              }}
              prefill={prefill}
              onSend={handleSendPrompt}
              onRunCommand={handleExecuteCommand}
              onStop={handleStop}
              onChangeMode={handleChangeMode}
              onChangeEffort={handleChangeEffort}
              onChangeModel={handleChangeModel}
            />
          </>
        ) : (
          <TuiView
            lines={tuiLines}
            connected={connectionState === 'connected'}
            backend={activeBackend}
            editingFile={editingFile}
            onCloseEditor={() => setEditingFile(null)}
            onSelectBackend={handleSelectBackend}
            onSendInput={(d) => clientRef.current?.sendTuiInput(d)}
            onReconnect={() => {
              setTuiLines([]);
              clientRef.current?.connectTui(
                activeSession?.cwd || targets[activeTarget].defaultWorkspace,
                tuiBackend,
                64,
                26,
                editingFile ? { cmd: 'editor', file: editingFile } : undefined
              );
            }}
          />
        )}
      </div>

      <SettingsSheet
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        targets={targets}
        activeTarget={activeTarget}
        syncConfig={syncConfig}
        connected={connectionState === 'connected'}
        syncBusy={syncBusy}
        syncLog={syncLog}
        onSaveTargets={handleSaveTargets}
        onSaveSyncConfig={handleSaveSyncConfig}
        onRunSync={(action, cfg) => handleRunSync(action, cfg, false)}
      />

      {toast && (
        <div className="toast" role="status" aria-live="polite">
          {toast}
        </div>
      )}
    </div>
  );
};
