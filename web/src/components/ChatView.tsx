import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { extractMessageFiles } from '../core';
import {
  AgentBackend,
  ChatMessage,
  ConnectionState,
  PermissionRequest,
  StepItem,
  TargetKind,
  ToolCallItem,
} from '../types';
import {
  AlertIcon,
  BoltIcon,
  CheckIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  FileIcon,
  GlobeIcon,
  OrbitIcon,
  PencilIcon,
  RefreshIcon,
  SearchIcon,
  ShieldIcon,
  SparkIcon,
  TerminalIcon,
  WrenchIcon,
} from './Icons';
import { Markdown } from './Markdown';
import { PermissionCard, RespondPermission } from './PermissionCard';
import { AGENTS, AgentIcon, describeSelectedModel } from '../agents';
import { FxDecor } from './FxDecor';

export interface AgyCliError {
  message: string;
  stderr?: string;
  hint?: string;
}

/** Pasted once into a fresh Termux so Orbit may run commands there (RUN_COMMAND). */
const TERMUX_ALLOW_CMD =
  "mkdir -p ~/.termux && echo 'allow-external-apps = true' >> ~/.termux/termux.properties && termux-reload-settings";

interface ChatViewProps {
  connectionState: ConnectionState;
  errorText?: string;
  agyError?: AgyCliError | null;
  activeTarget: TargetKind;
  targetLabel?: string;
  activeBackend?: AgentBackend;
  selectedModel?: string;
  availableModels?: Array<{ modelId?: string; id?: string; name?: string }>;
  agentUnavailable?: boolean;
  messages: ChatMessage[];
  steps: StepItem[];
  pendingPermission: PermissionRequest | null;
  isStreaming: boolean;
  onRetryConnect: () => void;
  onDismissAgyError?: () => void;
  onRunAgySetup?: () => void;
  setupRunning?: boolean;
  setupLogs?: string;
  onStartTermux: () => void;
  /** Android app only: first-time setup of a fresh Termux */
  onBootstrapTermux?: () => void;
  onCopyText?: (text: string, label: string) => void;
  onNewSession: () => void;
  onSuggest?: (text: string) => void;
  onRespondPermission: RespondPermission;
  onOpenFile?: (path: string, mode: 'default' | 'editor' | 'visual') => void;
}

const StepChecklist: React.FC<{ steps: StepItem[] }> = ({ steps }) => {
  const [open, setOpen] = useState(true);
  if (steps.length === 0) return null;
  const doneCount = steps.filter((s) => s.status === 'completed').length;
  const pct = Math.round((doneCount / steps.length) * 100);

  return (
    <section className="steps-card" aria-label="Agent plan">
      <button
        type="button"
        className="steps-header"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
      >
        <span className="steps-title-row">
          <span className="steps-icon" aria-hidden="true">
            <BoltIcon size={13} />
          </span>
          <span>Plan</span>
        </span>
        <span className="steps-progress" aria-hidden="true">
          <span className="steps-progress-fill" style={{ width: `${pct}%` }} />
        </span>
        <span className="tabular-meta">
          {doneCount}/{steps.length} done
        </span>
        {open ? <ChevronDownIcon size={15} /> : <ChevronRightIcon size={15} />}
      </button>
      {open && (
        <ol className="steps-list">
          {steps.map((s, i) => (
            <li key={s.id} className={`step-row step-${s.status}`}>
              <span className="step-badge" aria-label={s.status.replace('_', ' ')}>
                {s.status === 'completed' ? <CheckIcon size={11} /> : s.status === 'failed' ? '✕' : i + 1}
              </span>
              <span className="step-label">{s.title}</span>
              {s.status === 'in_progress' && <span className="step-now">Now</span>}
            </li>
          ))}
        </ol>
      )}
    </section>
  );
};

type ToolTone = 'read' | 'edit' | 'exec' | 'search' | 'web' | 'agent' | 'other';

/** Tool calls not made by a sub-agent (or whose sub-agent card isn't in this message) */
function topLevelCalls(calls: ToolCallItem[]): ToolCallItem[] {
  const ids = new Set(calls.map((c) => c.id));
  return calls.filter((c) => !c.parentId || !ids.has(c.parentId));
}

const isSubAgent = (tc: ToolCallItem) => tc.kind === 'agent' || /^sub-agent\b/i.test(tc.title);

function toolTone(tc: ToolCallItem): ToolTone {
  if (isSubAgent(tc)) return 'agent';
  const k = `${tc.kind || ''} ${tc.title}`.toLowerCase();
  if (/execute|run |shell|bash|command/.test(k)) return 'exec';
  if (/edit|write|delete|move|patch|create/.test(k)) return 'edit';
  if (/search|grep|glob|find/.test(k)) return 'search';
  if (/fetch|web|browse|http/.test(k)) return 'web';
  if (/read|open|view|cat /.test(k)) return 'read';
  return 'other';
}

const TOOL_ICON: Record<ToolTone, React.FC<{ size?: number }>> = {
  read: FileIcon,
  edit: PencilIcon,
  exec: TerminalIcon,
  search: SearchIcon,
  web: GlobeIcon,
  agent: SparkIcon,
  other: WrenchIcon,
};

const ToolCallRow: React.FC<{ tc: ToolCallItem; all: ToolCallItem[] }> = ({ tc, all }) => {
  const [open, setOpen] = useState(false);
  const children = all.filter((c) => c.parentId === tc.id);
  const subAgent = isSubAgent(tc);
  const statusLabel =
    tc.status === 'completed'
      ? 'Done'
      : tc.status === 'failed'
        ? 'Failed'
        : tc.status === 'in_progress'
          ? 'Running'
          : 'Queued';

  const tone = toolTone(tc);
  const Icon = TOOL_ICON[tone];

  return (
    <div className={`tool-item tone-${tone} tool-${tc.status}`}>
      <button
        type="button"
        className="tool-header"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
      >
        <span className="tool-title-wrap">
          <span className="tool-icon" aria-hidden="true">
            <Icon size={14} />
          </span>
          <span className="tool-title" title={tc.title}>
            {tc.title}
          </span>
        </span>
        <span className={`chip chip-${tc.status}`}>
          {tc.status === 'completed' && <CheckIcon size={11} />}
          {tc.status === 'failed' && <AlertIcon size={11} />}
          {tc.status === 'in_progress' && <span className="dot-pulse" />}
          <span>{statusLabel}</span>
        </span>
      </button>
      {subAgent && (children.length > 0 || tc.agentText) && (
        <div className="subagent-body" aria-label="Sub-agent activity">
          {children.length > 0 && (
            <div className="tool-list subagent-tools">
              {children.map((c) => (
                <ToolCallRow key={c.id} tc={c} all={all} />
              ))}
            </div>
          )}
          {tc.agentText && <p className="subagent-text">{tc.agentText.length > 600 ? `…${tc.agentText.slice(-600)}` : tc.agentText}</p>}
        </div>
      )}
      {open && (tc.input || tc.output) && (
        <div className="tool-body">
          {tc.input && (
            <div className="tool-detail">
              <div className="tool-detail-label">Input</div>
              <pre className="tool-pre">{tc.input}</pre>
            </div>
          )}
          {tc.output && (
            <div className="tool-detail">
              <div className="tool-detail-label">Output</div>
              <pre className="tool-pre">{tc.output}</pre>
            </div>
          )}
        </div>
      )}
    </div>
  );
};

const ThinkingBlock: React.FC<{ text: string }> = ({ text }) => {
  const [open, setOpen] = useState(false);
  return (
    <div className="thinking-block">
      <button
        type="button"
        className="thinking-toggle"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
      >
        <SparkIcon size={13} />
        <span>Thinking</span>
        {open ? <ChevronDownIcon size={13} /> : <ChevronRightIcon size={13} />}
      </button>
      {open && <p className="thinking-body">{text}</p>}
    </div>
  );
};

/** Shared formatter: `toLocaleTimeString` builds a new Intl formatter per call (it was the
 * single hottest line while streaming). */
const TIME_FMT = new Intl.DateTimeFormat([], { hour: '2-digit', minute: '2-digit' });

type OpenFile = (path: string, mode: 'default' | 'editor' | 'visual') => void;

/** One chat message. Memoised: while a reply streams only its own row re-renders (the list
 * used to re-render and re-parse every message on every token). */
const MessageItem = React.memo(function MessageItem({
  msg,
  who,
  onOpenFile,
}: {
  msg: ChatMessage;
  who: AgentBackend;
  onOpenFile?: OpenFile;
}) {
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const files = useMemo(() => (onOpenFile ? extractMessageFiles(msg) : []), [msg.toolCalls, msg.text, onOpenFile]);
    const time = TIME_FMT.format(msg.timestamp);
    if (msg.role === 'user') {
      return (
        <article className="msg msg-user">
          <div className="bubble">
            <span className="sr-only">You: </span>
            {msg.text}
          </div>
          <time className="tabular-meta">{time}</time>
        </article>
      );
    }
    return (
      <article className={`msg msg-${msg.role} agent-${who}`}>
        <div className="msg-meta">
          <span className="avatar" aria-hidden="true">
            {msg.role === 'system' ? <WrenchIcon size={14} /> : <AgentIcon agent={who} size={15} />}
          </span>
          <span className="msg-author">
            {msg.role === 'assistant' ? AGENTS[who].author : 'System'}
          </span>
          <time className="tabular-meta">{time}</time>
        </div>

        <div className="msg-body">
          {msg.thinking && <ThinkingBlock text={msg.thinking} />}

          {msg.toolCalls && msg.toolCalls.length > 0 && (
            <div className="tool-list">
              {topLevelCalls(msg.toolCalls).map((tc) => (
                <ToolCallRow key={tc.id} tc={tc} all={msg.toolCalls!} />
              ))}
            </div>
          )}

          {msg.text && <Markdown text={msg.text} onOpenFile={onOpenFile} />}
          {onOpenFile && files.length > 0 && (() => {
            return (
              <div className="file-list" aria-label="Message files">
                {files.map((f) => (
                  <div key={f.path} className="file-row">
                    <button
                      type="button"
                      className="file-open-btn"
                      onClick={() => onOpenFile(f.path, 'default')}
                      title={`Open ${f.path} in default app`}
                    >
                      <span className={`file-badge file-badge-${f.action.toLowerCase()}`}>{f.action}</span>
                      <span className="file-meta">
                        <span className="file-name-row">
                          <span className="file-name">{f.name}</span>
                          {(f.added > 0 || f.removed > 0) && (
                            <span className="file-diff tabular-meta">
                              {f.added > 0 && <span className="diff-add">+{f.added}</span>}
                              {f.removed > 0 && <span className="diff-del">-{f.removed}</span>}
                            </span>
                          )}
                        </span>
                        <span className="file-path">{f.path}</span>
                      </span>
                    </button>
                    <div className="file-edit-group" role="group" aria-label={`Edit ${f.name}`}>
                      <button
                        type="button"
                        className="file-micro-btn file-visual-btn"
                        onClick={() => onOpenFile(f.path, 'visual')}
                        title={`Open ${f.name} in Visual GUI editor`}
                      >
                        Visual
                      </button>
                      <button
                        type="button"
                        className="file-micro-btn"
                        onClick={() => onOpenFile(f.path, 'editor')}
                        title={`Open ${f.name} in Termux TUI editor (micro / $EDITOR)`}
                      >
                        TUI
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            );
          })()}
          {msg.streaming && !msg.text && msg.phase === 'launching' && (
            <div className="streaming-hint launch-hint" role="status">
              <span className="launch-ring" aria-hidden="true" />
              <span>Launching model…</span>
            </div>
          )}
          {msg.streaming && !msg.text && msg.phase !== 'launching' && (
            <div className="streaming-hint" role="status">
              <span className="typing-dots" aria-hidden="true">
                <i />
                <i />
                <i />
              </span>
              <span>Thinking…</span>
            </div>
          )}
          {msg.error && (
            <div className="msg-error">
              <AlertIcon size={14} />
              <span>{msg.error}</span>
            </div>
          )}
        </div>
      </article>
    );
});

export const ChatView: React.FC<ChatViewProps> = ({
  connectionState,
  errorText,
  agyError,
  activeTarget,
  targetLabel,
  activeBackend = 'agy',
  selectedModel,
  availableModels,
  agentUnavailable = false,
  messages,
  steps,
  pendingPermission,
  isStreaming,
  onRetryConnect,
  onDismissAgyError,
  onRunAgySetup,
  setupRunning,
  setupLogs,
  onStartTermux,
  onBootstrapTermux,
  onCopyText,
  onNewSession,
  onSuggest,
  onRespondPermission,
  onOpenFile,
}) => {
  const endRef = useRef<HTMLDivElement>(null);
  const setupLogRef = useRef<HTMLPreElement>(null);
  // Stable identity so memoised rows don't re-render when the parent passes a new closure
  const openFileRef = useRef(onOpenFile);
  openFileRef.current = onOpenFile;
  const hasOpenFile = Boolean(onOpenFile);
  const openFileStable = useCallback<OpenFile>((path, mode) => openFileRef.current?.(path, mode), []);
  const openFile = hasOpenFile ? openFileStable : undefined;

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: 'auto', block: 'end' });
  }, [messages.length, pendingPermission?.rpcId, isStreaming]);

  useEffect(() => {
    if (setupLogRef.current) {
      setupLogRef.current.scrollTop = setupLogRef.current.scrollHeight;
    }
  }, [setupLogs]);

  const showStartupLoading =
    (connectionState === 'starting_termux' || connectionState === 'connecting') &&
    messages.length === 0;

  return (
    <div className="chat-shell">
      {connectionState === 'error' && (
        <div className="banner banner-error" role="alert">
          <div className="banner-row">
            <span className="banner-icon" aria-hidden="true">
              <AlertIcon size={16} />
            </span>
            <div className="banner-copy">
              <strong>Connection lost</strong>
              <p>{errorText || 'Could not reach the Orbit bridge.'}</p>
              {activeTarget === 'phone' && (
                <div className="termux-req-box">
                  <strong>First time on this phone? Set up Termux once:</strong>
                  <ol>
                    <li>
                      Install <strong>Termux from F-Droid</strong> or its GitHub releases (not Google Play) and open it
                      once.
                    </li>
                    <li>
                      In Termux, paste this to let Orbit run its setup there:{' '}
                      <code>{TERMUX_ALLOW_CMD}</code>
                      {onCopyText && (
                        <button
                          type="button"
                          className="btn-secondary btn-xs termux-copy-btn"
                          onClick={() => onCopyText(TERMUX_ALLOW_CMD, 'Termux command')}
                        >
                          Copy
                        </button>
                      )}
                    </li>
                    <li>
                      {onBootstrapTermux ? (
                        <>
                          Tap <strong>Set up Termux</strong>. Termux opens and installs the bridge (a few minutes), then
                          come back and tap <strong>Retry</strong>. Later Orbit updates sync it automatically.
                        </>
                      ) : (
                        <>
                          Copy Orbit&apos;s <code>bridge/</code> folder to the phone and run{' '}
                          <code>bash termux-setup.sh</code> from it in Termux.
                        </>
                      )}
                    </li>
                    <li>
                      The setup also asks once for access to your files, so agents can reach them (you can deny).
                    </li>
                  </ol>
                </div>
              )}
            </div>
          </div>
          <div className="banner-actions">
            <button type="button" className="btn-secondary btn-sm" onClick={onRetryConnect}>
              <RefreshIcon size={14} />
              <span>Retry</span>
            </button>
            {activeTarget === 'phone' && onBootstrapTermux && (
              <button type="button" className="btn-primary btn-sm" onClick={onBootstrapTermux}>
                <span>Set up Termux</span>
              </button>
            )}
            {activeTarget === 'phone' && (
              <button type="button" className="btn-ghost btn-sm" onClick={onStartTermux}>
                <span>Start Termux bridge</span>
              </button>
            )}
          </div>
        </div>
      )}

      {connectionState === 'connected' && (agyError || setupRunning || setupLogs) && (
        <div className="banner banner-error" role="alert">
          <div className="banner-row">
            <span className="banner-icon" aria-hidden="true">
              <AlertIcon size={16} />
            </span>
            <div className="banner-copy">
              <strong>
                {setupRunning
                  ? activeBackend === 'claude'
                    ? 'Installing Claude Code CLI…'
                    : activeBackend === 'codex'
                      ? 'Installing OpenAI Codex CLI…'
                      : 'Setting up glibc + agy in Termux…'
                  : activeBackend === 'claude'
                    ? 'Claude CLI error'
                    : activeBackend === 'codex'
                      ? 'Codex CLI error'
                      : activeBackend === 'local'
                        ? 'Local LLM unavailable'
                        : 'agy CLI error'}
              </strong>
              {agyError && <p>{agyError.message}</p>}
              {agyError?.hint && <p>{agyError.hint}</p>}
            </div>
          </div>
          {setupLogs ? (
            <pre ref={setupLogRef} className="tool-pre">
              {setupLogs}
            </pre>
          ) : (
            agyError?.stderr && <pre className="tool-pre">{agyError.stderr}</pre>
          )}
          <div className="banner-actions">
            {onRunAgySetup &&
              (activeBackend === 'claude' ||
                activeBackend === 'codex' ||
                (activeBackend === 'agy' && activeTarget === 'phone')) && (
                <button
                  type="button"
                  className="btn-primary btn-sm"
                  disabled={setupRunning}
                  onClick={onRunAgySetup}
                >
                  <span>
                    {setupRunning
                      ? 'Installing…'
                      : activeBackend === 'claude'
                        ? 'Install Claude Code'
                        : activeBackend === 'codex'
                          ? 'Install Codex CLI'
                          : 'Install glibc + agy'}
                  </span>
                </button>
              )}
            <button type="button" className="btn-secondary btn-sm" onClick={onNewSession} disabled={setupRunning}>
              <RefreshIcon size={14} />
              <span>Retry</span>
            </button>
            {onDismissAgyError && !setupRunning && (
              <button type="button" className="btn-ghost btn-sm" onClick={onDismissAgyError}>
                <span>Dismiss</span>
              </button>
            )}
          </div>
        </div>
      )}

      <main className="chat-main" aria-label="Conversation">

      <StepChecklist steps={steps} />

      {showStartupLoading ? (
        <div className="state-center" role="status" aria-live="polite">
          <OrbitScene backend={activeBackend} small />
          <h2 className="state-title">
            {connectionState === 'starting_termux'
              ? `Starting Termux bridge…`
              : `Connecting to ${targetLabel || (activeTarget === 'phone' ? 'Phone' : 'PC')} bridge…`}
          </h2>
          <p className="state-body">
            {connectionState === 'starting_termux'
              ? 'Launching ~/.agy-pocket/start-bridge.sh in Termux.'
              : 'Waiting for WebSocket handshake with the Orbit bridge.'}
          </p>
        </div>
      ) : messages.length === 0 ? (
        <div className="state-center state-hero">
          <OrbitScene backend={activeBackend} />
          <div className="state-hero-heading">
            <h2 className="state-title state-title-hero">
              <span className="agent-text">{AGENTS[activeBackend].name}</span>
            </h2>
            {(() => {
              const meta = describeSelectedModel(activeBackend, selectedModel, availableModels);
              const showProvider =
                activeBackend === 'agy' &&
                !meta.modelLabel.toLowerCase().includes(meta.provider.toLowerCase());
              return (
                <p
                  className={`state-agent-subtitle state-agent-model ${
                    meta.isThirdPartyAgy ? 'is-third-party' : ''
                  }`}
                >
                  <BoltIcon size={11} />
                  <span>
                    {showProvider ? (
                      <>
                        {meta.provider} · <strong>{meta.modelLabel}</strong>
                      </>
                    ) : (
                      <strong>{meta.modelLabel}</strong>
                    )}
                  </span>
                </p>
              );
            })()}
          </div>
          {AGENTS[activeBackend].stage && (
            <p className="preview-note agent-stage-note">
              <span className="agent-alpha-tag">{AGENTS[activeBackend].stage}</span>
              <span>Early support in Orbit, expect rough edges</span>
            </p>
          )}
          {!AGENTS[activeBackend].implemented ? (
            <p className="preview-note">
              <span className="chip chip-pending">Preview</span>
              <span>Not connected yet</span>
            </p>
          ) : agentUnavailable ? (
            <div className="unavailable-callout" role="status">
              <FxDecor kind="blobs" />
              <div className="unavailable-callout-head">
                <span className="unavailable-callout-icon" aria-hidden="true">
                  <AlertIcon size={15} />
                </span>
                <span>{AGENTS[activeBackend].name} needs setup on {targetLabel || (activeTarget === 'phone' ? 'Phone' : 'PC')}</span>
              </div>
              <p className="unavailable-callout-body">
                {activeBackend === 'local'
                  ? 'Make sure localcoder or Ollama is running on your PC bridge.'
                  : `Install the ${AGENTS[activeBackend].name} CLI on this bridge to start chatting.`}
              </p>
              <div className="unavailable-callout-actions">
                {onRunAgySetup &&
                  (activeBackend === 'claude' ||
                    activeBackend === 'codex' ||
                    (activeBackend === 'agy' && activeTarget === 'phone')) && (
                    <button
                      type="button"
                      className="btn-primary btn-sm"
                      disabled={setupRunning}
                      onClick={onRunAgySetup}
                    >
                      <span>
                        {setupRunning
                          ? 'Installing…'
                          : activeBackend === 'claude'
                            ? 'Install Claude Code'
                            : activeBackend === 'codex'
                              ? 'Install Codex CLI'
                              : 'Install Antigravity CLI'}
                      </span>
                    </button>
                  )}
                <button type="button" className="btn-secondary btn-sm" onClick={onNewSession} disabled={setupRunning}>
                  <RefreshIcon size={13} />
                  <span>Check again</span>
                </button>
              </div>
            </div>
          ) : (
            <div className="suggest-grid">
              {SUGGESTIONS.map((sg) => {
                const Icon = TOOL_ICON[sg.tone];
                return (
                  <button
                    key={sg.title}
                    type="button"
                    className={`suggest-card tone-${sg.tone}`}
                    onClick={() => (onSuggest ? onSuggest(sg.prompt) : onNewSession())}
                  >
                    <span className="tool-icon" aria-hidden="true">
                      <Icon size={14} />
                    </span>
                    <span className="suggest-title">{sg.title}</span>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      ) : (
        <div className="message-list">
          {messages.map((msg) => (
            <MessageItem key={msg.id} msg={msg} who={msg.backend || activeBackend} onOpenFile={openFile} />
          ))}
        </div>
      )}

      <PermissionCard permission={pendingPermission} onRespond={onRespondPermission} />

      <div ref={endRef} />
      </main>
    </div>
  );
};

const SUGGESTIONS: Array<{ title: string; prompt: string; tone: ToolTone }> = [
  {
    title: 'Map this repo',
    prompt: 'Give me a quick map of this repository: main modules, entry points and how data flows between them.',
    tone: 'read',
  },
  {
    title: 'Run the tests',
    prompt: 'Find and run the test suite, then summarise any failures and propose fixes.',
    tone: 'exec',
  },
  {
    title: 'Review my diff',
    prompt: 'Review the uncommitted git diff for bugs and risky changes.',
    tone: 'search',
  },
  {
    title: 'Plan a feature',
    prompt: 'Help me plan a new feature step by step before touching any code. Ask me what it should do first.',
    tone: 'edit',
  },
];

/** Decorative 3D orbital illustration: each agent has a distinct celestial world and 3D orbiting moons. */
const OrbitScene: React.FC<{ backend: AgentBackend; small?: boolean }> = ({ backend, small }) => (
  <div
    className={`orbit-scene orbit-planet-${backend} ${small ? 'orbit-scene-small' : ''}`}
    aria-hidden="true"
  >
    <div className="orbit-stage">
      <span className="orbit-aura" />
      <span className="orbit-planetary-ring orbit-planetary-ring-a" />
      {(backend === 'codex' || backend === 'claude') && (
        <span className="orbit-planetary-ring orbit-planetary-ring-b" />
      )}
      <span className="orbit-planet">
        <span className="orbit-planet-surface" />
        <span className="orbit-planet-sheen" />
      </span>
      <span className="orbit-track orbit-track-1">
        <span className="orbit-carrier orbit-carrier-1">
          <span className="orbit-moon-3d orbit-moon-primary" />
        </span>
      </span>
      <span className="orbit-track orbit-track-2">
        <span className="orbit-carrier orbit-carrier-2">
          <span className="orbit-moon-3d orbit-moon-secondary" />
        </span>
      </span>
    </div>
  </div>
);
