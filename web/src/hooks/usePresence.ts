import { useEffect, useRef, useState } from 'react';

export type PresenceState = 'enter' | 'exit';

/** Exit duration shared with the `[data-presence='exit']` CSS transition. */
export const PRESENCE_EXIT_MS = 220;

/**
 * Keeps a popup mounted while it animates out. Render while `mounted`, and put
 * `data-presence={state}` on the popup root: CSS rises + fades it in on mount and sinks +
 * fades it out on 'exit' (styles.css "Floating surfaces").
 */
export function usePresence(open: boolean, exitMs = PRESENCE_EXIT_MS): { mounted: boolean; state: PresenceState } {
  const [mounted, setMounted] = useState(open);
  const [state, setState] = useState<PresenceState>('enter');
  const timer = useRef<number | null>(null);

  useEffect(() => {
    if (timer.current !== null) {
      window.clearTimeout(timer.current);
      timer.current = null;
    }
    if (open) {
      setMounted(true);
      setState('enter');
    } else if (mounted) {
      setState('exit');
      timer.current = window.setTimeout(() => {
        setMounted(false);
        timer.current = null;
      }, exitMs);
    }
    return () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, exitMs]);

  return { mounted, state };
}

/**
 * Like usePresence, but also remembers the last non-empty value so content stays on
 * screen while it animates out (toasts, notices).
 */
export function usePresentValue<T>(value: T | null | undefined | '', exitMs = PRESENCE_EXIT_MS) {
  const last = useRef<T | null>(null);
  if (value) last.current = value as T;
  const presence = usePresence(Boolean(value), exitMs);
  return { ...presence, value: (value || last.current) as T | null };
}
