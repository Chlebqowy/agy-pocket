import React, { useEffect, useMemo, useRef, useState } from 'react';
import { AgentBackend, SessionUsage, SlashCommand, WindowUsageLimits } from '../types';
import { BoltIcon, SendIcon, SlashIcon, StopIcon } from './Icons';
import { AGENTS, agentMode, defaultModel } from '../agents';

interface ModelOption {
  id: string;
  label: string;
  /** Secondary text in the picker (id, or mode · runtime for local models) */
  desc?: string;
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
  { name: '/rename', description: 'Rename the current session', hint: '/rename My session title' },
  { name: '/cd', description: 'Change working directory', hint: '/cd ~/projects' },
  { name: '/clear', description: 'Clear chat stream' },
  { name: '/halt', description: 'Stop active agent turn' },
  { name: '/theme', description: 'Switch color theme' },
  { name: '/backend', description: 'Switch agent (agy, claude, codex, local)', hint: '/backend claude' },
  { name: '/claude', description: 'Switch to Claude Code (optional prompt)', hint: '/claude ' },
  { name: '/codex', description: 'Switch to OpenAI Codex (optional prompt)', hint: '/codex ' },
  { name: '/local', description: 'Switch to Local LLM on PC (optional prompt)', hint: '/local ' },
  { name: '/cloud', description: 'Global cloud conversations (sync|save|list)', hint: '/cloud sync' },
  { name: '/rc', description: 'Start/stop Claude Remote Control on PC (start|stop)', hint: '/rc start' },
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

  const agent = AGENTS[backend];
  const currentMode = agentMode(agent, mode);
  const efforts = agent.efforts;

  const modelOptions: ModelOption[] = useMemo(() => {
    if (agentUnavailable) return [];
    if (availableModels && availableModels.length > 0) {
      return availableModels.map((m) => ({
        id: m.modelId || m.id || m.name || 'default',
        label: m.name || m.modelId || m.id || 'default',
      }));
    }
    return AGENTS[backend].models.map((m) => ({
      id: m.id,
      label: m.label,
      desc: m.mode ? `${m.mode}${m.via ? ` · ${m.via}` : ''}` : m.id,
    }));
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
      if (usageLimits.exact) {
        const p5 = Math.round((usageLimits.pct5h || 0) * 100);
        const p7 = Math.round((usageLimits.pct7d || 0) * 100);
        parts.push(`5h ${p5}% · 7d ${p7}%`);
      } else if (usageLimits.tokensOnly || backend === 'agy') {
        const t5 = usageLimits.tokens5h || 0;
        const t7 = usageLimits.tokens7d || 0;
        if (t5 > 0 || t7 > 0) {
          parts.push(`5h ${formatTokens(t5)} · 7d ${formatTokens(t7)} tok`);
        }
      } else {
        const t5 = usageLimits.tokens5h || 0;
        const t7 = usageLimits.tokens7d || 0;
        if (t5 > 0 || t7 > 0) {
          const p5 = Math.round((usageLimits.pct5h || 0) * 100);
          const p7 = Math.round((usageLimits.pct7d || 0) * 100);
          parts.push(`~5h ${p5}% · 7d ${p7}%`);
        }
      }
    }
    if (typeof usage?.tokensPerSec === 'number' && usage.tokensPerSec > 0) {
      parts.push(`⚡ ${usage.tokensPerSec.toFixed(1)} tok/s`);
    }
    if (usage?.contextWindow && usage.inputTokens) {
      const pct = Math.min(100, Math.round((usage.inputTokens / usage.contextWindow) * 100));
      parts.push(`ctx ${pct}%`);
    } else if (parts.length === 0 && usage) {
      if (usage.inputTokens || usage.outputTokens) {
        parts.push(`${formatTokens(usage.inputTokens)} in / ${formatTokens(usage.outputTokens)} out`);
      }
      if (typeof usage.costUsd === 'number') {
        parts.push(`$${usage.costUsd.toFixed(3)}`);
      }
    }
    return parts.length > 0 ? parts.join(' · ') : null;
  }, [usage, usageLimits, backend]);

  const usageTooltip = useMemo(() => {
    if (usageLimits?.tokensOnly || backend === 'agy') {
      const t5 = formatTokens(usageLimits?.tokens5h || 0);
      const t7 = formatTokens(usageLimits?.tokens7d || 0);
      return `Local Antigravity tokens on this device (5h: ${t5}, 7d: ${t7}). Exact Google quota % is not exposed by agy CLI — tap to refresh.`;
    }
    if (usageLimits && !usageLimits.exact) {
      const t5 = formatTokens(usageLimits.tokens5h || 0);
      const t7 = formatTokens(usageLimits.tokens7d || 0);
      return `Estimated from local transcripts on this device (5h: ${t5}, 7d: ${t7} weighted tokens). Tap to refresh.`;
    }
    return 'Usage summary (tap to refresh)';
  }, [usageLimits, backend]);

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
              <span className="slash-desc">{m.desc || m.id}</span>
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
            className={`meta-pill pill-mode mode-tone-${currentMode.tone}`}
            onClick={() => {
              const list = agent.modes;
              const next = list[(list.indexOf(currentMode) + 1) % list.length].id;
              onChangeMode(next);
              // Local LLM: code and chat use different model families
              const cur = agent.models.find((m) => m.id === model);
              if (cur?.mode && cur.mode !== next) onChangeModel(defaultModel(agent, next));
            }}
            title={`Mode: ${agent.modes.map((m) => m.id).join(' → ')}`}
          >
            <span className="pill-dot" aria-hidden="true" />
            <span>{currentMode.id}</span>
          </button>
          {efforts && (
            <button
              type="button"
              className="meta-pill pill-effort"
              onClick={() => {
                const idx = efforts.indexOf(effort);
                onChangeEffort(efforts[(idx + 1) % efforts.length]);
              }}
              title={`Effort: ${efforts.join(' → ')}`}
            >
              <span className="effort-bars" aria-hidden="true">
                {efforts.map((lvl, i) => (
                  <i
                    key={lvl}
                    className={i <= Math.max(0, efforts.indexOf(effort || 'medium')) ? 'on' : ''}
                  />
                ))}
              </span>
              <span>{efforts.includes(effort) ? effort : 'medium'}</span>
            </button>
          )}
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
                ? `Set up ${agent.name} first to load models`
                : 'Choose model'
            }
          >
            <BoltIcon size={11} />
            <span>
              {agentUnavailable
                ? 'Unavailable'
                : model || defaultModel(agent, currentMode.id)}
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
              title={usageTooltip}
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
                : `Message ${agent.short}`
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
