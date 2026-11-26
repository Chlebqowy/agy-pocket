/* Agent registry: everything the UI needs to know about each agent backend.
   Adding an agent = one entry here (+ a colour ramp in theme.css). Agents with
   `implemented: false` are visible and selectable but nothing is sent to the
   bridge for them yet. */
import React from 'react';
import type { AgentBackend, TargetKind } from './types';
import { CodexIcon, CpuIcon, OrbitIcon, SparkIcon } from './components/Icons';

export interface AgentMode {
  id: string;
  /** Category tone used by the mode pill (theme.css --tone-*) */
  tone: 'exec' | 'edit' | 'search' | 'read';
}

export interface AgentModel {
  id: string;
  label: string;
  /** For agents whose modes pick different model families (Local: code vs chat) */
  mode?: string;
  /** Where it runs, e.g. "localcoder", "Ollama" */
  via?: string;
}

export interface AgentInfo {
  id: AgentBackend;
  /** Full name: empty-state title, toasts */
  name: string;
  /** Message author label */
  author: string;
  /** Compact label: chips, tags, drawer grid */
  short: string;
  /** Optional short badge shown next to agent name (e.g. Gemini for Antigravity) */
  poweredBy?: string;
  /** Concise subtitle shown in empty state & tooltips */
  tagline?: string;
  implemented: boolean;
  /** Only offered when the PC target is active */
  pcOnly?: boolean;
  modes: AgentMode[];
  efforts: string[] | null;
  models: AgentModel[];
  /** Model has to load before it can answer: show "Launching" first */
  hasLaunchPhase?: boolean;
}

const STD_MODES: AgentMode[] = [
  { id: 'auto', tone: 'exec' },
  { id: 'accept-edits', tone: 'edit' },
  { id: 'plan', tone: 'search' },
];

export const AGENTS: Record<AgentBackend, AgentInfo> = {
  agy: {
    id: 'agy',
    name: 'Antigravity',
    author: 'Antigravity',
    short: 'agy',
    poweredBy: 'Gemini',
    tagline: 'Antigravity CLI · Powered by Gemini',
    implemented: true,
    modes: STD_MODES,
    efforts: ['low', 'medium', 'high', 'max'],
    models: [
      { id: 'gemini-4-neon', label: 'Gemini 4 Neon' },
      { id: 'gemini-3-pro', label: 'Gemini 3 Pro' },
      { id: 'gemini-3-flash', label: 'Gemini 3 Flash' },
      { id: 'claude-opus', label: 'Claude Opus' },
      { id: 'claude-sonnet', label: 'Claude Sonnet' },
    ],
  },
  claude: {
    id: 'claude',
    name: 'Claude Code',
    author: 'Claude',
    short: 'Claude',
    poweredBy: 'Anthropic',
    tagline: 'Claude Code CLI',
    implemented: true,
    modes: STD_MODES,
    efforts: ['low', 'medium', 'high', 'max'],
    models: [
      { id: 'opus', label: 'Claude Opus (latest)' },
      { id: 'sonnet', label: 'Claude Sonnet (latest)' },
      { id: 'haiku', label: 'Claude Haiku (latest)' },
    ],
  },
  codex: {
    id: 'codex',
    name: 'Codex',
    author: 'Codex',
    short: 'Codex',
    poweredBy: 'OpenAI',
    tagline: 'OpenAI Codex CLI',
    implemented: true,
    modes: [
      { id: 'suggest', tone: 'search' },
      { id: 'auto-edit', tone: 'edit' },
      { id: 'full-auto', tone: 'exec' },
    ],
    efforts: ['low', 'medium', 'high'],
    models: [
      { id: 'default', label: 'Codex default' },
      { id: 'o4-mini', label: 'o4-mini' },
      { id: 'o3', label: 'o3' },
      { id: 'gpt-5-codex', label: 'GPT-5 Codex' },
    ],
  },
  local: {
    id: 'local',
    name: 'Local LLM',
    author: 'Local LLM',
    short: 'Local',
    poweredBy: 'PC Local',
    tagline: 'On-device PC models via localcoder & Ollama',
    implemented: true,
    pcOnly: true,
    modes: [
      { id: 'code', tone: 'exec' },
      { id: 'chat', tone: 'search' },
    ],
    efforts: null,
    models: [
      { id: 'qwen2.5-coder-14b', label: 'Qwen2.5-Coder 14B', mode: 'code', via: 'localcoder' },
      { id: 'gemma-4', label: 'Gemma 4', mode: 'chat', via: 'Ollama' },
    ],
    hasLaunchPhase: true,
  },
};

export const AGENT_ORDER: AgentBackend[] = ['agy', 'claude', 'codex', 'local'];

export function isAgentBackend(v: unknown): v is AgentBackend {
  return typeof v === 'string' && (AGENT_ORDER as string[]).includes(v);
}

/** Agents offered for a target (Local LLM needs the PC). */
export function agentsFor(target: TargetKind): AgentInfo[] {
  return AGENT_ORDER.map((id) => AGENTS[id]).filter((a) => !a.pcOnly || target === 'pc');
}

/** Next agent in the list for this target (used by tap-to-cycle controls). */
export function nextAgent(current: AgentBackend, target: TargetKind, implementedOnly = false): AgentBackend {
  const list = agentsFor(target).filter((a) => !implementedOnly || a.implemented);
  const i = list.findIndex((a) => a.id === current);
  return list[(i + 1) % list.length].id;
}

/** The agent's mode list always contains `mode`; fall back to its first mode. */
export function agentMode(agent: AgentInfo, mode: string | undefined): AgentMode {
  return agent.modes.find((m) => m.id === mode) || agent.modes[0];
}

export function defaultModel(agent: AgentInfo, mode?: string): string {
  const m = agent.models.find((x) => !x.mode || x.mode === mode) || agent.models[0];
  return m.id;
}

export const AgentIcon: React.FC<{ agent: AgentBackend; size?: number }> = ({ agent, size = 14 }) => {
  switch (agent) {
    case 'claude':
      return <SparkIcon size={size} />;
    case 'codex':
      return <CodexIcon size={size} />;
    case 'local':
      return <CpuIcon size={size} />;
    default:
      return <OrbitIcon size={size} />;
  }
};
