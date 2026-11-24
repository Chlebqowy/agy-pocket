import React, { useMemo, useRef, useState } from 'react';
import { SlashCommand } from '../types';
import { SendIcon, SlashIcon, StopIcon } from './Icons';

interface ComposerProps {
  disabled: boolean;
  disabledReason?: string;
  isStreaming: boolean;
  mode: string;
  model: string;
  onSend: (text: string) => void;
  onStop: () => void;
  onChangeMode: (mode: string) => void;
  onSwitchToTui: () => void;
  onNewSession: () => void;
}

const SLASH_COMMANDS: SlashCommand[] = [
  { name: '/plan', description: 'Switch session to plan mode' },
  { name: '/auto', description: 'Switch session to auto mode' },
  { name: '/accept-edits', description: 'Auto-accept file edits' },
  { name: '/compact', description: 'Compact conversation context' },
  { name: '/model', description: 'Switch model', hint: '/model gemini-4-neon' },
  { name: '/new', description: 'Start a new agy session' },
  { name: '/tui', description: 'Open the raw agy TUI tab' },
];

export const Composer: React.FC<ComposerProps> = ({
  disabled,
  disabledReason,
  isStreaming,
  mode,
  model,
  onSend,
  onStop,
  onChangeMode,
  onSwitchToTui,
  onNewSession,
}) => {
  const [text, setText] = useState('');
  const [showSlash, setShowSlash] = useState(false);
  const inputRef = useRef<HTMLTextAreaElement>(null);

  const filteredCommands = useMemo(() => {
    if (!showSlash && !text.startsWith('/')) return [];
    const q = text.startsWith('/') ? text.toLowerCase().trim() : '/';
    return SLASH_COMMANDS.filter((c) => c.name.startsWith(q) || q === '/');
  }, [showSlash, text]);

  const handleSubmit = (e?: React.FormEvent) => {
    e?.preventDefault();
    const trimmed = text.trim();
    if (!trimmed || disabled) return;

    if (trimmed === '/tui') {
      setText('');
      setShowSlash(false);
      onSwitchToTui();
      return;
    }
    if (trimmed === '/new') {
      setText('');
      setShowSlash(false);
      onNewSession();
      return;
    }
    if (trimmed === '/plan') {
      setText('');
      setShowSlash(false);
      onChangeMode('plan');
      return;
    }
    if (trimmed === '/auto') {
      setText('');
      setShowSlash(false);
      onChangeMode('auto');
      return;
    }
    if (trimmed === '/accept-edits') {
      setText('');
      setShowSlash(false);
      onChangeMode('accept-edits');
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
      setText(cmd.name);
      setShowSlash(false);
      setTimeout(() => {
        if (cmd.name === '/tui') onSwitchToTui();
        else if (cmd.name === '/new') onNewSession();
        else if (cmd.name === '/plan') onChangeMode('plan');
        else if (cmd.name === '/auto') onChangeMode('auto');
        else if (cmd.name === '/accept-edits') onChangeMode('accept-edits');
        else onSend(cmd.name);
        setText('');
      }, 0);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleSubmit();
    } else if (e.key === 'Escape') {
      setShowSlash(false);
    }
  };

  return (
    <div className="composer-wrap">
      {filteredCommands.length > 0 && (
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
            className="meta-pill"
            onClick={() => {
              const order = ['auto', 'accept-edits', 'plan'];
              const next = order[(order.indexOf(mode) + 1) % order.length];
              onChangeMode(next);
            }}
            title="Cycle agent mode (auto, accept-edits, plan)"
          >
            Mode: {mode || 'auto'}
          </button>
          <span className="meta-pill meta-pill-static" title="Active model">
            {model || 'default model'}
          </span>
          <button
            type="button"
            className="meta-pill"
            onClick={() => setShowSlash((s) => !s)}
            aria-expanded={showSlash}
            title="Show slash commands"
          >
            <SlashIcon size={12} />
            <span>Commands</span>
          </button>
        </div>

        <div className="composer-input-row">
          <label htmlFor="prompt-input" className="sr-only">
            Message Antigravity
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
            placeholder={disabled ? disabledReason || 'Connect to send a prompt…' : 'Ask agy anything or type /…'}
            disabled={disabled && !isStreaming}
          />
          {isStreaming ? (
            <button
              type="button"
              className="btn-danger btn-icon"
              onClick={onStop}
              aria-label="Stop generation"
              title="Cancel current turn"
            >
              <StopIcon size={16} />
            </button>
          ) : (
            <button
              type="submit"
              className="btn-primary btn-icon"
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
