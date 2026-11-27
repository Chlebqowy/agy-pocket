/* Loader for the micro editor engine compiled to WebAssembly (micro-wasm/, MIT). It exposes
   micro's own syntax highlighter (every built-in syntax file), filetype detection and an
   undo history to the Visual editor. Built by `micro-wasm/build.ps1` into public/micro/. */

export interface MicroState {
  filetype: string;
  lineCount: number;
  dirty: boolean;
  canUndo: boolean;
  canRedo: boolean;
  engineVersion: string;
  filetypeCount: number;
}

export interface MicroToken {
  text: string;
  group: string;
}

export interface MicroLine {
  line: number;
  tokens: MicroToken[];
}

export interface MicroFind {
  found: boolean;
  startLine: number;
  startCol: number;
  endLine: number;
  endCol: number;
  totalMatches: number;
  matchIndex: number;
  error?: string;
}

interface RawMicro {
  version: string;
  open(path: string, content: string): string;
  setFiletype(ft: string): string;
  detectFiletype(path: string, firstLine: string): string;
  getState(): string;
  getContent(): string;
  applyEdit(next: string): string;
  undo(): string;
  redo(): string;
  markSaved(): string;
  tokenize(start: number, count: number): string;
  find(q: string, line: number, col: number, backwards: boolean, regex: boolean, ignoreCase: boolean): string;
  listFiletypes(): string;
  highlight(lang: string, text: string): string;
}

export interface MicroEngine {
  version: string;
  open(path: string, content: string): MicroState;
  setFiletype(ft: string): MicroState;
  detectFiletype(path: string, firstLine?: string): string;
  applyEdit(next: string): MicroState;
  undo(): { changed: boolean; content: string; offset: number; state: MicroState };
  redo(): { changed: boolean; content: string; offset: number; state: MicroState };
  markSaved(): MicroState;
  tokenize(start: number, count: number): MicroLine[];
  find(q: string, line: number, col: number, backwards?: boolean, regex?: boolean, ignoreCase?: boolean): MicroFind;
  listFiletypes(): string[];
  /** Stateless one-shot highlighting (chat code blocks); never touches the open document. */
  highlight(lang: string, text: string): { filetype: string; lines: MicroLine[] };
}

declare global {
  interface Window {
    Go?: new () => { importObject: WebAssembly.Imports; run(instance: WebAssembly.Instance): Promise<void> };
    OrbitMicro?: RawMicro;
  }
}

let enginePromise: Promise<MicroEngine> | null = null;

function loadScript(src: string): Promise<void> {
  return new Promise((resolve, reject) => {
    if (window.Go) {
      resolve();
      return;
    }
    const el = document.createElement('script');
    el.src = src;
    el.onload = () => resolve();
    el.onerror = () => reject(new Error(`Could not load ${src}`));
    document.head.appendChild(el);
  });
}

function wrap(raw: RawMicro): MicroEngine {
  const j = <T,>(s: string): T => JSON.parse(s) as T;
  return {
    version: raw.version,
    open: (path, content) => j(raw.open(path, content)),
    setFiletype: (ft) => j(raw.setFiletype(ft)),
    detectFiletype: (path, firstLine = '') => raw.detectFiletype(path, firstLine),
    applyEdit: (next) => j(raw.applyEdit(next)),
    undo: () => j(raw.undo()),
    redo: () => j(raw.redo()),
    markSaved: () => j(raw.markSaved()),
    tokenize: (start, count) => j(raw.tokenize(start, count)),
    find: (q, line, col, backwards = false, regex = false, ignoreCase = true) =>
      j(raw.find(q, line, col, backwards, regex, ignoreCase)),
    listFiletypes: () => j(raw.listFiletypes()),
    highlight: (lang, text) => j(raw.highlight(lang, text)),
  };
}

/** Loads the engine once; later calls share the same instance. */
export function loadMicro(): Promise<MicroEngine> {
  if (enginePromise) return enginePromise;
  // Served next to index.html (Vite base './', also inside the Android asset loader)
  const base = new URL('micro/', document.baseURI).href;
  enginePromise = (async () => {
    await loadScript(`${base}wasm_exec.js`);
    if (!window.Go) throw new Error('wasm_exec.js did not define Go');
    const go = new window.Go();
    const ready = new Promise<void>((resolve) => {
      window.__orbitMicroReady = () => resolve();
    });
    const res = await fetch(`${base}micro.wasm`);
    if (!res.ok) throw new Error(`micro.wasm: HTTP ${res.status}`);
    const bytes = await res.arrayBuffer();
    const { instance } = await WebAssembly.instantiate(bytes, go.importObject);
    void go.run(instance);
    await ready;
    if (!window.OrbitMicro) throw new Error('micro engine did not start');
    return wrap(window.OrbitMicro);
  })();
  enginePromise.catch(() => {
    enginePromise = null;
  });
  return enginePromise;
}

/** micro group "constant.string" -> "ve-m-constant ve-m-constant-string" (general rule first). */
export function groupClass(group: string): string {
  if (!group || group === 'default') return '';
  const parts = group.split('.');
  const out: string[] = [];
  for (let i = 1; i <= parts.length; i++) out.push(`ve-m-${parts.slice(0, i).join('-')}`);
  return out.join(' ');
}
