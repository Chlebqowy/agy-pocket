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
  RefreshIcon,
  SearchIcon,
  ShieldIcon,
  SparkIcon,
  TerminalIcon,
  WrenchIcon,
} from './Icons';
import { Markdown } from './Markdown';
import { AGENTS, AgentIcon, describeSelectedModel } from '../agents';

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
  onNewSession: () => void;
  onSuggest?: (text: string) => void;
  onRespondPermission: (rpcId: number | string, optionId: string, cancelled?: boolean) => void;
  onOpenFile?: (path: string, mode: 'default' | 'editor' | 'visual') => void;
}

interface ExtractedFile {
  path: string;
  name: string;
  action: string;
  added: number;
  removed: number;
}

function countLines(s: unknown): number {
  if (typeof s !== 'string' || !s) return 0;
  return s.split(/\r?\n/).length;
}

function computeDiffCounts(oldStr: string, newStr: string): { added: number; removed: number } {
  const oldLines = oldStr ? oldStr.split(/\r?\n/) : [];
  const newLines = newStr ? newStr.split(/\r?\n/) : [];
  // Trim common prefix & suffix for a concise, accurate changed-line count
  let start = 0;
  while (start < oldLines.length && start < newLines.length && oldLines[start] === newLines[start]) {
    start++;
  }
  let endOld = oldLines.length - 1;
  let endNew = newLines.length - 1;
  while (endOld >= start && endNew >= start && oldLines[endOld] === newLines[endNew]) {
    endOld--;
    endNew--;
  }
  return {
    removed: Math.max(0, endOld - start + 1),
    added: Math.max(0, endNew - start + 1),
  };
}

function extractMessageFiles(msg: ChatMessage): ExtractedFile[] {
  const seen = new Map<string, ExtractedFile>();
  const add = (rawPath: string, action: string, added = 0, removed = 0) => {
    const clean = rawPath.replace(/^file:\/+/i, (m) => (m.length === 8 ? '/' : '')).split('#')[0].trim();
    if (!clean) return;
    const key = clean.toLowerCase();
    const parts = clean.split(/[\\/]/);
    const name = parts[parts.length - 1] || clean;
    const prev = seen.get(key);
    if (!prev) {
      seen.set(key, { path: clean, name, action, added, removed });
    } else {
      const nextAction =
        action === 'Written' || action === 'Edited'
          ? action
          : prev.action;
      seen.set(key, {
        ...prev,
        action: nextAction,
        added: prev.added + added,
        removed: prev.removed + removed,
      });
    }
  };

  if (Array.isArray(msg.toolCalls)) {
    for (const tc of msg.toolCalls) {
      const t = (tc.title || '').toLowerCase();
      const action =
        t.includes('write') || t.includes('create')
          ? 'Written'
          : t.includes('edit') || t.includes('replace')
            ? 'Edited'
            : t.includes('read') || t.includes('view')
              ? 'Read'
              : 'File';
      let filePath = '';
      let added = 0;
      let removed = 0;

      if (tc.input) {
        try {
          const obj = JSON.parse(tc.input);
          const candidate =
            obj.file_path || obj.path || obj.Path || obj.TargetFile || obj.AbsolutePath || obj.notebook_path;
          if (typeof candidate === 'string') filePath = candidate;

          if (Array.isArray(obj.edits)) {
            for (const ed of obj.edits) {
              const d = computeDiffCounts(String(ed.old_string ?? ed.Target ?? ''), String(ed.new_string ?? ed.Replacement ?? ''));
              added += d.added;
              removed += d.removed;
            }
          } else if (obj.old_string !== undefined || obj.new_string !== undefined) {
            const d = computeDiffCounts(String(obj.old_string ?? ''), String(obj.new_string ?? ''));
            added += d.added;
            removed += d.removed;
          } else if (obj.Target !== undefined || obj.Replacement !== undefined) {
            const d = computeDiffCounts(String(obj.Target ?? ''), String(obj.Replacement ?? ''));
            added += d.added;
            removed += d.removed;
          } else if (action === 'Written' && (obj.content !== undefined || obj.Content !== undefined)) {
            added += countLines(obj.content ?? obj.Content);
          }
        } catch {
          const m = tc.input.match(/(?:file_path|path|Path)\s*[:=]\s*["']?([^\s"',\n)]+)/);
          if (m?.[1]) filePath = m[1];
        }
      }

      if (added === 0 && removed === 0 && tc.output) {
        const diffMatch = tc.output.match(/\(\+(\d+)\s*\/\s*-(\d+)\s*lines?\)/i);
        if (diffMatch) {
          added = Number(diffMatch[1]) || 0;
          removed = Number(diffMatch[2]) || 0;
        }
      }

      if (filePath) add(filePath, action, added, removed);
    }
  }

  if (msg.text) {
    const linkRe = /\[[^\]]+\]\((file:\/\/[^\s)]+)\)/g;
    let m: RegExpExecArray | null;
    while ((m = linkRe.exec(msg.text)) !== null) {
      add(m[1], 'File');
    }
  }

  return Array.from(seen.values());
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
  onNewSession,
  onSuggest,
  onRespondPermission,
  onOpenFile,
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
              {activeTarget === 'phone' && (
                <div className="termux-req-box">
                  <strong>Android Termux requirements:</strong>
                  <ol>
                    <li>Install <strong>Termux from F-Droid</strong> (not Google Play).</li>
                    <li>In Termux, run <code>termux-setup-storage</code> and grant storage access.</li>
                    <li>Run <code>bash /sdcard/agy-pocket-bridge/termux-setup.sh</code> once (future Orbit updates auto-sync &amp; restart it).</li>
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
                      {msg.toolCalls.map((tc) => (
                        <ToolCallRow key={tc.id} tc={tc} />
                      ))}
                    </div>
                  )}

                  {msg.text && <Markdown text={msg.text} onOpenFile={onOpenFile} />}
                  {onOpenFile && (() => {
                    const files = extractMessageFiles(msg);
                    if (files.length === 0) return null;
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
