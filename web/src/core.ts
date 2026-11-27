// Loads the Rust core (core/orbit-core, compiled to WASM by core/build-wasm.ps1) and wraps it
// for React. Keep this file thin: new logic goes into orbit-core, where Android (UniFFI) and the
// desktop app share it.
import init, { extractFiles } from './core-wasm/orbit_core_wasm.js';
import wasmUrl from './core-wasm/orbit_core_wasm_bg.wasm?url';
import type { ChatMessage } from './types';

let ready = false;

export const coreReady: Promise<boolean> = init({ module_or_path: wasmUrl })
  .then(() => (ready = true))
  .catch((err) => {
    console.error('orbit-core failed to load', err);
    return false;
  });

export const isCoreReady = () => ready;

export interface ExtractedFile {
  path: string;
  name: string;
  action: string;
  added: number;
  removed: number;
}

/** Files a chat message touched (paths, +/- lines). Computed in Rust: orbit-core `files`. */
export function extractMessageFiles(msg: ChatMessage): ExtractedFile[] {
  if (!ready) return [];
  const calls = msg.toolCalls ?? [];
  if (calls.length === 0 && !msg.text?.includes('](file://')) return [];
  const out = extractFiles(
    calls.map((c) => c.title || ''),
    calls.map((c) => c.input || ''),
    calls.map((c) => c.output || ''),
    msg.text || ''
  );
  return out.map((f) => {
    const plain = { path: f.path, name: f.name, action: f.action, added: f.added, removed: f.removed };
    f.free();
    return plain;
  });
}
