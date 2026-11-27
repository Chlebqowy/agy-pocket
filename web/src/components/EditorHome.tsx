import React from 'react';
import { DirBrowseResult } from '../types';
import { CodeIcon, PhoneIcon } from './Icons';
import { PathBrowser } from './PathBrowser';
import { FxDecor } from './FxDecor';

interface EditorHomeProps {
  connected: boolean;
  cwd: string;
  recentFiles: string[];
  /** Android: files can also come from the phone's own storage / other apps */
  canPickPhoneFile: boolean;
  onBrowse: (path?: string, includeFiles?: boolean) => Promise<DirBrowseResult | null>;
  onOpenPath: (path: string) => void;
  onCreatePath?: (dir: string, name: string, kind: 'file' | 'dir') => Promise<string>;
  onPickPhoneFile: () => void;
}

/** Editor tab with no file open: pick one on the bridge, or from the phone. */
export const EditorHome: React.FC<EditorHomeProps> = ({
  connected,
  cwd,
  recentFiles,
  canPickPhoneFile,
  onBrowse,
  onCreatePath,
  onOpenPath,
  onPickPhoneFile,
}) => (
  <main className="tui-main editor-home" aria-label="Open a file">
    <div className="editor-home-card">
      <FxDecor kind="blobs" />
      <div className="editor-home-head">
        <span className="tool-icon tone-edit" aria-hidden="true">
          <CodeIcon size={16} />
        </span>
        <span className="editor-home-title">Open a file</span>
        {canPickPhoneFile && (
          <button type="button" className="btn-secondary btn-xs editor-home-phone" onClick={onPickPhoneFile}>
            <PhoneIcon size={12} />
            <span>From phone</span>
          </button>
        )}
      </div>
      {connected ? (
        <PathBrowser
          mode="file"
          startPath={cwd}
          recent={recentFiles}
          connected={connected}
          onBrowse={onBrowse}
          onCreate={onCreatePath}
          onPick={onOpenPath}
        />
      ) : (
        <p className="drawer-empty">Connect to a bridge to browse its files{canPickPhoneFile ? ', or open one from the phone' : ''}.</p>
      )}
    </div>
  </main>
);
