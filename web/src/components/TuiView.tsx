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
  const outRef = useRef<HTMLPreElement>(null);
  const activeKeys = editingFile ? EDITOR_KEYS : TOUCH_KEYS;

  useEffect(() => {
    if (outRef.current) {
      outRef.current.scrollTop = outRef.current.scrollHeight;
    }
  }, [lines]);

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!cmd) {
      onSendInput('\r');
      return;
    }
    onSendInput(cmd + '\r');
    setCmd('');
  };

  return (
    <main className="tui-main" aria-label="Raw CLI TUI">
      <div className="tui-toolbar" role="toolbar" aria-label="Terminal shortcut keys">
        {editingFile ? (
          <button
            type="button"
            className="tui-key key-agent"
            title="Exit micro and return to agent CLI"
            onClick={() => onCloseEditor?.()}
          >
            ← Back to {backend}
          </button>
        ) : (
          <button
            type="button"
            className="tui-key key-agent"
            title="Switch between agy and claude TUI"
            onClick={() => onSelectBackend(backend === 'claude' ? 'agy' : 'claude')}
          >
            CLI: {backend}
          </button>
        )}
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

      <div className="tui-window">
        <div className="tui-window-bar" aria-hidden="true">
          <span className="tui-dots">
            <i />
            <i />
            <i />
          </span>
          <span className="tui-window-title">
            {editingFile ? `editor · ${editingFile.split(/[\\/]/).pop()}` : `${backend === 'claude' ? 'claude' : 'agy'} · pty`}
          </span>
          <span className={`tui-live ${connected ? 'is-live' : ''}`}>{connected ? 'Live' : 'Offline'}</span>
        </div>
        <pre ref={outRef} className="tui-screen" aria-live="off">
          {lines.length > 0
            ? stripAnsi(lines.join('\n'))
            : `Waiting for ${backend === 'claude' ? 'Claude Code' : 'Antigravity'} TUI output…\n(On Android, this attaches directly to your Termux PTY.)`}
        </pre>
      </div>

      <form className="tui-input-bar" onSubmit={submit}>
        <label htmlFor="tui-input" className="sr-only">
          Send input to {backend === 'claude' ? 'Claude Code' : 'Antigravity'} TUI
        </label>
        <span className="tui-prompt" aria-hidden="true">›</span>
        <input
          id="tui-input"
          type="text"
          className="tui-input"
          value={cmd}
          onChange={(e) => setCmd(e.target.value)}
          placeholder="Type input or slash command…"
          autoComplete="off"
          spellCheck={false}
          disabled={!connected}
        />
        <button
          type="submit"
          className="btn-primary btn-icon btn-send"
          aria-label="Send to TUI"
          disabled={!connected}
        >
          <SendIcon size={18} />
        </button>
      </form>
    </main>
  );
};
