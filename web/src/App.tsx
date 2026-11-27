import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { BridgeClient, PtySpec } from './api/bridgeClient';
import { getDemoSnapshotFromHash } from './api/demoStates';
import { fx } from './fx';

const attachBackdrop = (el: HTMLCanvasElement | null) => fx.attachBackdrop(el);
import { AGENTS, agentsFor, defaultModel, isAgentBackend, nextAgent } from './agents';
import { AgyCliError, ChatView } from './components/ChatView';
import { Composer } from './components/Composer';
import { Drawer } from './components/Drawer';
import { EditorHome } from './components/EditorHome';
import {
  ChatIcon,
  CheckIcon,
  CloseIcon,
  CodeIcon,
  LaptopIcon,
  MenuIcon,
  OrbitMark,
  PencilIcon,
  PhoneIcon,
  ShellIcon,
  TerminalIcon,
} from './components/Icons';
import { WorkspaceBar } from './components/WorkspaceBar';
import { usePresentValue } from './hooks/usePresence';
import { BridgeLinkType, SettingsSheet, SettingsTab } from './components/SettingsSheet';
import { TuiTerminalHandle, TuiView } from './components/TuiView';
import { VisualEditorView } from './components/VisualEditorView';
import {
  AgentBackend,
  AuthStatus,
  BranchSyncDirection,
  BridgeTarget,
  ChatMessage,
  ClaudeRcStatus,
  CloudConfig,
  CloudConversationMeta,
  CloudLocation,
  ConnectionState,
  AndroidOpenedFile,
  DirBrowseResult,
  EditorInfo,
  EditorSource,
  EffectsMode,
  FontMode,
  PairingInfo,
  PermissionRequest,
  SessionMeta,
  SessionUsage,
  SetupSyncAgent,
  StepItem,
  SyncConfig,
  SystemVersionInfo,
  TargetKind,
  ViewTab,
  WindowUsageLimits,
} from './types';
import { FxDecor } from './components/FxDecor';

export type { FontMode };

const APP_VERSION = '1.2.0';
const STORAGE_TARGETS_V2 = 'agy-pocket.targets.v2';
const STORAGE_TARGETS_V1 = 'agy-pocket.targets.v1';
const STORAGE_ACTIVE = 'agy-pocket.activeTarget.v1';
const STORAGE_THEME = 'agy-pocket.theme.v1';
const STORAGE_FONT = 'agy-pocket.font.v1';
const STORAGE_EFFECTS = 'agy-pocket.effects.v1';

/** Fast effects by default on phones that report few cores or little memory */
function defaultEffectsMode(): EffectsMode {
  const nav = navigator as Navigator & { deviceMemory?: number };
  const lowEnd = (navigator.hardwareConcurrency || 8) <= 4 || (nav.deviceMemory ?? 8) <= 3;
  return lowEnd ? 'fast' : 'full';
}
const STORAGE_CUSTOM_PALETTE = 'agy-pocket.customTheme.v1';
const STORAGE_BACKEND = 'agy-pocket.backend.v1';
const STORAGE_SYNC = 'agy-pocket.sync.v1';
const STORAGE_CLOUD = 'agy-pocket.cloud.v1';
const STORAGE_EDITOR = 'agy-pocket.editor.v1';
const STORAGE_RECENT_CWDS = 'agy-pocket.recentCwds.v1';
const STORAGE_RECENT_FILES = 'agy-pocket.recentFiles.v1';
const STORAGE_TAB = 'agy-pocket.tab.v1';

const DEFAULT_SYNC_CONFIG: SyncConfig = {
  enabled: false,
  repoUrl: '',
  branch: 'main',
  geminiBranch: 'gemini',
  syncGemini: true,
  autoSync: false,
  baseAgent: 'claude',
  targets: {
    claude: { enabled: true, branch: 'main' },
    gemini: { enabled: true, branch: 'gemini' },
    codex: { enabled: false, branch: 'codex' },
  },
  syncPeerBranch: '',
};

const DEFAULT_CLOUD_LOCATION: CloudLocation = {
  id: 'primary',
  name: 'Primary',
  repoUrl: '',
  branch: 'main',
  enabled: true,
  autoSync: false,
};

const DEFAULT_CLOUD_CONFIG: CloudConfig = {
  enabled: false,
  repoUrl: '',
  branch: 'main',
  autoSync: false,
  activeLocationId: 'primary',
  locations: [DEFAULT_CLOUD_LOCATION],
};

export interface CustomPalette {
  bg: string;
  surface: string;
  accent: string;
  text: string;
}

const DEFAULT_CUSTOM_PALETTE: CustomPalette = {
  bg: '#32303c',
  surface: '#423f50',
  accent: '#a855f7',
  text: '#f3effa',
};

function loadCustomPalette(): CustomPalette {
  try {
    const raw = localStorage.getItem(STORAGE_CUSTOM_PALETTE);
    if (raw) return { ...DEFAULT_CUSTOM_PALETTE, ...JSON.parse(raw) };
  } catch {}
  return DEFAULT_CUSTOM_PALETTE;
}

function normalizeSyncConfig(raw: Partial<SyncConfig> | null | undefined): SyncConfig {
  const merged = { ...DEFAULT_SYNC_CONFIG, ...(raw || {}) };
  const baseAgent: SetupSyncAgent =
    merged.baseAgent === 'gemini' || merged.baseAgent === 'codex' ? merged.baseAgent : 'claude';
  const prevTargets = merged.targets;
  const claudeTarget = {
    enabled: typeof prevTargets?.claude?.enabled === 'boolean' ? prevTargets.claude.enabled : true,
    branch: String(prevTargets?.claude?.branch || merged.branch || 'main').trim() || 'main',
  };
  const geminiTarget = {
    enabled:
      typeof prevTargets?.gemini?.enabled === 'boolean'
        ? prevTargets.gemini.enabled
        : merged.syncGemini !== false,
    branch: String(prevTargets?.gemini?.branch || merged.geminiBranch || 'gemini').trim() || 'gemini',
  };
  const codexTarget = {
    enabled: typeof prevTargets?.codex?.enabled === 'boolean' ? prevTargets.codex.enabled : false,
    branch: String(prevTargets?.codex?.branch || 'codex').trim() || 'codex',
  };
  return {
    ...merged,
    repoUrl: String(merged.repoUrl || '').trim(),
    branch: claudeTarget.branch,
    geminiBranch: geminiTarget.branch,
    syncGemini: geminiTarget.enabled,
    baseAgent,
    targets: {
      claude: claudeTarget,
      gemini: geminiTarget,
      codex: codexTarget,
    },
    syncPeerBranch: String(merged.syncPeerBranch || '').trim(),
  };
}

function loadSyncConfig(): SyncConfig {
  try {
    const raw = localStorage.getItem(STORAGE_SYNC);
    if (raw) return normalizeSyncConfig(JSON.parse(raw));
  } catch {}
  return DEFAULT_SYNC_CONFIG;
}

function normalizeCloudConfig(raw: Partial<CloudConfig> | null | undefined): CloudConfig {
  const base = { ...DEFAULT_CLOUD_CONFIG, ...(raw || {}) };
  let locations: CloudLocation[] = [];
  if (Array.isArray(base.locations) && base.locations.length > 0) {
    locations = base.locations.map((l: any, idx: number) => ({
      id: String(l?.id || (idx === 0 ? 'primary' : `loc-${idx + 1}`)).trim() || `loc-${idx + 1}`,
      name: String(l?.name || (idx === 0 ? 'Primary' : `Location ${idx + 1}`)).trim() || `Location ${idx + 1}`,
      repoUrl: String(l?.repoUrl || '').trim(),
      branch: String(l?.branch || 'main').trim() || 'main',
      localPath: l?.localPath ? String(l.localPath).trim() : undefined,
      enabled: l?.enabled !== false,
      autoSync: typeof l?.autoSync === 'boolean' ? l.autoSync : Boolean(base.autoSync),
    }));
  } else {
    locations = [
      {
        id: 'primary',
        name: 'Primary',
        repoUrl: String(base.repoUrl || '').trim(),
        branch: String(base.branch || 'main').trim() || 'main',
        enabled: true,
        autoSync: Boolean(base.autoSync),
      },
    ];
  }
  const activeId =
    base.activeLocationId && locations.some((l) => l.id === base.activeLocationId)
      ? base.activeLocationId
      : locations[0].id;
  const activeLoc = locations.find((l) => l.id === activeId) || locations[0];
  return {
    enabled: Boolean(base.enabled),
    repoUrl: activeLoc.repoUrl,
    branch: activeLoc.branch,
    autoSync: typeof base.autoSync === 'boolean' ? base.autoSync : Boolean(activeLoc.autoSync),
    activeLocationId: activeId,
    locations,
  };
}

function loadCloudConfig(): CloudConfig {
  try {
    const raw = localStorage.getItem(STORAGE_CLOUD);
    if (raw) return normalizeCloudConfig(JSON.parse(raw));
  } catch {}
  return DEFAULT_CLOUD_CONFIG;
}

function loadRecentList(key: string): string[] {
  try {
    const raw = localStorage.getItem(key);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) {
        return parsed.filter((x): x is string => typeof x === 'string' && x.trim().length > 0).slice(0, 8);
      }
    }
  } catch {}
  return [];
}

const loadRecentCwds = () => loadRecentList(STORAGE_RECENT_CWDS);
const loadRecentFiles = () => loadRecentList(STORAGE_RECENT_FILES);

function pushRecent(key: string, list: string[], item: string): string[] {
  const next = [item, ...list.filter((p) => p !== item)].slice(0, 8);
  try {
    localStorage.setItem(key, JSON.stringify(next));
  } catch {}
  return next;
}

function loadTab(): ViewTab {
  try {
    const t = localStorage.getItem(STORAGE_TAB);
    if (t === 'chat' || t === 'tui' || t === 'editor' || t === 'shell') return t;
  } catch {}
  return 'chat';
}

const fileLeaf = (p: string) => p.split('#')[0].split(/[\\/]/).pop() || p;

function makeInitialVersionInfo(): SystemVersionInfo {
  let appBuildTag: string | null = null;
  try {
    appBuildTag = window.AndroidBridge?.getAppBuildTag?.() || null;
  } catch {}
  return {
    appVersion: APP_VERSION,
    appBuildTag,
    bridgeVersion: '',
    bridgeBuildTag: null,
    termuxVersion: null,
    termuxSetupVersion: null,
    agents: {
      agy: { installed: false, version: null },
      claude: { installed: false, version: null },
      codex: { installed: false, version: null },
      local: { installed: false, version: null },
    },
    editors: { micro: null },
  };
}

const DEFAULT_TARGETS: BridgeTarget[] = [
  {
    id: 'phone',
    kind: 'phone',
    label: 'Phone',
    url: 'http://127.0.0.1:8787',
    token: '',
    defaultWorkspace: '/data/data/com.termux/files/home',
  },
  {
    id: 'pc',
    kind: 'pc',
    label: 'PC',
    url: 'http://192.168.1.100:8787',
    token: '',
    defaultWorkspace: '',
  },
];

function loadTargets(): BridgeTarget[] {
  try {
    const rawV2 = localStorage.getItem(STORAGE_TARGETS_V2);
    if (rawV2) {
      const parsed = JSON.parse(rawV2);
      if (Array.isArray(parsed) && parsed.length > 0) {
        return parsed.map((t: any) => ({
          id: String(t.id || 'pc'),
          kind: (t.kind === 'phone' || t.id === 'phone' ? 'phone' : 'pc') as TargetKind,
          label: String(t.label || (t.id === 'phone' ? 'Phone' : 'PC')),
          url: String(t.url || 'http://127.0.0.1:8787'),
          token: String(t.token || ''),
          defaultWorkspace: String(t.defaultWorkspace || ''),
          hideUrl: Boolean(t.hideUrl),
        }));
      }
    }
    const rawV1 = localStorage.getItem(STORAGE_TARGETS_V1);
    if (rawV1) {
      const parsed = JSON.parse(rawV1);
      return [
        { ...DEFAULT_TARGETS[0], ...(parsed.phone || {}), id: 'phone', kind: 'phone' },
        { ...DEFAULT_TARGETS[1], ...(parsed.pc || {}), id: 'pc', kind: 'pc' },
      ];
    }
  } catch {}
  return DEFAULT_TARGETS;
}

function loadActiveTargetId(): string {
  try {
    const v = localStorage.getItem(STORAGE_ACTIVE);
    if (v && v.trim()) return v;
  } catch {}
  return 'phone';
}

export type ThemeMode = 'dark' | 'black-hole' | 'light' | 'light-color' | 'slate' | 'custom' | 'chezmoi';

const BASE_THEMES: ThemeMode[] = ['dark', 'black-hole', 'light', 'light-color', 'slate', 'custom'];

export function nextTheme(m: ThemeMode, chezmoiEnabled = false): ThemeMode {
  const list: ThemeMode[] = chezmoiEnabled ? [...BASE_THEMES, 'chezmoi'] : BASE_THEMES;
  const idx = list.indexOf(m);
  return list[(idx + 1) % list.length];
}


const LIMIT_KEYS: AgentBackend[] = ['agy', 'claude', 'codex', 'local'];

/** Same limits shape for every agent: take whatever backends the bridge reported. */
function mergeLimits(
  prev: Record<AgentBackend, WindowUsageLimits | null>,
  next: Partial<Record<AgentBackend, WindowUsageLimits>>
): Record<AgentBackend, WindowUsageLimits | null> {
  const out = { ...prev };
  for (const b of LIMIT_KEYS) {
    if (b in next) out[b] = next[b] ?? null;
  }
  return out;
}

function backendFromSessionId(sid: string): AgentBackend | undefined {
  if (sid.startsWith('claude-')) return 'claude';
  if (sid.startsWith('codex-')) return 'codex';
  if (sid.startsWith('local-')) return 'local';
  return undefined;
}

interface PendingChunk {
  thought: boolean;
  text: string;
  backend?: AgentBackend;
}

/** Applies queued stream chunks in one pass: appends to the streaming assistant message, or
 * starts one. Linear in chunks (the per-chunk array copies made history replay quadratic). */
function foldChunks(prev: ChatMessage[], chunks: PendingChunk[]): ChatMessage[] {
  const next = prev.slice();
  let last = next[next.length - 1];
  let owned = false; // `last` is already a fresh copy we may mutate
  for (const c of chunks) {
    if (last && last.role === 'assistant' && last.streaming) {
      if (!owned) {
        last = { ...last };
        next[next.length - 1] = last;
        owned = true;
      }
      last.phase = 'thinking';
      if (c.thought) last.thinking = (last.thinking || '') + c.text;
      else last.text = last.text + c.text;
    } else {
      last = {
        id: `a-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        role: 'assistant',
        backend: c.backend,
        text: c.thought ? '' : c.text,
        thinking: c.thought ? c.text : undefined,
        timestamp: Date.now(),
        streaming: true,
        phase: 'thinking',
      };
      next.push(last);
      owned = true;
    }
  }
  return next;
}

export const App: React.FC = () => {
  const demo = useMemo(() => getDemoSnapshotFromHash(), []);

  const [targets, setTargets] = useState<BridgeTarget[]>(loadTargets);
  const [syncConfig, setSyncConfig] = useState<SyncConfig>(loadSyncConfig);
  const [syncBusy, setSyncBusy] = useState(false);
  const [syncLog, setSyncLog] = useState('');
  const [cloudConfig, setCloudConfig] = useState<CloudConfig>(loadCloudConfig);
  const [cloudConversations, setCloudConversations] = useState<CloudConversationMeta[]>([]);
  const [cloudBusy, setCloudBusy] = useState(false);
  const [cloudLog, setCloudLog] = useState('');
  const [chezmoiEnabled, setChezmoiEnabled] = useState<boolean>(() =>
    Boolean(window.location.hash.match(/theme=chezmoi/))
  );
  const [customPalette, setCustomPalette] = useState<CustomPalette>(loadCustomPalette);
  const [themeMode, setThemeMode] = useState<ThemeMode>(() => {
    const fromHash = window.location.hash.match(/theme=(black-hole|light-color|light|slate|custom|chezmoi|dark)/)?.[1];
    if (fromHash) return fromHash as ThemeMode;
    try {
      const saved = localStorage.getItem(STORAGE_THEME);
      if (
        saved === 'dark' ||
        saved === 'black-hole' ||
        saved === 'light' ||
        saved === 'light-color' ||
        saved === 'slate' ||
        saved === 'custom' ||
        saved === 'chezmoi'
      ) {
        return saved;
      }
    } catch {}
    return 'dark';
  });

  const [effectsMode, setEffectsMode] = useState<EffectsMode>(() => {
    const fromHash = window.location.hash.match(/effects=(full|fast)/i)?.[1]?.toLowerCase();
    if (fromHash === 'full' || fromHash === 'fast') return fromHash;
    try {
      const saved = localStorage.getItem(STORAGE_EFFECTS);
      if (saved === 'full' || saved === 'fast') return saved;
    } catch {}
    return defaultEffectsMode();
  });
  useLayoutEffect(() => {
    document.documentElement.dataset.effects = effectsMode;
    try {
      localStorage.setItem(STORAGE_EFFECTS, effectsMode);
    } catch {}
  }, [effectsMode]);

  const [fontMode, setFontMode] = useState<FontMode>(() => {
    const fromHash = window.location.hash.match(/font=(system|default)/i)?.[1]?.toLowerCase();
    if (fromHash === 'system' || fromHash === 'default') return fromHash;
    try {
      const saved = localStorage.getItem(STORAGE_FONT);
      if (saved === 'system' || saved === 'default') return saved;
    } catch {}
    return 'default';
  });

  const effectiveTheme = themeMode === 'chezmoi' && !chezmoiEnabled ? 'dark' : themeMode;
  useLayoutEffect(() => {
    const effective = effectiveTheme;
    document.documentElement.dataset.theme = effective;
    try {
      localStorage.setItem(STORAGE_THEME, effective);
    } catch {}
  }, [effectiveTheme]);

  useEffect(() => {
    document.documentElement.dataset.font = fontMode;
    try {
      localStorage.setItem(STORAGE_FONT, fontMode);
    } catch {}
  }, [fontMode]);

  useLayoutEffect(() => {
    const root = document.documentElement.style;
    root.setProperty('--custom-bg', customPalette.bg);
    root.setProperty('--custom-surface', customPalette.surface);
    root.setProperty('--custom-accent', customPalette.accent);
    root.setProperty('--custom-text', customPalette.text);
  }, [customPalette]);

  const [activeTargetId, setActiveTargetId] = useState<string>(
    demo?.activeTarget ?? loadActiveTargetId()
  );
  const currentTarget = useMemo(
    () => targets.find((t) => t.id === activeTargetId) || targets[0],
    [targets, activeTargetId]
  );
  const activeTargetKind: TargetKind = currentTarget.kind || (currentTarget.id === 'phone' ? 'phone' : 'pc');
  const lastBridgeTarget = useRef('');

  // Load config-gated chezmoi stylesheet dynamically from bridge only when enabled on that host
  useEffect(() => {
    const id = 'orbit-chezmoi-theme-css';
    const existing = document.getElementById(id) as HTMLLinkElement | null;
    if (chezmoiEnabled && currentTarget?.url) {
      const href = `${currentTarget.url.replace(/\/+$/, '')}/chezmoi-theme.css`;
      if (existing) {
        if (existing.href !== href) existing.href = href;
      } else {
        const link = document.createElement('link');
        link.id = id;
        link.rel = 'stylesheet';
        link.href = href;
        // its --c-* colours feed the palette tokens the effects engine animates
        link.addEventListener('load', () => fx.sync(false));
        document.head.appendChild(link);
      }
    } else if (existing) {
      existing.remove();
    }
  }, [chezmoiEnabled, currentTarget?.url]);

  const [activeBackend, setActiveBackendRaw] = useState<AgentBackend>(() => {
    if (demo?.backend) return demo.backend;
    try {
      const saved = localStorage.getItem(STORAGE_BACKEND);
      if (isAgentBackend(saved)) return saved;
    } catch {}
    return 'agy';
  });

  // Agent switch colours are animated by the Rust effects engine (fx.ts / orbit-core fx):
  // switching again mid-fade just retargets it, so there is nothing to wait for here.
  const setActiveBackend = setActiveBackendRaw;

  // Ensure local LLM is strictly PC-only
  useEffect(() => {
    if (activeTargetKind !== 'pc' && activeBackend === 'local') {
      setActiveBackend('agy');
    }
  }, [activeTargetKind, activeBackend]);

  const [connectionState, setConnectionState] = useState<ConnectionState>(
    demo?.connectionState ?? 'disconnected'
  );
  const [errorText, setErrorText] = useState<string | undefined>(demo?.errorText);
  const [agyError, setAgyError] = useState<AgyCliError | null>(null);
  const [claudeError, setClaudeError] = useState<AgyCliError | null>(null);
  const [codexError, setCodexError] = useState<AgyCliError | null>(null);
  const [localError, setLocalError] = useState<AgyCliError | null>(null);
  const [agentAvailable, setAgentAvailable] = useState<Record<AgentBackend, boolean>>(
    demo?.agentAvailable ?? {
      agy: true,
      claude: true,
      codex: true,
      local: true,
    }
  );
  const [versionInfo, setVersionInfo] = useState<SystemVersionInfo>(
    demo?.versionInfo ?? makeInitialVersionInfo()
  );
  const [bridgeWorkspaceRoot, setBridgeWorkspaceRoot] = useState<string>('');
  const [recentCwds, setRecentCwds] = useState<string[]>(loadRecentCwds);
  const [renamingTopbar, setRenamingTopbar] = useState<boolean>(false);
  const [topbarRenameDraft, setTopbarRenameDraft] = useState<string>('');
  const topbarRenameInputRef = useRef<HTMLInputElement | null>(null);
  const [modelsByBackend, setModelsByBackend] = useState<
    Record<AgentBackend, Array<{ modelId?: string; id?: string; name?: string }>>
  >({
    agy: [],
    claude: [],
    codex: [],
    local: [],
  });
  const [setupStatus, setSetupStatus] = useState<'idle' | 'running' | 'succeeded' | 'failed'>('idle');
  const setupRunning = setupStatus === 'running';
  const [setupLogs, setSetupLogs] = useState('');
  const [authStatus, setAuthStatus] = useState<AuthStatus>({
    agy: false,
    claude: false,
    codex: false,
    local: true,
  });
  const [authRunning, setAuthRunning] = useState(false);
  const [authBackend, setAuthBackend] = useState<AgentBackend | null>(null);
  const [authUrl, setAuthUrl] = useState('');
  const [authUrls, setAuthUrls] = useState<{ auto?: string; manual?: string }>({});
  const [authPrompt, setAuthPrompt] = useState<'theme' | 'method' | 'code' | 'retry' | null>(null);
  const [authLogs, setAuthLogs] = useState('');
  const [pairingInfo, setPairingInfo] = useState<PairingInfo | null>(null);
  const [claudeRc, setClaudeRc] = useState<ClaudeRcStatus | null>(null);
  const [modePref, setModePref] = useState<string>('auto');
  const [effortPref, setEffortPref] = useState<string>('medium');
  const [modelPrefs, setModelPrefs] = useState<Record<AgentBackend, string>>({
    agy: 'gemini-4-neon',
    claude: defaultModel(AGENTS.claude),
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
  >(
    demo?.limitsByBackend ?? {
      agy: null,
      claude: null,
      codex: null,
      local: null,
    }
  );
  const [tab, setTabState] = useState<ViewTab>(demo?.tab ?? loadTab());
  const hybridHostRef = useRef(false);
  const setTab = useCallback((t: ViewTab) => {
    if (t === 'chat' && hybridHostRef.current && window.AndroidBridge?.returnToNativeChat?.()) {
      return;
    }
    setTabState(t);
    try {
      localStorage.setItem(STORAGE_TAB, t);
    } catch {}
  }, []);
  const [workspaceOpenNonce, setWorkspaceOpenNonce] = useState(0);
  const [drawerOpen, setDrawerOpen] = useState(demo?.open === 'drawer');
  const [settingsOpen, setSettingsOpen] = useState(demo?.open === 'settings');
  const [settingsTab, setSettingsTab] = useState<SettingsTab>('accounts');
  const [settingsLinkType, setSettingsLinkType] = useState<BridgeLinkType>('bridge');
  /** Opens Settings on the tab that matches what the user tapped */
  const openSettings = useCallback((t: SettingsTab = 'accounts', linkType: BridgeLinkType = 'bridge') => {
    setSettingsTab(t);
    setSettingsLinkType(linkType);
    setSettingsOpen(true);
  }, []);
  const [prefill, setPrefill] = useState<{ text: string; nonce: number } | null>(null);

  useLayoutEffect(() => {
    document.documentElement.dataset.agent = activeBackend;
  }, [activeBackend]);

  // Phone <-> PC / Phone <-> Phone / PC <-> PC linked mode hue shift (smooth CSS hue transition)
  const linkMode = useMemo<'local' | 'pc' | 'peer-phone' | 'peer-pc'>(() => {
    const isLocalhost = /^https?:\/\/(127\.0\.0\.1|localhost|\[::1\])(?::|\/|$)/i.test(
      currentTarget.url.trim()
    );
    if (activeTargetKind === 'phone') {
      return currentTarget.id === 'phone' && isLocalhost ? 'local' : 'peer-phone';
    }
    return currentTarget.id === 'pc' ? 'pc' : 'peer-pc';
  }, [activeTargetKind, currentTarget.id, currentTarget.url]);

  useLayoutEffect(() => {
    document.documentElement.dataset.target = activeTargetKind;
    document.documentElement.dataset.link = linkMode;
  }, [activeTargetKind, linkMode]);

  // After the data-theme / data-agent / data-link layout effects above: hand the new palette to
  // the effects engine. Agent and link changes spring there; theme and palette edits snap.
  const fxPrev = useRef<{ theme: string; palette: unknown } | null>(null);
  useLayoutEffect(() => {
    const prev = fxPrev.current;
    const animate = Boolean(prev && prev.theme === effectiveTheme && prev.palette === customPalette);
    fxPrev.current = { theme: effectiveTheme, palette: customPalette };
    fx.sync(animate);
  }, [activeBackend, linkMode, effectiveTheme, customPalette]);

  const [sessions, setSessions] = useState<SessionMeta[]>(demo?.sessions ?? []);
  const [activeSessionId, setActiveSessionId] = useState<string>(demo?.activeSessionId ?? '');
  const [messages, setMessages] = useState<ChatMessage[]>(demo?.messages ?? []);
  const [steps, setSteps] = useState<StepItem[]>(demo?.steps ?? []);
  const [pendingPermission, setPendingPermission] = useState<PermissionRequest | null>(
    demo?.pendingPermission ?? null
  );
  const [isStreaming, setIsStreaming] = useState<boolean>(demo?.isStreaming ?? false);
  const agent = AGENTS[activeBackend];
  const tuiBackend: 'agy' | 'claude' | 'codex' =
    activeBackend === 'claude' ? 'claude' : activeBackend === 'codex' ? 'codex' : 'agy';

  // Drives the "aurora edge" effect on top bar, drawer, composer and settings
  useEffect(() => {
    document.documentElement.dataset.busy = isStreaming ? 'true' : 'false';
  }, [isStreaming]);

  const launching = messages.some((m) => m.streaming && m.phase === 'launching');
  useEffect(() => {
    document.documentElement.dataset.phase = launching ? 'launching' : '';
  }, [launching]);

  const [editorSource, setEditorSource] = useState<EditorSource | null>(
    demo?.editingFile ? { kind: 'bridge', path: demo.editingFile } : null
  );
  /** Bridge path of the open file (null for none, or for a file that came from Android) */
  const editingFile = editorSource?.kind === 'bridge' ? editorSource.path : null;
  const [editorMode, setEditorMode] = useState<'visual' | 'tui'>(demo?.editorMode ?? 'visual');
  const [recentFiles, setRecentFiles] = useState<string[]>(loadRecentFiles);
  const [visualContent, setVisualContent] = useState<string>(demo?.visualContent ?? '');
  const [visualLoading, setVisualLoading] = useState<boolean>(false);
  const [visualSaving, setVisualSaving] = useState<boolean>(false);
  const [visualError, setVisualError] = useState<string | null>(null);
  const [activeEditorName, setActiveEditorName] = useState<string | null>(null);
  const autoUpdatedTagRef = useRef<string>('');
  const autoUpdatedAtRef = useRef<number>(0);
  const [editorPref, setEditorPref] = useState<string>(() => {
    try {
      return localStorage.getItem(STORAGE_EDITOR) || 'auto';
    } catch {
      return 'auto';
    }
  });
  const [editorInfo, setEditorInfo] = useState<EditorInfo | null>(null);
  const [toast, setToast] = useState<string>('');

  const tuiHandleRef = useRef<TuiTerminalHandle | null>(null);
  const tuiBacklogRef = useRef<string[]>([]);
  const tuiSizeRef = useRef<{ cols: number; rows: number }>({ cols: 64, rows: 26 });

  const handleAttachTerminal = useCallback((handle: TuiTerminalHandle | null) => {
    tuiHandleRef.current = handle;
    if (handle && tuiBacklogRef.current.length > 0) {
      const buffered = tuiBacklogRef.current.join('');
      tuiBacklogRef.current = [];
      handle.write(buffered);
    }
  }, []);

  const handleResizeTui = useCallback((cols: number, rows: number) => {
    tuiSizeRef.current = { cols, rows };
    clientRef.current?.resizeTui(cols, rows);
  }, []);

  const handleSaveEditorPref = useCallback((next: string) => {
    const clean = next.trim() || 'auto';
    setEditorPref(clean);
    try {
      localStorage.setItem(STORAGE_EDITOR, clean);
    } catch {}
  }, []);

  const clientRef = useRef<BridgeClient | null>(null);
  const activeSession = useMemo(
    () => sessions.find((s) => s.id === activeSessionId) || null,
    [sessions, activeSessionId]
  );
  const currentCwd = activeSession?.cwd || currentTarget.defaultWorkspace || bridgeWorkspaceRoot || '';

  useEffect(() => {
    setRenamingTopbar(false);
  }, [activeSessionId]);

  useEffect(() => {
    if (renamingTopbar) {
      window.setTimeout(() => {
        topbarRenameInputRef.current?.focus();
        topbarRenameInputRef.current?.select();
      }, 0);
    }
  }, [renamingTopbar]);

  const recordRecentCwd = useCallback((dir: string) => {
    const clean = dir.trim();
    if (!clean) return;
    setRecentCwds((prev) => pushRecent(STORAGE_RECENT_CWDS, prev, clean));
  }, []);

  const showToast = useCallback((text: string) => {
    setToast(text);
    window.setTimeout(() => setToast((cur) => (cur === text ? '' : cur)), 4000);
  }, []);

  // Stream chunks are queued and applied once per frame (fast models send far more chunks than
  // the screen can show; one render per chunk saturated the phone's main thread).
  const pendingChunks = useRef<PendingChunk[]>([]);
  const chunkRaf = useRef(0);
  const flushChunks = useCallback(() => {
    if (chunkRaf.current) cancelAnimationFrame(chunkRaf.current);
    chunkRaf.current = 0;
    const queued = pendingChunks.current;
    if (queued.length === 0) return;
    pendingChunks.current = [];
    setMessages((prev) => foldChunks(prev, queued));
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

    if (kind === 'agent_message_chunk' || kind === 'agent_thought_chunk') {
      const chunk = update.content?.text ?? update.text ?? '';
      if (!chunk) return;
      pendingChunks.current.push({ thought: kind === 'agent_thought_chunk', text: chunk, backend: backendHint });
      if (!chunkRaf.current) chunkRaf.current = requestAnimationFrame(flushChunks);
      return;
    }
    // Anything else applies after the chunks that arrived before it
    flushChunks();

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
            : { id: `a-${Date.now()}`, role: 'assistant', backend: backendHint, text: '', timestamp: Date.now(), streaming: true };
        const existing = targetMsg.toolCalls || [];
        const idx = existing.findIndex((t) => t.id === id);
        const nextCalls =
          idx === -1
            ? [
                ...existing,
                {
                  id,
                  title,
                  kind: update.kind,
                  status,
                  input,
                  output,
                  parentId: update.parentToolCallId ? String(update.parentToolCallId) : undefined,
                },
              ]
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

    // A sub-agent's own words go on its Task/Agent card, not into the main reply
    if (kind === 'subagent_message') {
      const parentId = String(update.parentToolCallId || '');
      const text = update.content?.text ?? update.text ?? '';
      if (!parentId || !text) return;
      setMessages((prev) => {
        for (let i = prev.length - 1; i >= Math.max(0, prev.length - 4); i--) {
          const calls = prev[i].toolCalls;
          const idx = calls?.findIndex((t) => t.id === parentId) ?? -1;
          if (calls && idx >= 0) {
            const next = prev.slice();
            const nextCalls = calls.slice();
            const tc = nextCalls[idx];
            nextCalls[idx] = { ...tc, agentText: tc.agentText ? `${tc.agentText}\n\n${text}` : text };
            next[i] = { ...prev[i], toolCalls: nextCalls };
            return next;
          }
        }
        return prev;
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

  // Profiling scenario (`#state=populated&perf=stream`): streams fixed markdown in small chunks
  // at ~40 chunks/s, like a fast model, so before/after traces see the same load.
  useEffect(() => {
    if (!demo?.perfStream) return;
    const words = (
      'Here is the **plan** for the `bridge` refactor:\n\n1. Parse the stream in one place.\n' +
      '2. Batch updates per frame.\n\n```ts\nconst x = await client.send("session:list");\n```\n\n' +
      'Then run the tests and check `npm run build` passes. '
    ).split(/(?<= )/);
    let i = 0;
    const id = window.setInterval(() => {
      applyAcpUpdate({ sessionUpdate: 'agent_message_chunk', content: { text: words[i++ % words.length] } }, 'claude');
    }, 25);
    return () => window.clearInterval(id);
  }, [demo, applyAcpUpdate]);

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
        flushChunks();
        setMessages((prev) => prev.map((m) => (m.streaming ? { ...m, streaming: false } : m)));
      } catch {}
    },
    [applyAcpUpdate, demo, flushChunks]
  );

  const refreshCloudList = useCallback(async () => {
    if (demo) return;
    try {
      const res = await clientRef.current?.send('cloud:list');
      if (Array.isArray(res?.conversations)) {
        setCloudConversations(res.conversations);
      }
    } catch {}
  }, [demo]);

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
          setChezmoiEnabled(Boolean(msg.chezmoiAvailable));
          if (msg.authStatus && typeof msg.authStatus === 'object') {
            setAuthStatus((prev) => ({ ...prev, ...(msg.authStatus as Partial<AuthStatus>) }));
          }
          if (msg.pairing && typeof msg.pairing === 'object') {
            setPairingInfo(msg.pairing as PairingInfo);
          }
          if (msg.claudeRc && typeof msg.claudeRc === 'object') {
            setClaudeRc(msg.claudeRc as ClaudeRcStatus);
          }
          if (msg.editorInfo && typeof msg.editorInfo === 'object') {
            setEditorInfo(msg.editorInfo as EditorInfo);
          }
          if (typeof msg.workspaceRoot === 'string' && msg.workspaceRoot.trim()) {
            setBridgeWorkspaceRoot(msg.workspaceRoot.trim());
          }
          if (msg.versionInfo && typeof msg.versionInfo === 'object') {
            let appBuildTag: string | null = null;
            try {
              appBuildTag = window.AndroidBridge?.getAppBuildTag?.() || null;
            } catch {}
            const vi = msg.versionInfo as Partial<SystemVersionInfo>;
            setVersionInfo((prev) => ({
              ...prev,
              ...vi,
              appVersion: APP_VERSION,
              appBuildTag,
              bridgeVersion: String(vi.bridgeVersion || msg.version || prev.bridgeVersion || ''),
              bridgeBuildTag: vi.bridgeBuildTag ?? String(msg.bridgeBuildTag || '') ?? prev.bridgeBuildTag,
              agents: {
                ...prev.agents,
                ...(vi.agents || {}),
              },
              editors: {
                ...(prev.editors || {}),
                ...(vi.editors || {}),
              },
            }));
          }
          // Auto-sync & restart Termux bridge whenever Orbit APK has a newer bundled bridge build
          try {
            const appTag = window.AndroidBridge?.getAppBuildTag?.() || '';
            const runningTag = String(msg.bridgeBuildTag || msg.version || '');
            if (
              currentTarget.id === 'phone' &&
              appTag &&
              appTag !== runningTag &&
              // one push per tag, retried if the bridge still runs other code 90 s later
              (autoUpdatedTagRef.current !== appTag || Date.now() - autoUpdatedAtRef.current > 90_000) &&
              window.AndroidBridge?.getBundledBridgeJson
            ) {
              const bundleJson = window.AndroidBridge.getBundledBridgeJson();
              if (bundleJson) {
                const files = JSON.parse(bundleJson);
                if (files && typeof files === 'object' && Object.keys(files).length > 0) {
                  autoUpdatedTagRef.current = appTag;
                  autoUpdatedAtRef.current = Date.now();
                  showToast(`Updating Termux bridge (${appTag}) & restarting…`);
                  clientRef.current
                    ?.send('bridge:update_files', { files, buildTag: appTag })
                    .then(() => {
                      window.setTimeout(() => clientRef.current?.connect(), 3200);
                    })
                    .catch(() => {});
                }
              }
            }
          } catch {}
          if (msg.syncDefaults && typeof msg.syncDefaults === 'object') {
            const sd = msg.syncDefaults as Record<string, any>;
            if (sd.cloudRepoUrl || (Array.isArray(sd.cloudLocations) && sd.cloudLocations.length > 0)) {
              setCloudConfig((prev) => {
                const hasUserLoc = Boolean(prev.repoUrl || prev.locations?.some((l) => l.repoUrl));
                if (hasUserLoc) return prev;
                return normalizeCloudConfig({
                  enabled: Boolean(sd.cloudRepoUrl || (Array.isArray(sd.cloudLocations) && sd.cloudLocations.some((l: any) => l?.repoUrl))),
                  repoUrl: String(sd.cloudRepoUrl || ''),
                  branch: String(sd.cloudBranch || 'main'),
                  autoSync: Boolean(sd.autoSyncCloud),
                  locations: Array.isArray(sd.cloudLocations) && sd.cloudLocations.length > 0 ? sd.cloudLocations : undefined,
                  activeLocationId: sd.activeCloudLocationId || 'primary',
                });
              });
            }
            if (sd.setupRepoUrl) {
              setSyncConfig((prev) =>
                prev.repoUrl
                  ? prev
                  : normalizeSyncConfig({
                      enabled: true,
                      repoUrl: String(sd.setupRepoUrl),
                      branch: String(sd.claudeBranch || 'main'),
                      geminiBranch: String(sd.geminiBranch || 'gemini'),
                      syncGemini: sd.setupTargets?.gemini?.enabled ?? true,
                      autoSync: Boolean(sd.autoSyncAgentSetup),
                      baseAgent: sd.setupBaseAgent || 'claude',
                      targets: sd.setupTargets,
                    })
              );
            }
          }
          setAgyError((msg.agyError as AgyCliError | null) || null);
          setClaudeError((msg.claudeError as AgyCliError | null) || null);
          setCodexError((msg.codexError as AgyCliError | null) || null);
          setAgentAvailable((prev) => ({
            ...prev,
            agy: msg.agyAvailable !== false,
            claude: msg.claudeAvailable !== false,
            codex: msg.codexAvailable !== false,
            local: msg.localAvailable !== false,
          }));
          const byBackend = msg.availableModelsByBackend as
            | Partial<Record<AgentBackend, Array<{ modelId?: string; id?: string; name?: string }>>>
            | undefined;
          if (byBackend) {
            setModelsByBackend((prev) => ({
              ...prev,
              agy: Array.isArray(byBackend.agy) ? byBackend.agy : [],
              claude: Array.isArray(byBackend.claude) ? byBackend.claude : [],
              codex: Array.isArray(byBackend.codex) ? byBackend.codex : [],
              local: Array.isArray(byBackend.local) ? byBackend.local : [],
            }));
          }
          const limits = msg.usageLimits as Partial<Record<AgentBackend, WindowUsageLimits>> | null | undefined;
          if (limits) setLimitsByBackend((prev) => mergeLimits(prev, limits));
          void refreshCloudList();
          break;
        }
        case 'bridge:versions': {
          if (msg.versionInfo && typeof msg.versionInfo === 'object') {
            let appBuildTag: string | null = null;
            try {
              appBuildTag = window.AndroidBridge?.getAppBuildTag?.() || null;
            } catch {}
            const vi = msg.versionInfo as Partial<SystemVersionInfo>;
            setVersionInfo((prev) => ({
              ...prev,
              ...vi,
              appVersion: APP_VERSION,
              appBuildTag,
              agents: {
                ...prev.agents,
                ...(vi.agents || {}),
              },
              editors: {
                ...(prev.editors || {}),
                ...(vi.editors || {}),
              },
            }));
          }
          break;
        }
        case 'local:status': {
          const avail = msg.available !== false;
          setAgentAvailable((prev) => ({ ...prev, local: avail }));
          setLocalError((msg.error as AgyCliError | null) || null);
          if (Array.isArray(msg.models)) {
            setModelsByBackend((prev) => ({
              ...prev,
              local: msg.models as Array<{ modelId?: string; id?: string; name?: string }>,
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
        case 'bridge:codex_error': {
          const err = (msg.error as AgyCliError | null) || null;
          setCodexError(err);
          setAgentAvailable((prev) => ({ ...prev, codex: !err }));
          break;
        }
        case 'models:list': {
          const rawB = String(msg.backend || 'agy');
          const b: AgentBackend = isAgentBackend(rawB) ? rawB : 'agy';
          const list = Array.isArray(msg.models)
            ? (msg.models as Array<{ modelId?: string; id?: string; name?: string }>)
            : [];
          setModelsByBackend((prev) => ({ ...prev, [b]: list }));
          break;
        }
        case 'session:usage': {
          const sid = String(msg.sessionId || '');
          const b: AgentBackend = backendFromSessionId(sid) || 'agy';
          setUsageByBackend((prev) => ({ ...prev, [b]: (msg.usage as SessionUsage) || null }));
          break;
        }
        case 'usage:limits': {
          const limits = msg.limits as Partial<Record<AgentBackend, WindowUsageLimits>> | null | undefined;
          if (limits) setLimitsByBackend((prev) => mergeLimits(prev, limits));
          break;
        }
        case 'auth:status': {
          if (msg.authStatus && typeof msg.authStatus === 'object') {
            setAuthStatus((prev) => ({ ...prev, ...(msg.authStatus as Partial<AuthStatus>) }));
          }
          break;
        }
        case 'setup:started': {
          setSetupStatus('running');
          const name = msg.target === 'claude' ? 'Claude Code' : msg.target === 'codex' ? 'OpenAI Codex CLI' : 'Antigravity CLI';
          setSetupLogs(`${msg.update ? 'Updating' : 'Installing'} ${name}…\n`);
          break;
        }
        case 'setup:log': {
          setSetupLogs((prev) => (prev + String(msg.text || '')).slice(-6000));
          break;
        }
        case 'setup:done': {
          const target = msg.target === 'claude' || msg.target === 'codex' ? msg.target : 'agy';
          const available = msg[`${target}Available`];
          const succeeded = msg.ok === true && available !== false;
          setSetupStatus(succeeded ? 'succeeded' : 'failed');
          if (typeof available === 'boolean') {
            setAgentAvailable((prev) => ({ ...prev, [target]: available }));
          }
          if (succeeded) {
            if (target === 'claude') setClaudeError(null);
            else if (target === 'codex') setCodexError(null);
            else setAgyError(null);
          }
          showToast(succeeded ? 'Setup finished' : `Setup failed (code ${msg.exitCode})`);
          break;
        }
        case 'auth:started': {
          const b = isAgentBackend(String(msg.backend || '')) ? (msg.backend as AgentBackend) : 'agy';
          setAuthRunning(true);
          setAuthBackend(b);
          setAuthUrl('');
          setAuthUrls({});
          setAuthPrompt(null);
          setAuthLogs(`Running ${msg.command || 'auth'}…\n`);
          break;
        }
        case 'auth:log': {
          setAuthLogs((prev) => (prev + String(msg.text || '')).slice(-6000));
          break;
        }
        case 'auth:prompt': {
          const prompt = msg.prompt;
          if (prompt === 'theme' || prompt === 'method' || prompt === 'code' || prompt === 'retry') {
            setAuthPrompt(prompt);
            if (prompt === 'retry') {
              setAuthUrl('');
              setAuthUrls({});
            }
          }
          break;
        }
        case 'auth:url': {
          const u = String(msg.url || '');
          if (u) {
            const kind = msg.kind === 'auto' ? 'auto' : 'manual';
            setAuthUrls((prev) => ({ ...prev, [kind]: u }));
            setAuthUrl(u);
            showToast('Sign-in link ready: tap Open sign-in page');
          }
          break;
        }
        case 'auth:done': {
          setAuthRunning(false);
          setAuthPrompt(null);
          if (msg.authStatus && typeof msg.authStatus === 'object') {
            setAuthStatus((prev) => ({ ...prev, ...(msg.authStatus as Partial<AuthStatus>) }));
          }
          showToast(msg.ok ? 'Sign-in complete' : 'Sign-in finished (check log or try TUI)');
          break;
        }
        case 'claude:rc_status': {
          if (msg.rc && typeof msg.rc === 'object') {
            setClaudeRc(msg.rc as ClaudeRcStatus);
          }
          break;
        }
        case 'sync:auto_report': {
          if (Array.isArray(msg.conversations)) {
            setCloudConversations(msg.conversations as CloudConversationMeta[]);
          }
          if (msg.summary) showToast(String(msg.summary));
          break;
        }
        case 'sessions:list': {
          setSessions((msg.sessions as SessionMeta[]) || []);
          break;
        }
        case 'acp:phase': {
          const phase = msg.phase === 'launching' ? 'launching' : 'thinking';
          setMessages((prev) => {
            const last = prev[prev.length - 1];
            if (last && last.role === 'assistant' && last.streaming) {
              return [...prev.slice(0, -1), { ...last, phase }];
            }
            return prev;
          });
          break;
        }
        case 'acp:prompt_started': {
          const text = String(msg.text || '').trim();
          const sid = String(msg.sessionId || '');
          const backendHint = backendFromSessionId(sid);
          setIsStreaming(true);
          if (text) {
            setMessages((prev) => {
              const recentUser = [...prev].reverse().find((m) => m.role === 'user');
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
                  phase: backendHint === 'local' ? 'launching' : 'thinking',
                },
              ];
            });
          }
          break;
        }
        case 'acp:update': {
          const sid = String(msg.sessionId || '');
          const backendHint = backendFromSessionId(sid);
          applyAcpUpdate(msg.update, backendHint);
          break;
        }
        case 'acp:prompt_finished': {
          setIsStreaming(false);
          setMessages((prev) =>
            prev.map((m, i) => (i === prev.length - 1 ? { ...m, streaming: false, phase: undefined } : m))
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
    [applyAcpUpdate, currentTarget.id, loadSessionHistory, refreshCloudList, showToast]
  );

  // Connect whenever target changes (skip in demo hash mode)
  useEffect(() => {
    if (demo) return;
    const bridgeTarget = `${currentTarget.id}:${currentTarget.url}`;
    if (lastBridgeTarget.current && lastBridgeTarget.current !== bridgeTarget) {
      setSessions([]);
      setActiveSessionId('');
      setMessages([]);
      setSteps([]);
      setPendingPermission(null);
      setIsStreaming(false);
      setBridgeWorkspaceRoot('');
    }
    lastBridgeTarget.current = bridgeTarget;
    // Availability, errors, models and limits belong to one bridge: forget the previous
    // target's answers so another host (or an unreachable PC) never shows its "needs setup".
    setAgentAvailable({ agy: true, claude: true, codex: true, local: true });
    setAgyError(null);
    setClaudeError(null);
    setCodexError(null);
    setLocalError(null);
    setClaudeRc(null);
    setModelsByBackend({ agy: [], claude: [], codex: [], local: [] });
    setLimitsByBackend({ agy: null, claude: null, codex: null, local: null });
    setUsageByBackend({ agy: null, claude: null, codex: null, local: null });
    const client = new BridgeClient(
      currentTarget,
      (st, err) => {
        setConnectionState(st);
        setErrorText(err);
      },
      handleBridgeEvent,
      (chunk) => {
        if (tuiHandleRef.current) {
          tuiHandleRef.current.write(chunk);
        } else {
          tuiBacklogRef.current.push(chunk);
          if (tuiBacklogRef.current.length > 200) {
            tuiBacklogRef.current = tuiBacklogRef.current.slice(-200);
          }
        }
      },
      (meta) => {
        if (meta.editor) setActiveEditorName(meta.editor);
      }
    );
    clientRef.current = client;
    client.connect(true);
    return () => {
      client.dispose();
      clientRef.current = null;
    };
  }, [currentTarget, demo, handleBridgeEvent]);

  // Which persistent bridge PTY the visible tab shows (agent TUI, terminal editor, shell)
  const ptyCwd = activeSession?.cwd || currentTarget.defaultWorkspace || undefined;
  const ptySpec = useMemo<PtySpec | null>(() => {
    if (tab === 'tui') return { kind: 'agent', backend: tuiBackend, cwd: ptyCwd };
    if (tab === 'shell') return { kind: 'shell', cwd: ptyCwd };
    if (tab === 'editor' && editingFile && editorMode === 'tui') {
      return { kind: 'editor', file: editingFile, editor: editorPref !== 'auto' ? editorPref : undefined, cwd: ptyCwd };
    }
    return null;
  }, [tab, tuiBackend, ptyCwd, editingFile, editorMode, editorPref]);

  const connectPty = useCallback(
    (fresh = false) => {
      if (!ptySpec) return;
      tuiBacklogRef.current = [];
      tuiHandleRef.current?.reset();
      const { cols, rows } = tuiSizeRef.current;
      clientRef.current?.connectTui({ ...ptySpec, fresh }, cols, rows);
    },
    [ptySpec]
  );

  useEffect(() => {
    if (demo) return;
    if (ptySpec && connectionState === 'connected') {
      if (ptySpec.kind !== 'editor') setActiveEditorName(null);
      connectPty(false);
    } else {
      clientRef.current?.disconnectTui();
    }
  }, [ptySpec, connectionState, demo, connectPty]);

  const loadVisualFile = useCallback(
    async (filePath: string) => {
      if (demo) {
        if (demo.visualContent && filePath === demo.editingFile) {
          setVisualContent(demo.visualContent);
        } else {
          setVisualContent(`// Demo preview of ${filePath}\nexport const hello = "Orbit Visual Editor";\n`);
        }
        setVisualLoading(false);
        setVisualError(null);
        return;
      }
      setVisualLoading(true);
      setVisualError(null);
      try {
        const cwd = activeSession?.cwd || currentTarget.defaultWorkspace || undefined;
        const res = await clientRef.current?.send('file:read', { path: filePath, cwd });
        setVisualContent(String(res?.content ?? ''));
      } catch (err) {
        setVisualError(err instanceof Error ? err.message : 'Failed to load file');
      } finally {
        setVisualLoading(false);
      }
    },
    [activeSession?.cwd, currentTarget.defaultWorkspace, demo]
  );

  const saveVisualFile = useCallback(
    async (nextContent: string) => {
      if (editorSource?.kind === 'android') {
        const ok = Boolean(window.AndroidBridge?.writeContentUri?.(editorSource.uri, nextContent));
        if (ok) setVisualContent(nextContent);
        showToast(ok ? `Saved ${editorSource.name}` : `Could not save ${editorSource.name} (the app that shared it may be read-only)`);
        return;
      }
      if (!editingFile) return;
      if (demo) {
        setVisualContent(nextContent);
        showToast('Saved (demo)');
        return;
      }
      setVisualSaving(true);
      try {
        const cwd = activeSession?.cwd || currentTarget.defaultWorkspace || undefined;
        await clientRef.current?.send('file:write', { path: editingFile, cwd, content: nextContent });
        setVisualContent(nextContent);
        showToast(`Saved ${editingFile.split(/[\\/]/).pop() || editingFile}`);
      } catch (err) {
        showToast(err instanceof Error ? err.message : 'Failed to save file');
      } finally {
        setVisualSaving(false);
      }
    },
    [activeSession?.cwd, currentTarget.defaultWorkspace, demo, editingFile, editorSource, showToast]
  );

  // Load a bridge file once per open (the editor stays mounted across tab switches, so
  // unsaved edits survive looking at another tab).
  const loadedFileRef = useRef<string>('');
  useEffect(() => {
    if (!editingFile) {
      loadedFileRef.current = '';
      return;
    }
    if (editorMode !== 'visual' || !(connectionState === 'connected' || demo)) return;
    if (loadedFileRef.current === editingFile) return;
    loadedFileRef.current = editingFile;
    void loadVisualFile(editingFile);
  }, [editingFile, editorMode, connectionState, demo, loadVisualFile]);

  const openInEditor = useCallback(
    (filePath: string, mode: 'visual' | 'tui' = 'visual') => {
      const clean = filePath.trim();
      if (!clean) return;
      loadedFileRef.current = '';
      setVisualContent('');
      setVisualError(null);
      setEditorSource({ kind: 'bridge', path: clean });
      setEditorMode(mode);
      setTab('editor');
      setRecentFiles((prev) => pushRecent(STORAGE_RECENT_FILES, prev, clean));
    },
    [setTab]
  );

  const closeEditor = useCallback(() => {
    setEditorSource(null);
    setActiveEditorName(null);
    loadedFileRef.current = '';
  }, []);

  // Files opened/shared with Orbit from other Android apps land in the Editor tab
  useEffect(() => {
    const receive = (f: AndroidOpenedFile) => {
      if (!f || !f.uri) return;
      if (f.error) {
        showToast(`Could not open ${f.name || 'file'}: ${f.error}`);
        return;
      }
      setEditorSource({ kind: 'android', uri: f.uri, name: f.name || 'file.txt', writable: f.writable !== false });
      setVisualContent(f.text ?? '');
      setVisualError(null);
      setVisualLoading(false);
      setEditorMode('visual');
      setTab('editor');
    };
    window.__orbitOpenFile = receive;
    try {
      const pending = window.AndroidBridge?.takePendingFile?.();
      if (pending) receive(JSON.parse(pending) as AndroidOpenedFile);
    } catch {}
    return () => {
      if (window.__orbitOpenFile === receive) delete window.__orbitOpenFile;
    };
  }, [setTab, showToast]);

  // Hybrid launch from Orbit Native (EguiActivity) into TUI / Editor / Shell tabs
  useEffect(() => {
    const receiveHybrid = (payload: { tab?: string; backend?: string; file?: string; editorMode?: string }) => {
      if (!payload || !payload.tab) return;
      hybridHostRef.current = true;
      if (isAgentBackend(payload.backend)) {
        setActiveBackend(payload.backend);
      }
      if (payload.tab === 'editor' && payload.file) {
        openInEditor(payload.file, payload.editorMode === 'tui' ? 'tui' : 'visual');
      } else if (payload.tab === 'tui' || payload.tab === 'editor' || payload.tab === 'shell') {
        setTabState(payload.tab);
      }
    };
    window.__orbitHybridLaunch = receiveHybrid;
    try {
      const pending = window.AndroidBridge?.takeHybridLaunch?.();
      if (pending) receiveHybrid(JSON.parse(pending));
    } catch {}
    return () => {
      if (window.__orbitHybridLaunch === receiveHybrid) delete window.__orbitHybridLaunch;
    };
  }, [openInEditor]);

  const handleSelectBackend = (next: AgentBackend) => {
    if (next === 'local' && activeTargetKind !== 'pc') {
      showToast('Local LLM is only available when connected to a PC bridge');
      return;
    }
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

  const handleSelectTarget = (nextId: string) => {
    setActiveTargetId(nextId);
    const nextObj = targets.find((t) => t.id === nextId) || targets[0];
    const nextKind: TargetKind = nextObj.kind || (nextObj.id === 'phone' ? 'phone' : 'pc');
    if (!agentsFor(nextKind).some((a) => a.id === activeBackend)) {
      setActiveBackend('agy');
    }
    try {
      localStorage.setItem(STORAGE_ACTIVE, nextId);
    } catch {}
  };

  const handleSaveTargets = (next: BridgeTarget[], selectId?: string) => {
    setTargets(next);
    if (selectId && next.some((t) => t.id === selectId)) {
      setActiveTargetId(selectId);
      try {
        localStorage.setItem(STORAGE_ACTIVE, selectId);
      } catch {}
    }
    try {
      localStorage.setItem(STORAGE_TARGETS_V2, JSON.stringify(next));
    } catch {}
    showToast('Saved settings');
  };

  const getActiveCloudLocation = (cfg: CloudConfig, locationId?: string): CloudLocation => {
    const locs = cfg.locations && cfg.locations.length > 0 ? cfg.locations : [DEFAULT_CLOUD_LOCATION];
    if (locationId) {
      const found = locs.find((l) => l.id === locationId);
      if (found) return found;
    }
    const active = locs.find((l) => l.id === cfg.activeLocationId);
    return active || locs[0];
  };

  const handleSaveSyncConfig = (next: SyncConfig) => {
    const norm = normalizeSyncConfig(next);
    setSyncConfig(norm);
    try {
      localStorage.setItem(STORAGE_SYNC, JSON.stringify(norm));
    } catch {}
    clientRef.current
      ?.send('sync:configure', {
        autoSyncAgentSetup: Boolean(norm.enabled && norm.autoSync),
        setupRepoUrl: norm.repoUrl,
        claudeBranch: norm.targets?.claude.branch || norm.branch || 'main',
        geminiBranch: norm.targets?.gemini.branch || norm.geminiBranch || 'gemini',
        syncGemini: norm.targets?.gemini.enabled ?? norm.syncGemini,
        setupBaseAgent: norm.baseAgent || 'claude',
        setupTargets: norm.targets,
      })
      .catch(() => {});
  };

  const handleSaveCloudConfig = (next: CloudConfig) => {
    const norm = normalizeCloudConfig(next);
    setCloudConfig(norm);
    try {
      localStorage.setItem(STORAGE_CLOUD, JSON.stringify(norm));
    } catch {}
    const activeLoc = getActiveCloudLocation(norm);
    clientRef.current
      ?.send('sync:configure', {
        autoSyncCloud: Boolean(norm.enabled && (norm.autoSync || activeLoc.autoSync)),
        cloudRepoUrl: activeLoc.repoUrl,
        cloudBranch: activeLoc.branch || 'main',
        cloudLocations: norm.locations,
        activeCloudLocationId: norm.activeLocationId || activeLoc.id,
      })
      .catch(() => {});
  };

  const handleSelectCloudLocation = (locationId: string) => {
    const next = normalizeCloudConfig({ ...cloudConfig, activeLocationId: locationId });
    handleSaveCloudConfig(next);
    void refreshCloudList();
  };

  const handleSaveCustomPalette = (next: CustomPalette) => {
    setCustomPalette(next);
    try {
      localStorage.setItem(STORAGE_CUSTOM_PALETTE, JSON.stringify(next));
    } catch {}
  };

  const handleRunSync = async (
    action: 'pull' | 'push' | 'status',
    cfg: SyncConfig = syncConfig,
    echoToChat = false
  ) => {
    const norm = normalizeSyncConfig(cfg);
    if (demo) {
      showToast(`Sync ${action} (demo)`);
      return;
    }
    setSyncBusy(true);
    const baseBranch = norm.targets?.[norm.baseAgent || 'claude']?.branch || norm.branch || 'main';
    setSyncLog(`Running git ${action} (${norm.baseAgent || 'claude'} · ${baseBranch})…`);
    try {
      const res = await clientRef.current?.send(`sync:${action}`, {
        repoUrl: norm.repoUrl,
        branch: norm.targets?.claude.branch || norm.branch || 'main',
        geminiBranch: norm.targets?.gemini.branch || norm.geminiBranch || 'gemini',
        syncGemini: norm.targets?.gemini.enabled ?? norm.syncGemini,
        baseAgent: norm.baseAgent || 'claude',
        targets: norm.targets,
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

  const handleSyncBranch = async (
    otherBranch: string,
    direction: BranchSyncDirection = 'bidirectional',
    cfg: SyncConfig = syncConfig
  ) => {
    const norm = normalizeSyncConfig({ ...cfg, syncPeerBranch: otherBranch });
    const cleanOther = otherBranch.trim();
    if (!cleanOther) {
      showToast('Enter a branch name to sync with');
      return;
    }
    if (demo) {
      showToast(`Branch sync (${cleanOther}, ${direction}) (demo)`);
      return;
    }
    setSyncBusy(true);
    const baseAgent = norm.baseAgent || 'claude';
    const baseBranch = norm.targets?.[baseAgent]?.branch || norm.branch || 'main';
    setSyncLog(`Syncing ${baseBranch} ↔ ${cleanOther} (${direction})…`);
    try {
      const res = await clientRef.current?.send('sync:merge_branch', {
        repoUrl: norm.repoUrl,
        baseAgent,
        baseBranch,
        otherBranch: cleanOther,
        direction,
        targets: norm.targets,
      });
      const out = String(res?.log || (res?.ok ? 'Branch sync complete.' : 'Branch sync failed.'));
      setSyncLog(out);
      showToast(res?.ok ? `Synced ${baseBranch} ↔ ${cleanOther}` : `Branch sync failed (${cleanOther})`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Branch sync failed';
      setSyncLog(msg);
      showToast(msg);
    } finally {
      setSyncBusy(false);
    }
  };

  const handleRunCloudSync = async (
    action: 'sync' | 'status' | 'init',
    cfg: CloudConfig = cloudConfig,
    locationId?: string,
    echoToChat = false
  ) => {
    const norm = normalizeCloudConfig(cfg);
    const loc = getActiveCloudLocation(norm, locationId);
    if (demo) {
      showToast(`Cloud ${action} (${loc.name}) (demo)`);
      return;
    }
    setCloudBusy(true);
    setCloudLog(`Running cloud ${action} (${loc.name} · ${loc.branch || 'main'})…`);
    try {
      const res = await clientRef.current?.send(`cloud:${action}`, {
        locationId: loc.id,
        name: loc.name,
        localPath: loc.localPath || '',
        repoUrl: loc.repoUrl,
        branch: loc.branch || 'main',
      });
      if (Array.isArray(res?.conversations)) {
        setCloudConversations(res.conversations);
      }
      const out = String(
        res?.log || (res?.ok ? (action === 'init' ? 'Repository initialized.' : 'Synced.') : `Cloud ${action} failed.`)
      );
      setCloudLog(out);
      showToast(
        res?.ok
          ? action === 'init'
            ? `Initialized cloud repo (${loc.name})`
            : `Cloud ${action} complete (${loc.name})`
          : `Cloud ${action} failed (${loc.name})`
      );
      if (echoToChat) {
        setMessages((prev) => [
          ...prev,
          {
            id: `a-${Date.now()}`,
            role: 'assistant',
            text: `\`\`\`text\n${out}\n\`\`\``,
            timestamp: Date.now(),
            error: res?.ok ? undefined : `cloud ${action} failed`,
          },
        ]);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : `Cloud ${action} failed`;
      setCloudLog(msg);
      showToast(msg);
    } finally {
      setCloudBusy(false);
    }
  };

  const handleInitCloudLocation = (loc: CloudLocation) => {
    const locs = cloudConfig.locations && cloudConfig.locations.length > 0 ? cloudConfig.locations : [DEFAULT_CLOUD_LOCATION];
    const nextLocs = locs.some((l) => l.id === loc.id)
      ? locs.map((l) => (l.id === loc.id ? loc : l))
      : [...locs, loc];
    const nextCfg = normalizeCloudConfig({ ...cloudConfig, locations: nextLocs, activeLocationId: loc.id });
    handleSaveCloudConfig(nextCfg);
    void handleRunCloudSync('init', nextCfg, loc.id, false);
  };

  const handleSaveCloudConversation = async () => {
    if (demo || messages.length === 0) {
      showToast(messages.length === 0 ? 'Nothing to save yet' : 'Saved to cloud (demo)');
      return;
    }
    const loc = getActiveCloudLocation(cloudConfig);
    setCloudBusy(true);
    try {
      const res = await clientRef.current?.send('cloud:save', {
        id: activeSessionId || `conv-${Date.now()}`,
        title: activeSession?.title || messages.find((m) => m.role === 'user')?.text.slice(0, 64) || 'Conversation',
        backend: activeBackend,
        cwd: activeSession?.cwd || currentTarget.defaultWorkspace || '',
        messages,
        locationId: loc.id,
        name: loc.name,
        localPath: loc.localPath || '',
        repoUrl: cloudConfig.enabled && loc.enabled ? loc.repoUrl : '',
        branch: loc.branch || 'main',
        autoPush: Boolean(cloudConfig.enabled && loc.enabled && loc.repoUrl),
      });
      if (Array.isArray(res?.conversations)) setCloudConversations(res.conversations);
      showToast(res?.ok ? `Saved conversation to cloud (${loc.name})` : 'Saved locally (push failed)');
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Cloud save failed');
    } finally {
      setCloudBusy(false);
    }
  };

  const handleOpenCloudConversation = async (id: string, locationId?: string) => {
    if (demo) return;
    const loc = locationId ? cloudConfig.locations?.find((l) => l.id === locationId) : undefined;
    try {
      const res = await clientRef.current?.send('cloud:load', {
        id,
        locationId: loc?.id || locationId || '',
        localPath: loc?.localPath || '',
      });
      const conv = res?.conversation;
      if (!conv) return;
      const loaded: ChatMessage[] = (Array.isArray(conv.messages) ? conv.messages : []).map(
        (m: any, idx: number) => ({
          id: `cloud-${conv.id}-${idx}`,
          role: m.role === 'user' || m.role === 'system' ? m.role : 'assistant',
          backend: isAgentBackend(m.backend) ? m.backend : isAgentBackend(conv.backend) ? conv.backend : 'agy',
          text: String(m.text || ''),
          thinking: m.thinking ? String(m.thinking) : undefined,
          timestamp: Number(m.timestamp || conv.updatedAt || Date.now()),
        })
      );
      setMessages(loaded);
      setSteps([]);
      showToast(`Opened cloud conversation: ${conv.title}`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Failed to load cloud conversation');
    }
  };

  const handleRenameSession = async (sessionId: string, nextTitle: string) => {
    const clean = nextTitle.replace(/\s+/g, ' ').trim().slice(0, 80);
    if (!clean) {
      showToast('Session title cannot be empty');
      return;
    }
    const prevSnapshot = sessions;
    setSessions((prev) =>
      prev.map((s) =>
        s.id === sessionId ? { ...s, title: clean, customTitle: true, updatedAt: Date.now() } : s
      )
    );
    if (demo) {
      showToast(`Renamed session to "${clean}"`);
      return;
    }
    try {
      await clientRef.current?.send('session:rename', { sessionId, title: clean });
      showToast(`Renamed session to "${clean}"`);
    } catch (err) {
      setSessions(prevSnapshot);
      showToast(err instanceof Error ? err.message : 'Failed to rename session');
    }
  };

  const startTopbarRename = () => {
    if (!activeSession) return;
    setTopbarRenameDraft(activeSession.title || '');
    setRenamingTopbar(true);
  };

  const commitTopbarRename = async () => {
    setRenamingTopbar(false);
    if (!activeSession) return;
    const clean = topbarRenameDraft.replace(/\s+/g, ' ').trim();
    if (!clean || clean === activeSession.title) return;
    await handleRenameSession(activeSession.id, clean);
  };

  const handleBrowseDirs = useCallback(
    async (dirPath?: string, includeFiles = false): Promise<DirBrowseResult | null> => {
      if (demo) {
        const base = (dirPath || currentCwd || '/data/data/com.termux/files/home/projects').replace(/\/+$/, '');
        const parts = base.split('/').filter(Boolean);
        const parent = parts.length > 1 ? `/${parts.slice(0, -1).join('/')}` : '/';
        return {
          cwd: base || '/',
          parent: base === '/' ? null : parent,
          home: '/data/data/com.termux/files/home',
          dirs: [
            { name: 'metrics-collector-service', path: `${base}/metrics-collector-service` },
            { name: 'audio-dsp-engine', path: `${base}/audio-dsp-engine` },
            { name: 'dotfiles', path: `${base}/dotfiles` },
            { name: 'sandbox', path: `${base}/sandbox` },
          ],
          files: includeFiles
            ? [
                { name: 'Cargo.toml', path: `${base}/Cargo.toml` },
                { name: 'README.md', path: `${base}/README.md` },
              ]
            : undefined,
        };
      }
      try {
        const res = await clientRef.current?.send('fs:list_dirs', {
          path: dirPath ?? currentCwd,
          baseCwd: currentCwd || undefined,
          includeFiles,
        });
        if (!res) return null;
        return {
          cwd: String(res.cwd || res.path || dirPath || currentCwd || ''),
          parent: res.parent ? String(res.parent) : null,
          home: res.home ? String(res.home) : undefined,
          dirs: Array.isArray(res.dirs) ? res.dirs : [],
          files: Array.isArray(res.files) ? res.files : undefined,
          error: res.error ? String(res.error) : undefined,
        };
      } catch (err) {
        return {
          cwd: dirPath || currentCwd || '',
          parent: null,
          dirs: [],
          error: err instanceof Error ? err.message : 'Could not list directory',
        };
      }
    },
    [currentCwd, demo]
  );

  const handleChangeDirectory = async (nextPath: string) => {
    const clean = nextPath.trim();
    if (!clean) return;
    if (demo) {
      if (activeSessionId) {
        setSessions((prev) =>
          prev.map((s) => (s.id === activeSessionId ? { ...s, cwd: clean, updatedAt: Date.now() } : s))
        );
      }
      recordRecentCwd(clean);
      showToast(`Working directory: ${clean}`);
      return;
    }
    try {
      const res = await clientRef.current?.send('session:set_cwd', {
        sessionId: activeSessionId || undefined,
        cwd: clean,
        backend: activeBackend,
      });
      const resolvedCwd = String(res?.cwd || clean);
      if (res?.session?.id) {
        setActiveSessionId(res.session.id);
      }
      recordRecentCwd(resolvedCwd);
      showToast(`Changed directory to ${resolvedCwd}`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : 'Could not change directory');
    }
  };

  const runBridgeCommand = async (
    label: string,
    payload: { kind: 'shell' | 'agy'; command?: string; args?: string[] }
  ) => {
    const cwd = activeSession?.cwd || currentTarget.defaultWorkspace || undefined;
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
      case '/rename': {
        if (!restText) {
          if (activeSession) startTopbarRename();
          else showToast('Usage: /rename <new session title>');
          return;
        }
        if (!activeSessionId) {
          showToast('Start or select a session first');
          return;
        }
        await handleRenameSession(activeSessionId, restText);
        return;
      }
      case '/cd':
      case '/workspace': {
        if (!restText) {
          setTab('chat');
          setWorkspaceOpenNonce((n) => n + 1);
          return;
        }
        await handleChangeDirectory(restText);
        return;
      }
      case '/pwd': {
        showToast(currentCwd || '(default workspace)');
        return;
      }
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
        setThemeMode((m) => nextTheme(m, chezmoiEnabled));
        return;
      case '/tui':
        setTab('tui');
        return;
      case '/shell':
        setTab('shell');
        return;
      case '/edit':
      case '/open': {
        if (restText) openInEditor(restText);
        else setTab('editor');
        return;
      }
      case '/reconnect':
        handleStartTermux();
        return;
      case '/update-bridge':
      case '/termux-setup':
        handleRunTermuxSetup();
        return;
      case '/backend': {
        const b = (rest[0] || '').toLowerCase();
        if (isAgentBackend(b) && agentsFor(activeTargetKind).some((a) => a.id === b)) {
          handleSelectBackend(b);
        } else {
          handleSelectBackend(nextAgent(activeBackend, activeTargetKind));
        }
        return;
      }
      case '/claude': {
        if (activeBackend !== 'claude') handleSelectBackend('claude');
        if (restText) await handleSendPrompt(restText, 'claude');
        return;
      }
      case '/codex': {
        if (activeBackend !== 'codex') handleSelectBackend('codex');
        if (restText) await handleSendPrompt(restText, 'codex');
        return;
      }
      case '/local': {
        if (activeTargetKind !== 'pc') {
          showToast('Local LLM is only available when connected to a PC bridge');
          return;
        }
        if (activeBackend !== 'local') handleSelectBackend('local');
        if (restText) await handleSendPrompt(restText, 'local');
        return;
      }
      case '/cloud': {
        const sub = (rest[0] || 'sync').toLowerCase();
        if (sub === 'save') {
          await handleSaveCloudConversation();
        } else if (sub === 'list') {
          await refreshCloudList();
          setDrawerOpen(true);
        } else if (sub === 'init') {
          await handleRunCloudSync('init', cloudConfig, cloudConfig.activeLocationId, true);
        } else {
          if (!cloudConfig.enabled) {
            showToast('Enable Cloud Conversations in Settings first');
            openSettings('sync');
            return;
          }
          await handleRunCloudSync(sub === 'status' ? 'status' : 'sync', cloudConfig, cloudConfig.activeLocationId, true);
        }
        return;
      }
      case '/model': {
        if (restText) await handleChangeModel(restText);
        else showToast('Usage: /model <id> (or tap the model pill)');
        return;
      }
      case '/mode': {
        if (rest[0]) await handleChangeMode(rest[0]);
        else showToast('Usage: /mode auto|manual|accept-edits|plan');
        return;
      }
      case '/auto':
        await handleChangeMode('auto');
        return;
      case '/accept-edits':
        await handleChangeMode('accept-edits');
        return;
      case '/manual':
        await handleChangeMode('manual');
        return;
      case '/effort': {
        if (rest[0]) await handleChangeEffort(rest[0]);
        else showToast('Usage: /effort low|medium|high|max');
        return;
      }
      case '/rc': {
        const arg = rest[0];
        if (arg && /^https?:/i.test(arg)) {
          handleOpenClaudeRc(arg);
          return;
        }
        const sub = (arg || '').toLowerCase();
        if (sub === 'open' && claudeRc?.url) {
          handleOpenClaudeRc(claudeRc.url);
          return;
        }
        if (sub === 'stop') {
          if (activeTargetKind === 'pc' && claudeRc?.available) handleStopClaudeRc();
          else showToast('Select a PC bridge that supports Claude Remote Control');
        } else {
          if ((!sub || sub === 'start') && activeTargetKind === 'pc' && claudeRc?.available && !claudeRc.running) {
            handleStartClaudeRc();
          }
          openSettings('bridges', 'claude');
        }
        return;
      }
      case '/login': {
        if (activeBackend === 'local') {
          showToast('Local LLM needs no login');
          return;
        }
        openSettings('accounts');
        handleStartAuth(activeBackend);
        return;
      }
      case '/sync': {
        if (!syncConfig.enabled) {
          showToast('Enable Setup Sync in Settings first');
          openSettings('sync');
          return;
        }
        const sub = (rest[0] || 'pull').toLowerCase();
        if (sub === 'branch') {
          const targetBranch = rest[1] || syncConfig.syncPeerBranch || '';
          const rawDir = (rest[2] || 'both').toLowerCase();
          const dir: BranchSyncDirection =
            rawDir === 'pull' || rawDir === 'pull-into-base'
              ? 'pull-into-base'
              : rawDir === 'push' || rawDir === 'push-to-other'
                ? 'push-to-other'
                : 'bidirectional';
          if (!targetBranch) {
            showToast('Usage: /sync branch <branch-name> [pull|push|both]');
            return;
          }
          await handleSyncBranch(targetBranch, dir, syncConfig);
          return;
        }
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
        await handleSendPrompt(trimmed);
    }
  };

  const handleDeleteSession = async (sessionId: string) => {
    const prevSessions = sessions;
    const title = sessions.find((x) => x.id === sessionId)?.title || 'session';
    setSessions((prev) => prev.filter((x) => x.id !== sessionId));
    if (sessionId === activeSessionId) {
      setActiveSessionId('');
      setMessages([]);
      setSteps([]);
    }
    if (demo) {
      showToast(`Deleted "${title}"`);
      return;
    }
    try {
      await clientRef.current?.send('session:delete', { sessionId });
      showToast(`Deleted "${title}"`);
    } catch (err) {
      setSessions(prevSessions);
      showToast(err instanceof Error ? err.message : 'Could not delete session');
    }
  };

  const handleToggleHideUrl = (targetId: string) => {
    setTargets((prev) => {
      const next = prev.map((t) => (t.id === targetId ? { ...t, hideUrl: !t.hideUrl } : t));
      try {
        localStorage.setItem(STORAGE_TARGETS_V2, JSON.stringify(next));
      } catch {}
      return next;
    });
  };

  const handleCreatePath = async (dir: string, name: string, kind: 'file' | 'dir'): Promise<string> => {
    if (demo) return `${dir.replace(/\/+$/, '')}/${name}`;
    const res = await clientRef.current?.send('fs:create', { dir, name, kind, baseCwd: currentCwd || undefined });
    showToast(`Created ${name}`);
    return String(res?.path || '');
  };

  const handleReadLogs = async (): Promise<{ events: string; terminal: string; terminalEnabled: boolean }> => {
    if (demo) {
      return {
        events: '2026-11-26T15:18:56.706Z [cli] claude --version -> ok in 2140ms (demo)',
        terminal: '',
        terminalEnabled: false,
      };
    }
    const res = await clientRef.current?.send('logs:read');
    return {
      events: String(res?.text || ''),
      terminal: String(res?.terminal || ''),
      terminalEnabled: Boolean(res?.terminalLogEnabled),
    };
  };

  const handleSetTerminalLog = async (enabled: boolean): Promise<boolean> => {
    if (demo) return enabled;
    const res = await clientRef.current?.send('logs:set_terminal', { enabled });
    return Boolean(res?.terminalLogEnabled);
  };

  const openUrl = (url: string) => {
    if (window.AndroidBridge?.openUrl?.(url)) return;
    window.open(url, '_blank', 'noopener,noreferrer');
  };

  const SETUP_LABEL: Record<'agy' | 'claude' | 'codex', string> = {
    agy: 'Antigravity CLI',
    claude: 'Claude Code',
    codex: 'OpenAI Codex CLI',
  };

  /** Installs (or updates) an agent CLI on the bridge; progress streams into setupLogs. */
  const runAgentSetup = (target: 'agy' | 'claude' | 'codex', update = false) => {
    if (demo) {
      showToast(`${update ? 'Updating' : 'Installing'} ${SETUP_LABEL[target]} (demo)`);
      return;
    }
    setSetupStatus('running');
    setSetupLogs(`${update ? 'Updating' : 'Installing'} ${SETUP_LABEL[target]}…\n`);
    clientRef.current
      ?.send(update ? 'setup:update' : `setup:install_${target}`, update ? { target } : {})
      .catch((err) => {
        setSetupStatus('failed');
        showToast(err instanceof Error ? err.message : 'Failed to start setup');
      });
  };

  const handleStartAuth = (backend: 'agy' | 'claude' | 'codex') => {
    if (demo) {
      showToast(`Sign in (${backend}) (demo)`);
      return;
    }
    setAuthRunning(true);
    setAuthBackend(backend);
    setAuthUrl('');
    setAuthUrls({});
    setAuthPrompt(null);
    setAuthLogs(`Starting ${backend} sign-in…\n`);
    clientRef.current?.send('auth:start', { backend }).catch((err) => {
      setAuthRunning(false);
      showToast(err instanceof Error ? err.message : 'Could not start sign-in');
    });
  };

  const handleOpenAuthTui = (backend: 'agy' | 'claude' | 'codex') => {
    setActiveBackend(backend);
    setTab('tui');
    if (backend === 'claude') {
      showToast('Opening Claude Code TUI to sign in…');
      window.setTimeout(() => clientRef.current?.sendTuiInput('/login\r'), 3500);
    } else if (backend === 'codex') {
      showToast('Opening Codex TUI to sign in…');
    } else {
      showToast('Opening Antigravity TUI — follow its sign-in prompt');
    }
  };

  const handleSendAuthInput = async (backend: 'agy' | 'claude' | 'codex', text: string) => {
    const client = clientRef.current;
    if (!client) return false;
    setAuthPrompt(null);
    try {
      await client.send('auth:input', { backend, text: text.trim() });
      return true;
    } catch (err) {
      setAuthPrompt(authPrompt);
      showToast(err instanceof Error ? err.message : 'Could not send sign-in input');
      return false;
    }
  };

  const handleCancelAuth = (backend: 'agy' | 'claude' | 'codex') => {
    setAuthRunning(false);
    setAuthPrompt(null);
    clientRef.current?.send('auth:cancel', { backend }).catch(() => {});
  };

  const handleEnableLan = () => {
    if (demo) return;
    clientRef.current
      ?.send('bridge:enable_lan')
      .then((res) => {
        if (res?.pairing) {
          setPairingInfo(res.pairing as PairingInfo);
          const tok = String(res.pairing.token || '');
          if (tok) {
            setTargets((prev) => {
              const next = prev.map((t) => (t.id === currentTarget.id ? { ...t, token: tok } : t));
              try {
                localStorage.setItem(STORAGE_TARGETS_V2, JSON.stringify(next));
              } catch {}
              return next;
            });
          }
          showToast('LAN hosting enabled — restarting bridge with token…');
        }
      })
      .catch((err) => {
        showToast(err instanceof Error ? err.message : 'Failed to enable LAN hosting');
      });
  };

  const handleStartClaudeRc = () => {
    if (demo) return;
    clientRef.current
      ?.send('claude:rc_start', { cwd: activeSession?.cwd || currentTarget.defaultWorkspace || undefined })
      .then((res) => {
        if (res?.rc) setClaudeRc(res.rc as ClaudeRcStatus);
        showToast('Starting Claude Remote Control on PC…');
      })
      .catch((err) => {
        showToast(err instanceof Error ? err.message : 'Could not start claude rc');
      });
  };

  const handleOpenClaudeRc = (rawUrl: string) => {
    try {
      const url = new URL(rawUrl.trim());
      if (
        url.origin === 'https://claude.ai' &&
        !url.username &&
        !url.password &&
        (url.pathname === '/code' || url.pathname.startsWith('/code/'))
      ) {
        openUrl(url.href);
        return true;
      }
    } catch {}
    showToast('Paste the https://claude.ai/code link from Claude Code');
    return false;
  };

  const handleStopClaudeRc = () => {
    if (demo) return;
    clientRef.current
      ?.send('claude:rc_stop')
      .then((res) => {
        if (res?.rc) setClaudeRc(res.rc as ClaudeRcStatus);
        showToast('Stopped Claude Remote Control');
      })
      .catch(() => {});
  };

  const handleCopyText = (text: string, label: string) => {
    if (window.AndroidBridge?.copyToClipboard) {
      window.AndroidBridge.copyToClipboard(text);
      showToast(`Copied ${label}`);
    } else if (navigator.clipboard?.writeText) {
      navigator.clipboard.writeText(text).then(() => showToast(`Copied ${label}`)).catch(() => {});
    }
  };

  const handleStartTermux = () => {
    if (connectionState === 'connected') {
      showToast('Restarting Orbit bridge…');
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

  // First run on a fresh Termux: Orbit pushes its bundled bridge into Termux and opens a
  // Termux session running termux-setup.sh (MainActivity.bootstrapTermux).
  const handleBootstrapTermux = () => {
    const ok = window.AndroidBridge?.bootstrapTermux?.();
    showToast(ok ? 'Setting up Termux: watch it in Termux, then come back and tap Retry' : 'Could not start the Termux setup');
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
        cwd: currentTarget.defaultWorkspace || undefined,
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

  const handleSendPrompt = async (text: string, overrideBackend?: AgentBackend) => {
    const useBackend = overrideBackend || activeBackend;
    const useAgent = AGENTS[useBackend];
    if (!useAgent.implemented) {
      showToast(`${useAgent.name} isn't connected yet`);
      return;
    }
    if (text.startsWith('/model ')) {
      const modelId = text.slice(7).trim();
      if (modelId && activeSessionId && !demo) {
        try {
          await clientRef.current?.send('session:set_model', {
            sessionId: activeSessionId,
            modelId,
            backend: useBackend,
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
      backend: useBackend,
      text: '',
      timestamp: Date.now(),
      streaming: true,
      phase: useAgent.hasLaunchPhase ? 'launching' : 'thinking',
    };
    setMessages((prev) => [...prev, userMsg, placeholder]);
    setIsStreaming(true);

    if (demo) return;

    try {
      const currentSessBackend = activeSession?.backend || 'agy';
      let sid = activeSessionId && currentSessBackend === useBackend ? activeSessionId : '';
      if (!sid) {
        const created = await clientRef.current?.send('session:new', {
          cwd: currentTarget.defaultWorkspace || undefined,
          backend: useBackend,
          mode: modePref,
          model: modelPrefs[useBackend],
          effort: effortPref,
        });
        sid = created?.session?.id || '';
        setActiveSessionId(sid);
      }
      await clientRef.current?.send('session:prompt', {
        sessionId: sid,
        text,
        backend: useBackend,
      });
    } catch (err) {
      setIsStreaming(false);
      const errMsg = err instanceof Error ? err.message : 'Prompt failed';
      setMessages((prev) =>
        prev.map((m, i) =>
          i === prev.length - 1 ? { ...m, streaming: false, phase: undefined, error: errMsg } : m
        )
      );
    }
  };

  const handleOpenFile = useCallback(
    (filePath: string, mode: 'default' | 'editor' | 'visual') => {
      const cwd = activeSession?.cwd || currentTarget.defaultWorkspace || '';
      if (mode === 'visual' || mode === 'editor') {
        openInEditor(filePath, mode === 'visual' ? 'visual' : 'tui');
        return;
      }
      const base = currentTarget.url.replace(/\/+$/, '');
      const params = new URLSearchParams({ path: filePath, cwd });
      if (currentTarget.token) params.set('token', currentTarget.token);
      const downloadUrl = `${base}/api/file?${params.toString()}`;
      const cleanName = filePath.split('#')[0].split(/[\\/]/).pop() || 'file.txt';

      if (window.AndroidBridge?.openRemoteFile) {
        window.AndroidBridge.openRemoteFile(downloadUrl, cleanName, '', currentTarget.token || '');
        showToast(`Opening ${cleanName}…`);
      } else {
        clientRef.current?.send('file:open', { path: filePath, cwd }).catch(() => {
          window.open(downloadUrl, '_blank', 'noopener,noreferrer');
        });
      }
    },
    [activeSession?.cwd, currentTarget, showToast, openInEditor]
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
    cancelled = false,
    answers?: Record<string, string>
  ) => {
    setPendingPermission(null);
    if (demo) {
      showToast(cancelled ? 'Denied tool call' : `Approved (${optionId})`);
      return;
    }
    clientRef.current?.send('permission:respond', { rpcId, optionId, cancelled, answers }).catch(() => {});
  };

  const statusChip = (() => {
    const targetName = currentTarget.label;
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

  // The model each agent will use: the active session's (if it belongs to that agent) or the preference
  const selectedModels = useMemo<Record<AgentBackend, string>>(() => {
    const out = { ...modelPrefs };
    if (activeSession?.model) out[(activeSession.backend || 'agy') as AgentBackend] = activeSession.model;
    return out;
  }, [modelPrefs, activeSession?.model, activeSession?.backend]);

  // agy reports models per ACP session; for the others the bridge's live list is authoritative
  const modelsFor = (b: AgentBackend) =>
    b === 'agy' &&
    activeSession &&
    (activeSession.backend || 'agy') === 'agy' &&
    activeSession.availableModels &&
    activeSession.availableModels.length > 0
      ? activeSession.availableModels
      : modelsByBackend[b].length > 0
        ? modelsByBackend[b]
        : activeSession && (activeSession.backend || 'agy') === b
          ? activeSession.availableModels
          : undefined;

  const toastPresence = usePresentValue(toast);
  const editorLabel =
    editorSource?.kind === 'android' ? editorSource.name : editorSource?.kind === 'bridge' ? editorSource.path : '';

  const activeBackendError: AgyCliError | null =
    activeBackend === 'claude'
      ? claudeError
      : activeBackend === 'codex'
        ? codexError
        : activeBackend === 'local'
          ? localError
          : agyError;

  return (
    <div className="app-shell">
      <canvas className="backdrop" aria-hidden="true" ref={attachBackdrop} />

      <Drawer
        open={drawerOpen}
        onClose={() => setDrawerOpen(false)}
        targets={targets}
        activeTargetId={currentTarget.id}
        activeTargetKind={activeTargetKind}
        activeBackend={activeBackend}
        agentAvailable={agentAvailable}
        selectedModels={selectedModels}
        modelsByBackend={modelsByBackend}
        connectionState={connectionState}
        sessions={sessions}
        activeSessionId={activeSessionId}
        cloudEnabled={cloudConfig.enabled}
        cloudLocations={cloudConfig.locations}
        activeCloudLocationId={cloudConfig.activeLocationId}
        cloudConversations={cloudConversations}
        cloudBusy={cloudBusy}
        themeMode={themeMode}
        chezmoiEnabled={chezmoiEnabled}
        onCycleTheme={() => setThemeMode((m) => nextTheme(m, chezmoiEnabled))}
        onSelectTarget={handleSelectTarget}
        onOpenPhoneLink={() => openSettings('bridges')}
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
        onRenameSession={handleRenameSession}
        onDeleteSession={handleDeleteSession}
        onToggleHideUrl={handleToggleHideUrl}
        onNewSession={handleNewSession}
        onSelectCloudLocation={handleSelectCloudLocation}
        onOpenCloudConversation={handleOpenCloudConversation}
        onSaveCloudConversation={handleSaveCloudConversation}
        onSyncCloud={() => handleRunCloudSync('sync', cloudConfig, cloudConfig.activeLocationId, false)}
        onOpenSettings={(t) => openSettings(t)}
        onStartTermux={handleStartTermux}
        onRunTermuxSetup={handleRunTermuxSetup}
      />

      <div className="main-column">
        <header className="topbar">
          <FxDecor kind="ribbons" />
          <FxDecor kind="edge" className="fx-edge-bottom" />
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
            {renamingTopbar && activeSession ? (
              <form
                className="topbar-rename-form"
                onSubmit={(e) => {
                  e.preventDefault();
                  void commitTopbarRename();
                }}
              >
                <input
                  ref={topbarRenameInputRef}
                  type="text"
                  className="topbar-rename-input"
                  value={topbarRenameDraft}
                  maxLength={80}
                  onChange={(e) => setTopbarRenameDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') {
                      e.preventDefault();
                      setRenamingTopbar(false);
                    }
                  }}
                  aria-label="Session name"
                  placeholder="Session title"
                />
                <button
                  type="submit"
                  className="topbar-rename-action is-save"
                  aria-label="Save session name"
                  title="Save"
                >
                  <CheckIcon size={13} />
                </button>
                <button
                  type="button"
                  className="topbar-rename-action"
                  onClick={() => setRenamingTopbar(false)}
                  aria-label="Cancel rename"
                  title="Cancel"
                >
                  <CloseIcon size={13} />
                </button>
              </form>
            ) : (
              <div className="topbar-title-row">
                <h1
                  className="topbar-title"
                  title={activeSession ? `${activeSession.title} (tap to rename)` : 'New session'}
                  onClick={activeSession ? startTopbarRename : undefined}
                >
                  {activeSession?.title || 'New session'}
                </h1>
                {activeSession && (
                  <button
                    type="button"
                    className="topbar-rename-btn"
                    onClick={startTopbarRename}
                    aria-label="Rename session"
                    title="Rename session"
                  >
                    <PencilIcon size={13} />
                  </button>
                )}
              </div>
            )}
            <div className="topbar-chips">
              <button
                type="button"
                className={`chip ${statusChip.cls}`}
                onClick={() => openSettings('bridges')}
                title="Open settings"
              >
                {activeTargetKind === 'phone' ? <PhoneIcon size={11} /> : <LaptopIcon size={11} />}
                <span className="chip-state">{statusChip.state} · </span>
                <span className="chip-target">{statusChip.target}</span>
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
                onClick={() => handleSelectBackend(nextAgent(activeBackend, activeTargetKind))}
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
              aria-label="Agent TUI"
              className={`seg-btn ${tab === 'tui' ? 'seg-active' : ''}`}
              onClick={() => setTab('tui')}
            >
              <TerminalIcon size={14} />
              <span>TUI</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'editor'}
              aria-label="Editor"
              className={`seg-btn ${tab === 'editor' ? 'seg-active' : ''}`}
              onClick={() => setTab('editor')}
            >
              <CodeIcon size={14} />
              <span>Editor</span>
              {editorSource && <span className="seg-dot" aria-hidden="true" />}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'shell'}
              aria-label="Shell"
              className={`seg-btn ${tab === 'shell' ? 'seg-active' : ''}`}
              onClick={() => setTab('shell')}
            >
              <ShellIcon size={14} />
              <span>Shell</span>
            </button>
          </div>
        </header>

        {tab === 'chat' && (
          <>
            <WorkspaceBar
              currentCwd={currentCwd}
              recentCwds={recentCwds}
              connected={connectionState === 'connected' || Boolean(demo)}
              openNonce={workspaceOpenNonce}
              onChangeDirectory={handleChangeDirectory}
              onBrowseDirs={handleBrowseDirs}
              onCreatePath={handleCreatePath}
            />
            <ChatView
              connectionState={connectionState}
              errorText={errorText}
              agyError={activeBackendError}
              activeTarget={activeTargetKind}
              targetLabel={currentTarget.label}
              activeBackend={activeBackend}
              selectedModel={selectedModels[activeBackend]}
              availableModels={modelsFor(activeBackend)}
              agentUnavailable={connectionState === 'connected' && !agentAvailable[activeBackend]}
              messages={messages}
              steps={steps}
              pendingPermission={pendingPermission}
              isStreaming={isStreaming}
              onRetryConnect={() => clientRef.current?.connect()}
              onDismissAgyError={() => {
                if (activeBackend === 'claude') setClaudeError(null);
                else if (activeBackend === 'codex') setCodexError(null);
                else if (activeBackend === 'local') setLocalError(null);
                else setAgyError(null);
                setSetupLogs('');
              }}
              onRunAgySetup={() => {
                if (activeBackend !== 'local') runAgentSetup(activeBackend);
              }}
              setupRunning={setupRunning}
              setupLogs={setupStatus === 'succeeded' ? undefined : setupLogs}
              onStartTermux={handleStartTermux}
              onBootstrapTermux={window.AndroidBridge?.bootstrapTermux ? handleBootstrapTermux : undefined}
              onCopyText={handleCopyText}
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
              availableModels={modelsFor(activeBackend)}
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
              onSend={(t) => handleSendPrompt(t)}
              onRunCommand={handleExecuteCommand}
              onStop={handleStop}
              onChangeMode={handleChangeMode}
              onChangeEffort={handleChangeEffort}
              onChangeModel={handleChangeModel}
            />
          </>
        )}

        {/* The Visual editor stays mounted while a file is open so unsaved edits survive tab switches */}
        {editorSource && editorMode === 'visual' && (
          <div className="tab-keepalive" style={{ display: tab === 'editor' ? 'contents' : 'none' }}>
            <VisualEditorView
              filePath={editorLabel}
              locationLabel={editorSource.kind === 'android' ? 'Phone file' : currentTarget.label}
              content={visualContent}
              loading={visualLoading}
              saving={visualSaving}
              error={visualError}
              canSave={
                editorSource.kind === 'android'
                  ? editorSource.writable
                  : connectionState === 'connected' || Boolean(demo)
              }
              backend={activeBackend}
              canUseTui={editorSource.kind === 'bridge'}
              onSave={(next) => void saveVisualFile(next)}
              onReload={() => {
                if (editingFile) void loadVisualFile(editingFile);
              }}
              onSwitchToTui={() => setEditorMode('tui')}
              onClose={closeEditor}
            />
          </div>
        )}

        {tab === 'editor' && !editorSource && (
          <EditorHome
            connected={connectionState === 'connected' || Boolean(demo)}
            cwd={currentCwd}
            recentFiles={recentFiles}
            canPickPhoneFile={Boolean(window.AndroidBridge?.pickFile)}
            onBrowse={handleBrowseDirs}
            onCreatePath={handleCreatePath}
            onOpenPath={(p) => openInEditor(p)}
            onPickPhoneFile={() => window.AndroidBridge?.pickFile?.()}
          />
        )}

        {(tab === 'tui' || tab === 'shell' || (tab === 'editor' && editingFile && editorMode === 'tui')) && (
          <TuiView
            demoLines={demo?.tuiLines}
            connected={connectionState === 'connected'}
            backend={activeBackend}
            kind={tab === 'shell' ? 'shell' : tab === 'editor' ? 'editor' : 'agent'}
            editingFile={tab === 'editor' ? editingFile : null}
            activeEditorName={activeEditorName || (editorPref !== 'auto' ? editorPref : editorInfo?.resolved || null)}
            onCloseEditor={closeEditor}
            onSwitchToVisual={() => setEditorMode('visual')}
            onOpenSettings={() => openSettings('editor')}
            onSelectBackend={handleSelectBackend}
            onSendInput={(d) => clientRef.current?.sendTuiInput(d)}
            onResize={handleResizeTui}
            onAttachTerminal={handleAttachTerminal}
            onReconnect={() => connectPty(true)}
          />
        )}
      </div>

      <SettingsSheet
        open={settingsOpen}
        initialTab={settingsTab}
        initialLinkType={settingsLinkType}
        onClose={() => setSettingsOpen(false)}
        targets={targets}
        activeTargetId={currentTarget.id}
        syncConfig={syncConfig}
        cloudConfig={cloudConfig}
        themeMode={themeMode}
        fontMode={fontMode}
        effectsMode={effectsMode}
        onSelectEffects={setEffectsMode}
        chezmoiEnabled={chezmoiEnabled}
        customPalette={customPalette}
        versionInfo={versionInfo}
        connected={connectionState === 'connected'}
        authStatus={authStatus}
        selectedModels={selectedModels}
        authRunning={authRunning}
        authBackend={authBackend}
        authUrl={authUrl}
        authUrls={authUrls}
        authPrompt={authPrompt}
        preferAutoAuthUrl={linkMode === 'local'}
        authLogs={authLogs}
        pairingInfo={pairingInfo}
        claudeRc={claudeRc}
        onOpenClaudeRc={handleOpenClaudeRc}
        editorPref={editorPref}
        editorInfo={editorInfo}
        syncBusy={syncBusy}
        syncLog={syncLog}
        cloudBusy={cloudBusy}
        cloudLog={cloudLog}
        onSaveTargets={handleSaveTargets}
        onSaveEditorPref={handleSaveEditorPref}
        onSaveSyncConfig={handleSaveSyncConfig}
        onSaveCloudConfig={handleSaveCloudConfig}
        onSelectTheme={setThemeMode}
        onSelectFont={setFontMode}
        onSaveCustomPalette={handleSaveCustomPalette}
        onRefreshVersions={() => {
          if (demo) {
            showToast('Versions up to date (demo)');
            return;
          }
          clientRef.current?.send('versions:refresh').catch(() => {});
        }}
        onStartAuth={handleStartAuth}
        onOpenAuthTui={handleOpenAuthTui}
        onSendAuthInput={handleSendAuthInput}
        onCancelAuth={handleCancelAuth}
        onEnableLan={handleEnableLan}
        onStartClaudeRc={handleStartClaudeRc}
        onStopClaudeRc={handleStopClaudeRc}
        onCopyText={handleCopyText}
        onRunSync={(action, cfg) => handleRunSync(action, cfg, false)}
        onSyncBranch={handleSyncBranch}
        onRunCloudSync={(action, cfg, locationId) => handleRunCloudSync(action, cfg, locationId, false)}
        onInitCloudLocation={handleInitCloudLocation}
        onReadLogs={handleReadLogs}
        setupRunning={setupRunning}
        setupLogs={setupLogs}
        onRunAgentSetup={runAgentSetup}
        onSetTerminalLog={handleSetTerminalLog}
        onOpenUrl={openUrl}
      />

      {toastPresence.mounted && (
        <div className="toast" role="status" aria-live="polite" data-presence={toastPresence.state}>
          {toastPresence.value}
        </div>
      )}
    </div>
  );
};
