import React, { useEffect, useState } from 'react';
import { CheckIcon, CopyIcon } from './Icons';
import { groupClass, loadMicro, MicroLine } from '../micro';

interface MarkdownProps {
  text: string;
  onOpenFile?: (path: string, mode: 'default' | 'editor') => void;
}

function copyText(value: string) {
  if (window.AndroidBridge?.copyToClipboard) {
    window.AndroidBridge.copyToClipboard(value);
    return;
  }
  navigator.clipboard?.writeText(value).catch(() => {});
}

/** Highlights with micro's engine (same syntaxes and colours as the Visual editor). Waits for
 * the code to settle while a reply streams, so a growing block isn't re-highlighted per frame. */
function useHighlighted(lang: string, code: string): MicroLine[] | null {
  const [lines, setLines] = useState<MicroLine[] | null>(null);
  useEffect(() => {
    let alive = true;
    const t = window.setTimeout(() => {
      loadMicro()
        .then((m) => {
          if (alive) setLines(m.highlight(lang, code).lines);
        })
        .catch(() => {});
    }, 120);
    return () => {
      alive = false;
      window.clearTimeout(t);
    };
  }, [lang, code]);
  return lines;
}

const CodeBlock: React.FC<{ lang: string; code: string }> = ({ lang, code }) => {
  const [copied, setCopied] = useState(false);
  const lines = useHighlighted(lang, code);
  const handleCopy = () => {
    copyText(code);
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };
  return (
    <div className="md-code-block">
      <div className="md-code-header">
        <span className="md-code-lang">{lang || 'text'}</span>
        <button type="button" className="btn-ghost btn-xs" onClick={handleCopy}>
          {copied ? <CheckIcon size={13} /> : <CopyIcon size={13} />}
          <span>{copied ? 'Copied' : 'Copy'}</span>
        </button>
      </div>
      <pre className="md-pre">
        <code>
          {lines
            ? lines.map((ln, i) => (
                <React.Fragment key={ln.line}>
                  {i > 0 && '\n'}
                  {ln.tokens.map((t, k) => {
                    const cls = groupClass(t.group);
                    return cls ? (
                      <span key={k} className={cls}>
                        {t.text}
                      </span>
                    ) : (
                      t.text
                    );
                  })}
                </React.Fragment>
              ))
            : code}
        </code>
      </pre>
    </div>
  );
};

function renderInline(
  line: string,
  keyPrefix: string,
  onOpenFile?: (path: string, mode: 'default' | 'editor') => void
): React.ReactNode[] {
  const nodes: React.ReactNode[] = [];
  const regex =
    /(`[^`]+`|\*\*[^*]+\*\*|\*[^*]+\*|\[([^\]]+)\]\(((?:https?|file):\/\/[^\s)]+)\))/g;
  let last = 0;
  let match: RegExpExecArray | null;
  let idx = 0;

  while ((match = regex.exec(line)) !== null) {
    if (match.index > last) {
      nodes.push(line.slice(last, match.index));
    }
    const token = match[0];
    if (token.startsWith('`')) {
      nodes.push(
        <code key={`${keyPrefix}-c-${idx++}`} className="md-inline-code">
          {token.slice(1, -1)}
        </code>
      );
    } else if (token.startsWith('**')) {
      nodes.push(<strong key={`${keyPrefix}-b-${idx++}`}>{token.slice(2, -2)}</strong>);
    } else if (token.startsWith('*')) {
      nodes.push(<em key={`${keyPrefix}-i-${idx++}`}>{token.slice(1, -1)}</em>);
    } else if (match[2] && match[3]) {
      const href = match[3];
      if (href.startsWith('file://') && onOpenFile) {
        const label = match[2];
        nodes.push(
          <span key={`${keyPrefix}-f-${idx++}`} className="md-file-chip">
            <button
              type="button"
              className="md-file-open"
              onClick={() => onOpenFile(href, 'default')}
              title={`Open ${label} in default app`}
            >
              {label}
            </button>
            <button
              type="button"
              className="md-file-micro"
              onClick={() => onOpenFile(href, 'editor')}
              title={`Open ${label} in Termux editor`}
            >
              Edit
            </button>
          </span>
        );
      } else {
        nodes.push(
          <a
            key={`${keyPrefix}-a-${idx++}`}
            href={href}
            target="_blank"
            rel="noreferrer"
            className="md-link"
          >
            {match[2]}
          </a>
        );
      }
    }
    last = match.index + token.length;
  }
  if (last < line.length) {
    nodes.push(line.slice(last));
  }
  return nodes;
}

export const Markdown: React.FC<MarkdownProps> = ({ text, onOpenFile }) => {
  const blocks: React.ReactNode[] = [];
  const parts = text.split(/(```[\s\S]*?```)/g);

  parts.forEach((part, pIdx) => {
    if (part.startsWith('```') && part.endsWith('```')) {
      const inner = part.slice(3, -3);
      const nl = inner.indexOf('\n');
      const lang = nl === -1 ? '' : inner.slice(0, nl).trim();
      const code = nl === -1 ? inner : inner.slice(nl + 1).replace(/\n$/, '');
      blocks.push(<CodeBlock key={`cb-${pIdx}`} lang={lang} code={code} />);
      return;
    }

    const lines = part.split('\n');
    let listItems: string[] = [];
    const flushList = (key: string) => {
      if (listItems.length === 0) return;
      blocks.push(
        <ul key={key} className="md-list">
          {listItems.map((item, i) => (
            <li key={i}>{renderInline(item, `${key}-${i}`, onOpenFile)}</li>
          ))}
        </ul>
      );
      listItems = [];
    };

    lines.forEach((line, lIdx) => {
      const trimmed = line.trim();
      if (!trimmed) {
        flushList(`ul-${pIdx}-${lIdx}`);
        return;
      }
      if (/^[-*]\s+/.test(trimmed)) {
        listItems.push(trimmed.replace(/^[-*]\s+/, ''));
        return;
      }
      flushList(`ul-${pIdx}-${lIdx}`);

      if (trimmed.startsWith('### ')) {
        blocks.push(
          <h4 key={`h4-${pIdx}-${lIdx}`} className="md-h4">
            {renderInline(trimmed.slice(4), `h4-${pIdx}-${lIdx}`, onOpenFile)}
          </h4>
        );
      } else if (trimmed.startsWith('## ')) {
        blocks.push(
          <h3 key={`h3-${pIdx}-${lIdx}`} className="md-h3">
            {renderInline(trimmed.slice(3), `h3-${pIdx}-${lIdx}`, onOpenFile)}
          </h3>
        );
      } else {
        blocks.push(
          <p key={`p-${pIdx}-${lIdx}`} className="md-p">
            {renderInline(line, `p-${pIdx}-${lIdx}`, onOpenFile)}
          </p>
        );
      }
    });
    flushList(`ul-end-${pIdx}`);
  });

  return <div className="md-root">{blocks}</div>;
};
