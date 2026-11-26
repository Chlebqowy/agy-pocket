/* Effort that lives in the model ID (agy lists "gemini-4-neon-high · Gemini 4 Neon (High)").
   Variants are detected from the list itself: an ID ending in "-<x>" whose label ends in
   "(<X>)". They are grouped per base model so the menu shows each model once and the effort
   pill switches between that model's own variants. */

export interface ModelEntry {
  id: string;
  label: string;
  desc?: string;
  /** Effort levels the agent CLI accepts for this model (e.g. Claude's supportedEffortLevels) */
  efforts?: string[];
  /** Needs special access (e.g. Claude Mythos: verified organizations only) */
  restricted?: boolean;
}

export interface EffortVariant {
  base: string;
  baseLabel: string;
  effort: string;
}

export interface EffortGroup {
  base: string;
  label: string;
  /** effort -> full model ID, in ascending effort order */
  variants: Array<{ effort: string; id: string }>;
}

const ORDER = ['minimal', 'low', 'medium', 'high', 'xhigh', 'max'];
const rank = (e: string) => {
  const i = ORDER.indexOf(e);
  return i === -1 ? ORDER.length : i;
};

export function parseVariant(m: ModelEntry): EffortVariant | null {
  const label = m.label.match(/^(.*\S)\s*\(([^()]+)\)\s*$/);
  if (!label) return null;
  const effort = label[2].trim().toLowerCase().replace(/\s+/g, '');
  if (!m.id.toLowerCase().endsWith(`-${effort}`)) return null;
  return { base: m.id.slice(0, -(effort.length + 1)), baseLabel: label[1], effort };
}

/** Groups effort variants; models without variants are left as they are. */
export function groupByEffort(models: ModelEntry[]): {
  options: ModelEntry[];
  groups: Map<string, EffortGroup>;
  variantOf: Map<string, EffortVariant>;
} {
  const groups = new Map<string, EffortGroup>();
  const variantOf = new Map<string, EffortVariant>();
  const options: ModelEntry[] = [];
  for (const m of models) {
    const v = parseVariant(m);
    if (!v) {
      options.push(m);
      continue;
    }
    variantOf.set(m.id, v);
    let g = groups.get(v.base);
    if (!g) {
      g = { base: v.base, label: v.baseLabel, variants: [] };
      groups.set(v.base, g);
      options.push({ id: v.base, label: v.baseLabel });
    }
    g.variants.push({ effort: v.effort, id: m.id });
  }
  for (const g of groups.values()) {
    g.variants.sort((a, b) => rank(a.effort) - rank(b.effort));
    const opt = options.find((o) => o.id === g.base);
    if (opt) opt.desc = g.variants.map((x) => x.effort).join(' · ');
  }
  return { options, groups, variantOf };
}

/** The variant of `group` closest to `effort` (exact, else medium, else the middle one). */
export function pickVariant(group: EffortGroup, effort?: string): string {
  const exact = group.variants.find((v) => v.effort === effort);
  if (exact) return exact.id;
  const medium = group.variants.find((v) => v.effort === 'medium');
  return (medium || group.variants[Math.floor((group.variants.length - 1) / 2)]).id;
}
