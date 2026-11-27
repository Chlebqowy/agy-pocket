import React, { useCallback } from 'react';
import { DecorKind, fx } from '../fx';

/** A decoration layer (aurora edge, ribbons, blobs) whose tile the Rust core draws; CSS moves
 * it with transforms only (`.fx-decor-*` in styles.css), so it never repaints per frame. */
export const FxDecor: React.FC<{ kind: DecorKind; className?: string }> = ({ kind, className }) => {
  const ref = useCallback(
    (el: HTMLCanvasElement | null) => {
      if (el) {
        fx.attachDecor(el, kind);
        return () => fx.attachDecor(el, null);
      }
      return undefined;
    },
    [kind]
  );
  return (
    <span className={`fx-decor fx-decor-${kind} ${className || ''}`} aria-hidden="true">
      <canvas ref={ref} />
    </span>
  );
};
