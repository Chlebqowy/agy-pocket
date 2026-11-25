import React, { useEffect, useMemo, useRef, useState } from 'react';
import { AgentBackend, SessionUsage, SlashCommand, WindowUsageLimits } from '../types';
import { BoltIcon, SendIcon, SlashIcon, StopIcon } from './Icons';

interface ModelOption {
  id: string;
  label: string;
}

interface ComposerProps {
  disabled: boolean;
  disabledReason?: string;
  isStreaming: boolean;
  backend: AgentBackend;
  agentUnavailable?: boolean;
  mode: string;
  effort: string;
  model: string;
  availableModels?: Array<{ modelId?: string; id?: string; name?: string }>;
  usage?: SessionUsage | null;
  usageLimits?: WindowUsageLimits | null;
  onRefreshUsage?: () => void;
  prefill?: { text: string; nonce: number } | null;
  onSend: (text: string) => void;
  onRunCommand: (cmd: string) => void;
  onStop: () => void;
  onChangeMode: (mode: string) => void;
  onChangeEffort: (effort: string) => void;
  onChangeModel: (model: string) => void;
}

const SLASH_COMMANDS: SlashCommand[] = [
  // Shell & CLI runners (from Orbit Deck)
  { name: '/run', description: 'Run a shell command in workspace (or !cmd)', hint: '/run ls -la' },
  { name: '/sh', description: 'Alias for /run — execute shell command', hint: '/sh git status' },
  { name: '/agy', description: 'Switch to agy or run agy CLI subcommand', hint: '/agy mcp list' },
  { name: '/models', description: 'Run `agy models`' },
  { name: '/agents', description: 'Run `agy agents`' },
  { name: '/mcp', description: 'Run `agy mcp list`' },
  { name: '/plugins', description: 'Run `agy plugins list`' },
  // App & session commands (from Orbit Deck)
  { name: '/new', description: 'Start a new session' },
  { name: '/clear', description: 'Clear chat stream' },
  { name: '/halt', description: 'Stop active agent turn' },
  { name: '/theme', description: 'Switch theme (Orbit, Light, Chezmoi)' },
  { name: '/backend', description: 'Switch agent (agy or claude)', hint: '/backend claude' },
  { name: '/claude', description: 'Switch to Claude Code (optional prompt)', hint: '/claude ' },
  { name: '/model', description: 'Switch model', hint: '/model opus' },
  { name: '/mode', description: 'Switch mode (auto, accept-edits, plan)', hint: '/mode plan' },
  { name: '/effort', description: 'Set effort (low, medium, high, max)', hint: '/effort high' },
  { name: '/sync', description: 'Sync .claude & .gemini git setup (pull|push|status)', hint: '/sync pull' },
  { name: '/login', description: 'Sign in to the active agent (opens TUI)' },
  { name: '/tui', description: 'Open the raw CLI TUI tab' },
  { name: '/reconnect', description: 'Restart / reconnect bridge' },
  { name: '/update-bridge', description: 'Re-run termux-setup.sh and restart Termux bridge' },
  // Agent slash commands (forwarded to active backend)
  { name: '/plan', description: 'Step-by-step planning before execution' },
  { name: '/goal', description: 'Thorough long-running goal mode' },
  { name: '/compact', description: 'Compact conversation context' },
  { name: '/boost', description: 'Deep thinking & rigorous verification' },
  { name: '/grill-me', description: 'Interactive interview on a plan' },
  { name: '/teamwork', description: 'Multi-agent team workflow' },
  { name: '/swarm', description: 'Shared-board agent swarm' },
  { name: '/browser', description: 'Web browsing & interaction' },
  { name: '/schedule', description: 'One-shot timer or recurring cron' },
  { name: '/learn', description: 'Persist learned behavior' },
  { name: '/handoff', description: 'Write a handoff for another session' },
  { name: '/pickup', description: 'Pick up a handoff from another session' },
];

const DEFAULT_CLAUDE_MODELS: ModelOption[] = [
  { id: 'opus', label: 'Claude Opus (latest)' },
  { id: 'sonnet', label: 'Claude Sonnet (latest)' },
  { id: 'haiku', label: 'Claude Haiku (latest)' },
];

const DEFAULT_AGY_MODELS: ModelOption[] = [
  { id: 'gemini-4-neon', label: 'Gemini 4 Neon' },
  { id: 'gemini-3-pro', label: 'Gemini 3 Pro' },
  { id: 'gemini-3-flash', label: 'Gemini 3 Flash' },
  { id: 'claude-opus', label: 'Claude Opus' },
  { id: 'claude-sonnet', label: 'Claude Sonnet' },
];

const EFFORT_LEVELS = ['low', 'medium', 'high', 'max'] as const;

function formatTokens(n: number): string {
  if (n >= 1000000) return `${(n / 1000000).toFixed(1)}M`;
  if (n >= 1000) return `${(n / 1000).toFixed(1)}k`;
  return String(n);
}

export const Composer: React.FC<ComposerProps> = ({
  disabled,
  disabledReason,
  isStreaming,
  backend,
  agentUnavailable = false,
  mode,
  effort,
  model,
  availableModels,
  usage,
  usageLimits,
  onRefreshUsage,
  prefill,
  onSend,
  onRunCommand,
  onStop,
  onChangeMode,
  onChangeEffort,
  onChangeModel,
}) => {
  const [text, setText] = useState('');
  const [showSlash, setShowSlash] = useState(false);
  const [showModels, setShowModels] = useState(false);
  const inputRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (!prefill) return;
    setText(prefill.text);
    setShowSlash(false);
    inputRef.current?.focus();
  }, [prefill]);

  const modelOptions: ModelOption[] = useMemo(() => {
    if (agentUnavailable) return [];
    if (availableModels && availableModels.length > 0) {
      return availableModels.map((m) => ({
        id: m.modelId || m.id || m.name || 'default',
        label: m.name || m.modelId || m.id || 'default',
      }));
    }
    return backend === 'claude' ? DEFAULT_CLAUDE_MODELS : DEFAULT_AGY_MODELS;
  }, [availableModels, backend, agentUnavailable]);

  const filteredCommands = useMemo(() => {
    if (!showSlash && !text.startsWith('/')) return [];
    const raw = text.startsWith('/') ? text.toLowerCase().trim() : '/';
    if (raw === '/') return SLASH_COMMANDS;
    const token = raw.split(/\s+/)[0];
    return SLASH_COMMANDS.filter(
      (c) => c.name.startsWith(token) || c.description.toLowerCase().includes(token.slice(1))
    );
  }, [showSlash, text]);

  const handleSubmit = (e?: React.FormEvent) => {
    e?.preventDefault();
    const trimmed = text.trim();
    if (!trimmed || disabled) return;

    if (trimmed.startsWith('/') || trimmed.startsWith('!')) {
      onRunCommand(trimmed);
      setText('');
      setShowSlash(false);
      return;
    }

    onSend(trimmed);
    setText('');
    setShowSlash(false);
  };

  const pickCommand = (cmd: SlashCommand) => {
    if (cmd.hint) {
      setText(`${cmd.name} `);
      setShowSlash(false);
      inputRef.current?.focus();
    } else {
      setShowSlash(false);
      setText('');
      onRunCommand(cmd.name);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleSubmit();
    } else if (e.key === 'Escape') {
      setShowSlash(false);
      setShowModels(false);
    }
  };

  const usageSummary = useMemo(() => {
    const parts: string[] = [];
    if (usageLimits) {
      const p5 = Math.round((usageLimits.pct5h || 0) * 100);
      const p7 = Math.round((usageLimits.pct7d || 0) * 100);
      parts.push(`5h ${p5}% · 7d ${p7}%`);
    }
    if (usage?.contextWindow && usage.inputTokens) {
      const pct = Math.min(100, Math.round((usage.inputTokens / usage.contextWindow) * 100));
      parts.push(`ctx ${pct}%`);
    } else if (!usageLimits && usage) {
      if (usage.inputTokens || usage.outputTokens) {
        parts.push(`${formatTokens(usage.inputTokens)} in / ${formatTokens(usage.outputTokens)} out`);
      }
      if (typeof usage.costUsd === 'number') {
        parts.push(`$${usage.costUsd.toFixed(3)}`);
      }
    }
    return parts.length > 0 ? parts.join(' · ') : null;
  }, [usage, usageLimits]);

  return (
    <div className="composer-wrap">
      {showModels && modelOptions.length > 0 && (
        <div className="slash-menu" role="listbox" aria-label="Select model">
          {modelOptions.map((m) => (
            <button
              key={m.id}
              type="button"
              role="option"
              aria-selected={model === m.id}
              className="slash-item"
              onClick={() => {
                onChangeModel(m.id);
                setShowModels(false);
              }}
            >
              <span className="slash-name">{m.label}</span>
              <span className="slash-desc">{m.id}</span>
            </button>
          ))}
        </div>
      )}

      {!showModels && filteredCommands.length > 0 && (
        <div className="slash-menu" role="listbox" aria-label="Slash commands">
          {filteredCommands.map((cmd) => (
            <button
              key={cmd.name}
              type="button"
              role="option"
              aria-selected={false}
              className="slash-item"
              onClick={() => pickCommand(cmd)}
            >
              <span className="slash-name">{cmd.name}</span>
              <span className="slash-desc">{cmd.description}</span>
            </button>
          ))}
        </div>
      )}

      <form className="composer" onSubmit={handleSubmit}>
        <div className="composer-meta-row">
          <button
            type="button"
            className={`meta-pill pill-mode mode-${mode || 'auto'}`}
            onClick={() => {
              const order = ['auto', 'accept-edits', 'plan'];
              const next = order[(order.indexOf(mode) + 1) % order.length];
              onChangeMode(next);
            }}
            title="Mode: auto → accept-edits → plan"
          >
            <span className="pill-dot" aria-hidden="true" />
            <span>{mode || 'auto'}</span>
          </button>
          <button
            type="button"
            className="meta-pill pill-effort"
            onClick={() => {
              const idx = EFFORT_LEVELS.indexOf(effort as any);
              const next = EFFORT_LEVELS[(idx + 1) % EFFORT_LEVELS.length];
              onChangeEffort(next);
            }}
            title="Effort: low → medium → high → max"
          >
            <span className="effort-bars" aria-hidden="true">
              {EFFORT_LEVELS.map((lvl, i) => (
                <i
                  key={lvl}
                  className={i <= Math.max(0, EFFORT_LEVELS.indexOf((effort || 'medium') as any)) ? 'on' : ''}
                />
              ))}
            </span>
            <span>{effort || 'medium'}</span>
          </button>
          <button
            type="button"
            className="meta-pill pill-model"
            disabled={agentUnavailable}
            onClick={() => {
              if (agentUnavailable) return;
              setShowModels((s) => !s);
              setShowSlash(false);
            }}
            aria-expanded={showModels}
            title={
              agentUnavailable
                ? `Set up ${backend === 'claude' ? 'Claude Code' : 'Antigravity'} first to load models`
                : 'Choose model'
            }
          >
            <BoltIcon size={11} />
            <span>
              {agentUnavailable
                ? 'Unavailable'
                : model || (backend === 'claude' ? 'sonnet' : 'gemini-4-neon')}
            </span>
          </button>
          <button
            type="button"
            className="meta-pill pill-icon"
            onClick={() => {
              setShowSlash((s) => !s);
              setShowModels(false);
            }}
            aria-expanded={showSlash}
            title="Slash commands"
            aria-label="Slash commands"
          >
            <SlashIcon size={13} />
          </button>
          {usageSummary && (
            <button
              type="button"
              className="meta-pill usage-meta"
              onClick={() => onRefreshUsage?.()}
              title={
                usageLimits?.exact
                  ? 'Live OAuth 5h / 7d usage (tap to refresh)'
                  : 'Rolling 5h / 7d usage estimate (tap to refresh)'
              }
            >
              <span className="tabular-meta">{usageSummary}</span>
            </button>
          )}
        </div>

        <div className="composer-input-row">
          <label htmlFor="prompt-input" className="sr-only">
            Message agent
          </label>
          <textarea
            ref={inputRef}
            id="prompt-input"
            className="composer-textarea"
            rows={1}
            value={text}
            onChange={(e) => {
              setText(e.target.value);
              if (!e.target.value.startsWith('/')) setShowSlash(false);
            }}
            onKeyDown={handleKeyDown}
            placeholder={
              disabled
                ? disabledReason || 'Connect to send a prompt…'
                : `Message ${backend === 'claude' ? 'Claude' : 'agy'}`
            }
            disabled={disabled && !isStreaming}
          />
          {isStreaming ? (
            <button
              type="button"
              className="btn-danger btn-icon btn-send"
              onClick={onStop}
              aria-label="Stop generation"
              title="Cancel current turn"
            >
              <StopIcon size={16} />
            </button>
          ) : (
            <button
              type="submit"
              className="btn-primary btn-icon btn-send"
              disabled={disabled || !text.trim()}
              aria-label="Send prompt"
              title={disabled ? disabledReason || 'Not connected' : 'Send prompt (Enter)'}
            >
              <SendIcon size={18} />
            </button>
          )}
        </div>
      </form>
    </div>
  );
};
