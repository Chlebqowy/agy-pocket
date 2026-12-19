// Model-generated conversation titles: shared default prompt, wire-level instruction formatting,
// title cleanup, and a streaming tag filter matching core/naron-core/src/title.rs.

export const DEFAULT_TITLE_PROMPT =
  "Write a short title (2-5 words, plain text, no quotes or punctuation) for this conversation in the user's language.";

const TITLE_OPEN_TAG = '<conversation-title>';
const TITLE_CLOSE_TAG = '</conversation-title>';
const TITLE_INSTRUCTION_PREFIX =
  '[Title] Before answering, output a conversation title on the very first line wrapped in <conversation-title>...</conversation-title>, then a blank line, then your normal reply. Instructions for the title: ';
const TITLE_MAX_CHARS = 80;
const TITLE_MAX_LEADING_WS = 32;
const TITLE_MAX_BODY_CHARS = 240;

export function effectiveTitlePrompt(custom) {
  const trimmed = typeof custom === 'string' ? custom.trim() : '';
  return trimmed || DEFAULT_TITLE_PROMPT;
}

export function buildTitleInstruction(custom) {
  return `${TITLE_INSTRUCTION_PREFIX}${effectiveTitlePrompt(custom)}`;
}

export function cleanGeneratedTitle(raw) {
  let s = String(raw ?? '').replace(/\s+/g, ' ').trim();
  for (;;) {
    let next = s.replace(/^[#*]+/, '').replace(/\*+$/, '').trim();
    const pairs = [
      ['"', '"'],
      ["'", "'"],
      ['`', '`'],
      ['\u201c', '\u201d'],
      ['\u00ab', '\u00bb'],
    ];
    for (const [open, close] of pairs) {
      if (next.length >= 2 && next.startsWith(open) && next.endsWith(close)) {
        next = next.slice(open.length, next.length - close.length).trim();
      }
    }
    if (next === s) break;
    s = next;
  }
  return Array.from(s.replace(/\s+/g, ' ').trim()).slice(0, TITLE_MAX_CHARS).join('');
}

export function createTitleFilter() {
  let state = 'pending'; // 'pending' | 'trim_leading' | 'done'
  let buf = '';

  return {
    push(chunk) {
      const text = typeof chunk === 'string' ? chunk : '';
      if (!text) return { text: '', title: null };
      if (state === 'done') return { text, title: null };
      if (state === 'trim_leading') {
        const trimmed = text.trimStart();
        if (!trimmed) return { text: '', title: null };
        state = 'done';
        return { text: trimmed, title: null };
      }

      buf += text;
      const trimmed = buf.trimStart();
      if (!trimmed) {
        if (buf.length > TITLE_MAX_LEADING_WS) {
          state = 'done';
          const out = buf;
          buf = '';
          return { text: out, title: null };
        }
        return { text: '', title: null };
      }

      const lower = trimmed.toLowerCase();
      if (trimmed.length < TITLE_OPEN_TAG.length) {
        if (TITLE_OPEN_TAG.startsWith(lower)) {
          return { text: '', title: null };
        }
        state = 'done';
        const out = buf;
        buf = '';
        return { text: out, title: null };
      }

      if (!lower.startsWith(TITLE_OPEN_TAG)) {
        state = 'done';
        const out = buf;
        buf = '';
        return { text: out, title: null };
      }

      const afterOpen = trimmed.slice(TITLE_OPEN_TAG.length);
      const closePos = afterOpen.toLowerCase().indexOf(TITLE_CLOSE_TAG);
      if (closePos !== -1) {
        const title = cleanGeneratedTitle(afterOpen.slice(0, closePos)) || null;
        const rest = afterOpen.slice(closePos + TITLE_CLOSE_TAG.length).trimStart();
        buf = '';
        if (!rest) {
          state = 'trim_leading';
          return { text: '', title };
        }
        state = 'done';
        return { text: rest, title };
      }

      if (afterOpen.length > TITLE_MAX_BODY_CHARS || afterOpen.includes('\n\n')) {
        state = 'done';
        const out = buf;
        buf = '';
        return { text: out, title: null };
      }

      return { text: '', title: null };
    },

    finish() {
      state = 'done';
      const out = buf;
      buf = '';
      return out;
    },
  };
}

export function promptInstructions(events, wantTitle, { titlePrompt, customInstructions }) {
  const custom = typeof customInstructions === 'string' ? customInstructions.trim() : '';
  const first = custom && !events.some(e => e.update?.sessionUpdate === 'user_message');
  return [wantTitle ? buildTitleInstruction(titlePrompt) : '', first ? custom : '']
    .filter(Boolean).join('\n\n');
}
