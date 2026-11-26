import React, { useEffect, useState } from 'react';
import {
  AgentBackend,
  BridgeTarget,
  CloudConversationMeta,
  CloudLocation,
  ConnectionState,
  DirBrowseResult,
  SessionMeta,
  TargetKind,
} from '../types';
import {
  AlertIcon,
  CheckIcon,
  ChevronRightIcon,
  CloseIcon,
  FolderIcon,
  GlobeIcon,
  LaptopIcon,
  MoonIcon,
  OrbitMark,
  PaletteIcon,
  PencilIcon,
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
  currentCwd?: string;
  recentCwds?: string[];
  cloudEnabled?: boolean;
  cloudLocations?: CloudLocation[];
  activeCloudLocationId?: string;
  cloudConversations?: CloudConversationMeta[];
  cloudBusy?: boolean;
  themeMode: ThemeMode;
  chezmoiEnabled: boolean;
  onCycleTheme: () => void;
  onSelectTarget: (targetId: string) => void;
  onOpenPhoneLink?: () => void;
  onSelectBackend: (b: AgentBackend) => void;
  onSelectSession: (id: string) => void;
  onRenameSession?: (sessionId: string, nextTitle: string) => void;
  onChangeDirectory?: (dirPath: string) => void;
  onBrowseDirs?: (dirPath?: string) => Promise<DirBrowseResult | null>;
  onNewSession: () => void;
  onSelectCloudLocation?: (locationId: string) => void;
  onOpenCloudConversation?: (id: string, locationId?: string) => void;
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
  'black-hole': 'Black Hole',
  light: 'Starlight',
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
  currentCwd,
  recentCwds = [],
  cloudEnabled = false,
  cloudLocations = [],
  activeCloudLocationId,
  cloudConversations = [],
  cloudBusy = false,
  themeMode,
  onCycleTheme,
  onSelectTarget,
  onOpenPhoneLink,
  onSelectBackend,
  onSelectSession,
  onRenameSession,
  onChangeDirectory,
  onBrowseDirs,
  onNewSession,
  onSelectCloudLocation,
  onOpenCloudConversation,
  onSaveCloudConversation,
  onSyncCloud,
  onOpenSettings,
  onStartTermux,
  onRunTermuxSetup,
}) => {
  const currentTarget = targets.find((t) => t.id === activeTargetId) || targets[0];
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameText, setRenameText] = useState('');

  const [dirOpen, setDirOpen] = useState(false);
  const [dirInput, setDirInput] = useState('');
  const [dirBrowse, setDirBrowse] = useState<DirBrowseResult | null>(null);
  const [dirLoading, setDirLoading] = useState(false);
  const [dirError, setDirError] = useState('');

  const resolvedCwd = currentCwd || currentTarget?.defaultWorkspace || '~';

  useEffect(() => {
    if (!open) {
      setRenamingId(null);
      setDirOpen(false);
    }
  }, [open]);

  const browseTo = async (targetPath?: string) => {
    if (!onBrowseDirs) return;
    setDirLoading(true);
    setDirError('');
    try {
      const res = await onBrowseDirs(targetPath);
      if (res) {
        setDirBrowse(res);
        setDirInput(res.cwd);
        if (res.error) setDirError(res.error);
      }
    } catch (err) {
      setDirError(err instanceof Error ? err.message : 'Could not list folders');
    } finally {
      setDirLoading(false);
    }
  };

  const toggleDirPicker = () => {
    if (dirOpen) {
      setDirOpen(false);
      return;
    }
    setDirOpen(true);
    setDirInput(resolvedCwd);
    setDirError('');
    if (connectionState === 'connected' && onBrowseDirs) {
      void browseTo(currentCwd || undefined);
    }
  };

  const applyDirectory = (nextPath: string) => {
    const clean = nextPath.trim();
    if (!clean || !onChangeDirectory) return;
    onChangeDirectory(clean);
    setDirOpen(false);
  };

  const startRename = (e: React.MouseEvent, s: SessionMeta) => {
    e.stopPropagation();
    setRenamingId(s.id);
    setRenameText(s.title);
  };

  const submitRename = (e: React.FormEvent, sessionId: string) => {
    e.preventDefault();
    e.stopPropagation();
    const clean = renameText.trim();
    if (clean && onRenameSession) {
      onRenameSession(sessionId, clean);
    }
    setRenamingId(null);
  };

  const visibleCloudConversations =
    activeCloudLocationId && cloudLocations.length > 1
      ? cloudConversations.filter((c) => !c.locationId || c.locationId === activeCloudLocationId)
      : cloudConversations;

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
                      ? `${a.name}${a.poweredBy ? ` (${a.poweredBy})` : ''} — needs setup on this bridge`
                      : a.tagline || a.name
                  }
                >
                  <AgentIcon agent={a.id} size={14} />
                  <span className="agent-pick-name">{a.short}</span>
                  {unavailable ? (
                    <span className="agent-pick-status" aria-label="Needs setup">
                      <AlertIcon size={10} />
                      <span>Setup</span>
                    </span>
                  ) : !a.implemented ? (
                    <span className="agent-pick-tag">soon</span>
                  ) : a.id === 'agy' ? (
                    <span className="agent-pick-sub">Gemini</span>
                  ) : null}
                </button>
              );
            })}
          </div>

          <div className="drawer-cwd-card">
            <div className="drawer-cwd-row">
              <span className="drawer-cwd-info" title={resolvedCwd}>
                <FolderIcon size={13} />
                <span className="drawer-cwd-path">{middleTruncate(resolvedCwd, 26)}</span>
              </span>
              {onChangeDirectory && (
                <button
                  type="button"
                  className={`btn-ghost btn-xs drawer-cwd-btn ${dirOpen ? 'is-open' : ''}`}
                  onClick={toggleDirPicker}
                  aria-expanded={dirOpen}
                  title="Change working directory (/cd)"
                >
                  <span>{dirOpen ? 'Close' : 'Change'}</span>
                </button>
              )}
            </div>

            {dirOpen && onChangeDirectory && (
              <div className="dir-picker" role="region" aria-label="Change working directory">
                <form
                  className="dir-picker-form"
                  onSubmit={(e) => {
                    e.preventDefault();
                    applyDirectory(dirInput);
                  }}
                >
                  <input
                    type="text"
                    className="text-input mono-input dir-picker-input"
                    value={dirInput}
                    onChange={(e) => setDirInput(e.target.value)}
                    placeholder="~/projects"
                    aria-label="Working directory path"
                  />
                  {onBrowseDirs && (
                    <button
                      type="button"
                      className="btn-secondary btn-xs"
                      disabled={connectionState !== 'connected' || dirLoading}
                      onClick={() => void browseTo(dirInput.trim() || undefined)}
                      title="Browse this path"
                    >
                      Go
                    </button>
                  )}
                </form>

                <div className="dir-picker-shortcuts">
                  <button
                    type="button"
                    className="dir-shortcut-btn"
                    onClick={() => {
                      const home = dirBrowse?.home || '~';
                      setDirInput(home);
                      if (connectionState === 'connected' && onBrowseDirs) {
                        void browseTo(home);
                      }
                    }}
                    title="Go to home directory"
                  >
                    ~ Home
                  </button>
                  <button
                    type="button"
                    className="dir-shortcut-btn"
                    disabled={!dirBrowse?.parent}
                    onClick={() => {
                      if (dirBrowse?.parent) {
                        setDirInput(dirBrowse.parent);
                        void browseTo(dirBrowse.parent);
                      }
                    }}
                    title="Go to parent directory"
                  >
                    .. Up
                  </button>
                  {recentCwds.slice(0, 2).map((p) => {
                    const leaf = p.split(/[\\/]/).filter(Boolean).pop() || p;
                    return (
                      <button
                        key={p}
                        type="button"
                        className="dir-shortcut-btn"
                        title={p}
                        onClick={() => {
                          setDirInput(p);
                          if (connectionState === 'connected' && onBrowseDirs) {
                            void browseTo(p);
                          }
                        }}
                      >
                        {leaf}
                      </button>
                    );
                  })}
                </div>

                {dirError && <p className="field-error">{dirError}</p>}

                {onBrowseDirs && connectionState === 'connected' && (
                  <div className="dir-list" role="list" aria-label="Subfolders">
                    {dirLoading ? (
                      <div className="dir-empty">Loading folders…</div>
                    ) : dirBrowse && dirBrowse.dirs.length > 0 ? (
                      dirBrowse.dirs.slice(0, 40).map((d) => (
                        <button
                          key={d.path}
                          type="button"
                          className="dir-item"
                          onClick={() => void browseTo(d.path)}
                          title={d.path}
                        >
                          <FolderIcon size={12} />
                          <span className="dir-item-name">{d.name}</span>
                          <ChevronRightIcon size={12} />
                        </button>
                      ))
                    ) : (
                      <div className="dir-empty">No subfolders here.</div>
                    )}
                  </div>
                )}

                <div className="dir-picker-actions">
                  <button
                    type="button"
                    className="btn-primary btn-xs"
                    disabled={!dirInput.trim()}
                    onClick={() => applyDirectory(dirInput)}
                  >
                    Use folder
                  </button>
                  <button type="button" className="btn-ghost btn-xs" onClick={() => setDirOpen(false)}>
                    Cancel
                  </button>
                </div>
              </div>
            )}
          </div>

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
                const isRenaming = renamingId === s.id;
                return (
                  <li key={s.id}>
                    {isRenaming ? (
                      <form
                        className={`session-row session-rename-form ${selected ? 'session-selected' : ''}`}
                        onSubmit={(e) => submitRename(e, s.id)}
                        onClick={(e) => e.stopPropagation()}
                      >
                        <input
                          type="text"
                          className="session-rename-input"
                          value={renameText}
                          maxLength={80}
                          autoFocus
                          aria-label="New session title"
                          onChange={(e) => setRenameText(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === 'Escape') {
                              e.stopPropagation();
                              setRenamingId(null);
                            }
                          }}
                        />
                        <button
                          type="submit"
                          className="session-rename-action is-save"
                          aria-label="Save session name"
                          title="Save"
                        >
                          <CheckIcon size={13} />
                        </button>
                        <button
                          type="button"
                          className="session-rename-action"
                          onClick={(e) => {
                            e.stopPropagation();
                            setRenamingId(null);
                          }}
                          aria-label="Cancel rename"
                          title="Cancel"
                        >
                          <CloseIcon size={13} />
                        </button>
                      </form>
                    ) : (
                      <div className={`session-item-wrap ${selected ? 'session-selected' : ''}`}>
                        <button
                          type="button"
                          role="option"
                          aria-selected={selected}
                          className="session-row"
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
                              <span>{middleTruncate(s.cwd, 26)}</span>
                            </span>
                          </span>
                          <span className="session-side">
                            <span className={`session-agent tag-${sb}`}>{AGENTS[sb].short}</span>
                            <span className="tabular-meta">{relativeTime(s.updatedAt)}</span>
                          </span>
                        </button>
                        {onRenameSession && (
                          <button
                            type="button"
                            className="session-rename-btn"
                            onClick={(e) => startRename(e, s)}
                            aria-label={`Rename ${s.title}`}
                            title="Rename session"
                          >
                            <PencilIcon size={12} />
                          </button>
                        )}
                      </div>
                    )}
                  </li>
                );
              })}
            </ul>
          )}

          <div className="drawer-cloud">
            <div className="section-row">
              <span className="section-label">
                <GlobeIcon size={12} /> Cloud ({visibleCloudConversations.length})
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

            {cloudLocations.length > 1 && onSelectCloudLocation && (
              <div className="cloud-loc-pills" role="tablist" aria-label="Cloud locations">
                {cloudLocations.map((loc) => (
                  <button
                    key={loc.id}
                    type="button"
                    role="tab"
                    aria-selected={activeCloudLocationId === loc.id}
                    className={`cloud-loc-pill ${activeCloudLocationId === loc.id ? 'is-active' : ''}`}
                    onClick={() => onSelectCloudLocation(loc.id)}
                  >
                    {loc.name}
                  </button>
                ))}
              </div>
            )}

            {visibleCloudConversations.length === 0 ? (
              <p className="drawer-empty">
                {cloudEnabled
                  ? 'Tap Save to upload this chat, or Sync to pull.'
                  : 'Tap Set up to link a private Git repo, or Save locally.'}
              </p>
            ) : (
              <ul className="session-list" role="listbox" aria-label="Cloud conversations">
                {visibleCloudConversations.slice(0, 15).map((c) => (
                  <li key={`${c.locationId || 'default'}-${c.id}`}>
                    <button
                      type="button"
                      className="session-row"
                      onClick={() => {
                        onOpenCloudConversation?.(c.id, c.locationId);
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
                            {c.locationName ? `${c.locationName} · ` : ''}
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
            {themeMode === 'dark' || themeMode === 'slate' || themeMode === 'black-hole' ? (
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
