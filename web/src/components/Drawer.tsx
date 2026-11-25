import React from 'react';
import { AgentBackend, BridgeTarget, ConnectionState, SessionMeta, TargetKind } from '../types';
import {
  CloseIcon,
  FolderIcon,
  LaptopIcon,
  MoonIcon,
  OrbitIcon,
  OrbitMark,
  PaletteIcon,
  PhoneIcon,
  PlusIcon,
  RefreshIcon,
  SettingsIcon,
  SparkIcon,
  SunIcon,
  TerminalIcon,
} from './Icons';

interface DrawerProps {
  open: boolean;
  onClose: () => void;
  targets: Record<TargetKind, BridgeTarget>;
  activeTarget: TargetKind;
  activeBackend: AgentBackend;
  agentAvailable?: Record<AgentBackend, boolean>;
  connectionState: ConnectionState;
  sessions: SessionMeta[];
  activeSessionId: string;
  themeMode: 'dark' | 'light' | 'chezmoi';
  onToggleTheme: (mode: 'dark' | 'light' | 'chezmoi') => void;
  onSelectTarget: (t: TargetKind) => void;
  onSelectBackend: (b: AgentBackend) => void;
  onSelectSession: (id: string) => void;
  onNewSession: () => void;
  onOpenSettings: () => void;
  onStartTermux: () => void;
  onRunTermuxSetup?: () => void;
}

function middleTruncate(path: string, max = 38): string {
  if (path.length <= max) return path;
  const keepEnd = Math.floor(max * 0.58);
  const keepStart = max - keepEnd - 1;
  return `${path.slice(0, keepStart)}…${path.slice(-keepEnd)}`;
}

const THEME_NAME = { dark: 'Orbit', light: 'Light', chezmoi: 'Chezmoi' } as const;

/** Stable hue per session so each one gets its own colour badge. */
function sessionHue(id: string): number {
  let h = 0;
  for (let i = 0; i < id.length; i++) h = (h * 31 + id.charCodeAt(i)) % 360;
  return h;
}

function sessionInitials(title: string): string {
  const words = title.replace(/[^A-Za-z0-9 ]/g, ' ').split(/\s+/).filter(Boolean);
  return ((words[0]?.[0] || '?') + (words[1]?.[0] || '')).toUpperCase();
}

function relativeTime(ts: number): string {
  const diff = Math.max(0, Date.now() - ts);
  const m = Math.round(diff / 60000);
  if (m < 1) return 'now';
  if (m < 60) return `${m} min`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h} h`;
  return `${Math.round(h / 24)} d`;
}

export const Drawer: React.FC<DrawerProps> = ({
  open,
  onClose,
  targets,
  activeTarget,
  activeBackend,
  agentAvailable,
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
  onRunTermuxSetup,
}) => {
  return (
    <>
      {open && <div className="drawer-backdrop" onClick={onClose} aria-hidden="true" />}
      <aside className={`drawer ${open ? 'drawer-open' : ''}`} aria-label="Sessions and targets">
        <div className="drawer-head">
          <span className="brand">
            <OrbitMark size={32} />
            <span className="brand-text">
              <span className="brand-title">Orbit</span>
            </span>
          </span>
          <button
            type="button"
            className="btn-ghost btn-icon drawer-close"
            onClick={onClose}
            aria-label="Close navigation"
          >
            <CloseIcon size={18} />
          </button>
        </div>

        <div className="drawer-section drawer-switches">
          <div className="switch-row">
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
            <div className="agent-switch" role="radiogroup" aria-label="Agent">
              <button
                type="button"
                role="radio"
                aria-checked={activeBackend === 'agy'}
                className={`agent-pick tile-agy ${activeBackend === 'agy' ? 'agent-pick-active' : ''} ${
                  connectionState === 'connected' && agentAvailable && !agentAvailable.agy
                    ? 'agent-pick-unavailable'
                    : ''
                }`}
                onClick={() => onSelectBackend('agy')}
                title={
                  connectionState === 'connected' && agentAvailable && !agentAvailable.agy
                    ? 'Antigravity (Unavailable — set up agy first)'
                    : 'Antigravity'
                }
              >
                <OrbitIcon size={14} />
                <span>agy</span>
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={activeBackend === 'claude'}
                className={`agent-pick tile-claude ${activeBackend === 'claude' ? 'agent-pick-active' : ''} ${
                  connectionState === 'connected' && agentAvailable && !agentAvailable.claude
                    ? 'agent-pick-unavailable'
                    : ''
                }`}
                onClick={() => onSelectBackend('claude')}
                title={
                  connectionState === 'connected' && agentAvailable && !agentAvailable.claude
                    ? 'Claude Code (Unavailable — install Claude Code first)'
                    : 'Claude Code'
                }
              >
                <SparkIcon size={14} />
                <span>Claude</span>
              </button>
            </div>
          </div>
          {connectionState === 'connected' &&
            agentAvailable &&
            (!agentAvailable.agy || !agentAvailable.claude) && (
              <div className="agent-unavailable-note">
                Unavailable:{' '}
                {[
                  !agentAvailable.agy ? 'Antigravity' : '',
                  !agentAvailable.claude ? 'Claude' : '',
                ]
                  .filter(Boolean)
                  .join(', ')}
              </div>
            )}
          <div className="target-url" title={targets[activeTarget].url}>
            {targets[activeTarget].url}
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
            <p className="drawer-empty">No sessions yet.</p>
          ) : (
            <ul className="session-list" role="listbox" aria-label="Sessions">
              {sessions.map((s) => {
                const selected = s.id === activeSessionId;
                const sb = s.backend || 'agy';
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
                      <span
                        className="session-avatar"
                        style={{ '--hue': sessionHue(s.id) } as React.CSSProperties}
                        aria-hidden="true"
                      >
                        {sessionInitials(s.title)}
                      </span>
                      <span className="session-text">
                        <span className="session-title" title={s.title}>
                          {s.title}
                        </span>
                        <span className="session-path" title={s.cwd}>
                          <FolderIcon size={12} />
                          <span>{middleTruncate(s.cwd, 30)}</span>
                        </span>
                      </span>
                      <span className="session-side">
                        <span className={`session-agent tag-${sb}`}>{sb === 'claude' ? 'Claude' : 'agy'}</span>
                        <span className="tabular-meta">{relativeTime(s.updatedAt)}</span>
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </div>

        <div className="drawer-foot">
          <button
            type="button"
            className="btn-ghost btn-icon"
            onClick={() =>
              onToggleTheme(themeMode === 'dark' ? 'light' : themeMode === 'light' ? 'chezmoi' : 'dark')
            }
            aria-label={`Theme: ${THEME_NAME[themeMode]}`}
            title={`Theme: ${THEME_NAME[themeMode]}`}
          >
            {themeMode === 'dark' ? (
              <MoonIcon size={17} />
            ) : themeMode === 'light' ? (
              <SunIcon size={17} />
            ) : (
              <PaletteIcon size={17} />
            )}
          </button>
          {(activeTarget === 'phone' || connectionState === 'connected') && (
            <button
              type="button"
              className="btn-secondary btn-sm foot-grow"
              onClick={() => {
                onStartTermux();
                onClose();
              }}
            >
              <TerminalIcon size={14} />
              <span>{connectionState === 'connected' ? 'Restart bridge' : 'Start bridge'}</span>
            </button>
          )}
          {activeTarget === 'phone' && connectionState === 'connected' && onRunTermuxSetup && (
            <button
              type="button"
              className="btn-ghost btn-icon"
              onClick={() => {
                onRunTermuxSetup();
                onClose();
              }}
              aria-label="Run Termux setup"
              title="Run Termux setup"
            >
              <RefreshIcon size={17} />
            </button>
          )}
          <button
            type="button"
            className="btn-ghost btn-icon foot-end"
            onClick={() => {
              onOpenSettings();
              onClose();
            }}
            aria-label="Settings"
            title="Settings"
          >
            <SettingsIcon size={17} />
          </button>
        </div>
      </aside>
    </>
  );
};
