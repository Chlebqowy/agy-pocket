import React, { useEffect, useRef, useState } from 'react';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import { AgentBackend, PtyKind } from '../types';
import { CloseIcon, SendIcon } from './Icons';

export interface TuiTerminalHandle {
  write: (data: string) => void;
  reset: () => void;
}

interface TuiViewProps {
  demoLines?: string[];
  connected: boolean;
  backend: AgentBackend;
  /** agent CLI TUI, terminal editor for `editingFile`, or a plain shell */
  kind?: PtyKind;
  editingFile?: string | null;
  activeEditorName?: string | null;
  onCloseEditor?: () => void;
  onSwitchToVisual?: () => void;
  onOpenSettings?: () => void;
  onSelectBackend: (b: AgentBackend) => void;
  onSendInput: (data: string) => void;
  onResize: (cols: number, rows: number) => void;
  onAttachTerminal: (handle: TuiTerminalHandle | null) => void;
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
  { label: 'Ctrl+Z', seq: '\x1a', title: 'Undo (micro)', group: 'cmd' },
  { label: 'Ctrl+O', seq: '\x0f', title: 'Save (nano)', group: 'cmd' },
  { label: 'Ctrl+X', seq: '\x18', title: 'Exit (nano)', group: 'ctrl' },
  { label: 'Esc', seq: '\x1b', title: 'Escape (vim/micro)', group: 'nav' },
  { label: '↑', seq: '\x1b[A', title: 'Up', group: 'nav' },
  { label: '↓', seq: '\x1b[B', title: 'Down', group: 'nav' },
  { label: '←', seq: '\x1b[D', title: 'Left', group: 'nav' },
  { label: '→', seq: '\x1b[C', title: 'Right', group: 'nav' },
];

const SHELL_KEYS: Array<{ label: string; seq: string; title: string; group: KeyGroup }> = [
  { label: 'Ctrl+C', seq: '\x03', title: 'Interrupt', group: 'ctrl' },
  { label: 'Ctrl+D', seq: '\x04', title: 'End of input / exit', group: 'ctrl' },
  { label: 'Ctrl+L', seq: '\x0c', title: 'Clear screen', group: 'cmd' },
  { label: 'Ctrl+R', seq: '\x12', title: 'Search history', group: 'cmd' },
  { label: 'Tab', seq: '\t', title: 'Complete', group: 'nav' },
  { label: 'Esc', seq: '\x1b', title: 'Escape', group: 'nav' },
  { label: '↑', seq: '\x1b[A', title: 'Previous command', group: 'nav' },
  { label: '↓', seq: '\x1b[B', title: 'Next command', group: 'nav' },
  { label: '←', seq: '\x1b[D', title: 'Left', group: 'nav' },
  { label: '→', seq: '\x1b[C', title: 'Right', group: 'nav' },
];

function nextTuiCli(b: AgentBackend): AgentBackend {
  if (b === 'agy') return 'claude';
  if (b === 'claude') return 'codex';
  return 'agy';
}

export const TuiView: React.FC<TuiViewProps> = ({
  demoLines,
  connected,
  backend,
  kind = 'agent',
  editingFile,
  activeEditorName,
  onCloseEditor,
  onSwitchToVisual,
  onOpenSettings,
  onSelectBackend,
  onSendInput,
  onResize,
  onAttachTerminal,
  onReconnect,
}) => {
  const [cmd, setCmd] = useState('');
  const [keyboardOn, setKeyboardOn] = useState(false);
  const [hasOutput, setHasOutput] = useState<boolean>(Boolean(demoLines && demoLines.length > 0));
  const hostRef = useRef<HTMLDivElement>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const keyboardOnRef = useRef(keyboardOn);
  const connectedRef = useRef(connected);
  const onSendInputRef = useRef(onSendInput);
  const onResizeRef = useRef(onResize);
  const onAttachRef = useRef(onAttachTerminal);
  const lastSizeRef = useRef<{ cols: number; rows: number }>({ cols: 0, rows: 0 });

  keyboardOnRef.current = keyboardOn;
  connectedRef.current = connected;
  onSendInputRef.current = onSendInput;
  onResizeRef.current = onResize;
  onAttachRef.current = onAttachTerminal;

  const isEditor = kind === 'editor' && Boolean(editingFile);
  const isShell = kind === 'shell';
  const activeKeys = isEditor ? EDITOR_KEYS : isShell ? SHELL_KEYS : TOUCH_KEYS;

  // Mount real xterm.js terminal for full-screen ANSI/truecolor editors & CLIs
  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;

    const term = new Terminal({
      fontFamily: '"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
      fontSize: 13,
      lineHeight: 1.25,
      cursorBlink: true,
      cursorStyle: 'bar',
      scrollback: 1500,
      convertEol: false,
      allowProposedApi: false,
      disableStdin: !keyboardOnRef.current,
      theme: {
        background: '#090b14',
        foreground: '#e4ecfa',
        cursor: '#75ff98',
        cursorAccent: '#090b14',
        selectionBackground: 'rgba(117, 255, 152, 0.25)',
        black: '#1a1f2e',
        red: '#ff6b7a',
        green: '#75ff98',
        yellow: '#ffd166',
        blue: '#6cb6ff',
        magenta: '#d29bff',
        cyan: '#5ce1e6',
        white: '#e4ecfa',
        brightBlack: '#6b7694',
        brightRed: '#ff8a96',
        brightGreen: '#9dffb6',
        brightYellow: '#ffe08a',
        brightBlue: '#8cc9ff',
        brightMagenta: '#e2bcff',
        brightCyan: '#88eef2',
        brightWhite: '#ffffff',
      },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host);
    termRef.current = term;
    fitRef.current = fit;

    const syncFit = () => {
      try {
        fit.fit();
        const cols = Math.max(20, term.cols);
        const rows = Math.max(8, term.rows);
        if (cols !== lastSizeRef.current.cols || rows !== lastSizeRef.current.rows) {
          lastSizeRef.current = { cols, rows };
          onResizeRef.current(cols, rows);
        }
      } catch {}
    };

    const dataDisp = term.onData((data) => {
      if (!connectedRef.current) return;
      // Always allow terminal mouse reports & focus when Kbd is ON
      if (keyboardOnRef.current || data.startsWith('\x1b[<') || data.startsWith('\x1b[M')) {
        onSendInputRef.current(data);
      }
    });

    const handle: TuiTerminalHandle = {
      write: (chunk: string) => {
        if (!chunk) return;
        setHasOutput(true);
        term.write(chunk);
      },
      reset: () => {
        term.reset();
        setHasOutput(false);
      },
    };
    onAttachRef.current(handle);

    // Initial fit after layout settles
    const raf = requestAnimationFrame(syncFit);
    const t1 = window.setTimeout(syncFit, 180);

    let resizeTimer: number | null = null;
    const ro = new ResizeObserver(() => {
      if (resizeTimer !== null) window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(syncFit, 60);
    });
    ro.observe(host);

    if (demoLines && demoLines.length > 0) {
      setHasOutput(true);
      term.write(demoLines.join('\r\n'));
    }

    return () => {
      cancelAnimationFrame(raf);
      window.clearTimeout(t1);
      if (resizeTimer !== null) window.clearTimeout(resizeTimer);
      ro.disconnect();
      dataDisp.dispose();
      onAttachRef.current(null);
      term.dispose();
      termRef.current = null;
      fitRef.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Toggle direct keyboard mode on xterm cleanly
  useEffect(() => {
    const term = termRef.current;
    if (!term) return;
    term.options.disableStdin = !keyboardOn;
    if (keyboardOn) {
      term.focus();
    } else {
      term.blur();
    }
    // Refit because hiding/showing the bottom composer changes viewport height
    const t = window.setTimeout(() => {
      try {
        fitRef.current?.fit();
        if (term.cols && term.rows) {
          lastSizeRef.current = { cols: term.cols, rows: term.rows };
          onResizeRef.current(term.cols, term.rows);
        }
      } catch {}
    }, 60);
    return () => window.clearTimeout(t);
  }, [keyboardOn]);

  const submit = (e?: React.FormEvent) => {
    e?.preventDefault();
    if (!connected) return;
    if (!cmd) {
      onSendInput('\r');
      return;
    }
    const normalized = cmd.replace(/\r?\n/g, '\r');
    onSendInput(isEditor ? normalized : normalized + '\r');
    setCmd('');
  };

  const handleTextareaKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      submit();
    }
  };

  const cliLabel =
    backend === 'claude' ? 'Claude Code' : backend === 'codex' ? 'OpenAI Codex' : 'Antigravity';
  const fileBase = editingFile ? editingFile.split(/[\\/]/).pop() || editingFile : '';

  return (
    <main
      className="tui-main"
      aria-label={isEditor ? 'Terminal text editor' : isShell ? 'Shell' : 'Raw CLI TUI'}
    >
      <div className="tui-toolbar" role="toolbar" aria-label="Terminal shortcut keys">
        {isShell ? (
          <span className="tui-key key-agent" title="Login shell on the bridge">
            Shell
          </span>
        ) : isEditor ? (
          <>
            <button
              type="button"
              className="tui-key key-agent"
              title="Close the file"
              onClick={() => onCloseEditor?.()}
            >
              <CloseIcon size={13} />
              <span>Close</span>
            </button>
            {onSwitchToVisual && (
              <div className="segmented" role="tablist" aria-label="Editor mode">
                <button
                  type="button"
                  role="tab"
                  aria-selected={false}
                  className="seg-btn"
                  onClick={onSwitchToVisual}
                  title="Switch to the Visual editor"
                >
                  Visual
                </button>
                <button type="button" role="tab" aria-selected={true} className="seg-btn seg-active">
                  Terminal
                </button>
              </div>
            )}
            <button
              type="button"
              className="tui-key tui-editor-badge"
              title="Tap to change preferred terminal editor in Settings"
              onClick={() => onOpenSettings?.()}
            >
              {activeEditorName || 'editor'} · {fileBase}
            </button>
          </>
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
        <button
          type="button"
          className="tui-key key-restart tui-key-right"
          onClick={onReconnect}
          title="Restart the process"
        >
          Restart
        </button>
      </div>

      <div
        className="tui-window"
        onClick={() => {
          if (keyboardOn) termRef.current?.focus();
        }}
      >
        <div ref={hostRef} className="tui-xterm-host" />
        {!hasOutput && (
          <div className="tui-empty-hint" aria-live="polite">
            {!connected
              ? 'Connect to a bridge to use this tab.'
              : isEditor
                ? `Opening ${fileBase} in ${activeEditorName || 'terminal editor'}…\n(Tap Kbd for direct typing, or use the input bar below.)`
                : isShell
                  ? 'Starting shell…'
                  : `Waiting for ${cliLabel} TUI output…`}
          </div>
        )}
      </div>

      {!keyboardOn && (
        <div className="composer-wrap tui-composer-wrap">
          <form className="composer" onSubmit={submit}>
            <div className="composer-input-row">
              <label htmlFor="tui-input" className="sr-only">
                {isEditor ? `Send text to ${editingFile}` : isShell ? 'Send a command to the shell' : `Send input to ${cliLabel} TUI`}
              </label>
              <textarea
                id="tui-input"
                className="composer-textarea"
                rows={1}
                value={cmd}
                onChange={(e) => setCmd(e.target.value)}
                onKeyDown={handleTextareaKeyDown}
                placeholder={
                  isEditor
                    ? 'Type text for editor (Enter to send, Kbd for direct keys)…'
                    : isShell
                      ? 'Command…'
                      : 'Type input or slash command…'
                }
                autoComplete="off"
                spellCheck={false}
                disabled={!connected}
              />
              <button
                type="submit"
                className="btn-primary btn-icon btn-send"
                aria-label={isEditor ? 'Send text to editor' : isShell ? 'Run in shell' : 'Send to TUI'}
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
