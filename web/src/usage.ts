/* Agent-agnostic usage presentation: every agent's limits arrive in the same
   WindowUsageLimits shape from the bridge, so the composer pill, its tooltip and the
   warning / limit notice are all derived here, once. */
import type { SessionUsage, WindowUsageLimits } from './types';

export const USAGE_WARN_AT = 0.9;

export type UsageLevel = 'ok' | 'warn' | 'limit';

export interface UsageNotice {
  level: 'warn' | 'limit';
  /** Stable per condition, so a dismissed warning stays dismissed until it changes */
  key: string;
  title: string;
  body: string;
}

export interface UsageView {
  pill: string | null;
  tooltip: string;
  level: UsageLevel;
  notice: UsageNotice | null;
}

export function formatTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1000) return `${(n / 1000).toFixed(1)}k`;
  return String(Math.round(n));
}

const pct = (x: number | undefined) => Math.min(100, Math.max(0, Math.round((x || 0) * 100)));

export function formatDuration(ms: number): string {
  const mins = Math.max(1, Math.round(ms / 60_000));
  if (mins < 60) return `${mins} min`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  if (h < 24) return m ? `${h} h ${m} min` : `${h} h`;
  const d = Math.floor(h / 24);
  return h % 24 ? `${d} d ${h % 24} h` : `${d} d`;
}

/** "15:40 (in 1 h 12 min)", with the weekday when it isn't today. */
export function formatReset(at: number, now = Date.now()): string {
  const d = new Date(at);
  const sameDay = new Date(now).toDateString() === d.toDateString();
  const time = d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  const when = sameDay ? time : `${d.toLocaleDateString([], { weekday: 'short' })} ${time}`;
  return `${when} (in ${formatDuration(at - now)})`;
}

/** Tokens used in this conversation so far (input incl. cache writes + output). */
export function conversationTokens(usage?: SessionUsage | null): number | null {
  if (!usage) return null;
  if (typeof usage.totalInputTokens === 'number' || typeof usage.totalOutputTokens === 'number') {
    return (usage.totalInputTokens || 0) + (usage.totalOutputTokens || 0);
  }
  return null;
}

export function describeUsage(
  agentName: string,
  limits: WindowUsageLimits | null | undefined,
  usage: SessionUsage | null | undefined,
  now = Date.now()
): UsageView {
  const parts: string[] = [];
  const tips: string[] = [];
  let level: UsageLevel = 'ok';
  let notice: UsageNotice | null = null;

  if (limits && !limits.noLimits) {
    const approx = limits.exact ? '' : '~';
    const p5 = pct(limits.pct5h);
    const p7 = pct(limits.pct7d);
    parts.push(`5h ${approx}${p5}% · 7d ${approx}${p7}%`);
    const reset5 = limits.resets5hAt ? `, resets ${formatReset(limits.resets5hAt, now)}` : '';
    const reset7 = limits.resets7dAt ? `, resets ${formatReset(limits.resets7dAt, now)}` : '';
    tips.push(`5-hour window: ${approx}${p5}%${reset5}`, `7-day window: ${approx}${p7}%${reset7}`);
    if (!limits.exact) {
      tips.push(
        `Estimated from local transcripts (5h ${formatTokens(limits.tokens5h || 0)}, 7d ${formatTokens(limits.tokens7d || 0)} tokens): ${agentName} doesn't report its quota.`
      );
    }

    if (limits.limitHit) {
      level = 'limit';
      const resetAt = limits.limitResetsAt || null;
      notice = {
        level: 'limit',
        key: `limit-${resetAt || 'unknown'}`,
        title: `${agentName} usage limit reached`,
        body: resetAt
          ? `It resets at ${formatReset(resetAt, now)}.`
          : `The reset time wasn't reported${limits.limitMessage ? `: ${limits.limitMessage}` : '.'}`,
      };
    } else {
      const worst = (limits.pct7d || 0) >= (limits.pct5h || 0) ? '7d' : '5h';
      const worstPct = worst === '7d' ? limits.pct7d || 0 : limits.pct5h || 0;
      if (worstPct >= USAGE_WARN_AT) {
        level = 'warn';
        const resetAt = worst === '7d' ? limits.resets7dAt : limits.resets5hAt;
        const windowName = worst === '7d' ? '7-day' : '5-hour';
        notice = {
          level: 'warn',
          key: `warn-${worst}-${resetAt || Math.floor(worstPct * 20)}`,
          title: `${agentName} ${windowName} usage at ${approx}${pct(worstPct)}%`,
          body: resetAt
            ? `The window resets at ${formatReset(resetAt, now)}.`
            : limits.exact
              ? 'Close to the limit.'
              : 'Estimated from local transcripts, the real limit may differ.',
        };
      }
    }
  }

  const conv = conversationTokens(usage);
  if (conv !== null) {
    parts.push(`${formatTokens(conv)} tok`);
    tips.push(
      `This conversation: ${formatTokens(usage?.totalInputTokens || 0)} in / ${formatTokens(usage?.totalOutputTokens || 0)} out` +
        (usage?.totalCacheReadTokens ? ` (+${formatTokens(usage.totalCacheReadTokens)} cache reads)` : '') +
        (usage?.turns ? ` over ${usage.turns} turn${usage.turns === 1 ? '' : 's'}` : '')
    );
  } else if (usage && (usage.inputTokens || usage.outputTokens)) {
    parts.push(`${formatTokens(usage.inputTokens)} in / ${formatTokens(usage.outputTokens)} out`);
  }
  if (usage?.contextWindow && usage.inputTokens) {
    const ctx = Math.min(100, Math.round((usage.inputTokens / usage.contextWindow) * 100));
    parts.push(`ctx ${ctx}%`);
    tips.push(`Context window: ${ctx}% of ${formatTokens(usage.contextWindow)}`);
  }
  if (typeof usage?.tokensPerSec === 'number' && usage.tokensPerSec > 0) {
    parts.push(`${usage.tokensPerSec.toFixed(1)} tok/s`);
  }
  if (typeof usage?.costUsd === 'number' && usage.costUsd > 0) {
    tips.push(`Last turn cost: $${usage.costUsd.toFixed(3)}`);
  }

  return {
    pill: parts.length ? parts.join(' · ') : null,
    tooltip: [...tips, 'Tap to refresh.'].join('\n'),
    level,
    notice,
  };
}
