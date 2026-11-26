import React, { useEffect, useMemo, useRef, useState } from 'react';
import { AgentBackend } from '../types';

interface VisualEditorViewProps {
  filePath: string;
  content: string;
  loading: boolean;
  saving: boolean;
  error?: string | null;
  connected: boolean;
  backend: AgentBackend;
  onSave: (nextContent: string) => void;
  onReload: () => void;
  onSwitchToTui: () => void;
  onClose: () => void;
}

function detectLang(path: string): string {
  const ext = (path.split('.').pop() || '').toLowerCase();
  const map: Record<string, string> = {
    ts: 'typescript',
    tsx: 'tsx',
    js: 'javascript',
    jsx: 'jsx',
    mjs: 'javascript',
    cjs: 'javascript',
    py: 'python',
    rs: 'rust',
    go: 'go',
    kt: 'kotlin',
    java: 'java',
    sh: 'shell',
    bash: 'shell',
    ps1: 'powershell',
    json: 'json',
    toml: 'toml',
    yaml: 'yaml',
    yml: 'yaml',
    md: 'markdown',
    css: 'css',
    html: 'html',
    xml: 'xml',
    sql: 'sql',
    lua: 'lua',
    luau: 'luau',
  };
  return map[ext] || 'text';
}

function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

const KEYWORDS = new Set([
  'import', 'export', 'from', 'default', 'const', 'let', 'var', 'function', 'return', 'if', 'else',
  'for', 'while', 'switch', 'case', 'break', 'continue', 'try', 'catch', 'finally', 'throw', 'new',
  'class', 'interface', 'type', 'enum', 'extends', 'implements', 'async', 'await', 'true', 'false',
  'null', 'undefined', 'void', 'def', 'fn', 'pub', 'struct', 'impl', 'match', 'use', 'mod', 'mut',
  'crate', 'self', 'super', 'func', 'package', 'defer', 'chan', 'select', 'range', 'in', 'not',
  'and', 'or', 'None', 'True', 'False', 'elif', 'with', 'as', 'lambda', 'yield', 'local', 'then',
  'end', 'do', 'fi', 'done', 'esac', 'fun', 'val', 'object', 'when',
]);

/** Lightweight single-pass tokenizer for visual highlighting without external heavy deps.
 *  Paired with the viewport-anchored `.ve-syntax-gradient` global overlay (Wave 2 micro engine plugs underneath). */
function highlightCode(source: string, lang: string): string {
  if (lang === 'text' || source.length > 180_000) return escapeHtml(source);
  const re =
    /(\/\/[^\n]*|#[^\n]*|\/\*[\s\S]*?\*\/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|\b\d+(?:[._]\d+)*\b|\b[A-Za-z_][A-Za-z0-9_]*\b(?=\s*\()|\b[A-Z][A-Za-z0-9_]*\b|\b[A-Za-z_][A-Za-z0-9_]*\b)/g;
  let out = '';
  let last = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(source)) !== null) {
    if (m.index > last) out += escapeHtml(source.slice(last, m.index));
    const tok = m[0];
    if (tok.startsWith('//') || tok.startsWith('/*') || (tok.startsWith('#') && !['css', 'html'].includes(lang))) {
      out += `<span class="ve-tok-comment">${escapeHtml(tok)}</span>`;
    } else if (tok.startsWith('"') || tok.startsWith("'") || tok.startsWith('`')) {
      out += `<span class="ve-tok-string">${escapeHtml(tok)}</span>`;
    } else if (/^\d/.test(tok)) {
      out += `<span class="ve-tok-number">${escapeHtml(tok)}</span>`;
    } else if (KEYWORDS.has(tok)) {
      out += `<span class="ve-tok-keyword">${escapeHtml(tok)}</span>`;
    } else if (/^[A-Z]/.test(tok)) {
      out += `<span class="ve-tok-type">${escapeHtml(tok)}</span>`;
    } else if (source[re.lastIndex] === '(' || /^\s*\(/.test(source.slice(re.lastIndex, re.lastIndex + 8))) {
      out += `<span class="ve-tok-fn">${escapeHtml(tok)}</span>`;
    } else {
      out += escapeHtml(tok);
    }
    last = re.lastIndex;
  }
  if (last < source.length) out += escapeHtml(source.slice(last));
  return out + (source.endsWith('\n') ? ' ' : '');
}

export const VisualEditorView: React.FC<VisualEditorViewProps> = ({
  filePath,
  content,
  loading,
  saving,
  error,
  connected,
  backend,
  onSave,
  onReload,
  onSwitchToTui,
  onClose,
}) => {
  const [draft, setDraft] = useState(content);
  const [wrap, setWrap] = useState(false);
  const [cursor, setCursor] = useState({ line: 1, col: 1 });
  const historyRef = useRef<string[]>([content]);
  const histIdxRef = useRef<number>(0);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const preRef = useRef<HTMLPreElement>(null);
  const gutterRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setDraft(content);
    historyRef.current = [content];
    histIdxRef.current = 0;
  }, [content, filePath]);

  const dirty = draft !== content;
  const lang = useMemo(() => detectLang(filePath), [filePath]);
  const fileName = useMemo(() => filePath.split(/[\\/]/).pop() || filePath, [filePath]);
  const lineCount = useMemo(() => draft.split('\n').length, [draft]);
  const highlighted = useMemo(() => highlightCode(draft, lang), [draft, lang]);

  const updateCursor = () => {
    const el = textareaRef.current;
    if (!el) return;
    const pos = el.selectionStart || 0;
    const before = el.value.slice(0, pos);
    const lines = before.split('\n');
    setCursor({ line: lines.length, col: lines[lines.length - 1].length + 1 });
  };

  const syncScroll = () => {
    const el = textareaRef.current;
    if (!el) return;
    if (preRef.current) {
      preRef.current.scrollTop = el.scrollTop;
      preRef.current.scrollLeft = el.scrollLeft;
    }
    if (gutterRef.current) {
      gutterRef.current.scrollTop = el.scrollTop;
    }
  };

  const pushDraft = (next: string) => {
    setDraft(next);
    const hist = historyRef.current.slice(0, histIdxRef.current + 1);
    if (hist[hist.length - 1] !== next) {
      hist.push(next);
      if (hist.length > 80) hist.shift();
      historyRef.current = hist;
      histIdxRef.current = hist.length - 1;
    }
  };

  const undo = () => {
    if (histIdxRef.current <= 0) return;
    histIdxRef.current -= 1;
    setDraft(historyRef.current[histIdxRef.current]);
  };

  const redo = () => {
    if (histIdxRef.current >= historyRef.current.length - 1) return;
    histIdxRef.current += 1;
    setDraft(historyRef.current[histIdxRef.current]);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      if (connected && !saving) onSave(draft);
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z' && !e.shiftKey) {
      e.preventDefault();
      undo();
      return;
    }
    if ((e.ctrlKey || e.metaKey) && (e.key.toLowerCase() === 'y' || (e.key.toLowerCase() === 'z' && e.shiftKey))) {
      e.preventDefault();
      redo();
      return;
    }
    if (e.key === 'Tab') {
      e.preventDefault();
      const el = e.currentTarget;
      const start = el.selectionStart;
      const end = el.selectionEnd;
      const next = draft.slice(0, start) + '  ' + draft.slice(end);
      pushDraft(next);
      requestAnimationFrame(() => {
        el.selectionStart = el.selectionEnd = start + 2;
        updateCursor();
      });
    }
  };

  return (
    <main className="tui-main visual-editor-main" aria-label={`Visual editor for ${fileName}`}>
      <div className="tui-toolbar" role="toolbar" aria-label="Visual editor toolbar">
        <button
          type="button"
          className="tui-key key-agent"
          title={`Return to ${backend} chat`}
          onClick={onClose}
        >
          ← Back
        </button>

        <div className="editor-mode-switch" role="tablist" aria-label="Editor mode">
          <button
            type="button"
            role="tab"
            aria-selected={true}
            className="editor-mode-btn is-active"
          >
            Visual
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={false}
            className="editor-mode-btn"
            onClick={onSwitchToTui}
            title="Switch to Termux terminal editor (micro / $EDITOR)"
          >
            TUI
          </button>
        </div>

        <span className="tui-key tui-editor-badge" title={filePath}>
          {fileName}
          {dirty ? ' ●' : ''}
        </span>

        <button type="button" className="tui-key key-nav" onClick={undo} disabled={loading}>
          Undo
        </button>
        <button type="button" className="tui-key key-nav" onClick={redo} disabled={loading}>
          Redo
        </button>
        <button
          type="button"
          className={`tui-key ${wrap ? 'key-agent' : 'key-cmd'}`}
          aria-pressed={wrap}
          onClick={() => setWrap((w) => !w)}
        >
          Wrap
        </button>
        <button type="button" className="tui-key key-restart" onClick={onReload} disabled={!connected || loading}>
          Reload
        </button>
        <button
          type="button"
          className="tui-key key-agent tui-key-right"
          disabled={!connected || loading || saving || !dirty}
          onClick={() => onSave(draft)}
        >
          {saving ? 'Saving…' : dirty ? 'Save' : 'Saved'}
        </button>
      </div>

      {error && (
        <div className="banner banner-error" role="alert">
          <div className="banner-copy">
            <strong>Could not load file</strong>
            <p>{error}</p>
          </div>
          <div className="banner-actions">
            <button type="button" className="btn-secondary btn-sm" onClick={onReload}>
              Retry
            </button>
            <button type="button" className="btn-ghost btn-sm" onClick={onSwitchToTui}>
              Open in TUI editor
            </button>
          </div>
        </div>
      )}

      <div className={`visual-editor-surface ${wrap ? 'is-wrapped' : ''}`}>
        {loading ? (
          <div className="tui-empty-hint">Loading {fileName}…</div>
        ) : (
          <>
            <div ref={gutterRef} className="ve-gutter" aria-hidden="true">
              {Array.from({ length: lineCount }, (_, i) => (
                <div key={i} className={`ve-line-no ${cursor.line === i + 1 ? 'is-current' : ''}`}>
                  {i + 1}
                </div>
              ))}
            </div>
            <div className="ve-code-wrap">
              <div className="ve-highlight-stage" aria-hidden="true">
                <pre
                  ref={preRef}
                  className="ve-highlight"
                  dangerouslySetInnerHTML={{ __html: highlighted }}
                />
                <div className="ve-syntax-gradient" />
              </div>
              <textarea
                ref={textareaRef}
                className="ve-textarea"
                value={draft}
                onChange={(e) => {
                  pushDraft(e.target.value);
                  updateCursor();
                }}
                onKeyDown={handleKeyDown}
                onKeyUp={updateCursor}
                onClick={updateCursor}
                onScroll={syncScroll}
                spellCheck={false}
                autoComplete="off"
                autoCorrect="off"
                autoCapitalize="off"
                wrap={wrap ? 'soft' : 'off'}
                aria-label={`Edit ${fileName}`}
              />
            </div>
          </>
        )}
      </div>

      <footer className="ve-statusbar tabular-meta">
        <span>{lang}</span>
        <span>
          Ln {cursor.line}, Col {cursor.col}
        </span>
        <span>{lineCount} lines</span>
        <span>{dirty ? 'Modified · Ctrl+S to save' : 'UTF-8 · Clean'}</span>
      </footer>
    </main>
  );
};
