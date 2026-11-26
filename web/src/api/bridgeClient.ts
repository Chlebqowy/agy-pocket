import { AgentBackend, BridgeTarget, ConnectionState, PtyKind } from '../types';

export interface PtySpec {
  kind: PtyKind;
  backend?: AgentBackend;
  cwd?: string;
  file?: string;
  editor?: string;
  fresh?: boolean;
}

export interface TuiMeta {
  editor?: string;
  file?: string;
  reattached?: boolean;
}

export type BridgeEventHandler = (msg: Record<string, unknown>) => void;

export class BridgeClient {
  private ws: WebSocket | null = null;
  private tuiWs: WebSocket | null = null;
  private target: BridgeTarget;
  private onState: (state: ConnectionState, error?: string) => void;
  private onEvent: BridgeEventHandler;
  private onTuiData: (text: string) => void;
  private onTuiMeta?: (meta: TuiMeta) => void;
  private reconnectTimer: number | null = null;
  private intentionalClose = false;
  /** Set by dispose(): a late connect()/socket of a replaced client must not touch app state */
  private disposed = false;
  private reqCounter = 1;
  private pending = new Map<string, { resolve: (v: any) => void; reject: (e: Error) => void }>();

  constructor(
    target: BridgeTarget,
    onState: (state: ConnectionState, error?: string) => void,
    onEvent: BridgeEventHandler,
    onTuiData: (text: string) => void,
    onTuiMeta?: (meta: TuiMeta) => void
  ) {
    this.target = target;
    this.onState = onState;
    this.onEvent = onEvent;
    this.onTuiData = onTuiData;
    this.onTuiMeta = onTuiMeta;
  }

  private toWsUrl(path: string): string {
    const base = this.target.url.replace(/\/+$/, '');
    const wsBase = base.replace(/^http:\/\//i, 'ws://').replace(/^https:\/\//i, 'wss://');
    const qs = this.target.token ? `?token=${encodeURIComponent(this.target.token)}` : '';
    return `${wsBase}${path}${qs}`;
  }

  /** Quick /health check (≤600 ms) so a running bridge is connected to without delay. */
  private async bridgeAnswers(): Promise<boolean> {
    const ctrl = new AbortController();
    const timer = window.setTimeout(() => ctrl.abort(), 600);
    try {
      // no-cors: an opaque reply is enough to know something is listening
      await fetch(`${this.target.url.replace(/\/+$/, '')}/health`, { signal: ctrl.signal, cache: 'no-store', mode: 'no-cors' });
      return true;
    } catch {
      return false;
    } finally {
      window.clearTimeout(timer);
    }
  }

  async connect(autoStartTermux = true, silent = false): Promise<void> {
    this.intentionalClose = false;
    this.clearReconnect();
    this.closeSocketOnly();

    if (
      !silent &&
      this.target.kind === 'phone' &&
      this.target.id === 'phone' &&
      autoStartTermux &&
      window.AndroidBridge?.startTermuxBridge &&
      // Only wake Termux when the bridge isn't already answering: switching to the Phone used
      // to wait ~1 s on every switch even with the bridge running.
      !(await this.bridgeAnswers())
    ) {
      if (this.disposed) return;
      this.onState('starting_termux');
      try {
        window.AndroidBridge.startTermuxBridge();
      } catch {}
      await new Promise((r) => setTimeout(r, 900));
    }
    if (this.disposed) return;

    if (!silent) {
      this.onState('connecting');
    }
    try {
      const ws = new WebSocket(this.toWsUrl('/ws'));
      this.ws = ws;
      let opened = false;

      ws.onopen = () => {
        if (this.disposed || this.ws !== ws) return;
        opened = true;
        this.onState('connected');
      };

      ws.onmessage = (ev) => {
        if (this.disposed || this.ws !== ws) return;
        try {
          const msg = JSON.parse(String(ev.data));
          if (msg.reqId && this.pending.has(msg.reqId)) {
            const p = this.pending.get(msg.reqId)!;
            this.pending.delete(msg.reqId);
            if (msg.type === 'bridge:error') p.reject(new Error(msg.message || 'Bridge error'));
            else p.resolve(msg);
          }
          this.onEvent(msg);
        } catch {}
      };

      ws.onerror = () => {
        // onclose handles reporting
      };

      ws.onclose = (ev) => {
        if (this.intentionalClose || this.disposed || this.ws !== ws) return;
        // Requests in flight on this socket will never get a reply: fail them now so the UI
        // (file browser, saves…) doesn't wait forever across a bridge restart.
        for (const [, p] of this.pending) p.reject(new Error('Connection to the bridge was lost'));
        this.pending.clear();
        if (!silent || opened) {
          const reason =
            ev.code === 1006
              ? `Could not reach bridge at ${this.target.url}. Check that ${
                  (this.target.kind ?? this.target.id) === 'phone' ? 'Termux bridge' : 'PC bridge (start-pc.ps1)'
                } is running.`
              : ev.reason || `Disconnected (code ${ev.code})`;
          this.onState('error', reason);
        }
        this.scheduleReconnect();
      };
    } catch (err) {
      if (!silent) {
        this.onState('error', err instanceof Error ? err.message : String(err));
      }
      this.scheduleReconnect();
    }
  }

  send(type: string, payload: Record<string, unknown> = {}): Promise<any> {
    return new Promise((resolve, reject) => {
      if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
        reject(new Error('Not connected to agy bridge'));
        return;
      }
      const reqId = `r-${this.reqCounter++}`;
      this.pending.set(reqId, { resolve, reject });
      this.ws.send(JSON.stringify({ reqId, type, ...payload }));
      window.setTimeout(() => {
        if (this.pending.has(reqId)) {
          this.pending.delete(reqId);
          reject(new Error(`Request '${type}' timed out`));
        }
      }, 600000);
    });
  }

  /**
   * Attaches to one of the bridge's persistent PTYs (agent CLI TUI, terminal editor or
   * shell). Only one PTY socket is open at a time; the bridge keeps the others running and
   * replays their screen when re-attached. `fresh` restarts the process.
   */
  connectTui(spec: PtySpec, cols = 64, rows = 26) {
    this.disconnectTui();
    const base = this.target.url.replace(/\/+$/, '');
    const wsBase = base.replace(/^http:\/\//i, 'ws://').replace(/^https:\/\//i, 'wss://');
    const params = new URLSearchParams({
      cols: String(cols),
      rows: String(rows),
      backend: spec.backend || 'agy',
    });
    if (spec.cwd) params.set('cwd', spec.cwd);
    if (spec.kind === 'shell') params.set('cmd', 'shell');
    if (spec.kind === 'editor' && spec.file) {
      params.set('cmd', 'editor');
      params.set('file', spec.file);
      if (spec.editor && spec.editor !== 'auto') params.set('editor', spec.editor);
    }
    if (spec.fresh) params.set('fresh', '1');
    if (this.target.token) params.set('token', this.target.token);

    const ws = new WebSocket(`${wsBase}/ws/tui?${params.toString()}`);
    this.tuiWs = ws;
    // Streaming decoder so multi-byte UTF-8 split across frames isn't mangled.
    const decoder = new TextDecoder('utf-8', { fatal: false });
    ws.onmessage = (ev) => {
      // Output from a PTY socket we already left must not land in the next tab's terminal
      if (this.tuiWs !== ws) return;
      try {
        const msg = JSON.parse(String(ev.data));
        if (msg.type === 'tui:meta') {
          this.onTuiMeta?.({
            editor: typeof msg.editor === 'string' ? msg.editor : undefined,
            file: typeof msg.file === 'string' ? msg.file : undefined,
            reattached: Boolean(msg.reattached),
          });
        } else if ((msg.type === 'tui:output' || msg.type === 'output') && msg.data) {
          const binary = atob(msg.data);
          const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
          this.onTuiData(decoder.decode(bytes, { stream: true }));
        } else if (msg.type === 'tui:exit' || msg.type === 'exit') {
          this.onTuiData(`\r\n\x1b[33m[Process exited with code ${msg.code ?? 0}]\x1b[0m\r\n`);
        }
      } catch {}
    };
  }

  sendTuiInput(data: string) {
    if (this.tuiWs && this.tuiWs.readyState === WebSocket.OPEN) {
      this.tuiWs.send(JSON.stringify({ type: 'input', data }));
    }
  }

  resizeTui(cols: number, rows: number) {
    if (this.tuiWs && this.tuiWs.readyState === WebSocket.OPEN) {
      this.tuiWs.send(JSON.stringify({ type: 'resize', cols, rows }));
    }
  }

  disconnectTui() {
    if (this.tuiWs) {
      try {
        this.tuiWs.close();
      } catch {}
      this.tuiWs = null;
    }
  }

  private scheduleReconnect() {
    this.clearReconnect();
    this.reconnectTimer = window.setTimeout(() => {
      if (!this.intentionalClose) this.connect(false, true);
    }, 4500);
  }

  private clearReconnect() {
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }

  private closeSocketOnly() {
    if (this.ws) {
      try {
        this.ws.close();
      } catch {}
      this.ws = null;
    }
  }

  dispose() {
    this.disposed = true;
    this.intentionalClose = true;
    this.clearReconnect();
    this.closeSocketOnly();
    this.disconnectTui();
    for (const [, p] of this.pending) p.reject(new Error('Client disposed'));
    this.pending.clear();
  }
}
