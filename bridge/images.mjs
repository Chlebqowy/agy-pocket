// Images in the chat. One form everywhere: Markdown `![alt](path)` with a path on this machine, in
// replies and in prompts, so history, the queue, resend and older apps need nothing special. The app
// fetches the files with `image:read` and uploads picked ones with `image:upload`. These helpers hold
// no bridge state, so `tools/images-test.mjs` can run them without a bridge or an agent.
// APK build: server.mjs inlines this file, so keep every top-level name unique (`image…`).
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

/** Base64 of this still fits one WebSocket frame of the app (16 MiB). */
const IMAGE_MAX_BYTES = 10 * 1024 * 1024;
/** Larger images go to an agent as a path only: the APIs refuse more than 5 MB of base64. */
const IMAGE_INLINE_MAX_BYTES = 3_750_000;

const imagePattern = () => /!\[([^\]\n]*)\]\((?:<([^>\n]+)>|([^\s()<>]+(?:\([^\s()]*\)[^\s()]*)*))\)/g;

/** The type by content, not by name: what the app and every agent here can decode, else null. */
export function imageMime(bytes) {
  if (bytes.length < 12) return null;
  if (bytes.readUInt32BE(0) === 0x89504e47) return 'image/png';
  if (bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) return 'image/jpeg';
  if (bytes.toString('latin1', 0, 4) === 'GIF8') return 'image/gif';
  if (bytes.toString('latin1', 0, 4) === 'RIFF' && bytes.toString('latin1', 8, 12) === 'WEBP') return 'image/webp';
  return null;
}

/** An absolute path for what a model or the user wrote: `file://`, `~`, relative to `cwd`, `%20`. */
export function imageResolvePath(raw, cwd) {
  let p = String(raw || '').trim();
  if (!p) return '';
  if (/^file:/i.test(p)) {
    try { p = fileURLToPath(p); } catch { return ''; }
  } else if (/^[a-z][a-z0-9+.-]+:/i.test(p)) {
    return '';
  }
  if (p === '~' || /^~[\\/]/.test(p)) p = path.join(os.homedir(), p.slice(2));
  p = path.resolve(cwd || os.homedir(), p);
  if (!fs.existsSync(p) && p.includes('%')) {
    try {
      const decoded = decodeURIComponent(p);
      if (fs.existsSync(decoded)) return decoded;
    } catch {}
  }
  return p;
}

/** Reads an image file; throws a message for the user. */
export function imageRead(file) {
  const stat = fs.statSync(file, { throwIfNoEntry: false });
  if (!stat) throw new Error('Image not found');
  if (!stat.isFile()) throw new Error('Not an image file');
  if (stat.size > IMAGE_MAX_BYTES) throw new Error(`Image too large (${(stat.size / 1048576).toFixed(1)} MB)`);
  const bytes = fs.readFileSync(file);
  const mime = imageMime(bytes);
  if (!mime) throw new Error('Not a PNG, JPEG, GIF or WebP image');
  return { bytes, mime, mtimeMs: stat.mtimeMs };
}

/** Writes `bytes` into `dir` under a unique name that needs no escaping in Markdown. */
export function imageSave(dir, bytes, name = '') {
  const mime = imageMime(bytes);
  if (!mime) throw new Error('Not a PNG, JPEG, GIF or WebP image');
  if (bytes.length > IMAGE_MAX_BYTES) throw new Error('Image too large');
  const stem = path.basename(String(name)).replace(/\.[^.]*$/, '').replace(/[^A-Za-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40);
  const ext = mime === 'image/jpeg' ? 'jpg' : mime.slice(6);
  fs.mkdirSync(dir, { recursive: true, mode: 0o700 });
  const file = path.join(dir, `${stem || 'image'}-${crypto.randomBytes(4).toString('hex')}.${ext}`);
  fs.writeFileSync(file, bytes, { mode: 0o600 });
  return file;
}

export function imageMarkdown(alt, file) {
  const target = process.platform === 'win32' ? file.replace(/\\/g, '/') : file;
  return `![${String(alt).replace(/[[\]\r\n]/g, ' ').trim()}](${/[\s()<>]/.test(target) ? `<${target}>` : target})`;
}

/** `text` without its images, for titles. */
export function imageStripMarkdown(text) {
  return text.replace(imagePattern(), '').trim();
}

/**
 * What an agent gets for a prompt: the attached images as bytes, and the text naming their paths in
 * place (so it can also edit or copy the files). Only absolute and `~` paths of readable images count;
 * anything else, such as a pasted README's relative image, stays as written.
 */
export function imagePrompt(text) {
  const images = [];
  let out = '';
  let end = 0;
  for (const m of text.matchAll(imagePattern())) {
    const raw = m[2] || m[3];
    if (!path.isAbsolute(raw) && !/^(~[\\/]|file:)/i.test(raw)) continue;
    const file = imageResolvePath(raw);
    let image;
    try { image = imageRead(file); } catch { continue; }
    out += `${text.slice(end, m.index)}[Attached image: ${file}]`;
    end = m.index + m[0].length;
    if (image.bytes.length <= IMAGE_INLINE_MAX_BYTES) images.push({ path: file, mime: image.mime, data: image.bytes.toString('base64') });
  }
  return { text: out + text.slice(end), images };
}

/** The content of a Claude user message. */
export function imageClaudeContent(text, images) {
  if (!images.length) return text;
  return [
    ...images.map((i) => ({ type: 'image', source: { type: 'base64', media_type: i.mime, data: i.data } })),
    { type: 'text', text },
  ];
}

/** Image files in `dir`, oldest first. */
export function imageList(dir) {
  let names = [];
  try { names = fs.readdirSync(dir); } catch { return []; }
  return names
    .filter((n) => /\.(png|jpe?g|gif|webp)$/i.test(n))
    .map((n) => path.join(dir, n))
    .map((file) => ({ file, at: fs.statSync(file, { throwIfNoEntry: false })?.mtimeMs || 0 }))
    .sort((a, b) => a.at - b.at)
    .map((f) => f.file);
}

/** Those of `files` that `reply` doesn't show yet, neither by path nor as a copy made elsewhere. */
export function imageNotShown(files, reply, cwd) {
  const shown = [...reply.matchAll(imagePattern())].map((m) => imageResolvePath(m[2] || m[3], cwd)).filter(Boolean);
  const same = (a, b) => {
    try {
      return a === b || (fs.statSync(a).size === fs.statSync(b).size && fs.readFileSync(a).equals(fs.readFileSync(b)));
    } catch { return false; }
  };
  return files.filter((file) => !shown.some((s) => same(file, s)));
}

/** Tool output without image data, which is of no use as text and would bloat the saved session. */
export function imageStripData(content) {
  if (!Array.isArray(content)) return content;
  return content.map((b) => (b?.type === 'image' ? { type: 'text', text: '[image]' } : b));
}
