import React, { useEffect, useMemo, useRef, useState } from 'react';
import { AgentBackend } from '../types';
import { groupClass, loadMicro, MicroEngine, MicroFind, MicroState } from '../micro';
import { CloseIcon, SearchIcon } from './Icons';

interface VisualEditorViewProps {
  filePath: string;
  /** Where the file lives, shown in the status bar ("Phone file", "PC bridge"…) */
  locationLabel?: string;
  content: string;
  loading: boolean;
  saving: boolean;
  error?: string | null;
  /** Saving is possible (bridge connected, or a writable Android file) */
  canSave: boolean;
  backend: AgentBackend;
  /** The file is on the bridge, so it can also be opened in the terminal editor */
  canUseTui: boolean;
  onSave: (nextContent: string) => void;
  onReload: () => void;
  onSwitchToTui: () => void;
  onClose: () => void;
}

/** Above this the editor highlights only the first lines (keeps typing responsive). */
const MAX_HIGHLIGHT_LINES = 6000;

function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

function renderTokens(engine: MicroEngine, text: string, lineCount: number): string {
  const n = Math.min(lineCount, MAX_HIGHLIGHT_LINES);
  const lines = engine.tokenize(0, n);
  let out = lines
    .map((l) =>
      l.tokens
        .map((t) => {
          const cls = groupClass(t.group);
          return cls ? `<span class="${cls}">${escapeHtml(t.text)}</span>` : escapeHtml(t.text);
        })
        .join('')
    )
    .join('\n');
  if (lineCount > n) {
    const rest = text.split('\n').slice(n).join('\n');
    out += '\n' + escapeHtml(rest);
  }
  return out + (text.endsWith('\n') ? ' ' : '');
}

function offsetOf(text: string, line: number, col: number): number {
  let off = 0;
  for (let i = 0; i < line; i++) {
    const nl = text.indexOf('\n', off);
    if (nl < 0) return text.length;
    off = nl + 1;
  }
  // micro columns are code points
  let c = 0;
  while (c < col && off < text.length && text[off] !== '\n') {
    const cp = text.codePointAt(off) || 0;
    off += cp > 0xffff ? 2 : 1;
    c++;
  }
  return off;
}

function cursorOf(text: string, offset: number): { line: number; col: number } {
  const before = text.slice(0, offset);
  const lines = before.split('\n');
  return { line: lines.length - 1, col: Array.from(lines[lines.length - 1]).length };
}

export const VisualEditorView: React.FC<VisualEditorViewProps> = ({
  filePath,
  locationLabel,
  content,
  loading,
  saving,
  error,
  canSave,
  backend,
  canUseTui,
  onSave,
  onReload,
  onSwitchToTui,
  onClose,
}) => {
  const [engine, setEngine] = useState<MicroEngine | null>(null);
  const [engineError, setEngineError] = useState<string | null>(null);
  const [draft, setDraft] = useState(content);
  const [mstate, setMstate] = useState<MicroState | null>(null);
  const [synced, setSynced] = useState(0);
  const [wrap, setWrap] = useState(false);
  const [cursor, setCursor] = useState({ line: 1, col: 1 });
  const [findOpen, setFindOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [found, setFound] = useState<MicroFind | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const preRef = useRef<HTMLPreElement>(null);
  const gutterRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let alive = true;
    loadMicro()
      .then((e) => alive && setEngine(e))
      .catch((err) => alive && setEngineError(err instanceof Error ? err.message : String(err)));
    return () => {
      alive = false;
    };
  }, []);

  // New file / reloaded content: reset the draft and micro's buffer together
  useEffect(() => {
    setDraft(content);
    if (engine) setMstate(engine.open(filePath, content));
    setSynced((n) => n + 1);
    setFound(null);
  }, [content, filePath, engine]);

  const dirty = draft !== content;
  const fileName = useMemo(() => filePath.split(/[\\/]/).pop() || filePath, [filePath]);
  const lineCount = useMemo(() => draft.split('\n').length, [draft]);
  const highlighted = useMemo(
    () => (engine && mstate ? renderTokens(engine, draft, lineCount) : escapeHtml(draft) + (draft.endsWith('\n') ? ' ' : '')),
    // `synced` marks that micro's buffer matches `draft`
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [draft, engine, mstate, synced, lineCount]
  );

  const updateCursor = () => {
    const el = textareaRef.current;
    if (!el) return;
    const c = cursorOf(el.value, el.selectionStart || 0);
    setCursor({ line: c.line + 1, col: c.col + 1 });
  };

  const syncScroll = () => {
    const el = textareaRef.current;
    if (!el) return;
    if (preRef.current) {
      preRef.current.scrollTop = el.scrollTop;
      preRef.current.scrollLeft = el.scrollLeft;
    }
    if (gutterRef.current) gutterRef.current.scrollTop = el.scrollTop;
  };

  const setText = (next: string, caret?: number) => {
    if (engine) setMstate(engine.applyEdit(next));
    setDraft(next);
    if (caret !== undefined) {
      requestAnimationFrame(() => {
        const el = textareaRef.current;
        if (!el) return;
        el.selectionStart = el.selectionEnd = caret;
        updateCursor();
      });
    }
  };

  const applyHistory = (res: { changed: boolean; content: string; offset: number; state: MicroState } | null) => {
    if (!res || !res.changed) return;
    setMstate(res.state);
    setDraft(res.content);
    requestAnimationFrame(() => {
      const el = textareaRef.current;
      if (!el) return;
      const at = res.offset >= 0 ? Math.min(res.offset, res.content.length) : el.selectionStart;
      el.selectionStart = el.selectionEnd = at;
      updateCursor();
    });
  };

  // Without the engine, fall back to a plain snapshot history
  const fallbackHist = useRef<{ list: string[]; idx: number }>({ list: [content], idx: 0 });
  useEffect(() => {
    fallbackHist.current = { list: [content], idx: 0 };
  }, [content, filePath]);
  const pushFallback = (next: string) => {
    const h = fallbackHist.current;
    const list = h.list.slice(0, h.idx + 1);
    list.push(next);
    if (list.length > 100) list.shift();
    fallbackHist.current = { list, idx: list.length - 1 };
  };

  const undo = () => {
    if (engine) return applyHistory(engine.undo());
    const h = fallbackHist.current;
    if (h.idx > 0) setDraft(h.list[--h.idx]);
  };
  const redo = () => {
    if (engine) return applyHistory(engine.redo());
    const h = fallbackHist.current;
    if (h.idx < h.list.length - 1) setDraft(h.list[++h.idx]);
  };

  const save = () => {
    if (!canSave || saving || !dirty) return;
    onSave(draft);
    if (engine) setMstate(engine.markSaved());
  };

  const runFind = (backwards = false) => {
    const el = textareaRef.current;
    if (!engine || !el || !query) return;
    const from = cursorOf(draft, backwards ? el.selectionStart : el.selectionEnd);
    const res = engine.find(query, from.line, from.col, backwards);
    setFound(res);
    if (!res.found) return;
    const a = offsetOf(draft, res.startLine, res.startCol);
    const b = offsetOf(draft, res.endLine, res.endCol);
    el.focus();
    el.setSelectionRange(a, b);
    const lh = parseFloat(getComputedStyle(el).lineHeight) || 20;
    el.scrollTop = Math.max(0, res.startLine * lh - el.clientHeight / 3);
    syncScroll();
    updateCursor();
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (mod && k === 's') {
      e.preventDefault();
      save();
    } else if (mod && k === 'z' && !e.shiftKey) {
      e.preventDefault();
      undo();
    } else if (mod && (k === 'y' || (k === 'z' && e.shiftKey))) {
      e.preventDefault();
      redo();
    } else if (mod && k === 'f') {
      e.preventDefault();
      setFindOpen(true);
    } else if (e.key === 'Tab') {
      e.preventDefault();
      const el = e.currentTarget;
      const start = el.selectionStart;
      const next = draft.slice(0, start) + '  ' + draft.slice(el.selectionEnd);
      setText(next, start + 2);
      if (!engine) pushFallback(next);
    }
  };

  const filetype = mstate?.filetype && mstate.filetype !== 'unknown' ? mstate.filetype : 'plain text';

  return (
    <main className="tui-main visual-editor-main" aria-label={`Editor for ${fileName}`}>
      <div className="tui-toolbar" role="toolbar" aria-label="Editor toolbar">
        <button type="button" className="tui-key key-agent" title={`Close ${fileName}`} onClick={onClose}>
          <CloseIcon size={13} />
          <span>Close</span>
        </button>

        {canUseTui && (
          <div className="segmented" role="tablist" aria-label="Editor mode">
            <button type="button" role="tab" aria-selected={true} className="seg-btn seg-active">
              Visual
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={false}
              className="seg-btn"
              onClick={onSwitchToTui}
              title="Open in the terminal editor (micro / $EDITOR)"
            >
              Terminal
            </button>
          </div>
        )}

        <span className="tui-key tui-editor-badge" title={filePath}>
          {fileName}
          {dirty ? ' ●' : ''}
        </span>

        <button
          type="button"
          className={`tui-key ${findOpen ? 'key-agent' : 'key-cmd'}`}
          aria-pressed={findOpen}
          onClick={() => setFindOpen((v) => !v)}
          disabled={!engine || loading}
          title="Find (Ctrl+F)"
        >
          <SearchIcon size={12} />
          <span>Find</span>
        </button>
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
        <button type="button" className="tui-key key-restart" onClick={onReload} disabled={loading}>
          Reload
        </button>
        <button
          type="button"
          className="tui-key key-agent tui-key-right"
          disabled={!canSave || loading || saving || !dirty}
          onClick={save}
        >
          {saving ? 'Saving…' : dirty ? 'Save' : 'Saved'}
        </button>
      </div>

      {findOpen && (
        <form
          className="ve-findbar"
          onSubmit={(e) => {
            e.preventDefault();
            runFind(false);
          }}
        >
          <input
            className="ve-find-input"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Find in file"
            aria-label="Find in file"
            autoFocus
            onKeyDown={(e) => {
              if (e.key === 'Escape') setFindOpen(false);
            }}
          />
          <span className="ve-find-count" aria-live="polite">
            {found ? (found.found ? `${found.matchIndex + 1}/${found.totalMatches}` : found.error ? 'bad pattern' : 'none') : ''}
          </span>
          <button type="button" className="ve-find-btn" onClick={() => runFind(true)} disabled={!query} aria-label="Previous match">
            ↑
          </button>
          <button type="submit" className="ve-find-btn" disabled={!query} aria-label="Next match">
            ↓
          </button>
        </form>
      )}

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
            {canUseTui && (
              <button type="button" className="btn-ghost btn-sm" onClick={onSwitchToTui}>
                Open in terminal editor
              </button>
            )}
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
                <pre ref={preRef} className="ve-highlight" dangerouslySetInnerHTML={{ __html: highlighted }} />
                <div className="ve-syntax-gradient" />
              </div>
              <textarea
                ref={textareaRef}
                className="ve-textarea"
                value={draft}
                onChange={(e) => {
                  setText(e.target.value);
                  if (!engine) pushFallback(e.target.value);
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
        <span className="ve-engine-badge" title={engineError || engine?.version || 'Loading micro engine…'}>
          <span className="ve-engine-dot" aria-hidden="true" />
          {engine ? filetype : engineError ? 'plain (engine unavailable)' : 'loading…'}
        </span>
        <span>
          Ln {cursor.line}, Col {cursor.col}
        </span>
        <span>{lineCount} lines</span>
        <span>{dirty ? 'Modified' : locationLabel || (backend === 'local' ? 'PC' : 'Saved')}</span>
      </footer>
    </main>
  );
};
