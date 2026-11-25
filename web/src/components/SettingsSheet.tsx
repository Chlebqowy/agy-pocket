import React, { useEffect, useState } from 'react';
import { BridgeTarget, CloudConfig, SyncConfig, TargetKind } from '../types';
import { BranchIcon, CloseIcon, GlobeIcon, OrbitIcon, PaletteIcon, PlusIcon } from './Icons';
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
  syncBusy: boolean;
  syncLog: string;
  cloudBusy: boolean;
  cloudLog: string;
  onSaveTargets: (next: BridgeTarget[], selectId?: string) => void;
  onSaveSyncConfig: (next: SyncConfig) => void;
  onSaveCloudConfig: (next: CloudConfig) => void;
  onSelectTheme: (mode: ThemeMode) => void;
  onSaveCustomPalette: (next: CustomPalette) => void;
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
  syncBusy,
  syncLog,
  cloudBusy,
  cloudLog,
  onSaveTargets,
  onSaveSyncConfig,
  onSaveCloudConfig,
  onSelectTheme,
  onSaveCustomPalette,
  onRunSync,
  onRunCloudSync,
}) => {
  const [editingId, setEditingId] = useState<string>(activeTargetId);
  const [draft, setDraft] = useState<BridgeTarget[]>(targets);
  const [syncDraft, setSyncDraft] = useState<SyncConfig>(syncConfig);
  const [cloudDraft, setCloudDraft] = useState<CloudConfig>(cloudConfig);
  const [paletteDraft, setPaletteDraft] = useState<CustomPalette>(customPalette);
  const [urlError, setUrlError] = useState('');

  useEffect(() => {
    if (open) {
      setDraft(targets);
      setSyncDraft(syncConfig);
      setCloudDraft(cloudConfig);
      setPaletteDraft(customPalette);
      setEditingId(activeTargetId);
      setUrlError('');
    }
  }, [open, targets, syncConfig, cloudConfig, customPalette, activeTargetId]);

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

  const addPeer = (kind: TargetKind) => {
    const id = `peer-${kind}-${Date.now().toString(36)}`;
    const count = draft.filter((t) => (t.kind || (t.id === 'phone' ? 'phone' : 'pc')) === kind).length + 1;
    const nextPeer: BridgeTarget = {
      id,
      kind,
      label: kind === 'phone' ? `Phone ${count}` : `PC ${count}`,
      url: 'http://192.168.1.100:8787',
      token: '',
      defaultWorkspace: kind === 'phone' ? '/data/data/com.termux/files/home' : '',
    };
    setDraft((prev) => [...prev, nextPeer]);
    setEditingId(id);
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
    });
    onSaveCloudConfig({
      ...cloudDraft,
      repoUrl: cloudDraft.repoUrl.trim(),
      branch: cloudDraft.branch.trim() || 'main',
    });
    onSaveCustomPalette(paletteDraft);
    onClose();
  };

  const themeOptions: ThemeMode[] = chezmoiEnabled
    ? ['dark', 'light', 'light-color', 'slate', 'custom', 'chezmoi']
    : ['dark', 'light', 'light-color', 'slate', 'custom'];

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

        <div className="settings-section-head tone-read">
          <span className="tool-icon" aria-hidden="true">
            <OrbitIcon size={16} />
          </span>
          <span>
            <span className="settings-section-title">Bridge peers (Phone↔Phone · PC↔PC · Phone↔PC)</span>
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
              ? '(optional on localhost; required for --lan Phone↔Phone)'
              : '(printed by start-pc.ps1 or start-bridge.sh --lan)'}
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

        {!isDefaultPeer && (
          <div>
            <button type="button" className="btn-danger btn-sm" onClick={removeCurrentPeer}>
              Remove peer
            </button>
          </div>
        )}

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
            <span>Sync conversations across Orbit mobile &amp; Orbit Deck PC (private Git repo)</span>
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
                  Branch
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

              <div className="field">
                <label htmlFor="sync-branch" className="field-label">
                  Branch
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

              <label className="checkbox-row checkbox-sub">
                <input
                  type="checkbox"
                  checked={syncDraft.syncGemini}
                  onChange={(e) => setSyncDraft((s) => ({ ...s, syncGemini: e.target.checked }))}
                />
                <span>Also mirror ~/.claude into ~/.gemini</span>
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
