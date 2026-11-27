// Effects controller: drives orbit-core's FxEngine (Rust, see core/orbit-core/src/fx.rs).
// - Agent and Phone<->PC link changes: the palette tokens (fxTokens(), hue-shifted for the link)
//   are written to :root once, and the backdrop springs to the new palette in OKLCH. A change
//   mid-flight just retargets the springs (no cooldown, no restart).
//   Writing the tokens every frame instead restyles the whole document: 100-150 ms per frame on
//   a mid-range phone (measured), so only the backdrop animates.
// - Backdrop: the engine renders the nebula into a small canvas the GPU scales up, so a frame
//   costs a small texture upload instead of repainting full-screen gradients.
// Only glue lives here; behaviour belongs in the Rust core.
import { FxEngine, fxTokens } from './core-wasm/orbit_core_wasm.js';
import { isCoreReady } from './core';

/** Backdrop buffer: one pixel per SCALE css px (the nebula is all soft gradients) */
const SCALE = 8;

/** Decoration tiles (orbit-core `decor`): drawn when the palette changes, moved by CSS
 * transforms only. Sizes are tile pixels; CSS scales them (all soft gradients). */
export type DecorKind = 'edge' | 'edge-v' | 'ribbons' | 'blobs';
const DECOR: Record<DecorKind, { kind: number; w: number; h: number }> = {
  edge: { kind: 0, w: 256, h: 1 },
  'edge-v': { kind: 0, w: 256, h: 1 }, // same pixels laid out as a 1 x 256 column
  ribbons: { kind: 1, w: 512, h: 48 },
  blobs: { kind: 2, w: 96, h: 96 },
};

class Fx {
  private engine: FxEngine | null = null;
  private tokens: string[] = [];
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private glow: [number, number, number] = [0, 0, 0];
  private nebula = true;
  private raf = 0;
  private last = 0;
  private started = false;
  private decors = new Map<HTMLCanvasElement, DecorKind>();
  /** Ribbon tiles follow their panel's shape (diagonals must not stretch) */
  private resize = new ResizeObserver((entries) => {
    for (const e of entries) {
      const canvas = (e.target as HTMLElement).querySelector('canvas');
      const kind = canvas && this.decors.get(canvas);
      if (canvas && kind) this.attachDecor(canvas, kind);
    }
  });
  private ribbon: [number, number, number] = [0, 0, 0];
  private blob: [number, number, number] = [0, 0, 0];

  /** FxDecor canvases register here; null unregisters. */
  attachDecor(canvas: HTMLCanvasElement, kind: DecorKind | null) {
    const host = canvas.parentElement;
    if (!kind) {
      this.decors.delete(canvas);
      if (host) this.resize.unobserve(host);
      return;
    }
    const [w, h] = this.tileSize(canvas, kind);
    const vertical = kind === 'edge-v';
    const cw = vertical ? 1 : w;
    const ch = vertical ? w : h;
    if (canvas.width !== cw) canvas.width = cw;
    if (canvas.height !== ch) canvas.height = ch;
    if (!this.decors.has(canvas) && host && kind === 'ribbons') this.resize.observe(host);
    this.decors.set(canvas, kind);
    this.drawDecor(canvas, kind);
  }

  /** Ribbons: one strip 2.2x the panel's width (like the CSS sheen it replaces) at a quarter of
   * its css resolution, keeping square pixels so the 115deg bands aren't stretched; the others
   * are fixed small tiles. */
  private tileSize(canvas: HTMLCanvasElement, kind: DecorKind): [number, number] {
    const d = DECOR[kind];
    if (kind !== 'ribbons') return [d.w, d.h];
    const r = canvas.parentElement?.getBoundingClientRect();
    if (!r || r.width < 2 || r.height < 2) return [d.w, d.h];
    const w = Math.min(560, Math.max(64, Math.round((r.width * 2.2) / 4)));
    const h = Math.min(512, Math.max(8, Math.round((r.height * w) / (2.2 * r.width))));
    return [w, h];
  }

  private drawDecor(canvas: HTMLCanvasElement, kind: DecorKind) {
    const engine = this.engine;
    const ctx = canvas.getContext('2d');
    if (!engine || !ctx) return;
    const d = DECOR[kind];
    const a = kind === 'blobs' ? this.blob : this.ribbon;
    const vertical = kind === 'edge-v';
    const w = vertical ? canvas.height : canvas.width;
    const h = vertical ? 1 : canvas.height;
    const px = engine.renderDecor(d.kind, w, h, a[0], a[1], a[2]);
    const data = new Uint8ClampedArray(px.buffer as ArrayBuffer, px.byteOffset, px.length);
    ctx.putImageData(new ImageData(data, canvas.width, canvas.height), 0, 0);
  }

  private ensure(): FxEngine | null {
    if (!this.engine && isCoreReady()) {
      this.engine = new FxEngine();
      this.tokens = fxTokens();
    }
    return this.engine;
  }

  attachBackdrop(canvas: HTMLCanvasElement | null) {
    this.canvas = canvas;
    this.ctx = canvas?.getContext('2d', { alpha: false }) ?? null;
    if (canvas) this.draw();
  }

  /** Re-read the palette after data-agent / data-link / data-theme changed. `animate` = spring
   * there (agent and link changes); otherwise snap (theme switch, first paint, palette edit). */
  sync(animate: boolean) {
    const engine = this.ensure();
    if (!engine) return;
    const root = document.documentElement;
    for (const t of this.tokens) root.style.removeProperty(t);
    const cs = getComputedStyle(root);
    const css = this.tokens.map((t) => cs.getPropertyValue(t).trim());
    const hue = parseFloat(cs.getPropertyValue('--link-hue')) || 0;
    const sat = parseFloat(cs.getPropertyValue('--link-sat')) || 1;
    this.glow = [1, 2, 3].map((i) => (parseFloat(cs.getPropertyValue(`--glow-${i}`)) || 0) / 100) as [number, number, number];
    this.nebula = cs.getPropertyValue('--nebula').trim() !== '0';
    const pct = (name: string) => (parseFloat(cs.getPropertyValue(name)) || 0) / 100;
    this.ribbon = [pct('--ribbon-a'), pct('--ribbon-b'), pct('--ribbon-c')];
    this.blob = [pct('--blob-a'), pct('--blob-b'), pct('--blob-c')];
    const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    engine.setTargets(css, hue, sat, !animate || reduced || !this.started);
    this.started = true;
    // Same task as the removal above, so the page never paints without the overrides
    const values = engine.targetValues();
    this.tokens.forEach((t, i) => {
      if (values[i]) root.style.setProperty(t, values[i]);
    });
    this.draw();
    for (const [c, k] of this.decors) this.drawDecor(c, k);
    if (!this.raf) {
      this.last = performance.now();
      this.raf = requestAnimationFrame(this.frame);
    }
  }

  private frame = (now: number) => {
    const engine = this.engine;
    if (!engine) return;
    const moving = engine.step(now - this.last);
    this.last = now;
    this.draw();
    for (const [c, k] of this.decors) this.drawDecor(c, k);
    this.raf = moving ? requestAnimationFrame(this.frame) : 0;
  };

  /** Repaint the backdrop (also after a resize) */
  draw() {
    const { canvas, ctx, engine } = this;
    if (!canvas || !ctx || !engine) return;
    const w = Math.max(1, Math.ceil(window.innerWidth / SCALE));
    const h = Math.max(1, Math.ceil(window.innerHeight / SCALE));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    const visibility = this.nebula ? '' : 'hidden';
    if (canvas.style.visibility !== visibility) canvas.style.visibility = visibility;
    if (!canvas.dataset.fx) canvas.dataset.fx = '1';
    if (!this.nebula) return;
    const px = engine.renderBackdrop(w, h, ...this.glow);
    ctx.putImageData(new ImageData(new Uint8ClampedArray(px.buffer as ArrayBuffer, px.byteOffset, px.length), w, h), 0, 0);
  }
}

export const fx = new Fx();
window.addEventListener('resize', () => fx.draw());
