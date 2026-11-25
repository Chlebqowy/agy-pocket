import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { BridgeClient } from './api/bridgeClient';
import { getDemoSnapshotFromHash } from './api/demoStates';
import { AgyCliError, ChatView } from './components/ChatView';
import { Composer } from './components/Composer';
import { Drawer } from './components/Drawer';
import {
  ChatIcon,
  LaptopIcon,
  MenuIcon,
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
  TargetKind,
  ViewTab,
} from './types';

const STORAGE_TARGETS = 'agy-pocket.targets.v1';
const STORAGE_ACTIVE = 'agy-pocket.activeTarget.v1';
const STORAGE_THEME = 'agy-pocket.theme.v1';
const STORAGE_BACKEND = 'agy-pocket.backend.v1';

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

export const App: React.FC = () => {
  const demo = useMemo(() => getDemoSnapshotFromHash(), []);

  const [targets, setTargets] = useState<Record<TargetKind, BridgeTarget>>(loadTargets);
  const [themeMode, setThemeMode] = useState<'dark' | 'light'>(() => {
    if (window.location.hash.includes('theme=light')) return 'light';
    try {
      const saved = localStorage.getItem(STORAGE_THEME);
      if (saved === 'light' || saved === 'dark') return saved;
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
    try {
      const saved = localStorage.getItem(STORAGE_BACKEND);
      if (saved === 'claude' || saved === 'agy') return saved;
    } catch {}
    return 'agy';
  });
  const [connectionState, setConnectionState] = useState<ConnectionState>(
    demo?.connectionState ?? 'disconnected'
  );
  const [errorText, setErrorText] = useState<string | undefined>(demo?.errorText);
  const [agyError, setAgyError] = useState<AgyCliError | null>(null);
  const [claudeError, setClaudeError] = useState<AgyCliError | null>(null);
  const [setupRunning, setSetupRunning] = useState(false);
  const [setupLogs, setSetupLogs] = useState('');
  const [modePref, setModePref] = useState<string>('auto');
  const [effortPref, setEffortPref] = useState<string>('medium');
  const [modelPrefs, setModelPrefs] = useState<Record<AgentBackend, string>>({
    agy: 'gemini-4-neon',
    claude: 'opus',
  });
  const [usageByBackend, setUsageByBackend] = useState<Record<AgentBackend, SessionUsage | null>>({
    agy: null,
    claude: null,
  });
  const [tab, setTab] = useState<ViewTab>(demo?.tab ?? 'chat');
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);

  const [sessions, setSessions] = useState<SessionMeta[]>(demo?.sessions ?? []);
  const [activeSessionId, setActiveSessionId] = useState<string>(demo?.activeSessionId ?? '');
  const [messages, setMessages] = useState<ChatMessage[]>(demo?.messages ?? []);
  const [steps, setSteps] = useState<StepItem[]>(demo?.steps ?? []);
  const [pendingPermission, setPendingPermission] = useState<PermissionRequest | null>(
    demo?.pendingPermission ?? null
  );
  const [isStreaming, setIsStreaming] = useState<boolean>(demo?.isStreaming ?? false);
  const [tuiLines, setTuiLines] = useState<string[]>(demo?.tuiLines ?? []);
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

  const applyAcpUpdate = useCallback((update: any) => {
    if (!update || typeof update !== 'object') return;
    const kind = update.sessionUpdate || update.type;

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
          { id: `a-${Date.now()}`, role: 'assistant', text: chunk, timestamp: Date.now(), streaming: true },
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
            id: `a-${Date.now()}`,
            role: 'assistant',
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

  const handleBridgeEvent = useCallback(
    (msg: Record<string, unknown>) => {
      switch (msg.type) {
        case 'bridge:hello': {
          const list = (msg.sessions as SessionMeta[]) || [];
          setSessions(list);
          if (list.length > 0) setActiveSessionId((cur) => cur || list[0].id);
          const perms = (msg.pendingPermissions as PermissionRequest[]) || [];
          if (perms.length > 0) setPendingPermission(perms[0]);
          setAgyError((msg.agyError as AgyCliError | null) || null);
          setClaudeError((msg.claudeError as AgyCliError | null) || null);
          break;
        }
        case 'bridge:agy_error': {
          setAgyError((msg.error as AgyCliError | null) || null);
          break;
        }
        case 'bridge:claude_error': {
          setClaudeError((msg.error as AgyCliError | null) || null);
          break;
        }
        case 'session:usage': {
          const sid = String(msg.sessionId || '');
          const b: AgentBackend = sid.startsWith('claude-') ? 'claude' : 'agy';
          setUsageByBackend((prev) => ({ ...prev, [b]: (msg.usage as SessionUsage) || null }));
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
          showToast(msg.ok ? 'agy setup finished' : `agy setup failed (code ${msg.exitCode})`);
          break;
        }
        case 'sessions:list': {
          setSessions((msg.sessions as SessionMeta[]) || []);
          break;
        }
        case 'acp:update': {
          applyAcpUpdate(msg.update);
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
    [applyAcpUpdate, showToast]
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

  // Attach/detach TUI PTY when tab or agent backend switches
  useEffect(() => {
    if (demo) return;
    if (tab === 'tui' && connectionState === 'connected') {
      setTuiLines([]);
      clientRef.current?.connectTui(
        activeSession?.cwd || targets[activeTarget].defaultWorkspace,
        activeBackend
      );
    } else {
      clientRef.current?.disconnectTui();
    }
  }, [tab, connectionState, activeSession?.cwd, activeTarget, activeBackend, targets, demo]);

  const handleSelectBackend = (next: AgentBackend) => {
    setActiveBackend(next);
    try {
      localStorage.setItem(STORAGE_BACKEND, next);
    } catch {}
    showToast(`Switched agent to ${next === 'claude' ? 'Claude Code' : 'Antigravity'}`);
  };

  const handleSelectTarget = (next: TargetKind) => {
    setActiveTarget(next);
    try {
      localStorage.setItem(STORAGE_ACTIVE, next);
    } catch {}
  };

  const handleSaveTargets = (next: Record<TargetKind, BridgeTarget>) => {
    setTargets(next);
    try {
      localStorage.setItem(STORAGE_TARGETS, JSON.stringify(next));
    } catch {}
    showToast('Saved connection settings');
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

  const handleNewSession = async () => {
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
        showToast(`Started new ${activeBackend === 'claude' ? 'Claude' : 'agy'} session`);
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Failed to create session');
    }
  };

  const handleSendPrompt = async (text: string) => {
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

  const handleStop = () => {
    if (activeSessionId) {
      clientRef.current?.send('session:cancel', { sessionId: activeSessionId }).catch(() => {});
    }
    setIsStreaming(false);
  };

  const handleChangeMode = async (modeId: string) => {
    setModePref(modeId);
    if (!activeSessionId || demo) {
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
    if (!activeSessionId || demo) {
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
    if (!activeSessionId || demo) {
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
      return { cls: 'chip-completed', label: `Connected · ${targetName}` };
    }
    if (connectionState === 'starting_termux') {
      return { cls: 'chip-in_progress', label: 'Starting Termux…' };
    }
    if (connectionState === 'connecting') {
      return { cls: 'chip-in_progress', label: `Connecting · ${targetName}` };
    }
    return { cls: 'chip-failed', label: `Offline · ${targetName}` };
  })();

  return (
    <div className="app-shell">
      <Drawer
        open={drawerOpen}
        onClose={() => setDrawerOpen(false)}
        targets={targets}
        activeTarget={activeTarget}
        activeBackend={activeBackend}
        connectionState={connectionState}
        sessions={sessions}
        activeSessionId={activeSessionId}
        themeMode={themeMode}
        onToggleTheme={setThemeMode}
        onSelectTarget={handleSelectTarget}
        onSelectBackend={handleSelectBackend}
        onSelectSession={setActiveSessionId}
        onNewSession={handleNewSession}
        onOpenSettings={() => setSettingsOpen(true)}
        onStartTermux={handleStartTermux}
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

          <div className="topbar-title-group">
            <h1 className="topbar-title" title={activeSession?.title || 'New session'}>
              {activeSession?.title || 'New session'}
            </h1>
            <button
              type="button"
              className={`chip ${statusChip.cls}`}
              onClick={() => setSettingsOpen(true)}
              title="Open connection settings"
            >
              {activeTarget === 'phone' ? <PhoneIcon size={11} /> : <LaptopIcon size={11} />}
              <span>{statusChip.label}</span>
            </button>
          </div>

          <div className="segmented segmented-compact" role="tablist" aria-label="View mode">
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'chat'}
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
              onRespondPermission={handleRespondPermission}
            />
            <Composer
              disabled={connectionState !== 'connected'}
              disabledReason={
                connectionState === 'starting_termux'
                  ? 'Starting Termux bridge…'
                  : 'Connect to Phone or PC bridge first'
              }
              isStreaming={isStreaming}
              backend={activeBackend}
              mode={activeSession?.mode || modePref}
              effort={activeSession?.effort || effortPref}
              model={activeSession?.model || modelPrefs[activeBackend]}
              availableModels={activeSession?.availableModels}
              usage={
                activeSession && (activeSession.backend || 'agy') === activeBackend
                  ? activeSession.usage || usageByBackend[activeBackend]
                  : usageByBackend[activeBackend]
              }
              onSend={handleSendPrompt}
              onStop={handleStop}
              onChangeMode={handleChangeMode}
              onChangeEffort={handleChangeEffort}
              onChangeModel={handleChangeModel}
              onSwitchToTui={() => setTab('tui')}
              onNewSession={handleNewSession}
            />
          </>
        ) : (
          <TuiView
            lines={tuiLines}
            connected={connectionState === 'connected'}
            backend={activeBackend}
            onSelectBackend={handleSelectBackend}
            onSendInput={(d) => clientRef.current?.sendTuiInput(d)}
            onReconnect={() => {
              setTuiLines([]);
              clientRef.current?.connectTui(
                activeSession?.cwd || targets[activeTarget].defaultWorkspace,
                activeBackend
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
        onSaveTargets={handleSaveTargets}
      />

      {toast && (
        <div className="toast" role="status" aria-live="polite">
          {toast}
        </div>
      )}
    </div>
  );
};
