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
const SCALE = 6;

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
    const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    engine.setTargets(css, hue, sat, !animate || reduced || !this.started);
    this.started = true;
    // Same task as the removal above, so the page never paints without the overrides
    const values = engine.targetValues();
    this.tokens.forEach((t, i) => {
      if (values[i]) root.style.setProperty(t, values[i]);
    });
    this.draw();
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
