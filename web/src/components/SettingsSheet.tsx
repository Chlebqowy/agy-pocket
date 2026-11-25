import React, { useEffect, useState } from 'react';
import { BridgeTarget, SyncConfig, TargetKind } from '../types';
import { BranchIcon, CloseIcon, OrbitIcon } from './Icons';

interface SettingsSheetProps {
  open: boolean;
  onClose: () => void;
  targets: Record<TargetKind, BridgeTarget>;
  activeTarget: TargetKind;
  syncConfig: SyncConfig;
  connected: boolean;
  syncBusy: boolean;
  syncLog: string;
  onSaveTargets: (next: Record<TargetKind, BridgeTarget>) => void;
  onSaveSyncConfig: (next: SyncConfig) => void;
  onRunSync: (action: 'pull' | 'push' | 'status', cfg: SyncConfig) => void;
}

export const SettingsSheet: React.FC<SettingsSheetProps> = ({
  open,
  onClose,
  targets,
  activeTarget,
  syncConfig,
  connected,
  syncBusy,
  syncLog,
  onSaveTargets,
  onSaveSyncConfig,
  onRunSync,
}) => {
  const [editing, setEditing] = useState<TargetKind>(activeTarget);
  const [draft, setDraft] = useState<Record<TargetKind, BridgeTarget>>(targets);
  const [syncDraft, setSyncDraft] = useState<SyncConfig>(syncConfig);
  const [urlError, setUrlError] = useState('');

  useEffect(() => {
    if (open) {
      setDraft(targets);
      setSyncDraft(syncConfig);
      setEditing(activeTarget);
      setUrlError('');
    }
  }, [open, targets, syncConfig, activeTarget]);

  if (!open) return null;

  const current = draft[editing];

  const updateField = (field: keyof BridgeTarget, value: string) => {
    if (field === 'url') setUrlError('');
    setDraft((prev) => ({
      ...prev,
      [editing]: { ...prev[editing], [field]: value },
    }));
  };

  const handleSave = (e: React.FormEvent) => {
    e.preventDefault();
    if (!/^https?:\/\/.+/.test(current.url.trim())) {
      setUrlError('Enter a full URL starting with http:// or https:// (e.g. http://100.64.0.12:8787).');
      return;
    }
    onSaveTargets(draft);
    onSaveSyncConfig({
      ...syncDraft,
      repoUrl: syncDraft.repoUrl.trim(),
      branch: syncDraft.branch.trim() || 'main',
    });
    onClose();
  };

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
            <span className="settings-section-title">Bridge connection</span>
            <span className="settings-section-sub">Where Orbit sends prompts</span>
          </span>
        </div>

        <div className="segmented" role="tablist" aria-label="Target configuration">
          <button
            type="button"
            role="tab"
            aria-selected={editing === 'phone'}
            className={`seg-btn ${editing === 'phone' ? 'seg-active' : ''}`}
            onClick={() => setEditing('phone')}
          >
            Phone (Termux)
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={editing === 'pc'}
            className={`seg-btn ${editing === 'pc' ? 'seg-active' : ''}`}
            onClick={() => setEditing('pc')}
          >
            PC (LAN / Tailscale)
          </button>
        </div>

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
              editing === 'phone' ? 'http://127.0.0.1:8787' : 'http://100.64.0.12:8787'
            }
          />
          {urlError && <p className="field-error">{urlError}</p>}
        </div>

        <div className="field">
          <label htmlFor="target-token" className="field-label">
            Auth token {editing === 'phone' ? '(optional on localhost)' : '(printed by start-pc.ps1)'}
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
            Default workspace path
          </label>
          <input
            id="target-cwd"
            type="text"
            className="text-input mono-input"
            value={current.defaultWorkspace}
            onChange={(e) => updateField('defaultWorkspace', e.target.value)}
            placeholder={editing === 'phone' ? '/data/data/com.termux/files/home' : 'C:\\Users\\Chlebqowy\\Projects'}
          />
        </div>

        <div className="sync-section">
          <div className="settings-section-head tone-search">
            <span className="tool-icon" aria-hidden="true">
              <BranchIcon size={16} />
            </span>
            <span>
              <span className="settings-section-title">Config sync</span>
              <span className="settings-section-sub">Keep agent setup in a Git repo</span>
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
                  placeholder="https://github.com/Chlebqowy/claude-setup.git"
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
                <span>Also mirror ~/.claude into ~/.gemini (claude-setup plugin)</span>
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
