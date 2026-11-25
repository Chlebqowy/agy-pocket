import React, { useEffect, useRef, useState } from 'react';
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
  PlusIcon,
  RefreshIcon,
  SearchIcon,
  ShieldIcon,
  SparkIcon,
  TerminalIcon,
  WrenchIcon,
} from './Icons';
import { Markdown } from './Markdown';

export interface AgyCliError {
  message: string;
  stderr?: string;
  hint?: string;
}

interface ChatViewProps {
  connectionState: ConnectionState;
  errorText?: string;
  agyError?: AgyCliError | null;
  activeTarget: TargetKind;
  activeBackend?: AgentBackend;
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
  onNewSession: () => void;
  onSuggest?: (text: string) => void;
  onRespondPermission: (rpcId: number | string, optionId: string, cancelled?: boolean) => void;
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

type ToolTone = 'read' | 'edit' | 'exec' | 'search' | 'web' | 'other';

function toolTone(tc: ToolCallItem): ToolTone {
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
  other: WrenchIcon,
};

const ToolCallRow: React.FC<{ tc: ToolCallItem }> = ({ tc }) => {
  const [open, setOpen] = useState(false);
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

export const ChatView: React.FC<ChatViewProps> = ({
  connectionState,
  errorText,
  agyError,
  activeTarget,
  activeBackend = 'agy',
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
  onNewSession,
  onSuggest,
  onRespondPermission,
}) => {
  const endRef = useRef<HTMLDivElement>(null);
  const setupLogRef = useRef<HTMLPreElement>(null);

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
            </div>
          </div>
          <div className="banner-actions">
            <button type="button" className="btn-secondary btn-sm" onClick={onRetryConnect}>
              <RefreshIcon size={14} />
              <span>Retry</span>
            </button>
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
                    : 'Setting up glibc + agy in Termux…'
                  : activeBackend === 'claude'
                    ? 'Claude CLI error'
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
            {onRunAgySetup && (activeTarget === 'phone' || activeBackend === 'claude') && (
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
          <OrbitScene small />
          <h2 className="state-title">
            {connectionState === 'starting_termux'
              ? `Starting Termux bridge…`
              : `Connecting to ${activeTarget === 'phone' ? 'Phone' : 'PC'} bridge…`}
          </h2>
          <p className="state-body">
            {connectionState === 'starting_termux'
              ? 'Launching ~/.agy-pocket/start-bridge.sh in Termux.'
              : 'Waiting for WebSocket handshake with the Orbit bridge.'}
          </p>
        </div>
      ) : messages.length === 0 ? (
        <div className="state-center state-hero">
          <OrbitScene />
          <p className="state-eyebrow">
            {activeTarget === 'phone' ? 'Termux on this phone' : 'Remote PC'}
          </p>
          <h2 className="state-title state-title-hero">
            Ready to launch{' '}
            <span className="agent-text">
              {activeBackend === 'claude' ? 'Claude Code' : 'Antigravity'}
            </span>
          </h2>
          <p className="state-body">
            Pick a starter or write your own prompt below. Type{' '}
            <code className="md-inline-code">/</code> for commands.
          </p>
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
                    <Icon size={16} />
                  </span>
                  <span className="suggest-title">{sg.title}</span>
                  <span className="suggest-sub">{sg.sub}</span>
                </button>
              );
            })}
          </div>
          <button type="button" className="btn-ghost btn-sm" onClick={onNewSession}>
            <PlusIcon size={14} />
            <span>Create new session</span>
          </button>
        </div>
      ) : (
        <div className="message-list">
          {messages.map((msg) => {
            const who = msg.backend || activeBackend;
            const time = new Date(msg.timestamp).toLocaleTimeString([], {
              hour: '2-digit',
              minute: '2-digit',
            });
            if (msg.role === 'user') {
              return (
                <article key={msg.id} className="msg msg-user">
                  <div className="bubble">
                    <span className="sr-only">You: </span>
                    {msg.text}
                  </div>
                  <time className="tabular-meta">{time}</time>
                </article>
              );
            }
            return (
              <article key={msg.id} className={`msg msg-${msg.role} agent-${who}`}>
                <div className="msg-meta">
                  <span className="avatar" aria-hidden="true">
                    {msg.role === 'system' ? (
                      <WrenchIcon size={14} />
                    ) : who === 'claude' ? (
                      <SparkIcon size={15} />
                    ) : (
                      <OrbitIcon size={15} />
                    )}
                  </span>
                  <span className="msg-author">
                    {msg.role === 'assistant' ? (who === 'claude' ? 'Claude' : 'Antigravity') : 'System'}
                  </span>
                  <time className="tabular-meta">{time}</time>
                </div>

                <div className="msg-body">
                  {msg.thinking && <ThinkingBlock text={msg.thinking} />}

                  {msg.toolCalls && msg.toolCalls.length > 0 && (
                    <div className="tool-list">
                      {msg.toolCalls.map((tc) => (
                        <ToolCallRow key={tc.id} tc={tc} />
                      ))}
                    </div>
                  )}

                  {msg.text && <Markdown text={msg.text} />}
                  {msg.streaming && !msg.text && (
                    <div className="streaming-hint">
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
          })}
        </div>
      )}

      {pendingPermission && (
        <section className="permission-card" role="dialog" aria-label="Tool approval required">
          <div className="permission-head">
            <span className="permission-icon" aria-hidden="true">
              <ShieldIcon size={18} />
            </span>
            <span>Approval required</span>
          </div>
          <p className="permission-title">
            {pendingPermission.toolCall?.title || 'Run tool action'}
          </p>
          {pendingPermission.toolCall?.rawInput != null && (
            <pre className="tool-pre">
              {typeof pendingPermission.toolCall.rawInput === 'string'
                ? pendingPermission.toolCall.rawInput
                : JSON.stringify(pendingPermission.toolCall.rawInput, null, 2)}
            </pre>
          )}
          <div className="permission-actions">
            {pendingPermission.options.length > 0 ? (
              pendingPermission.options.map((opt) => {
                const isReject = opt.kind?.startsWith('reject');
                const isAllowOnce = opt.kind === 'allow_once';
                return (
                  <button
                    key={opt.optionId}
                    type="button"
                    className={
                      isReject
                        ? 'btn-danger btn-sm'
                        : isAllowOnce
                          ? 'btn-primary btn-sm'
                          : 'btn-secondary btn-sm'
                    }
                    onClick={() =>
                      onRespondPermission(pendingPermission.rpcId, opt.optionId, false)
                    }
                  >
                    {opt.name}
                  </button>
                );
              })
            ) : (
              <>
                <button
                  type="button"
                  className="btn-primary btn-sm"
                  onClick={() => onRespondPermission(pendingPermission.rpcId, 'allow_once', false)}
                >
                  Allow once
                </button>
                <button
                  type="button"
                  className="btn-danger btn-sm"
                  onClick={() => onRespondPermission(pendingPermission.rpcId, 'reject_once', true)}
                >
                  Deny
                </button>
              </>
            )}
          </div>
        </section>
      )}

      <div ref={endRef} />
      </main>
    </div>
  );
};

const SUGGESTIONS: Array<{ title: string; sub: string; prompt: string; tone: ToolTone }> = [
  {
    title: 'Map this repo',
    sub: 'Modules, entry points, data flow',
    prompt: 'Give me a quick map of this repository: main modules, entry points and how data flows between them.',
    tone: 'read',
  },
  {
    title: 'Run the tests',
    sub: 'Find the suite, fix failures',
    prompt: 'Find and run the test suite, then summarise any failures and propose fixes.',
    tone: 'exec',
  },
  {
    title: 'Review my changes',
    sub: 'Bugs in the current diff',
    prompt: 'Review the uncommitted git diff for bugs and risky changes.',
    tone: 'search',
  },
  {
    title: 'Plan a feature',
    sub: 'Step by step, before editing',
    prompt: 'Help me plan a new feature step by step before touching any code. Ask me what it should do first.',
    tone: 'edit',
  },
];

/** Decorative orbit illustration for the empty and loading states. */
const OrbitScene: React.FC<{ small?: boolean }> = ({ small }) => (
  <div className={`orbit-scene ${small ? 'orbit-scene-small' : ''}`} aria-hidden="true">
    <span className="orbit-ring orbit-ring-1">
      <span className="orbit-moon" />
    </span>
    <span className="orbit-ring orbit-ring-2">
      <span className="orbit-moon orbit-moon-2" />
    </span>
    <span className="orbit-planet" />
  </div>
);
