import React, { useEffect, useState } from 'react';
import {
  AgentBackend,
  AuthStatus,
  BridgeTarget,
  ClaudeRcStatus,
  CloudConfig,
  EditorInfo,
  PairingInfo,
  SyncConfig,
  TargetKind,
} from '../types';
import { BranchIcon, CloseIcon, GlobeIcon, OrbitIcon, PaletteIcon, PlusIcon, ShieldIcon, TerminalIcon } from './Icons';
import type { CustomPalette, ThemeMode } from '../App';

interface SettingsSheetProps {
  open: boolean;
  onClose: () => void;
  targets: BridgeTarget[];
  activeTargetId: string;
  syncConfig: SyncConfig;
  cloudConfig: CloudConfig;
  themeMode: ThemeMode;
  chezmoiEnabled: boolean;
  customPalette: CustomPalette;
  connected: boolean;
  authStatus: AuthStatus;
  authRunning: boolean;
  authBackend: AgentBackend | null;
  authUrl: string;
  authLogs: string;
  pairingInfo: PairingInfo | null;
  claudeRc: ClaudeRcStatus | null;
  editorPref: string;
  editorInfo: EditorInfo | null;
  syncBusy: boolean;
  syncLog: string;
  cloudBusy: boolean;
  cloudLog: string;
  onSaveTargets: (next: BridgeTarget[], selectId?: string) => void;
  onSaveEditorPref: (next: string) => void;
  onSaveSyncConfig: (next: SyncConfig) => void;
  onSaveCloudConfig: (next: CloudConfig) => void;
  onSelectTheme: (mode: ThemeMode) => void;
  onSaveCustomPalette: (next: CustomPalette) => void;
  onStartAuth: (backend: 'agy' | 'claude' | 'codex') => void;
  onOpenAuthTui: (backend: 'agy' | 'claude' | 'codex') => void;
  onSendAuthInput: (backend: 'agy' | 'claude' | 'codex', text: string) => void;
  onCancelAuth: (backend: 'agy' | 'claude' | 'codex') => void;
  onEnableLan: () => void;
  onStartClaudeRc: () => void;
  onStopClaudeRc: () => void;
  onCopyText: (text: string, label: string) => void;
  onRunSync: (action: 'pull' | 'push' | 'status', cfg: SyncConfig) => void;
  onRunCloudSync: (action: 'sync' | 'status', cfg: CloudConfig) => void;
}

const THEME_LABELS: Record<ThemeMode, string> = {
  dark: 'Orbit (Dark)',
  light: 'Light',
  'light-color': 'Aurora Light',
  slate: 'Slate (Dark Gray)',
  custom: 'Custom',
  chezmoi: 'Chezmoi',
};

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
      // Plain URL optionally followed by token separated by whitespace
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
  onClose,
  targets,
  activeTargetId,
  syncConfig,
  cloudConfig,
  themeMode,
  chezmoiEnabled,
  customPalette,
  connected,
  authStatus,
  authRunning,
  authBackend,
  authUrl,
  authLogs,
  pairingInfo,
  claudeRc,
  editorPref,
  editorInfo,
  syncBusy,
  syncLog,
  cloudBusy,
  cloudLog,
  onSaveTargets,
  onSaveEditorPref,
  onSaveSyncConfig,
  onSaveCloudConfig,
  onSelectTheme,
  onSaveCustomPalette,
  onStartAuth,
  onOpenAuthTui,
  onSendAuthInput,
  onCancelAuth,
  onEnableLan,
  onStartClaudeRc,
  onStopClaudeRc,
  onCopyText,
  onRunSync,
  onRunCloudSync,
}) => {
  const [editingId, setEditingId] = useState<string>(activeTargetId);
  const [draft, setDraft] = useState<BridgeTarget[]>(targets);
  const [syncDraft, setSyncDraft] = useState<SyncConfig>(syncConfig);
  const [cloudDraft, setCloudDraft] = useState<CloudConfig>(cloudConfig);
  const [paletteDraft, setPaletteDraft] = useState<CustomPalette>(customPalette);
  const [editorDraft, setEditorDraft] = useState<string>(editorPref);
  const [pairInput, setPairInput] = useState('');
  const [authReply, setAuthReply] = useState('');
  const [urlError, setUrlError] = useState('');

  useEffect(() => {
    if (open) {
      setDraft(targets);
      setSyncDraft(syncConfig);
      setCloudDraft(cloudConfig);
      setPaletteDraft(customPalette);
      setEditorDraft(editorPref);
      setEditingId(activeTargetId);
      setUrlError('');
      setPairInput('');
    }
  }, [open, targets, syncConfig, cloudConfig, customPalette, editorPref, activeTargetId]);

  if (!open) return null;

  const current = draft.find((t) => t.id === editingId) || draft[0];
  const currentKind: TargetKind = current.kind || (current.id === 'phone' ? 'phone' : 'pc');
  const isDefaultPeer = current.id === 'phone' || current.id === 'pc';

  const updateField = <K extends keyof BridgeTarget>(field: K, value: BridgeTarget[K]) => {
    if (field === 'url') setUrlError('');
    setDraft((prev) =>
      prev.map((t) => (t.id === current.id ? { ...t, [field]: value } : t))
    );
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
        prev.map((t) =>
          t.id === 'pc' ? { ...t, url: parsed.url!, token: parsed.token ?? t.token } : t
        )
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

  const handleSave = (e: React.FormEvent) => {
    e.preventDefault();
    if (!/^https?:\/\/.+/.test(current.url.trim())) {
      setUrlError('Enter a full URL starting with http:// or https:// (e.g. http://100.64.0.12:8787).');
      return;
    }
    onSaveTargets(draft, editingId);
    onSaveSyncConfig({
      ...syncDraft,
      repoUrl: syncDraft.repoUrl.trim(),
      branch: syncDraft.branch.trim() || 'main',
      geminiBranch: (syncDraft.geminiBranch || 'gemini').trim() || 'gemini',
    });
    onSaveCloudConfig({
      ...cloudDraft,
      repoUrl: cloudDraft.repoUrl.trim(),
      branch: cloudDraft.branch.trim() || 'main',
    });
    onSaveCustomPalette(paletteDraft);
    onSaveEditorPref(editorDraft);
    onClose();
  };

  const themeOptions: ThemeMode[] = chezmoiEnabled
    ? ['dark', 'light', 'light-color', 'slate', 'custom', 'chezmoi']
    : ['dark', 'light', 'light-color', 'slate', 'custom'];

  const authAgents: Array<{ id: 'agy' | 'claude' | 'codex'; name: string }> = [
    { id: 'agy', name: 'Antigravity (agy)' },
    { id: 'claude', name: 'Claude Code' },
    { id: 'codex', name: 'OpenAI Codex' },
  ];

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Settings">
      <form className="modal-sheet" onSubmit={handleSave}>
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
            return (
              <div key={a.id} className="auth-row">
                <div className="auth-row-meta">
                  <span className="auth-row-name">{a.name}</span>
                  <span className={`auth-row-status ${signedIn ? 'is-authed' : ''}`}>
                    {isThisRunning ? 'Signing in…' : signedIn ? 'Signed in' : 'Not signed in'}
                  </span>
                </div>
                <div className="cloud-actions-inline">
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

        {(authRunning || authUrl || authLogs) && (
          <div className="pairing-box">
            {authUrl && (
              <div className="sync-actions">
                <a
                  href={authUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="btn-primary btn-sm"
                >
                  Open sign-in page
                </a>
                <button
                  type="button"
                  className="btn-secondary btn-sm"
                  onClick={() => onCopyText(authUrl, 'Sign-in link')}
                >
                  Copy URL
                </button>
              </div>
            )}
            {authLogs && <pre className="tool-pre sync-log">{authLogs}</pre>}
            {authRunning && authBackend && (authBackend === 'agy' || authBackend === 'claude' || authBackend === 'codex') && (
              <div className="auth-inline-form">
                <input
                  type="text"
                  className="text-input mono-input"
                  value={authReply}
                  onChange={(e) => setAuthReply(e.target.value)}
                  placeholder="Paste auth code (if prompted)…"
                />
                <button
                  type="button"
                  className="btn-secondary btn-sm"
                  onClick={() => {
                    onSendAuthInput(authBackend, authReply);
                    setAuthReply('');
                  }}
                >
                  Send
                </button>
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
            <label htmlFor="pair-paste" className="field-label">
              Quick pair (paste pairing link from another Phone or PC)
            </label>
            <div className="auth-inline-form">
              <input
                id="pair-paste"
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
                currentKind === 'phone' ? '/data/data/com.termux/files/home' : '~/Projects'
              }
            />
          </div>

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
                    <a
                      href={claudeRc.url}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="btn-secondary btn-sm"
                    >
                      Open RC link
                    </a>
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

        <div className="sync-section">
          <div className="settings-section-head tone-web">
            <span className="tool-icon" aria-hidden="true">
              <PaletteIcon size={16} />
            </span>
            <span>
              <span className="settings-section-title">Appearance &amp; Custom theme</span>
            </span>
          </div>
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
        </div>

        <div className="sync-section">
          <div className="settings-section-head tone-exec">
            <span className="tool-icon" aria-hidden="true">
              <GlobeIcon size={16} />
            </span>
            <span>
              <span className="settings-section-title">Global cloud conversations</span>
            </span>
          </div>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={cloudDraft.enabled}
              onChange={(e) => setCloudDraft((c) => ({ ...c, enabled: e.target.checked }))}
            />
            <span>Sync conversations across your Orbit devices &amp; upcoming Orbit Deck PC (private Git repo)</span>
          </label>

          {cloudDraft.enabled && (
            <div className="sync-fields">
              <div className="field">
                <label htmlFor="cloud-repo" className="field-label">
                  Private Git repository URL
                </label>
                <input
                  id="cloud-repo"
                  type="text"
                  className="text-input mono-input"
                  value={cloudDraft.repoUrl}
                  onChange={(e) => setCloudDraft((c) => ({ ...c, repoUrl: e.target.value }))}
                  placeholder="https://github.com/your-user/orbit-cloud-conversations.git"
                />
              </div>

              <div className="field">
                <label htmlFor="cloud-branch" className="field-label">
                  Branch (default: main)
                </label>
                <input
                  id="cloud-branch"
                  type="text"
                  className="text-input mono-input"
                  value={cloudDraft.branch}
                  onChange={(e) => setCloudDraft((c) => ({ ...c, branch: e.target.value }))}
                  placeholder="main"
                />
              </div>

              <label className="checkbox-row checkbox-sub">
                <input
                  type="checkbox"
                  checked={Boolean(cloudDraft.autoSync)}
                  onChange={(e) => setCloudDraft((c) => ({ ...c, autoSync: e.target.checked }))}
                />
                <span>Auto-save &amp; sync in background (on startup, after turns, every 5m)</span>
              </label>

              <div className="sync-actions">
                <button
                  type="button"
                  className="btn-secondary btn-sm"
                  disabled={!connected || cloudBusy}
                  onClick={() => {
                    onSaveCloudConfig(cloudDraft);
                    onRunCloudSync('sync', cloudDraft);
                  }}
                >
                  {cloudBusy ? 'Syncing…' : 'Sync now'}
                </button>
                <button
                  type="button"
                  className="btn-ghost btn-sm"
                  disabled={!connected || cloudBusy}
                  onClick={() => onRunCloudSync('status', cloudDraft)}
                >
                  Status
                </button>
              </div>

              {cloudLog && <pre className="tool-pre sync-log">{cloudLog}</pre>}
            </div>
          )}
        </div>

        <div className="sync-section">
          <div className="settings-section-head tone-search">
            <span className="tool-icon" aria-hidden="true">
              <BranchIcon size={16} />
            </span>
            <span>
              <span className="settings-section-title">Config sync</span>
            </span>
          </div>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={syncDraft.enabled}
              onChange={(e) => setSyncDraft((s) => ({ ...s, enabled: e.target.checked }))}
            />
            <span>Sync .claude &amp; .gemini setup with Git (optional)</span>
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
                  placeholder="https://github.com/your-user/claude-setup.git"
                />
              </div>

              <div className="custom-color-grid">
                <div className="field">
                  <label htmlFor="sync-branch" className="field-label">
                    .claude branch
                  </label>
                  <input
                    id="sync-branch"
                    type="text"
                    className="text-input mono-input"
                    value={syncDraft.branch}
                    onChange={(e) => setSyncDraft((s) => ({ ...s, branch: e.target.value }))}
                    placeholder="main"
                  />
                </div>
                <div className="field">
                  <label htmlFor="sync-gemini-branch" className="field-label">
                    .gemini branch (forked)
                  </label>
                  <input
                    id="sync-gemini-branch"
                    type="text"
                    className="text-input mono-input"
                    value={syncDraft.geminiBranch || 'gemini'}
                    onChange={(e) => setSyncDraft((s) => ({ ...s, geminiBranch: e.target.value }))}
                    placeholder="gemini"
                  />
                </div>
              </div>

              <label className="checkbox-row checkbox-sub">
                <input
                  type="checkbox"
                  checked={syncDraft.syncGemini}
                  onChange={(e) => setSyncDraft((s) => ({ ...s, syncGemini: e.target.checked }))}
                />
                <span>Sync ~/.gemini on its forked branch &amp; mirror ~/.claude → ~/.gemini</span>
              </label>

              <label className="checkbox-row checkbox-sub">
                <input
                  type="checkbox"
                  checked={Boolean(syncDraft.autoSync)}
                  onChange={(e) => setSyncDraft((s) => ({ ...s, autoSync: e.target.checked }))}
                />
                <span>Auto-sync .claude &amp; .gemini in background (startup + every 5m)</span>
              </label>

              <div className="sync-actions">
                <button
                  type="button"
                  className="btn-secondary btn-sm"
                  disabled={!connected || syncBusy}
                  onClick={() => {
                    onSaveSyncConfig(syncDraft);
                    onRunSync('pull', syncDraft);
                  }}
                >
                  {syncBusy ? 'Syncing…' : 'Pull & Apply'}
                </button>
                <button
                  type="button"
                  className="btn-secondary btn-sm"
                  disabled={!connected || syncBusy}
                  onClick={() => {
                    onSaveSyncConfig(syncDraft);
                    onRunSync('push', syncDraft);
                  }}
                >
                  Commit &amp; Push
                </button>
                <button
                  type="button"
                  className="btn-ghost btn-sm"
                  disabled={!connected || syncBusy}
                  onClick={() => onRunSync('status', syncDraft)}
                >
                  Status
                </button>
              </div>

              {syncLog && <pre className="tool-pre sync-log">{syncLog}</pre>}
            </div>
          )}
        </div>

        <div className="modal-actions">
          <button type="submit" className="btn-primary">
            Save settings
          </button>
          <button type="button" className="btn-secondary" onClick={onClose}>
            Cancel
          </button>
        </div>
      </form>
    </div>
  );
};
