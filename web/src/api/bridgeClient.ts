import { BridgeTarget, ConnectionState } from '../types';

export type BridgeEventHandler = (msg: Record<string, unknown>) => void;

export class BridgeClient {
  private ws: WebSocket | null = null;
  private tuiWs: WebSocket | null = null;
  private target: BridgeTarget;
  private onState: (state: ConnectionState, error?: string) => void;
  private onEvent: BridgeEventHandler;
  private onTuiData: (text: string) => void;
  private onTuiMeta?: (meta: { editor?: string; file?: string }) => void;
  private reconnectTimer: number | null = null;
  private intentionalClose = false;
  private reqCounter = 1;
  private pending = new Map<string, { resolve: (v: any) => void; reject: (e: Error) => void }>();

  constructor(
    target: BridgeTarget,
    onState: (state: ConnectionState, error?: string) => void,
    onEvent: BridgeEventHandler,
    onTuiData: (text: string) => void,
    onTuiMeta?: (meta: { editor?: string; file?: string }) => void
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

  async connect(autoStartTermux = true, silent = false): Promise<void> {
    this.intentionalClose = false;
    this.clearReconnect();
    this.closeSocketOnly();

    if (
      !silent &&
      this.target.kind === 'phone' &&
      this.target.id === 'phone' &&
      autoStartTermux &&
      window.AndroidBridge?.startTermuxBridge
    ) {
      this.onState('starting_termux');
      try {
        window.AndroidBridge.startTermuxBridge();
      } catch {}
      await new Promise((r) => setTimeout(r, 900));
    }

    if (!silent) {
      this.onState('connecting');
    }
    try {
      const ws = new WebSocket(this.toWsUrl('/ws'));
      this.ws = ws;
      let opened = false;

      ws.onopen = () => {
        opened = true;
        this.onState('connected');
      };

      ws.onmessage = (ev) => {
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
        if (this.intentionalClose) return;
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

  connectTui(
    cwd?: string,
    backend: 'agy' | 'claude' | 'codex' = 'agy',
    cols = 64,
    rows = 26,
    editorFile?: { cmd: 'editor'; file: string; editor?: string }
  ) {
    this.disconnectTui();
    const base = this.target.url.replace(/\/+$/, '');
    const wsBase = base.replace(/^http:\/\//i, 'ws://').replace(/^https:\/\//i, 'wss://');
    const params = new URLSearchParams({
      cols: String(cols),
      rows: String(rows),
      backend,
    });
    if (cwd) params.set('cwd', cwd);
    if (editorFile) {
      params.set('cmd', editorFile.cmd);
      params.set('file', editorFile.file);
      if (editorFile.editor && editorFile.editor !== 'auto') {
        params.set('editor', editorFile.editor);
      }
    }
    if (this.target.token) params.set('token', this.target.token);

    const ws = new WebSocket(`${wsBase}/ws/tui?${params.toString()}`);
    this.tuiWs = ws;
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(String(ev.data));
        if (msg.type === 'tui:meta') {
          this.onTuiMeta?.({
            editor: typeof msg.editor === 'string' ? msg.editor : undefined,
            file: typeof msg.file === 'string' ? msg.file : undefined,
          });
        } else if ((msg.type === 'tui:output' || msg.type === 'output') && msg.data) {
          const binary = atob(msg.data);
          const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
          const decoded = new TextDecoder('utf-8', { fatal: false }).decode(bytes);
          this.onTuiData(decoded);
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
    this.intentionalClose = true;
    this.clearReconnect();
    this.closeSocketOnly();
    this.disconnectTui();
    for (const [, p] of this.pending) p.reject(new Error('Client disposed'));
    this.pending.clear();
  }
}
