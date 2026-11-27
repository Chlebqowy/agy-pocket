import React, { useEffect, useMemo, useRef, useState } from 'react';
import { AgentBackend, SessionUsage, SlashCommand, WindowUsageLimits } from '../types';
import { AlertIcon, BoltIcon, CloseIcon, SendIcon, SlashIcon, StopIcon } from './Icons';
import { AGENTS, agentMode, defaultModel } from '../agents';
import { describeUsage } from '../usage';
import { groupByEffort, pickVariant } from '../modelEffort';
import { usePresence, usePresentValue } from '../hooks/usePresence';
import { FxDecor } from './FxDecor';

interface ModelOption {
  id: string;
  label: string;
  /** Secondary text in the picker (id, or mode · runtime for local models) */
  desc?: string;
  efforts?: string[];
  /** Needs special access (e.g. Claude Mythos: verified organizations only) */
  restricted?: boolean;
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
  { name: '/rc', description: 'Join a Claude Remote Control session or manage it on PC', hint: '/rc <link>' },
  { name: '/model', description: 'Switch model', hint: '/model opus' },
  { name: '/mode', description: 'Switch mode (auto, manual, accept-edits, plan)', hint: '/mode plan' },
  { name: '/effort', description: 'Set effort (low, medium, high, max)', hint: '/effort high' },
  { name: '/sync', description: 'Sync .claude & .gemini git setup (pull|push|status)', hint: '/sync pull' },
  { name: '/login', description: 'Sign in to the active agent (opens TUI)' },
  { name: '/tui', description: 'Open the agent TUI tab' },
  { name: '/edit', description: 'Open a file in the Editor tab', hint: '/edit src/main.rs' },
  { name: '/shell', description: 'Open the Shell tab (full terminal)' },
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
  const [customModel, setCustomModel] = useState('');
  const [dismissedNotice, setDismissedNotice] = useState('');
  const [now, setNow] = useState(() => Date.now());
  const inputRef = useRef<HTMLTextAreaElement>(null);

  // Keep reset countdowns current
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(t);
  }, []);

  useEffect(() => {
    if (!prefill) return;
    setText(prefill.text);
    setShowSlash(false);
    inputRef.current?.focus();
  }, [prefill]);

  const agent = AGENTS[backend];
  const currentMode = agentMode(agent, mode);

  // Raw model list (live from the bridge, else the registry fallback)
  const rawModels: ModelOption[] = useMemo(() => {
    if (agentUnavailable) return [];
    if (availableModels && availableModels.length > 0) {
      const list: ModelOption[] = availableModels.map((m) => ({
        id: m.modelId || m.id || m.name || 'default',
        label: m.name || m.modelId || m.id || 'default',
        desc: (m as { description?: string }).description || undefined,
        efforts: (m as { efforts?: string[] }).efforts,
        restricted: Boolean((m as { restricted?: boolean }).restricted) || /verified organizations only/i.test(m.name || ''),
      }));
      // A model picked by ID that the live list doesn't know stays selectable
      if (model && !list.some((m) => m.id === model) && !list.some((m) => m.id.startsWith(`${model}-`))) {
        list.push({ id: model, label: model, desc: 'custom' });
      }
      return list;
    }
    return AGENTS[backend].models.map((m) => ({
      id: m.id,
      label: m.label,
      desc: m.mode ? `${m.mode}${m.via ? ` · ${m.via}` : ''}` : m.id,
    }));
  }, [availableModels, backend, agentUnavailable, model]);

  // Agents like agy put effort in the model ID ("…-high"): show each model once and let the
  // effort pill switch between its variants. Otherwise effort is a separate CLI setting,
  // limited to what the selected model supports when the CLI says so (Claude).
  const effortModel = useMemo(() => groupByEffort(rawModels), [rawModels]);
  const modelOptions = effortModel.groups.size > 0 ? effortModel.options : rawModels;
  const variant = effortModel.variantOf.get(model);
  const group = effortModel.groups.get(variant ? variant.base : model);
  const selectedRaw = rawModels.find((m) => m.id === model);
  const efforts: string[] | null = group
    ? group.variants.map((v) => v.effort)
    : selectedRaw?.efforts && selectedRaw.efforts.length > 0
      ? selectedRaw.efforts
      : effortModel.groups.size > 0
        ? null
        : agent.efforts;
  const currentEffort = variant ? variant.effort : effort;
  const modelLabel = group ? group.label : selectedRaw?.label || model;
  const selectedOptionId = group ? group.base : model;

  const cycleEffort = () => {
    if (!efforts || efforts.length === 0) return;
    const next = efforts[(efforts.indexOf(currentEffort) + 1) % efforts.length];
    if (group) onChangeModel(pickVariant(group, next));
    else onChangeEffort(next);
  };

  const chooseModel = (id: string) => {
    const g = effortModel.groups.get(id);
    onChangeModel(g ? pickVariant(g, currentEffort) : id);
  };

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

  const usageView = useMemo(
    () => describeUsage(agent.name, usageLimits, usage, now),
    [agent.name, usageLimits, usage, now]
  );
  const noticeShown =
    usageView.notice && (usageView.notice.level === 'limit' || usageView.notice.key !== dismissedNotice)
      ? usageView.notice
      : null;
  const notice = usePresentValue(noticeShown);
  const modelMenu = usePresence(showModels && modelOptions.length > 0);
  const slashMenu = usePresence(!showModels && filteredCommands.length > 0);
  const lastCommands = useRef(filteredCommands);
  if (filteredCommands.length > 0) lastCommands.current = filteredCommands;

  const applyCustomModel = () => {
    const id = customModel.trim();
    if (!id) return;
    onChangeModel(id);
    setCustomModel('');
    setShowModels(false);
  };

  return (
    <div className="composer-wrap">
      {notice.mounted && notice.value && (
        <div
          className={`usage-notice ${notice.value.level === 'limit' ? 'is-limit' : ''}`}
          role={notice.value.level === 'limit' ? 'alert' : 'status'}
          data-presence={notice.state}
        >
          <span className="usage-notice-icon" aria-hidden="true">
            <AlertIcon size={15} />
          </span>
          <span className="usage-notice-body">
            <span className="usage-notice-title">{notice.value.title}</span>
            <span>{notice.value.body}</span>
          </span>
          {notice.value.level === 'warn' && (
            <button
              type="button"
              className="btn-ghost btn-icon usage-notice-close"
              onClick={() => setDismissedNotice(notice.value?.key || '')}
              aria-label="Dismiss usage warning"
            >
              <CloseIcon size={13} />
            </button>
          )}
        </div>
      )}

      {modelMenu.mounted && (
        <div className="slash-menu" role="listbox" aria-label="Select model" data-presence={modelMenu.state}>
          {modelOptions.map((m) => (
            <button
              key={m.id}
              type="button"
              role="option"
              aria-selected={selectedOptionId === m.id}
              className="slash-item"
              onClick={() => {
                chooseModel(m.id);
                setShowModels(false);
              }}
            >
              <span className="slash-name">{m.label}</span>
              <span className={`slash-desc ${m.restricted ? 'is-restricted' : ''}`}>
                {m.restricted && <AlertIcon size={11} />} {m.desc || m.id}
              </span>
            </button>
          ))}
          <form
            className="model-custom-row"
            onSubmit={(e) => {
              e.preventDefault();
              applyCustomModel();
            }}
          >
            <input
              type="text"
              className="text-input mono-input"
              value={customModel}
              onChange={(e) => setCustomModel(e.target.value)}
              placeholder="Other model ID…"
              aria-label="Custom model ID"
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
            />
            <button type="submit" className="btn-secondary btn-xs" disabled={!customModel.trim()}>
              Use
            </button>
          </form>
        </div>
      )}

      {slashMenu.mounted && (
        <div className="slash-menu" role="listbox" aria-label="Slash commands" data-presence={slashMenu.state}>
          {lastCommands.current.map((cmd) => (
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
        <FxDecor kind="ribbons" />
        <FxDecor kind="edge" className="fx-ring" />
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
              onClick={cycleEffort}
              title={`Effort: ${efforts.join(' → ')}${group ? ' (part of the model)' : ''}`}
            >
              <span className="effort-bars" aria-hidden="true">
                {efforts.map((lvl, i) => (
                  <i
                    key={lvl}
                    className={i <= Math.max(0, efforts.indexOf(currentEffort || 'medium')) ? 'on' : ''}
                  />
                ))}
              </span>
              <span>{efforts.includes(currentEffort) ? currentEffort : efforts[Math.floor((efforts.length - 1) / 2)]}</span>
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
                : modelLabel || defaultModel(agent, currentMode.id)}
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
          {usageView.pill && (
            <button
              type="button"
              className={`meta-pill usage-meta ${usageView.level === 'limit' ? 'is-limit' : usageView.level === 'warn' ? 'is-warn' : ''}`}
              onClick={() => onRefreshUsage?.()}
              title={usageView.tooltip}
            >
              <span className="tabular-meta">{usageView.pill}</span>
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
