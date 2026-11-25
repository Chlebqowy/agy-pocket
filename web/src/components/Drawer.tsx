import React from 'react';
import { AgentBackend, BridgeTarget, ConnectionState, SessionMeta, TargetKind } from '../types';
import {
  CloseIcon,
  FolderIcon,
  LaptopIcon,
  PhoneIcon,
  PlusIcon,
  SettingsIcon,
  TerminalIcon,
} from './Icons';

interface DrawerProps {
  open: boolean;
  onClose: () => void;
  targets: Record<TargetKind, BridgeTarget>;
  activeTarget: TargetKind;
  activeBackend: AgentBackend;
  connectionState: ConnectionState;
  sessions: SessionMeta[];
  activeSessionId: string;
  themeMode: 'dark' | 'light';
  onToggleTheme: (mode: 'dark' | 'light') => void;
  onSelectTarget: (t: TargetKind) => void;
  onSelectBackend: (b: AgentBackend) => void;
  onSelectSession: (id: string) => void;
  onNewSession: () => void;
  onOpenSettings: () => void;
  onStartTermux: () => void;
}

function middleTruncate(path: string, max = 38): string {
  if (path.length <= max) return path;
  const keepEnd = Math.floor(max * 0.58);
  const keepStart = max - keepEnd - 1;
  return `${path.slice(0, keepStart)}…${path.slice(-keepEnd)}`;
}

export const Drawer: React.FC<DrawerProps> = ({
  open,
  onClose,
  targets,
  activeTarget,
  activeBackend,
  connectionState,
  sessions,
  activeSessionId,
  themeMode,
  onToggleTheme,
  onSelectTarget,
  onSelectBackend,
  onSelectSession,
  onNewSession,
  onOpenSettings,
  onStartTermux,
}) => {
  return (
    <>
      {open && <div className="drawer-backdrop" onClick={onClose} aria-hidden="true" />}
      <aside className={`drawer ${open ? 'drawer-open' : ''}`} aria-label="Sessions and targets">
        <div className="drawer-head">
          <span className="brand-title">Orbit</span>
          <button
            type="button"
            className="btn-ghost btn-icon drawer-close"
            onClick={onClose}
            aria-label="Close navigation"
          >
            <CloseIcon size={18} />
          </button>
        </div>

        <div className="drawer-section">
          <div className="section-label">Target</div>
          <div className="segmented" role="radiogroup" aria-label="Bridge target">
            <button
              type="button"
              role="radio"
              aria-checked={activeTarget === 'phone'}
              className={`seg-btn ${activeTarget === 'phone' ? 'seg-active' : ''}`}
              onClick={() => onSelectTarget('phone')}
            >
              <PhoneIcon size={14} />
              <span>Phone</span>
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={activeTarget === 'pc'}
              className={`seg-btn ${activeTarget === 'pc' ? 'seg-active' : ''}`}
              onClick={() => onSelectTarget('pc')}
            >
              <LaptopIcon size={14} />
              <span>PC</span>
            </button>
          </div>
          <div className="target-url" title={targets[activeTarget].url}>
            {targets[activeTarget].url}
          </div>

          <div className="section-label">Agent CLI</div>
          <div className="segmented" role="radiogroup" aria-label="Agent CLI">
            <button
              type="button"
              role="radio"
              aria-checked={activeBackend === 'agy'}
              className={`seg-btn ${activeBackend === 'agy' ? 'seg-active' : ''}`}
              onClick={() => onSelectBackend('agy')}
            >
              Antigravity
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={activeBackend === 'claude'}
              className={`seg-btn ${activeBackend === 'claude' ? 'seg-active' : ''}`}
              onClick={() => onSelectBackend('claude')}
            >
              Claude
            </button>
          </div>
        </div>

        <div className="drawer-section drawer-sessions">
          <div className="section-row">
            <span className="section-label">
              Sessions ({sessions.length})
            </span>
            <button
              type="button"
              className="btn-secondary btn-xs"
              onClick={() => {
                onNewSession();
                onClose();
              }}
              disabled={connectionState !== 'connected'}
              title={
                connectionState !== 'connected'
                  ? 'Connect to a bridge first'
                  : `Create a new ${activeBackend === 'claude' ? 'Claude Code' : 'Antigravity'} session`
              }
            >
              <PlusIcon size={13} />
              <span>New</span>
            </button>
          </div>

          {sessions.length === 0 ? (
            <p className="drawer-empty">No sessions yet. Create one to start chatting.</p>
          ) : (
            <ul className="session-list" role="listbox" aria-label="Sessions">
              {sessions.map((s) => {
                const selected = s.id === activeSessionId;
                return (
                  <li key={s.id}>
                    <button
                      type="button"
                      role="option"
                      aria-selected={selected}
                      className={`session-row ${selected ? 'session-selected' : ''}`}
                      onClick={() => {
                        onSelectSession(s.id);
                        onClose();
                      }}
                    >
                      <span className="session-title" title={s.title}>
                        {s.title}
                      </span>
                      <span className="session-path" title={s.cwd}>
                        <FolderIcon size={12} />
                        <span>{middleTruncate(s.cwd)}</span>
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </div>

        <div className="drawer-foot">
          <div className="segmented" role="radiogroup" aria-label="Theme">
            <button
              type="button"
              role="radio"
              aria-checked={themeMode === 'dark'}
              className={`seg-btn ${themeMode === 'dark' ? 'seg-active' : ''}`}
              onClick={() => onToggleTheme('dark')}
            >
              Dark
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={themeMode === 'light'}
              className={`seg-btn ${themeMode === 'light' ? 'seg-active' : ''}`}
              onClick={() => onToggleTheme('light')}
            >
              Light
            </button>
          </div>
          {(activeTarget === 'phone' || connectionState === 'connected') && (
            <button
              type="button"
              className="btn-secondary btn-full"
              onClick={() => {
                onStartTermux();
                onClose();
              }}
            >
              <TerminalIcon size={15} />
              <span>
                {connectionState === 'connected' ? 'Restart bridge' : 'Start Termux bridge'}
              </span>
            </button>
          )}
          <button
            type="button"
            className="btn-ghost btn-full"
            onClick={() => {
              onOpenSettings();
              onClose();
            }}
          >
            <SettingsIcon size={15} />
            <span>Settings</span>
          </button>
        </div>
      </aside>
    </>
  );
};
