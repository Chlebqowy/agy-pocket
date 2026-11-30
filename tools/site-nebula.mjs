// Renders the web UI's nebula backdrop (orbit-core FxEngine, the same wasm the old web UI used) into
// small PNGs for the static site: `node tools/site-nebula.mjs` -> site/nebula-{wide,tall}.png.
// The browser scales them up; the nebula is soft gradients, so a low resolution is enough.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';
import { initSync, FxEngine, fxTokens } from '../web/src/core-wasm/orbit_core_wasm.js';

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
initSync({ module: fs.readFileSync(path.join(root, 'web/src/core-wasm/orbit_core_wasm_bg.wasm')) });

// Antigravity's palette from web/src/theme.css (agent ramp, fills, backdrop mesh), in fxTokens() order.
const palette = {
  '--agent-1': '#36bdd8', '--agent-2': '#2887ed', '--agent-3': '#6b5cff', '--agent-ink': '#7fd6ee',
  '--fill-1': '#17739f', '--fill-2': '#1f5fcc', '--fill-3': '#5240d6',
  '--bg-1': '#0c1a3e', '--bg-2': '#07303f', '--bg-3': '#221358',
};
const engine = new FxEngine();
engine.setTargets(fxTokens().map((t) => palette[t]), 0, 1, true);

function png(w, h, rgba) {
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) {
    raw[y * (w * 4 + 1)] = 0; // filter: none
    Buffer.from(rgba.buffer, rgba.byteOffset + y * w * 4, w * 4).copy(raw, y * (w * 4 + 1) + 1);
  }
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(zlib.crc32(td));
    return Buffer.concat([len, td, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr.set([8, 6, 0, 0, 0], 8); // 8-bit RGBA
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const out = path.join(root, 'site');
fs.mkdirSync(out, { recursive: true });
for (const [name, w, h] of [['wide', 240, 135], ['tall', 90, 195]]) {
  // --glow-1..3 from theme.css (44 %, 34 %, 24 %)
  const px = engine.renderBackdrop(w, h, 0.44, 0.34, 0.24);
  fs.writeFileSync(path.join(out, `nebula-${name}.png`), png(w, h, px));
  console.log(`site/nebula-${name}.png ${w}x${h}`);
}
