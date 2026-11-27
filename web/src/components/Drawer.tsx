import React, { useEffect, useState } from 'react';
import {
  AgentBackend,
  BridgeTarget,
  CloudConversationMeta,
  CloudLocation,
  ConnectionState,
  SessionMeta,
  TargetKind,
} from '../types';
import { usePresence } from '../hooks/usePresence';
import {
  AlertIcon,
  CheckIcon,
  CloseIcon,
  EyeIcon,
  EyeOffIcon,
  TrashIcon,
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
import { AGENTS, AgentIcon, agentsFor, describeSelectedModel } from '../agents';
import type { ThemeMode } from '../App';
import type { SettingsTab } from './SettingsSheet';
import { FxDecor } from './FxDecor';

interface DrawerProps {
  open: boolean;
  onClose: () => void;
  targets: BridgeTarget[];
  activeTargetId: string;
  activeTargetKind: TargetKind;
  activeBackend: AgentBackend;
  agentAvailable?: Record<AgentBackend, boolean> | null;
  selectedModels?: Partial<Record<AgentBackend, string>>;
  modelsByBackend?: Partial<Record<AgentBackend, Array<{ modelId?: string; id?: string; name?: string }>>>;
  connectionState: ConnectionState;
  sessions: SessionMeta[];
  activeSessionId: string;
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
  onDeleteSession?: (sessionId: string) => void;
  /** Mask / show this target's address in the sidebar */
  onToggleHideUrl?: (targetId: string) => void;
  onNewSession: () => void;
  onSelectCloudLocation?: (locationId: string) => void;
  onOpenCloudConversation?: (id: string, locationId?: string) => void;
  onSaveCloudConversation?: () => void;
  onSyncCloud?: () => void;
  onOpenSettings: (tab?: SettingsTab) => void;
  onStartTermux: () => void;
  onRunTermuxSetup?: () => void;
}

function middleTruncate(path: string, max = 38): string {
  if (path.length <= max) return path;
  const keepEnd = Math.floor(max * 0.58);
  const keepStart = max - keepEnd - 1;
  return `${path.slice(0, keepStart)}…${path.slice(-keepEnd)}`;
}

/** Keeps the scheme and port, hides the host: "http://•••••:8787". */
function maskUrl(url: string): string {
  const m = url.match(/^(\w+:\/\/)?([^/:]+)(:\d+)?/);
  if (!m) return '•••••';
  return `${m[1] || ''}•••••${m[3] || ''}`;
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
  selectedModels,
  modelsByBackend,
  connectionState,
  sessions,
  activeSessionId,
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
  onDeleteSession,
  onToggleHideUrl,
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
  /** Delete needs a second tap on the same row within a few seconds */
  const [armedDeleteId, setArmedDeleteId] = useState<string | null>(null);
  const backdrop = usePresence(open);

  useEffect(() => {
    if (!open) {
      setRenamingId(null);
      setArmedDeleteId(null);
    }
  }, [open]);

  useEffect(() => {
    if (!armedDeleteId) return;
    const t = window.setTimeout(() => setArmedDeleteId(null), 3500);
    return () => window.clearTimeout(t);
  }, [armedDeleteId]);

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
      {backdrop.mounted && (
        <div className="drawer-backdrop" data-presence={backdrop.state} onClick={onClose} aria-hidden="true" />
      )}
      <aside className={`drawer ${open ? 'drawer-open' : ''}`} aria-label="Sessions and targets">
        <FxDecor kind="blobs" />
        <FxDecor kind="ribbons" />
        <FxDecor kind="edge-v" className="fx-edge-right" />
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
              // Strictly gate [Setup] on live connected target availability so it never flashes during Phone<->PC switch
              const unavailable =
                a.implemented &&
                connectionState === 'connected' &&
                agentAvailable != null &&
                agentAvailable[a.id] === false;
              const modelMeta = describeSelectedModel(
                a.id,
                selectedModels?.[a.id],
                modelsByBackend?.[a.id]
              );
              const subCaption = unavailable
                ? 'Needs setup'
                : !a.implemented
                  ? 'Coming soon'
                  : modelMeta.shortModel;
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
                      ? `${a.name} — needs setup on this bridge`
                      : `${a.name} · ${modelMeta.modelLabel}`
                  }
                >
                  <span className="agent-pick-top">
                    <span className="agent-pick-id">
                      <AgentIcon agent={a.id} size={13} />
                      <span className="agent-pick-name">{a.short}</span>
                    </span>
                    {unavailable ? (
                      <span className="agent-pick-status" aria-label="Needs setup">
                        <AlertIcon size={10} />
                        <span>Setup</span>
                      </span>
                    ) : !a.implemented ? (
                      <span className="agent-pick-tag">soon</span>
                    ) : a.stage ? (
                      <span className="agent-pick-tag is-alpha">{a.stage}</span>
                    ) : null}
                  </span>
                  <span className="agent-pick-model" title={modelMeta.modelLabel}>
                    {subCaption}
                  </span>
                </button>
              );
            })}
          </div>

          {currentTarget && (
            <div className="target-url-row">
              <div
                className={`target-url ${currentTarget.hideUrl ? 'is-masked' : ''}`}
                title={currentTarget.hideUrl ? 'Address hidden' : currentTarget.url}
              >
                {currentTarget.hideUrl ? maskUrl(currentTarget.url) : currentTarget.url}
              </div>
              {onToggleHideUrl && (
                <button
                  type="button"
                  className="btn-ghost btn-icon target-url-toggle"
                  onClick={() => onToggleHideUrl(currentTarget.id)}
                  aria-label={currentTarget.hideUrl ? `Show ${currentTarget.label} address` : `Hide ${currentTarget.label} address`}
                  title={currentTarget.hideUrl ? 'Show address' : 'Hide address (it may be a public IP)'}
                >
                  {currentTarget.hideUrl ? <EyeIcon size={14} /> : <EyeOffIcon size={14} />}
                </button>
              )}
            </div>
          )}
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
                        {onRenameSession && armedDeleteId !== s.id && (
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
                        {onDeleteSession && (
                          <button
                            type="button"
                            className={`session-rename-btn session-delete-btn ${armedDeleteId === s.id ? 'is-armed' : ''}`}
                            onClick={(e) => {
                              e.stopPropagation();
                              if (armedDeleteId === s.id) {
                                setArmedDeleteId(null);
                                onDeleteSession(s.id);
                              } else {
                                setArmedDeleteId(s.id);
                              }
                            }}
                            aria-label={armedDeleteId === s.id ? `Confirm deleting ${s.title}` : `Delete ${s.title}`}
                            title={armedDeleteId === s.id ? 'Tap again to delete' : 'Delete session'}
                          >
                            {armedDeleteId === s.id ? 'Delete' : <TrashIcon size={12} />}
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
                      onOpenSettings('sync');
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
