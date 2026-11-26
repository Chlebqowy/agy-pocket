import React, { useEffect, useRef, useState } from 'react';
import { DirBrowseResult } from '../types';
import { ChevronRightIcon, FileIcon, FolderIcon, PlusIcon } from './Icons';

export interface PathBrowserProps {
  /** 'dir' picks a folder (workspace), 'file' picks a file (Editor tab) */
  mode: 'dir' | 'file';
  startPath: string;
  recent?: string[];
  connected: boolean;
  onBrowse?: (path?: string, includeFiles?: boolean) => Promise<DirBrowseResult | null>;
  onPick: (path: string) => void;
  /** Creates an empty file or a folder inside `dir`; resolves to the new path */
  onCreate?: (dir: string, name: string, kind: 'file' | 'dir') => Promise<string>;
  onCancel?: () => void;
  pickLabel?: string;
  autoFocus?: boolean;
}

const leafOf = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() || p;

/** Path field + Home/Up/recent shortcuts + listing. Shared by the workspace picker and the Editor tab. */
export const PathBrowser: React.FC<PathBrowserProps> = ({
  mode,
  startPath,
  recent = [],
  connected,
  onBrowse,
  onPick,
  onCreate,
  onCancel,
  pickLabel,
  autoFocus = false,
}) => {
  const [input, setInput] = useState(startPath);
  const [listing, setListing] = useState<DirBrowseResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [creating, setCreating] = useState<'file' | 'dir' | null>(null);
  const [newName, setNewName] = useState('');

  const go = (target?: string) => {
    navigated.current = true;
    void browseTo(target);
  };

  const browseTo = async (target?: string) => {
    if (!onBrowse || !connected) return;
    setLoading(true);
    setError('');
    try {
      const res = await onBrowse(target, mode === 'file');
      if (res) {
        setListing(res);
        setInput(res.cwd);
        if (res.error) setError(res.error);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not list folders');
    } finally {
      setLoading(false);
    }
  };

  // Open at startPath once; after that stay where the user navigated. A reconnect (the
  // socket can blip when the bridge restarts) re-lists the current folder instead of
  // jumping back to the start.
  const navigated = useRef(false);
  useEffect(() => {
    if (navigated.current && listing) return;
    setInput(startPath);
    void browseTo(startPath || undefined);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [startPath]);
  useEffect(() => {
    if (connected) void browseTo(listing?.cwd || startPath || undefined);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [connected]);

  const create = async () => {
    const name = newName.trim();
    if (!onCreate || !creating || !name || !listing) return;
    try {
      const created = await onCreate(listing.cwd, name, creating);
      setCreating(null);
      setNewName('');
      if (creating === 'file') onPick(created);
      else go(created);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not create it');
    }
  };

  const submit = () => {
    const clean = input.trim();
    if (!clean) return;
    const isDir = clean === listing?.cwd || Boolean(listing?.dirs.some((d) => d.path === clean));
    if (mode === 'file' && isDir) go(clean);
    else onPick(clean);
  };

  return (
    <div className="path-browser">
      <form
        className="dir-picker-form"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <input
          type="text"
          className="text-input mono-input dir-picker-input"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Escape') onCancel?.();
          }}
          placeholder={mode === 'dir' ? '~/projects' : '~/projects/notes.md'}
          aria-label={mode === 'dir' ? 'Folder path' : 'File path'}
          autoCapitalize="off"
          autoCorrect="off"
          spellCheck={false}
          autoFocus={autoFocus}
        />
        {onBrowse && (
          <button
            type="button"
            className="btn-secondary btn-xs"
            disabled={!connected || loading}
            onClick={() => go(input.trim() || undefined)}
            title="Browse this path"
          >
            Go
          </button>
        )}
      </form>

      <div className="dir-picker-shortcuts">
        <button
          type="button"
          className="dir-shortcut-btn"
          onClick={() => go(listing?.home || '~')}
          disabled={!connected}
          title="Home folder"
        >
          ~ Home
        </button>
        <button
          type="button"
          className="dir-shortcut-btn"
          disabled={!listing?.parent}
          onClick={() => listing?.parent && go(listing.parent)}
          title="Parent folder"
        >
          .. Up
        </button>
        {recent.slice(0, 3).map((p) => (
          <button
            key={p}
            type="button"
            className="dir-shortcut-btn"
            title={p}
            onClick={() => (mode === 'file' ? onPick(p) : go(p))}
          >
            {leafOf(p)}
          </button>
        ))}
      </div>

      {onCreate && connected && listing && (
        creating ? (
          <form
            className="dir-picker-form path-create-form"
            onSubmit={(e) => {
              e.preventDefault();
              void create();
            }}
          >
            <input
              type="text"
              className="text-input dir-picker-input"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Escape') setCreating(null);
              }}
              placeholder={creating === 'file' ? 'New file name, e.g. notes.md' : 'New folder name'}
              aria-label={creating === 'file' ? 'New file name' : 'New folder name'}
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
              autoFocus
            />
            <button type="submit" className="btn-primary btn-xs" disabled={!newName.trim()}>
              Create
            </button>
            <button type="button" className="btn-ghost btn-xs" onClick={() => setCreating(null)}>
              Cancel
            </button>
          </form>
        ) : (
          <div className="dir-picker-shortcuts path-create-actions">
            {mode === 'file' && (
              <button type="button" className="dir-shortcut-btn" onClick={() => setCreating('file')} title={`New file in ${listing.cwd}`}>
                <PlusIcon size={11} /> File
              </button>
            )}
            <button type="button" className="dir-shortcut-btn" onClick={() => setCreating('dir')} title={`New folder in ${listing.cwd}`}>
              <PlusIcon size={11} /> Folder
            </button>
          </div>
        )
      )}

      {error && <p className="field-error">{error}</p>}

      {onBrowse && connected && (
        <div className="dir-list" role="list" aria-label={mode === 'dir' ? 'Subfolders' : 'Folders and files'}>
          {loading && !listing ? (
            <div className="dir-empty">Loading…</div>
          ) : listing && (listing.dirs.length > 0 || (listing.files?.length || 0) > 0) ? (
            <>
              {listing.dirs.slice(0, 80).map((d) => (
                <button key={d.path} type="button" className="dir-item" onClick={() => go(d.path)} title={d.path}>
                  <FolderIcon size={12} />
                  <span className="dir-item-name">{d.name}</span>
                  <ChevronRightIcon size={12} />
                </button>
              ))}
              {mode === 'file' &&
                listing.files?.slice(0, 200).map((f) => (
                  <button key={f.path} type="button" className="dir-item dir-item-file" onClick={() => onPick(f.path)} title={f.path}>
                    <FileIcon size={12} />
                    <span className="dir-item-name">{f.name}</span>
                  </button>
                ))}
            </>
          ) : (
            <div className="dir-empty">{mode === 'dir' ? 'No subfolders here.' : 'Empty folder.'}</div>
          )}
        </div>
      )}

      {mode === 'dir' && (
        <div className="dir-picker-actions">
          <button type="button" className="btn-primary btn-xs" disabled={!input.trim()} onClick={() => onPick(input.trim())}>
            {pickLabel || 'Use folder'}
          </button>
          {onCancel && (
            <button type="button" className="btn-ghost btn-xs" onClick={onCancel}>
              Cancel
            </button>
          )}
        </div>
      )}
    </div>
  );
};
