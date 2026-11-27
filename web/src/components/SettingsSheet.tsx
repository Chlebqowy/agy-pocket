import React, { useEffect, useState } from 'react';
import {
  AgentBackend,
  AuthStatus,
  BranchSyncDirection,
  BridgeTarget,
  ClaudeRcStatus,
  CloudConfig,
  CloudLocation,
  EditorInfo,
  EffectsMode,
  FontMode,
  PairingInfo,
  SetupSyncAgent,
  SetupSyncTarget,
  SyncConfig,
  SystemVersionInfo,
  TargetKind,
} from '../types';
import {
  AlertIcon,
  BranchIcon,
  CheckIcon,
  CloseIcon,
  GlobeIcon,
  OrbitIcon,
  PaletteIcon,
  PlusIcon,
  RefreshIcon,
  ShieldIcon,
  TerminalIcon,
} from './Icons';
import { describeSelectedModel } from '../agents';
import { usePresence } from '../hooks/usePresence';
import type { CustomPalette, ThemeMode } from '../App';

export type SettingsTab = 'accounts' | 'bridges' | 'editor' | 'look' | 'sync' | 'about';
export type BridgeLinkType = 'bridge' | 'claude';

const SETTINGS_TABS: Array<{ id: SettingsTab; label: string }> = [
  { id: 'accounts', label: 'Accounts' },
  { id: 'bridges', label: 'Bridges' },
  { id: 'editor', label: 'Editor' },
  { id: 'look', label: 'Look' },
  { id: 'sync', label: 'Sync' },
  { id: 'about', label: 'About' },
];

interface SettingsSheetProps {
  /** Tab to show when the sheet opens (links into Settings pick the relevant one) */
  initialTab?: SettingsTab;
  initialLinkType?: BridgeLinkType;
  open: boolean;
  onClose: () => void;
  targets: BridgeTarget[];
  activeTargetId: string;
  syncConfig: SyncConfig;
  cloudConfig: CloudConfig;
  themeMode: ThemeMode;
  fontMode?: FontMode;
  effectsMode?: EffectsMode;
  onSelectEffects?: (mode: EffectsMode) => void;
  chezmoiEnabled: boolean;
  customPalette: CustomPalette;
  connected: boolean;
  authStatus: AuthStatus;
  selectedModels?: Partial<Record<AgentBackend, string>>;
  authRunning: boolean;
  authBackend: AgentBackend | null;
  authUrl: string;
  /** Sign-in links by kind: 'auto' finishes via a localhost callback on the bridge host, 'manual' shows a code */
  authUrls?: { auto?: string; manual?: string };
  authPrompt: 'theme' | 'method' | 'code' | 'retry' | null;
  /** The bridge runs on this device, so the localhost-callback link works */
  preferAutoAuthUrl?: boolean;
  authLogs: string;
  pairingInfo: PairingInfo | null;
  claudeRc: ClaudeRcStatus | null;
  onOpenClaudeRc: (url: string) => boolean;
  editorPref: string;
  editorInfo: EditorInfo | null;
  versionInfo?: SystemVersionInfo | null;
  syncBusy: boolean;
  syncLog: string;
  cloudBusy: boolean;
  cloudLog: string;
  onSaveTargets: (next: BridgeTarget[], selectId?: string) => void;
  onSaveEditorPref: (next: string) => void;
  onSaveSyncConfig: (next: SyncConfig) => void;
  onSaveCloudConfig: (next: CloudConfig) => void;
  onSelectTheme: (mode: ThemeMode) => void;
  onSelectFont?: (mode: FontMode) => void;
  onSaveCustomPalette: (next: CustomPalette) => void;
  onRefreshVersions?: () => void;
  onStartAuth: (backend: 'agy' | 'claude' | 'codex') => void;
  onOpenAuthTui: (backend: 'agy' | 'claude' | 'codex') => void;
  onSendAuthInput: (backend: 'agy' | 'claude' | 'codex', text: string) => Promise<boolean>;
  onCancelAuth: (backend: 'agy' | 'claude' | 'codex') => void;
  onEnableLan: () => void;
  onStartClaudeRc: () => void;
  onStopClaudeRc: () => void;
  onCopyText: (text: string, label: string) => void;
  onRunSync: (action: 'pull' | 'push' | 'status', cfg: SyncConfig) => void;
  onSyncBranch?: (otherBranch: string, direction: BranchSyncDirection, cfg: SyncConfig) => void;
  onRunCloudSync: (action: 'sync' | 'status', cfg: CloudConfig, locationId?: string) => void;
  onInitCloudLocation?: (loc: CloudLocation) => void;
  setupRunning?: boolean;
  setupLogs?: string;
  /** Install (update=false) or update an agent CLI on the connected bridge */
  onRunAgentSetup?: (target: 'agy' | 'claude' | 'codex', update?: boolean) => void;
  onReadLogs?: () => Promise<{ events: string; terminal: string; terminalEnabled: boolean }>;
  onSetTerminalLog?: (enabled: boolean) => Promise<boolean>;
  onOpenUrl?: (url: string) => void;
}

const THEME_LABELS: Record<ThemeMode, string> = {
  dark: 'Orbit (Dark)',
  'black-hole': 'Black Hole',
  light: 'Starlight (Light)',
  'light-color': 'Aurora Light',
  slate: 'Slate (Dark Gray)',
  custom: 'Custom',
  chezmoi: 'Chezmoi',
};

const SYNC_AGENTS: Array<{ id: SetupSyncAgent; label: string; dir: string; defaultBranch: string }> = [
  { id: 'claude', label: 'Claude', dir: '~/.claude', defaultBranch: 'main' },
  { id: 'gemini', label: 'Gemini', dir: '~/.gemini', defaultBranch: 'gemini' },
  { id: 'codex', label: 'Codex', dir: '~/.codex', defaultBranch: 'codex' },
];

const VERSION_AGENTS: Array<{ id: AgentBackend; label: string }> = [
  { id: 'agy', label: 'Antigravity (agy)' },
  { id: 'claude', label: 'Claude Code' },
  { id: 'codex', label: 'Codex' },
  { id: 'local', label: 'Local LLM' },
];

function ensureCloudLocations(cfg: CloudConfig): CloudConfig {
  const existing = Array.isArray(cfg.locations) && cfg.locations.length > 0 ? cfg.locations : null;
  const locations: CloudLocation[] = existing
    ? existing.map((l) => ({
        id: l.id || 'primary',
        name: l.name || 'Primary',
        repoUrl: l.repoUrl || '',
        branch: l.branch || 'main',
        localPath: l.localPath || '',
        enabled: l.enabled !== false,
        autoSync: Boolean(l.autoSync),
      }))
    : [
        {
          id: 'primary',
          name: 'Primary',
          repoUrl: cfg.repoUrl || '',
          branch: cfg.branch || 'main',
          localPath: '',
          enabled: true,
          autoSync: Boolean(cfg.autoSync),
        },
      ];
  const activeLocationId =
    cfg.activeLocationId && locations.some((l) => l.id === cfg.activeLocationId)
      ? cfg.activeLocationId
      : locations[0].id;
  const active = locations.find((l) => l.id === activeLocationId) || locations[0];
  return {
    ...cfg,
    locations,
    activeLocationId,
    repoUrl: active.repoUrl,
    branch: active.branch,
    autoSync: active.autoSync,
  };
}

function ensureSyncTargets(cfg: SyncConfig): SyncConfig {
  const baseAgent: SetupSyncAgent = cfg.baseAgent || 'claude';
  const targets: Record<SetupSyncAgent, SetupSyncTarget> = {
    claude: {
      enabled: cfg.targets?.claude?.enabled ?? true,
      branch: cfg.targets?.claude?.branch || cfg.branch || 'main',
    },
    gemini: {
      enabled: cfg.targets?.gemini?.enabled ?? cfg.syncGemini ?? true,
      branch: cfg.targets?.gemini?.branch || cfg.geminiBranch || 'gemini',
    },
    codex: {
      enabled: cfg.targets?.codex?.enabled ?? false,
      branch: cfg.targets?.codex?.branch || 'codex',
    },
  };
  return {
    ...cfg,
    baseAgent,
    targets,
    branch: targets.claude.branch,
    geminiBranch: targets.gemini.branch,
    syncGemini: targets.gemini.enabled,
  };
}

function parsePairingInput(raw: string): Partial<BridgeTarget> | null {
  const s = raw.trim();
  if (!s) return null;
  try {
    if (s.startsWith('orbit://') || s.startsWith('http://') || s.startsWith('https://')) {
      const normalized = s.startsWith('orbit://') ? s.replace(/^orbit:\/\//i, 'https://orbit.local/') : s;
      const u = new URL(normalized);
      const urlParam = u.searchParams.get('url');
      if (urlParam) {
        const kindParam = u.searchParams.get('kind');
        return {
          url: urlParam,
          token: u.searchParams.get('token') || '',
          kind: kindParam === 'phone' ? 'phone' : 'pc',
          label: u.searchParams.get('label') || (kindParam === 'phone' ? 'Linked Phone' : 'Linked PC'),
        };
      }
      const parts = s.split(/\s+/);
      return {
        url: parts[0],
        token: parts[1] || '',
      };
    }
  } catch {}
  return null;
}

export const SettingsSheet: React.FC<SettingsSheetProps> = ({
  open,
  initialTab = 'accounts',
  initialLinkType = 'bridge',
  onClose,
  targets,
  activeTargetId,
  syncConfig,
  cloudConfig,
  themeMode,
  fontMode = 'default',
  effectsMode = 'full',
  onSelectEffects,
  chezmoiEnabled,
  customPalette,
  connected,
  authStatus,
  selectedModels,
  authRunning,
  authBackend,
  authUrl,
  authUrls = {},
  authPrompt,
  preferAutoAuthUrl = false,
  authLogs,
  pairingInfo,
  claudeRc,
  onOpenClaudeRc,
  editorPref,
  editorInfo,
  versionInfo,
  syncBusy,
  syncLog,
  cloudBusy,
  cloudLog,
  onSaveTargets,
  onSaveEditorPref,
  onSaveSyncConfig,
  onSaveCloudConfig,
  onSelectTheme,
  onSelectFont,
  onSaveCustomPalette,
  onRefreshVersions,
  onStartAuth,
  onOpenAuthTui,
  onSendAuthInput,
  onCancelAuth,
  onEnableLan,
  onStartClaudeRc,
  onStopClaudeRc,
  onCopyText,
  onRunSync,
  onSyncBranch,
  onRunCloudSync,
  onInitCloudLocation,
  onReadLogs,
  onSetTerminalLog,
  setupRunning = false,
  setupLogs = '',
  onRunAgentSetup,
  onOpenUrl,
}) => {
  const [editingId, setEditingId] = useState<string>(activeTargetId);
  const [draft, setDraft] = useState<BridgeTarget[]>(targets);
  const [syncDraft, setSyncDraft] = useState<SyncConfig>(() => ensureSyncTargets(syncConfig));
  const [cloudDraft, setCloudDraft] = useState<CloudConfig>(() => ensureCloudLocations(cloudConfig));
  const [paletteDraft, setPaletteDraft] = useState<CustomPalette>(customPalette);
  const [editorDraft, setEditorDraft] = useState<string>(editorPref);
  const [pairInput, setPairInput] = useState('');
  const [claudeRcInput, setClaudeRcInput] = useState('');
  const [linkType, setLinkType] = useState<BridgeLinkType>(initialLinkType);
  const [authReply, setAuthReply] = useState('');
  const [urlError, setUrlError] = useState('');

  const presence = usePresence(open);
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  useEffect(() => {
    if (open) setTab(initialTab);
  }, [open, initialTab]);
  useEffect(() => {
    if (open) setLinkType(initialLinkType);
  }, [open, initialLinkType]);
  const [logs, setLogs] = useState<{ events: string; terminal: string; terminalEnabled: boolean } | null>(null);
  const [logView, setLogView] = useState<'events' | 'terminal' | null>(null);
  const [logBusy, setLogBusy] = useState(false);

  const loadLogs = async (view: 'events' | 'terminal') => {
    if (!onReadLogs) return;
    if (logView === view) {
      setLogView(null);
      return;
    }
    setLogBusy(true);
    try {
      setLogs(await onReadLogs());
      setLogView(view);
    } catch (err) {
      setLogs({ events: err instanceof Error ? err.message : 'Could not read the log', terminal: '', terminalEnabled: false });
      setLogView('events');
    } finally {
      setLogBusy(false);
    }
  };

  useEffect(() => {
    if (open) {
      setDraft(targets);
      setSyncDraft(ensureSyncTargets(syncConfig));
      setCloudDraft(ensureCloudLocations(cloudConfig));
      setPaletteDraft(customPalette);
      setEditorDraft(editorPref);
      setEditingId(activeTargetId);
      setUrlError('');
      setPairInput('');
    }
  }, [open, targets, syncConfig, cloudConfig, customPalette, editorPref, activeTargetId]);

  if (!presence.mounted) return null;

  const current = draft.find((t) => t.id === editingId) || draft[0];
  const currentKind: TargetKind = current.kind || (current.id === 'phone' ? 'phone' : 'pc');
  const isDefaultPeer = current.id === 'phone' || current.id === 'pc';

  const cloudLocations = cloudDraft.locations || [];
  const activeCloudLoc =
    cloudLocations.find((l) => l.id === cloudDraft.activeLocationId) || cloudLocations[0];

  const syncTargets = syncDraft.targets || ensureSyncTargets(syncDraft).targets!;
  const syncBase: SetupSyncAgent = syncDraft.baseAgent || 'claude';

  const updateField = <K extends keyof BridgeTarget>(field: K, value: BridgeTarget[K]) => {
    if (field === 'url') setUrlError('');
    setDraft((prev) => prev.map((t) => (t.id === current.id ? { ...t, [field]: value } : t)));
  };

  const addPeer = (kind: TargetKind, init?: Partial<BridgeTarget>) => {
    const id = `peer-${kind}-${Date.now().toString(36)}`;
    const count = draft.filter((t) => (t.kind || (t.id === 'phone' ? 'phone' : 'pc')) === kind).length + 1;
    const nextPeer: BridgeTarget = {
      id,
      kind,
      label: init?.label || (kind === 'phone' ? `Phone ${count}` : `PC ${count}`),
      url: init?.url || 'http://192.168.1.100:8787',
      token: init?.token || '',
      defaultWorkspace: init?.defaultWorkspace ?? (kind === 'phone' ? '/data/data/com.termux/files/home' : ''),
    };
    setDraft((prev) => [...prev, nextPeer]);
    setEditingId(id);
    setUrlError('');
  };

  const applyPairing = () => {
    const parsed = parsePairingInput(pairInput);
    if (!parsed || !parsed.url) {
      setUrlError('Paste an orbit://pair?... link or "<url> <token>" line.');
      return;
    }
    const kind: TargetKind = parsed.kind || currentKind;
    if (kind === 'pc' && editingId === 'pc') {
      setDraft((prev) =>
        prev.map((t) => (t.id === 'pc' ? { ...t, url: parsed.url!, token: parsed.token ?? t.token } : t))
      );
    } else {
      addPeer(kind, parsed);
    }
    setPairInput('');
    setUrlError('');
  };

  const removeCurrentPeer = () => {
    if (isDefaultPeer) return;
    const remaining = draft.filter((t) => t.id !== current.id);
    setDraft(remaining);
    setEditingId(remaining[0]?.id || 'phone');
  };

  const updateCloudLocation = <K extends keyof CloudLocation>(field: K, value: CloudLocation[K]) => {
    if (!activeCloudLoc) return;
    setCloudDraft((prev) => {
      const nextLocs = (prev.locations || []).map((l) =>
        l.id === activeCloudLoc.id ? { ...l, [field]: value } : l
      );
      const updated = nextLocs.find((l) => l.id === activeCloudLoc.id) || nextLocs[0];
      return {
        ...prev,
        locations: nextLocs,
        repoUrl: updated.repoUrl,
        branch: updated.branch,
        autoSync: updated.autoSync,
      };
    });
  };

  const addCloudLocation = () => {
    const id = `loc-${Date.now().toString(36)}`;
    const idx = cloudLocations.length + 1;
    const nextLoc: CloudLocation = {
      id,
      name: `Location ${idx}`,
      repoUrl: '',
      branch: 'main',
      localPath: '',
      enabled: true,
      autoSync: false,
    };
    setCloudDraft((prev) => ({
      ...prev,
      locations: [...(prev.locations || []), nextLoc],
      activeLocationId: id,
      repoUrl: nextLoc.repoUrl,
      branch: nextLoc.branch,
      autoSync: nextLoc.autoSync,
    }));
  };

  const removeCloudLocation = () => {
    if (!activeCloudLoc || cloudLocations.length <= 1) return;
    const remaining = cloudLocations.filter((l) => l.id !== activeCloudLoc.id);
    const nextActive = remaining[0];
    setCloudDraft((prev) => ({
      ...prev,
      locations: remaining,
      activeLocationId: nextActive.id,
      repoUrl: nextActive.repoUrl,
      branch: nextActive.branch,
      autoSync: nextActive.autoSync,
    }));
  };

  const selectCloudLocation = (id: string) => {
    const match = cloudLocations.find((l) => l.id === id);
    if (!match) return;
    setCloudDraft((prev) => ({
      ...prev,
      activeLocationId: id,
      repoUrl: match.repoUrl,
      branch: match.branch,
      autoSync: match.autoSync,
    }));
  };

  const buildCleanCloudConfig = (): CloudConfig => {
    const cleanedLocs = (cloudDraft.locations || []).map((l) => ({
      ...l,
      name: l.name.trim() || 'Primary',
      repoUrl: l.repoUrl.trim(),
      branch: l.branch.trim() || 'main',
      localPath: (l.localPath || '').trim(),
    }));
    const active = cleanedLocs.find((l) => l.id === cloudDraft.activeLocationId) || cleanedLocs[0];
    return {
      ...cloudDraft,
      locations: cleanedLocs,
      activeLocationId: active?.id,
      repoUrl: active?.repoUrl || '',
      branch: active?.branch || 'main',
      autoSync: Boolean(active?.autoSync),
    };
  };

  const buildCleanSyncConfig = (): SyncConfig => {
    const cleanedTargets: Record<SetupSyncAgent, SetupSyncTarget> = {
      claude: {
        enabled: syncTargets.claude.enabled,
        branch: syncTargets.claude.branch.trim() || 'main',
      },
      gemini: {
        enabled: syncTargets.gemini.enabled,
        branch: syncTargets.gemini.branch.trim() || 'gemini',
      },
      codex: {
        enabled: syncTargets.codex.enabled,
        branch: syncTargets.codex.branch.trim() || 'codex',
      },
    };
    return {
      ...syncDraft,
      repoUrl: syncDraft.repoUrl.trim(),
      baseAgent: syncBase,
      targets: cleanedTargets,
      branch: cleanedTargets.claude.branch,
      geminiBranch: cleanedTargets.gemini.branch,
      syncGemini: cleanedTargets.gemini.enabled,
      syncPeerBranch: (syncDraft.syncPeerBranch || '').trim(),
    };
  };

  const updateSyncTarget = (agentKey: SetupSyncAgent, patch: Partial<SetupSyncTarget>) => {
    setSyncDraft((prev) => {
      const normalized = ensureSyncTargets(prev);
      const nextTargets = {
        ...normalized.targets!,
        [agentKey]: { ...normalized.targets![agentKey], ...patch },
      };
      return {
        ...normalized,
        targets: nextTargets,
        branch: nextTargets.claude.branch,
        geminiBranch: nextTargets.gemini.branch,
        syncGemini: nextTargets.gemini.enabled,
      };
    });
  };

  const handleSave = (e: React.FormEvent) => {
    e.preventDefault();
    if (!/^https?:\/\/.+/.test(current.url.trim())) {
      setUrlError('Enter a full URL starting with http:// or https:// (e.g. http://100.64.0.12:8787).');
      return;
    }
    onSaveTargets(draft, editingId);
    onSaveSyncConfig(buildCleanSyncConfig());
    onSaveCloudConfig(buildCleanCloudConfig());
    onSaveCustomPalette(paletteDraft);
    onSaveEditorPref(editorDraft);
    onClose();
  };

  const themeOptions: ThemeMode[] = chezmoiEnabled
    ? ['dark', 'black-hole', 'light', 'light-color', 'slate', 'custom', 'chezmoi']
    : ['dark', 'black-hole', 'light', 'light-color', 'slate', 'custom'];

  const authAgents: Array<{ id: 'agy' | 'claude' | 'codex'; name: string }> = [
    { id: 'agy', name: 'Antigravity (agy)' },
    { id: 'claude', name: 'Claude Code' },
    { id: 'codex', name: 'OpenAI Codex' },
  ];

  const isTermuxHost = Boolean(versionInfo?.termuxVersion || versionInfo?.hostKind === 'termux');

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Settings"
      data-presence={presence.state}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <form className="modal-sheet" onSubmit={handleSave}>
        <div className="modal-sheet-top">
          <span className="sheet-handle" aria-hidden="true" />
          <div className="modal-head">
            <h2 className="modal-title">Settings</h2>
            <button
              type="button"
              className="btn-ghost btn-icon"
              onClick={onClose}
              aria-label="Close settings"
            >
              <CloseIcon size={18} />
            </button>
          </div>
          <div className="settings-tabs" role="tablist" aria-label="Settings sections">
            {SETTINGS_TABS.map((t) => (
              <button
                key={t.id}
                type="button"
                role="tab"
                aria-selected={tab === t.id}
                className={`settings-tab ${tab === t.id ? 'is-active' : ''}`}
                onClick={() => setTab(t.id)}
              >
                {t.label}
              </button>
            ))}
          </div>
        </div>

        <div className="modal-sheet-body">
        {tab === 'accounts' && (
        <>
        {/* ---- 1. Agent CLI Auth (handled inside Orbit) ---- */}
        <div className="settings-section-head tone-edit">
          <span className="tool-icon" aria-hidden="true">
            <ShieldIcon size={16} />
          </span>
          <span>
            <span className="settings-section-title">Agent accounts (Sign in)</span>
          </span>
        </div>

        <div className="auth-list">
          {authAgents.map((a) => {
            const signedIn = Boolean(authStatus[a.id]);
            const isThisRunning = authRunning && authBackend === a.id;
            const sel = describeSelectedModel(a.id, selectedModels?.[a.id]);
            const installed = Boolean(versionInfo?.agents?.[a.id]?.installed);
            const cliVersion = versionInfo?.agents?.[a.id]?.version || null;
            return (
              <div key={a.id} className="auth-row">
                <div className="auth-row-meta">
                  <span className="auth-row-name">{a.name}</span>
                  <span className={`auth-row-status ${signedIn ? 'is-authed' : ''}`}>
                    {isThisRunning ? 'Signing in…' : signedIn ? 'Signed in' : 'Not signed in'}
                    {' · '}
                    <span className="auth-row-model">{sel.shortModel}</span>
                  </span>
                  <span className={`auth-row-status ${installed ? '' : 'is-missing'}`}>
                    {installed ? `Installed${cliVersion ? ` · v${cliVersion}` : ''}` : 'Not installed'}
                  </span>
                </div>
                <div className="cloud-actions-inline">
                  {onRunAgentSetup && (
                    <button
                      type="button"
                      className={installed ? 'btn-secondary btn-xs' : 'btn-primary btn-xs'}
                      disabled={!connected || setupRunning}
                      onClick={() => onRunAgentSetup(a.id, installed)}
                      title={installed ? `Update ${a.name} on this bridge` : `Install ${a.name} on this bridge`}
                    >
                      {installed ? 'Update' : 'Install'}
                    </button>
                  )}
                  <button
                    type="button"
                    className="btn-primary btn-xs"
                    disabled={!connected || authRunning}
                    onClick={() => onStartAuth(a.id)}
                  >
                    {signedIn ? 'Re-auth' : 'Sign in'}
                  </button>
                  <button
                    type="button"
                    className="btn-secondary btn-xs"
                    disabled={!connected}
                    onClick={() => {
                      onOpenAuthTui(a.id);
                      onClose();
                    }}
                    title="Open interactive TUI login"
                  >
                    TUI
                  </button>
                </div>
              </div>
            );
          })}
        </div>

        {(setupRunning || setupLogs) && (
          <div className="pairing-box">
            <span className="field-label">{setupRunning ? 'Installing / updating…' : 'Last install / update'}</span>
            <pre className="tool-pre sync-log diag-log">{setupLogs}</pre>
          </div>
        )}

        {(authRunning || authUrl || authLogs) && (
          <div className="pairing-box">
            {authUrl && (() => {
              const primary =
                (preferAutoAuthUrl ? authUrls.auto || authUrls.manual : authUrls.manual || authUrls.auto) || authUrl;
              const secondary = primary === authUrls.auto ? authUrls.manual : authUrls.auto;
              return (
                <>
                  <div className="sync-actions">
                    <button
                      type="button"
                      className="btn-primary btn-sm"
                      onClick={() => (onOpenUrl ? onOpenUrl(primary) : window.open(primary, '_blank', 'noopener'))}
                    >
                      Open sign-in page
                    </button>
                    <button type="button" className="btn-secondary btn-sm" onClick={() => onCopyText(primary, 'Sign-in link')}>
                      Copy link
                    </button>
                    {secondary && (
                      <button
                        type="button"
                        className="btn-ghost btn-sm"
                        onClick={() => (onOpenUrl ? onOpenUrl(secondary) : window.open(secondary, '_blank', 'noopener'))}
                        title={secondary === authUrls.manual ? 'Shows a code to paste below' : 'Finishes automatically on the bridge device'}
                      >
                        {secondary === authUrls.manual ? 'Use a code instead' : 'Auto sign-in link'}
                      </button>
                    )}
                  </div>
                  <p className="field-hint">
                    {primary === authUrls.manual
                      ? 'After signing in, copy the code the page shows and paste it below.'
                      : 'Sign in in the browser; Orbit finishes the login automatically.'}
                  </p>
                </>
              );
            })()}
            {authLogs && <pre className="tool-pre sync-log">{authLogs}</pre>}
            {authRunning &&
              authBackend &&
              (authBackend === 'agy' || authBackend === 'claude' || authBackend === 'codex') && (
                <div className="auth-inline-form">
                  {authBackend === 'claude' && authPrompt && authPrompt !== 'code' && (
                    <button type="button" className="btn-secondary btn-sm" onClick={() => void onSendAuthInput('claude', '')}>
                      {authPrompt === 'theme' ? 'Use default theme' : authPrompt === 'method' ? 'Use Claude subscription' : 'Retry Claude sign-in'}
                    </button>
                  )}
                  {(authBackend !== 'claude' || authPrompt === 'code') && (
                    <>
                      <input
                        type="password"
                        className="text-input mono-input"
                        value={authReply}
                        onChange={(e) => setAuthReply(e.target.value)}
                        aria-label="Authorization code"
                        placeholder="Paste auth code (if prompted)…"
                        autoComplete="off"
                      />
                      <button
                        type="button"
                        className="btn-secondary btn-sm"
                        disabled={!authReply.trim()}
                        onClick={async () => {
                          if (await onSendAuthInput(authBackend, authReply)) setAuthReply('');
                        }}
                      >
                        Send
                      </button>
                    </>
                  )}
                  <button
                    type="button"
                    className="btn-ghost btn-sm"
                    onClick={() => onCancelAuth(authBackend)}
                  >
                    Stop
                  </button>
                </div>
              )}
          </div>
        )}

        </>
        )}

        {tab === 'bridges' && (
        <>
        {/* ---- 2. Bridge Peers & Pairing Auth ---- */}
        <div className="sync-section">
          <div className="settings-section-head tone-read">
            <span className="tool-icon" aria-hidden="true">
              <OrbitIcon size={16} />
            </span>
            <span>
              <span className="settings-section-title">Bridge peers &amp; pairing auth</span>
            </span>
          </div>

          <div className="peer-pills" role="tablist" aria-label="Target configuration">
            {draft.map((t) => (
              <button
                key={t.id}
                type="button"
                role="tab"
                aria-selected={editingId === t.id}
                className={`peer-pill-btn ${editingId === t.id ? 'seg-active' : ''}`}
                onClick={() => setEditingId(t.id)}
              >
                {t.label}
              </button>
            ))}
            <button
              type="button"
              className="peer-pill-btn"
              onClick={() => addPeer('pc')}
              title="Add another PC bridge (PC↔PC or multi-PC)"
            >
              <PlusIcon size={12} /> PC
            </button>
            <button
              type="button"
              className="peer-pill-btn"
              onClick={() => addPeer('phone')}
              title="Add another Phone bridge (Phone↔Phone via --lan)"
            >
              <PlusIcon size={12} /> Phone
            </button>
          </div>

          <div className="field">
            <label className="field-label" htmlFor="bridge-link-type">Link type</label>
            <select
              id="bridge-link-type"
              className="text-input"
              value={linkType}
              onChange={(event) => setLinkType(event.target.value === 'claude' ? 'claude' : 'bridge')}
            >
              <option value="bridge">Orbit bridge</option>
              <option value="claude">Claude Remote Control</option>
            </select>
          </div>

          {linkType === 'bridge' ? (
          <div className="field">
            <label htmlFor="pair-paste" className="field-label">
              Quick pair (paste pairing link from another Phone or PC)
            </label>
            <p id="pc-link-hint" className="field-hint">
              PC linking requires the Sol app or Orbit Dock. Both are unreleased.
            </p>
            <div className="auth-inline-form">
              <input
                id="pair-paste"
                aria-describedby="pc-link-hint"
                type="text"
                className="text-input mono-input"
                value={pairInput}
                onChange={(e) => setPairInput(e.target.value)}
                placeholder="orbit://pair?url=http://...&token=..."
              />
              <button type="button" className="btn-secondary btn-sm" onClick={applyPairing}>
                Apply
              </button>
            </div>
          </div>
          ) : (
          <div className="pairing-box">
            <label className="field-label" htmlFor="claude-rc-link">Claude Remote Control link</label>
            <p className="field-hint">Run /rc in Claude Code on your PC, then paste the session link to join in Claude Code on the web.</p>
            <form
              className="auth-inline-form"
              onSubmit={(event) => {
                event.preventDefault();
                if (onOpenClaudeRc(claudeRcInput)) setClaudeRcInput('');
              }}
            >
              <input
                id="claude-rc-link"
                type="url"
                className="text-input"
                value={claudeRcInput}
                onChange={(event) => setClaudeRcInput(event.target.value)}
                placeholder="https://claude.ai/code/…"
              />
              <button type="submit" className="btn-secondary btn-sm" disabled={!claudeRcInput.trim()}>Join session</button>
            </form>
          </div>
          )}

          {connected && pairingInfo && (
            <div className="pairing-box">
              <span className="field-label">
                Share this device ({pairingInfo.isLan ? 'LAN active' : 'Localhost only'})
              </span>
              {pairingInfo.isLan ? (
                <>
                  <code className="tool-pre">{pairingInfo.primaryUrl}</code>
                  <div className="sync-actions">
                    <button
                      type="button"
                      className="btn-secondary btn-sm"
                      onClick={() => onCopyText(pairingInfo.pairingUri, 'Pairing link')}
                    >
                      Copy pairing link
                    </button>
                    {pairingInfo.token && (
                      <button
                        type="button"
                        className="btn-ghost btn-sm"
                        onClick={() => onCopyText(pairingInfo.token, 'Auth token')}
                      >
                        Copy token
                      </button>
                    )}
                  </div>
                </>
              ) : (
                <div className="sync-actions">
                  <button type="button" className="btn-secondary btn-sm" onClick={onEnableLan}>
                    Enable LAN hosting (auto-generate token)
                  </button>
                </div>
              )}
            </div>
          )}

          {!isDefaultPeer && (
            <div className="field">
              <label htmlFor="target-label" className="field-label">
                Peer name
              </label>
              <input
                id="target-label"
                type="text"
                className="text-input"
                value={current.label}
                onChange={(e) => updateField('label', e.target.value)}
                placeholder="Work PC / Second Phone"
              />
            </div>
          )}

          <div className="field">
            <label htmlFor="target-url" className="field-label">
              Bridge URL
            </label>
            <input
              id="target-url"
              type="url"
              className="text-input"
              value={current.url}
              onChange={(e) => updateField('url', e.target.value)}
              placeholder={
                current.id === 'phone' ? 'http://127.0.0.1:8787' : 'http://100.64.0.12:8787'
              }
            />
            {urlError && <p className="field-error">{urlError}</p>}
          </div>

          <div className="field">
            <label htmlFor="target-token" className="field-label">
              Auth token{' '}
              {current.id === 'phone'
                ? '(optional on localhost; auto-filled via pairing link)'
                : '(printed by start-pc.ps1 or pairing link)'}
            </label>
            <input
              id="target-token"
              type="password"
              className="text-input"
              value={current.token}
              onChange={(e) => updateField('token', e.target.value)}
              placeholder="Paste bearer token"
            />
          </div>

          <div className="field">
            <label htmlFor="target-cwd" className="field-label">
              Default workspace path (optional — uses bridge default if blank)
            </label>
            <input
              id="target-cwd"
              type="text"
              className="text-input mono-input"
              value={current.defaultWorkspace}
              onChange={(e) => updateField('defaultWorkspace', e.target.value)}
              placeholder={
                currentKind === 'phone' ? '/data/data/com.termux/files/home' : '~/projects'
              }
            />
          </div>

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={Boolean(current.hideUrl)}
              onChange={(e) => updateField('hideUrl', e.target.checked)}
            />
            <span>Hide this address in the sidebar (it may be a public IP)</span>
          </label>

          {current.id === 'phone' && (
            <div className="termux-req-box">
              <strong>Termux prerequisites:</strong> Install <strong>Termux from F-Droid</strong> (not Play Store) and run{' '}
              <code>termux-setup-storage</code> for storage access. After initial setup, Orbit automatically updates &amp; restarts Termux setup on every app update.
            </div>
          )}

          {!isDefaultPeer && (
            <div>
              <button type="button" className="btn-danger btn-sm" onClick={removeCurrentPeer}>
                Remove peer
              </button>
            </div>
          )}

          {connected && claudeRc?.available && (
            <div className="pairing-box">
              <span className="field-label">
                Claude Remote Control on PC (<code>claude rc</code>){' '}
                {claudeRc.running ? '· Running' : '· Stopped'}
              </span>
              <div className="sync-actions">
                {claudeRc.running ? (
                  <button type="button" className="btn-danger btn-sm" onClick={onStopClaudeRc}>
                    Stop claude rc
                  </button>
                ) : (
                  <button type="button" className="btn-primary btn-sm" onClick={onStartClaudeRc}>
                    Start claude rc
                  </button>
                )}
                {claudeRc.url && (
                  <>
                    <button
                      type="button"
                      onClick={() => onOpenClaudeRc(claudeRc.url)}
                      className="btn-secondary btn-sm"
                    >
                      Join session
                    </button>
                    <button
                      type="button"
                      className="btn-ghost btn-sm"
                      onClick={() => onCopyText(claudeRc.url, 'Claude RC URL')}
                    >
                      Copy URL
                    </button>
                  </>
                )}
              </div>
              {claudeRc.log && <pre className="tool-pre sync-log">{claudeRc.log}</pre>}
            </div>
          )}
        </div>

        </>
        )}

        {tab === 'editor' && (
        <>
        {/* ---- 3. Terminal Editor ---- */}
        <div className="sync-section">
          <div className="settings-section-head tone-read">
            <span className="tool-icon" aria-hidden="true">
              <TerminalIcon size={16} />
            </span>
            <span>
              <span className="settings-section-title">Terminal editor</span>
              <span className="settings-section-sub">
                {editorInfo
                  ? `Auto resolves to: ${editorInfo.resolved} (${editorInfo.source})`
                  : 'Used when tapping Edit on file cards'}
              </span>
            </span>
          </div>
          <div className="peer-pills" role="radiogroup" aria-label="Preferred terminal editor">
            {['auto', ...(editorInfo?.detected?.length ? editorInfo.detected : ['micro', 'nano', 'nvim', 'vim'])].map(
              (ed) => (
                <button
                  key={ed}
                  type="button"
                  role="radio"
                  aria-checked={editorDraft === ed}
                  className={`peer-pill-btn ${editorDraft === ed ? 'seg-active' : ''}`}
                  onClick={() => {
                    setEditorDraft(ed);
                    onSaveEditorPref(ed);
                  }}
                >
                  {ed === 'auto' ? 'Auto' : ed}
                </button>
              )
            )}
          </div>
          <div className="field">
            <label htmlFor="editor-cmd" className="field-label">
              Custom command (leave as <code>auto</code> to follow Termux <code>$VISUAL</code> / <code>$EDITOR</code>)
            </label>
            <input
              id="editor-cmd"
              type="text"
              className="text-input mono-input"
              value={editorDraft}
              onChange={(e) => setEditorDraft(e.target.value)}
              placeholder="auto (or micro, nano, nvim, vim)"
            />
          </div>
        </div>

        </>
        )}

        {tab === 'look' && (
        <>
        {/* ---- 4. Appearance, Custom Theme & Font ---- */}
        <div className="sync-section">
          <div className="settings-section-head tone-web">
            <span className="tool-icon" aria-hidden="true">
              <PaletteIcon size={16} />
            </span>
            <span>
              <span className="settings-section-title">Appearance &amp; Typography</span>
            </span>
          </div>
          <div className="field">
            <span className="field-label">Color theme</span>
            <div className="peer-pills" role="radiogroup" aria-label="Color theme">
              {themeOptions.map((m) => (
                <button
                  key={m}
                  type="button"
                  role="radio"
                  aria-checked={themeMode === m}
                  className={`peer-pill-btn ${themeMode === m ? 'seg-active' : ''}`}
                  onClick={() => onSelectTheme(m)}
                >
                  {THEME_LABELS[m]}
                </button>
              ))}
            </div>
          </div>

          {themeMode === 'custom' && (
            <div className="custom-color-grid">
              <label className="color-field">
                <span>Background</span>
                <input
                  type="color"
                  value={paletteDraft.bg}
                  onChange={(e) => {
                    const next = { ...paletteDraft, bg: e.target.value };
                    setPaletteDraft(next);
                    onSaveCustomPalette(next);
                  }}
                />
              </label>
              <label className="color-field">
                <span>Surface</span>
                <input
                  type="color"
                  value={paletteDraft.surface}
                  onChange={(e) => {
                    const next = { ...paletteDraft, surface: e.target.value };
                    setPaletteDraft(next);
                    onSaveCustomPalette(next);
                  }}
                />
              </label>
              <label className="color-field">
                <span>Accent</span>
                <input
                  type="color"
                  value={paletteDraft.accent}
                  onChange={(e) => {
                    const next = { ...paletteDraft, accent: e.target.value };
                    setPaletteDraft(next);
                    onSaveCustomPalette(next);
                  }}
                />
              </label>
              <label className="color-field">
                <span>Text</span>
                <input
                  type="color"
                  value={paletteDraft.text}
                  onChange={(e) => {
                    const next = { ...paletteDraft, text: e.target.value };
                    setPaletteDraft(next);
                    onSaveCustomPalette(next);
                  }}
                />
              </label>
            </div>
          )}

          {onSelectFont && (
            <div className="field">
              <span className="field-label">Font</span>
              <div className="segmented font-switch" role="radiogroup" aria-label="Font family">
                <button
                  type="button"
                  role="radio"
                  aria-checked={fontMode === 'default'}
                  className={`seg-btn ${fontMode === 'default' ? 'seg-active' : ''}`}
                  onClick={() => onSelectFont('default')}
                >
                  Orbit (Default)
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={fontMode === 'system'}
                  className={`seg-btn ${fontMode === 'system' ? 'seg-active' : ''}`}
                  onClick={() => onSelectFont('system')}
                >
                  System font
                </button>
              </div>
            </div>
          )}

          {onSelectEffects && (
            <div className="field">
              <span className="field-label">Effects</span>
              <div className="segmented font-switch" role="radiogroup" aria-label="Visual effects">
                <button
                  type="button"
                  role="radio"
                  aria-checked={effectsMode === 'full'}
                  className={`seg-btn ${effectsMode === 'full' ? 'seg-active' : ''}`}
                  onClick={() => onSelectEffects('full')}
                >
                  Full
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={effectsMode === 'fast'}
                  className={`seg-btn ${effectsMode === 'fast' ? 'seg-active' : ''}`}
                  onClick={() => onSelectEffects('fast')}
                >
                  Fast
                </button>
              </div>
              <span className="field-hint">
                {effectsMode === 'full'
                  ? 'Moving blobs, flowing edges and glass blur.'
                  : 'Still decoration and no blur, for smoother scrolling on slower phones.'}
              </span>
            </div>
          )}
        </div>

        </>
        )}

        {tab === 'sync' && (
        <>
        {/* ---- 5. Global Cloud Conversations (Multi-location + Init Repo) ---- */}
        <div className="sync-section">
          <div className="settings-section-head tone-exec">
            <span className="tool-icon" aria-hidden="true">
              <GlobeIcon size={16} />
            </span>
            <span>
              <span className="settings-section-title">Global cloud conversations</span>
              <span className="settings-section-sub">
                Sync chats across devices using one or more private Git locations
              </span>
            </span>
          </div>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={cloudDraft.enabled}
              onChange={(e) => setCloudDraft((c) => ({ ...c, enabled: e.target.checked }))}
            />
            <span>Enable cloud conversation sync</span>
          </label>

          {cloudDraft.enabled && activeCloudLoc && (
            <div className="sync-fields">
              <div className="peer-pills" role="tablist" aria-label="Cloud locations">
                {cloudLocations.map((loc) => (
                  <button
                    key={loc.id}
                    type="button"
                    role="tab"
                    aria-selected={loc.id === activeCloudLoc.id}
                    className={`peer-pill-btn ${loc.id === activeCloudLoc.id ? 'seg-active' : ''}`}
                    onClick={() => selectCloudLocation(loc.id)}
                  >
                    {loc.name || 'Unnamed'}
                  </button>
                ))}
                <button
                  type="button"
                  className="peer-pill-btn"
                  onClick={addCloudLocation}
                  title="Add another cloud location"
                >
                  <PlusIcon size={12} /> Location
                </button>
              </div>

              <div className="pairing-box">
                <div className="custom-color-grid">
                  <div className="field">
                    <label htmlFor="cloud-loc-name" className="field-label">
                      Location name
                    </label>
                    <input
                      id="cloud-loc-name"
                      type="text"
                      className="text-input"
                      value={activeCloudLoc.name}
                      onChange={(e) => updateCloudLocation('name', e.target.value)}
                      placeholder="Primary / Work"
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="cloud-branch" className="field-label">
                      Branch
                    </label>
                    <input
                      id="cloud-branch"
                      type="text"
                      className="text-input mono-input"
                      value={activeCloudLoc.branch}
                      onChange={(e) => updateCloudLocation('branch', e.target.value)}
                      placeholder="main"
                    />
                  </div>
                </div>

                <div className="field">
                  <label htmlFor="cloud-repo" className="field-label">
                    Private Git repository URL
                  </label>
                  <input
                    id="cloud-repo"
                    type="text"
                    className="text-input mono-input"
                    value={activeCloudLoc.repoUrl}
                    onChange={(e) => updateCloudLocation('repoUrl', e.target.value)}
                    placeholder="https://github.com/your-username/orbit-cloud.git"
                  />
                </div>

                <div className="field">
                  <label htmlFor="cloud-local-path" className="field-label">
                    Local folder override (optional — defaults to ~/.orbit-cloud)
                  </label>
                  <input
                    id="cloud-local-path"
                    type="text"
                    className="text-input mono-input"
                    value={activeCloudLoc.localPath || ''}
                    onChange={(e) => updateCloudLocation('localPath', e.target.value)}
                    placeholder="~/.orbit-cloud"
                  />
                </div>

                <label className="checkbox-row checkbox-sub">
                  <input
                    type="checkbox"
                    checked={activeCloudLoc.enabled}
                    onChange={(e) => updateCloudLocation('enabled', e.target.checked)}
                  />
                  <span>Location enabled</span>
                </label>

                <label className="checkbox-row checkbox-sub">
                  <input
                    type="checkbox"
                    checked={Boolean(activeCloudLoc.autoSync)}
                    onChange={(e) => updateCloudLocation('autoSync', e.target.checked)}
                  />
                  <span>Auto-save &amp; sync in background (on startup, after turns, every 5m)</span>
                </label>

                <div className="sync-actions">
                  <button
                    type="button"
                    className="btn-secondary btn-sm"
                    disabled={!connected || cloudBusy}
                    onClick={() => {
                      const clean = buildCleanCloudConfig();
                      onSaveCloudConfig(clean);
                      onRunCloudSync('sync', clean, activeCloudLoc.id);
                    }}
                  >
                    {cloudBusy ? 'Syncing…' : 'Sync now'}
                  </button>
                  <button
                    type="button"
                    className="btn-secondary btn-sm"
                    disabled={!connected || cloudBusy || !onInitCloudLocation}
                    onClick={() => {
                      const clean = buildCleanCloudConfig();
                      onSaveCloudConfig(clean);
                      const targetLoc =
                        clean.locations?.find((l) => l.id === activeCloudLoc.id) || activeCloudLoc;
                      onInitCloudLocation?.(targetLoc);
                    }}
                    title="Initialize git repository, conversations/ folder, and README"
                  >
                    Initialize repo
                  </button>
                  <button
                    type="button"
                    className="btn-ghost btn-sm"
                    disabled={!connected || cloudBusy}
                    onClick={() => onRunCloudSync('status', buildCleanCloudConfig(), activeCloudLoc.id)}
                  >
                    Status
                  </button>
                  {cloudLocations.length > 1 && (
                    <button
                      type="button"
                      className="btn-danger btn-sm"
                      onClick={removeCloudLocation}
                    >
                      Remove
                    </button>
                  )}
                </div>
              </div>

              {cloudLog && <pre className="tool-pre sync-log">{cloudLog}</pre>}
            </div>
          )}
        </div>

        {/* ---- 6. Config Sync (Base Agent + Optional Claude / Gemini / Codex) ---- */}
        <div className="sync-section">
          <div className="settings-section-head tone-search">
            <span className="tool-icon" aria-hidden="true">
              <BranchIcon size={16} />
            </span>
            <span>
              <span className="settings-section-title">Config sync</span>
              <span className="settings-section-sub">
                Choose a base agent config; other enabled agents sync as forks
              </span>
            </span>
          </div>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={syncDraft.enabled}
              onChange={(e) => setSyncDraft((s) => ({ ...s, enabled: e.target.checked }))}
            />
            <span>Sync agent setup directories with Git (optional)</span>
          </label>

          {syncDraft.enabled && (
            <div className="sync-fields">
              <div className="field">
                <label htmlFor="sync-repo" className="field-label">
                  Git repository URL
                </label>
                <input
                  id="sync-repo"
                  type="text"
                  className="text-input mono-input"
                  value={syncDraft.repoUrl}
                  onChange={(e) => setSyncDraft((s) => ({ ...s, repoUrl: e.target.value }))}
                  placeholder="https://github.com/your-username/agent-setup.git"
                />
              </div>

              <div className="field">
                <span className="field-label">Base config agent</span>
                <div className="segmented font-switch" role="radiogroup" aria-label="Base config agent">
                  {SYNC_AGENTS.map((ag) => (
                    <button
                      key={ag.id}
                      type="button"
                      role="radio"
                      aria-checked={syncBase === ag.id}
                      className={`seg-btn ${syncBase === ag.id ? 'seg-active' : ''}`}
                      onClick={() => {
                        setSyncDraft((prev) => {
                          const norm = ensureSyncTargets(prev);
                          return {
                            ...norm,
                            baseAgent: ag.id,
                            targets: {
                              ...norm.targets!,
                              [ag.id]: { ...norm.targets![ag.id], enabled: true },
                            },
                          };
                        });
                      }}
                    >
                      {ag.label}
                    </button>
                  ))}
                </div>
                <span className="field-hint">
                  The base agent owns the primary config; other enabled agents sync as branches/forks. Leave unused agents unchecked to skip them cleanly.
                </span>
              </div>

              <div className="sync-targets-list">
                {SYNC_AGENTS.map((ag) => {
                  const cfg = syncTargets[ag.id];
                  const isBase = syncBase === ag.id;
                  return (
                    <div
                      key={ag.id}
                      className={`sync-target-row ${cfg.enabled ? 'is-enabled' : 'is-disabled'}`}
                    >
                      <div className="sync-target-head">
                        <label className="checkbox-row sync-target-check">
                          <input
                            type="checkbox"
                            checked={cfg.enabled}
                            onChange={(e) => updateSyncTarget(ag.id, { enabled: e.target.checked })}
                          />
                          <span>
                            <strong>{ag.label}</strong>{' '}
                            <code className="sync-target-dir">{ag.dir}</code>
                          </span>
                        </label>
                        <span className={`sync-role-chip ${isBase ? 'is-base' : ''}`}>
                          {isBase ? 'Base' : cfg.enabled ? 'Fork' : 'Skipped'}
                        </span>
                      </div>
                      {cfg.enabled && (
                        <input
                          type="text"
                          className="text-input sync-branch-input"
                          value={cfg.branch}
                          onChange={(e) => updateSyncTarget(ag.id, { branch: e.target.value })}
                          placeholder={ag.defaultBranch}
                          aria-label={`${ag.label} branch`}
                        />
                      )}
                    </div>
                  );
                })}
              </div>

              <label className="checkbox-row checkbox-sub">
                <input
                  type="checkbox"
                  checked={Boolean(syncDraft.autoSync)}
                  onChange={(e) => setSyncDraft((s) => ({ ...s, autoSync: e.target.checked }))}
                />
                <span>Auto-sync enabled configs in background (startup + every 5m)</span>
              </label>

              <div className="sync-actions">
                <button
                  type="button"
                  className="btn-secondary btn-sm"
                  disabled={!connected || syncBusy}
                  onClick={() => {
                    const clean = buildCleanSyncConfig();
                    onSaveSyncConfig(clean);
                    onRunSync('pull', clean);
                  }}
                >
                  {syncBusy ? 'Syncing…' : 'Pull & Apply'}
                </button>
                <button
                  type="button"
                  className="btn-secondary btn-sm"
                  disabled={!connected || syncBusy}
                  onClick={() => {
                    const clean = buildCleanSyncConfig();
                    onSaveSyncConfig(clean);
                    onRunSync('push', clean);
                  }}
                >
                  Commit &amp; Push
                </button>
                <button
                  type="button"
                  className="btn-ghost btn-sm"
                  disabled={!connected || syncBusy}
                  onClick={() => onRunSync('status', buildCleanSyncConfig())}
                >
                  Status
                </button>
              </div>

              {onSyncBranch && (
                <div className="pairing-box">
                  <div className="field">
                    <label htmlFor="sync-peer-branch" className="field-label">
                      Sync base branch (<code>{syncTargets[syncBase].branch || 'main'}</code>) with another branch
                    </label>
                    <input
                      id="sync-peer-branch"
                      type="text"
                      className="text-input"
                      value={syncDraft.syncPeerBranch || ''}
                      onChange={(e) =>
                        setSyncDraft((s) => ({ ...s, syncPeerBranch: e.target.value }))
                      }
                      placeholder="e.g. main-laptop, main-phone"
                    />
                  </div>
                  <div className="sync-actions">
                    <button
                      type="button"
                      className="btn-secondary btn-sm"
                      disabled={!connected || syncBusy || !(syncDraft.syncPeerBranch || '').trim()}
                      title={
                        !(syncDraft.syncPeerBranch || '').trim()
                          ? 'Enter another branch name first'
                          : 'Merge the other branch into the base branch'
                      }
                      onClick={() => {
                        const clean = buildCleanSyncConfig();
                        onSaveSyncConfig(clean);
                        onSyncBranch(clean.syncPeerBranch || '', 'pull-into-base', clean);
                      }}
                    >
                      Merge into base
                    </button>
                    <button
                      type="button"
                      className="btn-secondary btn-sm"
                      disabled={!connected || syncBusy || !(syncDraft.syncPeerBranch || '').trim()}
                      title={
                        !(syncDraft.syncPeerBranch || '').trim()
                          ? 'Enter another branch name first'
                          : 'Merge the base branch into the other branch'
                      }
                      onClick={() => {
                        const clean = buildCleanSyncConfig();
                        onSaveSyncConfig(clean);
                        onSyncBranch(clean.syncPeerBranch || '', 'push-to-other', clean);
                      }}
                    >
                      Sync to branch
                    </button>
                    <button
                      type="button"
                      className="btn-ghost btn-sm"
                      disabled={!connected || syncBusy || !(syncDraft.syncPeerBranch || '').trim()}
                      title={
                        !(syncDraft.syncPeerBranch || '').trim()
                          ? 'Enter another branch name first'
                          : 'Bidirectional sync between base and other branch'
                      }
                      onClick={() => {
                        const clean = buildCleanSyncConfig();
                        onSaveSyncConfig(clean);
                        onSyncBranch(clean.syncPeerBranch || '', 'bidirectional', clean);
                      }}
                    >
                      Two-way sync
                    </button>
                  </div>
                </div>
              )}

              {syncLog && <pre className="tool-pre sync-log">{syncLog}</pre>}
            </div>
          )}
        </div>

        </>
        )}

        {tab !== 'accounts' && tab !== 'about' && (
        <div className="modal-actions">
          <button type="submit" className="btn-primary">
            Save settings
          </button>
          <button type="button" className="btn-secondary" onClick={onClose}>
            Cancel
          </button>
        </div>

        )}

        {tab === 'about' && (
        <>
        {onReadLogs && (
          <div className="sync-section">
            <div className="settings-section-head tone-search">
              <span className="tool-icon" aria-hidden="true">
                <TerminalIcon size={16} />
              </span>
              <span>
                <span className="settings-section-title">Diagnostics</span>
              </span>
            </div>
            <p className="field-hint">
              The event log records agent CLI checks, installs, sign-ins and crashes. The terminal log (off by
              default) records what the TUI, editor and shell tabs printed.
            </p>
            {onSetTerminalLog && (
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={Boolean(logs?.terminalEnabled)}
                  disabled={!connected}
                  onChange={async (e) => {
                    const enabled = await onSetTerminalLog(e.target.checked);
                    setLogs((l) => ({ events: l?.events || '', terminal: l?.terminal || '', terminalEnabled: enabled }));
                  }}
                />
                <span>Record terminal sessions to a separate log</span>
              </label>
            )}
            <div className="sync-actions">
              <button
                type="button"
                className={`btn-sm ${logView === 'events' ? 'btn-primary' : 'btn-secondary'}`}
                aria-pressed={logView === 'events'}
                disabled={!connected || logBusy}
                onClick={() => void loadLogs('events')}
              >
                Event log
              </button>
              <button
                type="button"
                className={`btn-sm ${logView === 'terminal' ? 'btn-primary' : 'btn-secondary'}`}
                aria-pressed={logView === 'terminal'}
                disabled={!connected || logBusy}
                onClick={() => void loadLogs('terminal')}
              >
                Terminal log
              </button>
              {logView && logs && (
                <button
                  type="button"
                  className="btn-ghost btn-sm"
                  onClick={() => onCopyText(logView === 'events' ? logs.events : logs.terminal, `${logView === 'events' ? 'event' : 'terminal'} log`)}
                >
                  Copy
                </button>
              )}
            </div>
            {logView && logs && (
              <pre className="tool-pre sync-log diag-log">
                {(logView === 'events' ? logs.events : logs.terminal) ||
                  (logView === 'terminal' && !logs.terminalEnabled
                    ? 'Terminal logging is off. Turn it on above, then use a terminal tab.'
                    : '(empty)')}
              </pre>
            )}
          </div>
        )}

        {/* ---- 7. Version Info Footer ---- */}
        {versionInfo && (
          <footer className="version-footer" aria-label="Version information">
            <div className="version-footer-head">
              <span className="version-footer-title">System &amp; versions</span>
              {onRefreshVersions && (
                <button
                  type="button"
                  className="btn-ghost btn-xs version-refresh-btn"
                  disabled={!connected}
                  onClick={onRefreshVersions}
                  title="Refresh detected CLI and setup versions"
                >
                  <RefreshIcon size={12} />
                  <span>Refresh</span>
                </button>
              )}
            </div>

            <div className="version-core-grid">
              <div className="version-kv">
                <span className="version-k">Orbit app</span>
                <span className="version-v tabular-meta">
                  v{versionInfo.appVersion}
                  {versionInfo.appBuildTag && (
                    <span className="version-tag">{versionInfo.appBuildTag}</span>
                  )}
                </span>
              </div>
              <div className="version-kv">
                <span className="version-k">Bridge</span>
                <span className="version-v tabular-meta">
                  {versionInfo.bridgeVersion ? `v${versionInfo.bridgeVersion}` : 'Offline'}
                  {versionInfo.bridgeBuildTag &&
                    versionInfo.bridgeBuildTag !== versionInfo.bridgeVersion && (
                      <span className="version-tag">{versionInfo.bridgeBuildTag}</span>
                    )}
                </span>
              </div>
              <div className="version-kv">
                <span className="version-k">{isTermuxHost ? 'Termux setup' : 'Host runtime'}</span>
                <span className="version-v tabular-meta">
                  {isTermuxHost
                    ? [
                        versionInfo.termuxVersion ? `Termux ${versionInfo.termuxVersion}` : 'Termux',
                        versionInfo.termuxSetupVersion ? `setup ${versionInfo.termuxSetupVersion}` : null,
                      ]
                        .filter(Boolean)
                        .join(' · ')
                    : [
                        versionInfo.termuxSetupVersion || versionInfo.hostKind || 'PC',
                        versionInfo.nodeVersion ? `Node ${versionInfo.nodeVersion.replace(/^v/, '')}` : null,
                      ]
                        .filter(Boolean)
                        .join(' · ')}
                </span>
              </div>
              {versionInfo.editors?.micro && (
                <div className="version-kv">
                  <span className="version-k">Micro editor</span>
                  <span className="version-v tabular-meta">{versionInfo.editors.micro}</span>
                </div>
              )}
            </div>

            <div className="version-agents-label">Agent TUIs</div>
            <div className="version-agents-grid">
              {VERSION_AGENTS.map((ag) => {
                const info = versionInfo.agents?.[ag.id];
                const installed = Boolean(info?.installed);
                return (
                  <div
                    key={ag.id}
                    className={`version-agent-pill ${installed ? 'is-installed' : 'is-missing'}`}
                  >
                    <span className="version-agent-name">{ag.label}</span>
                    <span className="version-agent-ver tabular-meta">
                      {installed ? (
                        <>
                          <CheckIcon size={11} />
                          <span>{info?.version || 'Installed'}</span>
                        </>
                      ) : (
                        <>
                          <AlertIcon size={11} />
                          <span>Not installed</span>
                        </>
                      )}
                    </span>
                  </div>
                );
              })}
            </div>
          </footer>
        )}
        </>
        )}
        </div>
      </form>
    </div>
  );
};
