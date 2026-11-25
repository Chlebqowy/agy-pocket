import React, { useEffect, useRef, useState } from 'react';
import { AgentBackend } from '../types';
import { SendIcon } from './Icons';

interface TuiViewProps {
  lines: string[];
  connected: boolean;
  backend: AgentBackend;
  editingFile?: string | null;
  onCloseEditor?: () => void;
  onSelectBackend: (b: AgentBackend) => void;
  onSendInput: (data: string) => void;
  onReconnect: () => void;
}

type KeyGroup = 'ctrl' | 'nav' | 'cmd';

const TOUCH_KEYS: Array<{ label: string; seq: string; title: string; group: KeyGroup }> = [
  { label: 'Ctrl+K', seq: '\x0b', title: 'Approve tool execution', group: 'ctrl' },
  { label: 'Ctrl+C', seq: '\x03', title: 'Interrupt current action', group: 'ctrl' },
  { label: 'Esc', seq: '\x1b', title: 'Escape', group: 'nav' },
  { label: 'Tab', seq: '\t', title: 'Autocomplete / switch focus', group: 'nav' },
  { label: '↑', seq: '\x1b[A', title: 'Previous line or history', group: 'nav' },
  { label: '↓', seq: '\x1b[B', title: 'Next line or history', group: 'nav' },
  { label: '/model', seq: '/model\r', title: 'Switch model', group: 'cmd' },
  { label: '/usage', seq: '/usage\r', title: 'Show usage limits', group: 'cmd' },
];

const EDITOR_KEYS: Array<{ label: string; seq: string; title: string; group: KeyGroup }> = [
  { label: 'Ctrl+S', seq: '\x13', title: 'Save (micro)', group: 'cmd' },
  { label: 'Ctrl+Q', seq: '\x11', title: 'Quit (micro)', group: 'ctrl' },
  { label: 'Ctrl+O', seq: '\x0f', title: 'Save (nano)', group: 'cmd' },
  { label: 'Ctrl+X', seq: '\x18', title: 'Exit (nano)', group: 'ctrl' },
  { label: 'Esc', seq: '\x1b', title: 'Escape (vim/micro)', group: 'nav' },
  { label: '↑', seq: '\x1b[A', title: 'Up', group: 'nav' },
  { label: '↓', seq: '\x1b[B', title: 'Down', group: 'nav' },
  { label: '←', seq: '\x1b[D', title: 'Left', group: 'nav' },
  { label: '→', seq: '\x1b[C', title: 'Right', group: 'nav' },
];

function stripAnsi(raw: string): string {
  // Strip CSI/OSC ANSI escape sequences cleanly for readable monospace rendering
  return raw
    .replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, '')
    .replace(/\x1b\][^\x07]*\x07/g, '')
    .replace(/\r\n/g, '\n')
    .replace(/\r/g, '\n');
}

function nextTuiCli(b: AgentBackend): AgentBackend {
  if (b === 'agy') return 'claude';
  if (b === 'claude') return 'codex';
  return 'agy';
}

export const TuiView: React.FC<TuiViewProps> = ({
  lines,
  connected,
  backend,
  editingFile,
  onCloseEditor,
  onSelectBackend,
  onSendInput,
  onReconnect,
}) => {
  const [cmd, setCmd] = useState('');
  const [keyboardOn, setKeyboardOn] = useState(false);
  const outRef = useRef<HTMLPreElement>(null);
  const directInputRef = useRef<HTMLInputElement>(null);
  const activeKeys = editingFile ? EDITOR_KEYS : TOUCH_KEYS;

  useEffect(() => {
    if (outRef.current) {
      outRef.current.scrollTop = outRef.current.scrollHeight;
    }
  }, [lines]);

  useEffect(() => {
    if (keyboardOn) {
      directInputRef.current?.focus();
    } else {
      directInputRef.current?.blur();
    }
  }, [keyboardOn]);

  const submit = (e?: React.FormEvent) => {
    e?.preventDefault();
    if (!connected) return;
    if (!cmd) {
      onSendInput('\r');
      return;
    }
    const normalized = cmd.replace(/\r?\n/g, '\r');
    onSendInput(editingFile ? normalized : normalized + '\r');
    setCmd('');
  };

  const handleTextareaKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      submit();
    }
  };

  const handleDirectKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (!connected) return;
    if (e.ctrlKey && e.key.length === 1) {
      const code = e.key.toUpperCase().charCodeAt(0);
      if (code >= 65 && code <= 90) {
        e.preventDefault();
        onSendInput(String.fromCharCode(code - 64));
        return;
      }
    }
    switch (e.key) {
      case 'Enter':
        e.preventDefault();
        onSendInput('\r');
        break;
      case 'Backspace':
        e.preventDefault();
        onSendInput('\x7f');
        break;
      case 'Tab':
        e.preventDefault();
        onSendInput('\t');
        break;
      case 'Escape':
        e.preventDefault();
        onSendInput('\x1b');
        break;
      case 'ArrowUp':
        e.preventDefault();
        onSendInput('\x1b[A');
        break;
      case 'ArrowDown':
        e.preventDefault();
        onSendInput('\x1b[B');
        break;
      case 'ArrowRight':
        e.preventDefault();
        onSendInput('\x1b[C');
        break;
      case 'ArrowLeft':
        e.preventDefault();
        onSendInput('\x1b[D');
        break;
    }
  };

  const cliLabel =
    backend === 'claude' ? 'Claude Code' : backend === 'codex' ? 'OpenAI Codex' : 'Antigravity';

  return (
    <main className="tui-main" aria-label={editingFile ? 'Terminal text editor' : 'Raw CLI TUI'}>
      <div className="tui-toolbar" role="toolbar" aria-label="Terminal shortcut keys">
        {editingFile ? (
          <button
            type="button"
            className="tui-key key-agent"
            title="Exit editor and return to agent CLI"
            onClick={() => onCloseEditor?.()}
          >
            ← Back to {backend}
          </button>
        ) : (
          <button
            type="button"
            className="tui-key key-agent"
            title="Switch between agy, claude, and codex TUI"
            onClick={() => onSelectBackend(nextTuiCli(backend))}
          >
            CLI: {backend === 'local' ? 'agy' : backend}
          </button>
        )}
        <button
          type="button"
          className={`tui-key ${keyboardOn ? 'key-agent' : 'key-cmd'}`}
          aria-pressed={keyboardOn}
          title={
            keyboardOn
              ? 'Direct keyboard mode ON (tap to show bottom text input)'
              : 'Direct keyboard mode OFF (tap to type directly & hide bottom text input)'
          }
          disabled={!connected}
          onClick={() => setKeyboardOn((v) => !v)}
        >
          {keyboardOn ? 'Kbd: ON' : 'Kbd'}
        </button>
        {activeKeys.map((k) => (
          <button
            key={k.label}
            type="button"
            className={`tui-key key-${k.group}`}
            title={k.title}
            disabled={!connected}
            onClick={() => onSendInput(k.seq)}
          >
            {k.label}
          </button>
        ))}
        <button type="button" className="tui-key key-restart tui-key-right" onClick={onReconnect}>
          Restart TUI
        </button>
      </div>

      <div
        className="tui-window"
        onClick={() => {
          if (keyboardOn) directInputRef.current?.focus();
        }}
      >
        <input
          ref={directInputRef}
          type="text"
          className="sr-only"
          aria-label="Direct terminal keyboard input"
          value=""
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
          disabled={!connected || !keyboardOn}
          onKeyDown={handleDirectKeyDown}
          onChange={(e) => {
            const val = e.target.value;
            if (val) onSendInput(val);
          }}
        />
        <pre ref={outRef} className="tui-screen" aria-live="off">
          {lines.length > 0
            ? stripAnsi(lines.join('\n'))
            : editingFile
              ? `Opening ${editingFile} in terminal editor…\n(Type in the input bar below or tap Kbd for direct keystrokes.)`
              : `Waiting for ${cliLabel} TUI output…\n(On Android, this attaches directly to your Termux PTY.)`}
        </pre>
      </div>

      {!keyboardOn && (
        <div className="composer-wrap tui-composer-wrap">
          <form className="composer" onSubmit={submit}>
            <div className="composer-input-row">
              <label htmlFor="tui-input" className="sr-only">
                {editingFile ? `Send text to ${editingFile}` : `Send input to ${cliLabel} TUI`}
              </label>
              <textarea
                id="tui-input"
                className="composer-textarea"
                rows={1}
                value={cmd}
                onChange={(e) => setCmd(e.target.value)}
                onKeyDown={handleTextareaKeyDown}
                placeholder={
                  editingFile
                    ? 'Type text for editor (Enter to send, Kbd for direct keys)…'
                    : 'Type input or slash command…'
                }
                autoComplete="off"
                spellCheck={false}
                disabled={!connected}
              />
              <button
                type="submit"
                className="btn-primary btn-icon btn-send"
                aria-label={editingFile ? 'Send text to editor' : 'Send to TUI'}
                disabled={!connected}
              >
                <SendIcon size={18} />
              </button>
            </div>
          </form>
        </div>
      )}
    </main>
  );
};
