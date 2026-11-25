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
  CheckIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  PlusIcon,
  RefreshIcon,
  ShieldIcon,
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
  onRespondPermission: (rpcId: number | string, optionId: string, cancelled?: boolean) => void;
}

const StepChecklist: React.FC<{ steps: StepItem[] }> = ({ steps }) => {
  const [open, setOpen] = useState(true);
  if (steps.length === 0) return null;
  const doneCount = steps.filter((s) => s.status === 'completed').length;

  return (
    <section className="steps-card" aria-label="Agent steps">
      <button
        type="button"
        className="steps-header"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
      >
        <span className="steps-title-row">
          {open ? <ChevronDownIcon size={15} /> : <ChevronRightIcon size={15} />}
          <span>Steps</span>
        </span>
        <span className="tabular-meta">
          {doneCount}/{steps.length} done
        </span>
      </button>
      {open && (
        <ol className="steps-list">
          {steps.map((s) => (
            <li key={s.id} className={`step-row step-${s.status}`}>
              <span className="step-badge" aria-label={s.status}>
                {s.status === 'completed' ? (
                  <CheckIcon size={12} />
                ) : s.status === 'in_progress' ? (
                  <span className="dot-pulse" />
                ) : s.status === 'failed' ? (
                  '✕'
                ) : (
                  '○'
                )}
              </span>
              <span className="step-label">{s.title}</span>
            </li>
          ))}
        </ol>
      )}
    </section>
  );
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

  return (
    <div className="tool-item">
      <button
        type="button"
        className="tool-header"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
      >
        <span className="tool-title-wrap">
          <WrenchIcon size={13} />
          <span className="tool-title" title={tc.title}>
            {tc.title}
          </span>
        </span>
        <span className={`chip chip-${tc.status}`}>
          {tc.status === 'completed' && <CheckIcon size={11} />}
          {tc.status === 'failed' && <AlertIcon size={11} />}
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
        {open ? <ChevronDownIcon size={14} /> : <ChevronRightIcon size={14} />}
        <span>Thinking</span>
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
            <AlertIcon size={16} />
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
            <AlertIcon size={16} />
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
          <div className="spinner" aria-hidden="true" />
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
        <div className="state-center">
          <h2 className="state-title">
            Ready to run {activeBackend === 'claude' ? 'Claude Code' : 'Antigravity'}
          </h2>
          <p className="state-body">
            Send a prompt below to start working in your{' '}
            {activeTarget === 'phone' ? 'local Termux' : 'remote PC'} workspace, or type{' '}
            <code className="md-inline-code">/</code> for slash commands.
          </p>
          <button type="button" className="btn-secondary" onClick={onNewSession}>
            <PlusIcon size={16} />
            <span>Create new session</span>
          </button>
        </div>
      ) : (
        <div className="message-list">
          {messages.map((msg) => (
            <article key={msg.id} className={`msg msg-${msg.role}`}>
              <div className="msg-meta">
                <span className="msg-author">
                  {msg.role === 'user'
                    ? 'You'
                    : msg.role === 'assistant'
                      ? (msg.backend || activeBackend) === 'claude'
                        ? 'Claude'
                        : 'Antigravity'
                      : 'System'}
                </span>
                <time className="tabular-meta">
                  {new Date(msg.timestamp).toLocaleTimeString([], {
                    hour: '2-digit',
                    minute: '2-digit',
                  })}
                </time>
              </div>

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
                  <span className="dot-pulse" />
                  <span>Thinking…</span>
                </div>
              )}
              {msg.error && (
                <div className="msg-error">
                  <AlertIcon size={14} />
                  <span>{msg.error}</span>
                </div>
              )}
            </article>
          ))}
        </div>
      )}

      {pendingPermission && (
        <section className="permission-card" role="dialog" aria-label="Tool approval required">
          <div className="permission-head">
            <ShieldIcon size={16} />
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
                          ? 'btn-success btn-sm'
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
                  className="btn-success btn-sm"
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
