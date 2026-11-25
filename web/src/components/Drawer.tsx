import React from 'react';
import {
  AgentBackend,
  BridgeTarget,
  CloudConversationMeta,
  ConnectionState,
  SessionMeta,
  TargetKind,
} from '../types';
import {
  CloseIcon,
  FolderIcon,
  GlobeIcon,
  LaptopIcon,
  MoonIcon,
  OrbitMark,
  PaletteIcon,
  PhoneIcon,
  PlusIcon,
  RefreshIcon,
  SettingsIcon,
  SunIcon,
  TerminalIcon,
} from './Icons';
import { AGENTS, AgentIcon, agentsFor } from '../agents';
import type { ThemeMode } from '../App';

interface DrawerProps {
  open: boolean;
  onClose: () => void;
  targets: BridgeTarget[];
  activeTargetId: string;
  activeTargetKind: TargetKind;
  activeBackend: AgentBackend;
  agentAvailable?: Record<AgentBackend, boolean>;
  connectionState: ConnectionState;
  sessions: SessionMeta[];
  activeSessionId: string;
  cloudEnabled?: boolean;
  cloudConversations?: CloudConversationMeta[];
  cloudBusy?: boolean;
  themeMode: ThemeMode;
  chezmoiEnabled: boolean;
  onCycleTheme: () => void;
  onSelectTarget: (targetId: string) => void;
  onOpenPhoneLink?: () => void;
  onSelectBackend: (b: AgentBackend) => void;
  onSelectSession: (id: string) => void;
  onNewSession: () => void;
  onOpenCloudConversation?: (id: string) => void;
  onSaveCloudConversation?: () => void;
  onSyncCloud?: () => void;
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

const THEME_NAME: Record<ThemeMode, string> = {
  dark: 'Orbit',
  light: 'Light',
  'light-color': 'Aurora Light',
  slate: 'Slate',
  custom: 'Custom',
  chezmoi: 'Chezmoi',
};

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
  activeTargetId,
  activeTargetKind,
  activeBackend,
  agentAvailable,
  connectionState,
  sessions,
  activeSessionId,
  cloudEnabled = false,
  cloudConversations = [],
  cloudBusy = false,
  themeMode,
  onCycleTheme,
  onSelectTarget,
  onOpenPhoneLink,
  onSelectBackend,
  onSelectSession,
  onNewSession,
  onOpenCloudConversation,
  onSaveCloudConversation,
  onSyncCloud,
  onOpenSettings,
  onStartTermux,
  onRunTermuxSetup,
}) => {
  const currentTarget = targets.find((t) => t.id === activeTargetId) || targets[0];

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
          {targets.length <= 2 ? (
            <div className="segmented target-switch" role="radiogroup" aria-label="Bridge target">
              {targets.map((t) => {
                const kind = t.kind || (t.id === 'phone' ? 'phone' : 'pc');
                return (
                  <button
                    key={t.id}
                    type="button"
                    role="radio"
                    aria-checked={activeTargetId === t.id}
                    className={`seg-btn ${activeTargetId === t.id ? 'seg-active' : ''}`}
                    onClick={() => onSelectTarget(t.id)}
                  >
                    {kind === 'phone' ? <PhoneIcon size={14} /> : <LaptopIcon size={14} />}
                    <span>{t.label}</span>
                  </button>
                );
              })}
              {onOpenPhoneLink && (
                <button
                  type="button"
                  className="seg-btn"
                  onClick={() => {
                    onOpenPhoneLink();
                    onClose();
                  }}
                  title="Link Phone ↔ Phone (pair another phone)"
                >
                  <PhoneIcon size={13} />
                  <span>Link</span>
                </button>
              )}
            </div>
          ) : (
            <div className="peer-pills" role="radiogroup" aria-label="Bridge peers">
              {targets.map((t) => {
                const kind = t.kind || (t.id === 'phone' ? 'phone' : 'pc');
                return (
                  <button
                    key={t.id}
                    type="button"
                    role="radio"
                    aria-checked={activeTargetId === t.id}
                    className={`peer-pill-btn ${activeTargetId === t.id ? 'seg-active' : ''}`}
                    onClick={() => onSelectTarget(t.id)}
                  >
                    {kind === 'phone' ? <PhoneIcon size={13} /> : <LaptopIcon size={13} />}
                    <span>{t.label}</span>
                  </button>
                );
              })}
            </div>
          )}

          <div className="agent-grid" role="radiogroup" aria-label="Agent">
            {agentsFor(activeTargetKind).map((a) => {
              const unavailable =
                a.implemented && connectionState === 'connected' && !!agentAvailable && !agentAvailable[a.id];
              return (
                <button
                  key={a.id}
                  type="button"
                  role="radio"
                  aria-checked={activeBackend === a.id}
                  className={`agent-pick tile-${a.id} ${activeBackend === a.id ? 'agent-pick-active' : ''} ${
                    unavailable ? 'agent-pick-unavailable' : ''
                  }`}
                  onClick={() => onSelectBackend(a.id)}
                  title={
                    unavailable
                      ? `${a.name} (unavailable: set it up first)`
                      : a.implemented
                        ? a.name
                        : `${a.name} (preview, not connected yet)`
                  }
                >
                  <AgentIcon agent={a.id} size={14} />
                  <span className="agent-pick-name">{a.short}</span>
                  {!a.implemented && <span className="agent-pick-tag">soon</span>}
                </button>
              );
            })}
          </div>
          {connectionState === 'connected' &&
            agentAvailable &&
            agentsFor(activeTargetKind).some((a) => a.implemented && !agentAvailable[a.id]) && (
              <div className="agent-unavailable-note">
                Unavailable:{' '}
                {agentsFor(activeTargetKind)
                  .filter((a) => a.implemented && !agentAvailable[a.id])
                  .map((a) => a.short)
                  .join(', ')}
              </div>
            )}
          <div className="target-url" title={currentTarget?.url}>
            {currentTarget?.url}
          </div>
        </div>

        <div className="drawer-section drawer-sessions">
          <div className="section-row">
            <span className="section-label">Sessions ({sessions.length})</span>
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
                  : `Create a new ${AGENTS[activeBackend].name} session`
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
                        <span className={`session-agent tag-${sb}`}>{AGENTS[sb].short}</span>
                        <span className="tabular-meta">{relativeTime(s.updatedAt)}</span>
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}

          <div className="drawer-cloud">
            <div className="section-row">
              <span className="section-label">
                <GlobeIcon size={12} /> Cloud ({cloudConversations.length})
              </span>
              <span className="cloud-actions-inline">
                {onSaveCloudConversation && (
                  <button
                    type="button"
                    className="btn-ghost btn-xs"
                    disabled={connectionState !== 'connected' || cloudBusy}
                    onClick={() => onSaveCloudConversation()}
                    title="Save current conversation to global cloud"
                  >
                    Save
                  </button>
                )}
                {cloudEnabled && onSyncCloud ? (
                  <button
                    type="button"
                    className="btn-secondary btn-xs"
                    disabled={connectionState !== 'connected' || cloudBusy}
                    onClick={() => onSyncCloud()}
                    title="Sync cloud conversations"
                  >
                    <RefreshIcon size={11} />
                    <span>{cloudBusy ? '…' : 'Sync'}</span>
                  </button>
                ) : (
                  <button
                    type="button"
                    className="btn-secondary btn-xs"
                    onClick={() => {
                      onOpenSettings();
                      onClose();
                    }}
                    title="Configure private Git repo for global cloud sync"
                  >
                    Set up
                  </button>
                )}
              </span>
            </div>
            {cloudConversations.length === 0 ? (
              <p className="drawer-empty">
                {cloudEnabled
                  ? 'Tap Save to upload this chat, or Sync to pull.'
                  : 'Tap Set up to link a private Git repo, or Save locally.'}
              </p>
            ) : (
              <ul className="session-list" role="listbox" aria-label="Cloud conversations">
                {cloudConversations.slice(0, 15).map((c) => (
                  <li key={c.id}>
                    <button
                      type="button"
                      className="session-row"
                      onClick={() => {
                        onOpenCloudConversation?.(c.id);
                        onClose();
                      }}
                    >
                      <span
                        className="session-avatar"
                        style={{ '--hue': sessionHue(c.id) } as React.CSSProperties}
                        aria-hidden="true"
                      >
                        {sessionInitials(c.title)}
                      </span>
                      <span className="session-text">
                        <span className="session-title" title={c.title}>
                          {c.title}
                        </span>
                        <span className="session-path">
                          <span>
                            {c.sourceHost || 'cloud'} · {c.messageCount} msgs
                          </span>
                        </span>
                      </span>
                      <span className="session-side">
                        <span className={`session-agent tag-${c.backend}`}>
                          {AGENTS[c.backend]?.short || c.backend}
                        </span>
                        <span className="tabular-meta">{relativeTime(c.updatedAt)}</span>
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>

        <div className="drawer-foot">
          <button
            type="button"
            className="btn-ghost btn-icon"
            onClick={onCycleTheme}
            aria-label={`Theme: ${THEME_NAME[themeMode]}`}
            title={`Theme: ${THEME_NAME[themeMode]} (tap to cycle)`}
          >
            {themeMode === 'dark' || themeMode === 'slate' ? (
              <MoonIcon size={17} />
            ) : themeMode === 'light' || themeMode === 'light-color' ? (
              <SunIcon size={17} />
            ) : (
              <PaletteIcon size={17} />
            )}
          </button>
          {(activeTargetId === 'phone' || connectionState === 'connected') && (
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
          {activeTargetId === 'phone' && connectionState === 'connected' && onRunTermuxSetup && (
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
