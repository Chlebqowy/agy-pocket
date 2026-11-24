import React, { useState } from 'react';
import { BridgeTarget, TargetKind } from '../types';
import { CloseIcon } from './Icons';

interface SettingsSheetProps {
  open: boolean;
  onClose: () => void;
  targets: Record<TargetKind, BridgeTarget>;
  activeTarget: TargetKind;
  onSaveTargets: (next: Record<TargetKind, BridgeTarget>) => void;
}

export const SettingsSheet: React.FC<SettingsSheetProps> = ({
  open,
  onClose,
  targets,
  activeTarget,
  onSaveTargets,
}) => {
  const [editing, setEditing] = useState<TargetKind>(activeTarget);
  const [draft, setDraft] = useState<Record<TargetKind, BridgeTarget>>(targets);
  const [urlError, setUrlError] = useState('');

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
    onClose();
  };

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Connection settings">
      <form className="modal-sheet" onSubmit={handleSave}>
        <div className="modal-head">
          <h2 className="modal-title">Connection settings</h2>
          <button
            type="button"
            className="btn-ghost btn-icon"
            onClick={onClose}
            aria-label="Close settings"
          >
            <CloseIcon size={18} />
          </button>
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
