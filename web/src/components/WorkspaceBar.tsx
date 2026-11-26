import React, { useEffect, useState } from 'react';
import { DirBrowseResult } from '../types';
import { usePresence } from '../hooks/usePresence';
import { CloseIcon, FolderIcon } from './Icons';
import { PathBrowser } from './PathBrowser';

export interface WorkspaceBarProps {
  currentCwd: string;
  recentCwds?: string[];
  connected: boolean;
  /** Incrementing this nonce opens the workspace folder picker (e.g. from `/cd` or demo hash). */
  openNonce?: number;
  onChangeDirectory: (dirPath: string) => void;
  onBrowseDirs?: (dirPath?: string, includeFiles?: boolean) => Promise<DirBrowseResult | null>;
  onCreatePath?: (dir: string, name: string, kind: 'file' | 'dir') => Promise<string>;
}

function middleTruncate(path: string, max = 42): string {
  if (path.length <= max) return path;
  const keepEnd = Math.floor(max * 0.6);
  const keepStart = max - keepEnd - 1;
  return `${path.slice(0, keepStart)}…${path.slice(-keepEnd)}`;
}

/** Working-directory strip above the chat with a folder picker popover. */
export const WorkspaceBar: React.FC<WorkspaceBarProps> = ({
  currentCwd,
  recentCwds = [],
  connected,
  openNonce = 0,
  onChangeDirectory,
  onBrowseDirs,
  onCreatePath,
}) => {
  const [open, setOpen] = useState(false);
  const presence = usePresence(open);
  const resolvedCwd = currentCwd || '~';

  useEffect(() => {
    if (openNonce > 0) setOpen(true);
  }, [openNonce]);

  return (
    <div className="workspace-bar-wrap">
      <div className="workspace-bar">
        <button
          type="button"
          className="workspace-bar-trigger"
          onClick={() => setOpen((v) => !v)}
          aria-expanded={open}
          title={`Workspace: ${resolvedCwd} (tap to change)`}
        >
          <span className="workspace-bar-icon" aria-hidden="true">
            <FolderIcon size={13} />
          </span>
          <span className="workspace-bar-label">Workspace</span>
          <span className="workspace-bar-path">{middleTruncate(resolvedCwd, 36)}</span>
          <span className="workspace-bar-action">{open ? 'Close' : 'Change'}</span>
        </button>
      </div>

      {presence.mounted && (
        <>
          <div
            className="workspace-popover-scrim"
            data-presence={presence.state}
            onClick={() => setOpen(false)}
            aria-hidden="true"
          />
          <div
            className="workspace-popover"
            role="dialog"
            aria-label="Change working directory"
            data-presence={presence.state}
          >
            <div className="workspace-popover-head">
              <span className="workspace-popover-title">
                <FolderIcon size={14} />
                <span>Workspace folder</span>
              </span>
              <button
                type="button"
                className="btn-ghost btn-icon workspace-popover-close"
                onClick={() => setOpen(false)}
                aria-label="Close workspace picker"
              >
                <CloseIcon size={15} />
              </button>
            </div>
            <PathBrowser
              mode="dir"
              startPath={resolvedCwd}
              recent={recentCwds}
              connected={connected}
              onBrowse={onBrowseDirs}
              onCreate={onCreatePath}
              onPick={(p) => {
                onChangeDirectory(p);
                setOpen(false);
              }}
              onCancel={() => setOpen(false)}
              autoFocus
            />
          </div>
        </>
      )}
    </div>
  );
};
