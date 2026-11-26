export type TargetKind = 'phone' | 'pc';
export type AgentBackend = 'agy' | 'claude' | 'codex' | 'local';

export interface BridgeTarget {
  id: string;
  kind?: TargetKind;
  label: string;
  url: string;
  token: string;
  defaultWorkspace: string;
}

export type ConnectionState =
  | 'disconnected'
  | 'starting_termux'
  | 'connecting'
  | 'connected'
  | 'error';

export type ViewTab = 'chat' | 'tui';

export interface SessionUsage {
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens?: number;
  costUsd?: number | null;
  contextWindow?: number | null;
  durationMs?: number | null;
  tokensPerSec?: number | null;
}

export interface WindowUsageLimits {
  pct5h: number;
  pct7d: number;
  tokens5h?: number;
  tokens7d?: number;
  turns5h?: number;
  turns7d?: number;
  tokensOnly?: boolean;
  exact?: boolean;
}

export interface SessionMeta {
  id: string;
  backend?: AgentBackend;
  title: string;
  cwd: string;
  mode: string;
  effort?: string;
  model: string;
  usage?: SessionUsage | null;
  availableModes?: Array<{ id: string; name?: string; description?: string }>;
  availableModels?: Array<{ modelId?: string; id?: string; name?: string }>;
  createdAt: number;
  updatedAt: number;
}

export interface StepItem {
  id: string;
  title: string;
  status: 'pending' | 'in_progress' | 'completed' | 'failed';
}

export interface ToolCallItem {
  id: string;
  title: string;
  kind?: string;
  status: 'pending' | 'in_progress' | 'completed' | 'failed';
  input?: string;
  output?: string;
  expanded?: boolean;
}

export interface PermissionOption {
  optionId: string;
  name: string;
  kind?: 'allow_once' | 'allow_always' | 'reject_once' | 'reject_always' | string;
}

export interface PermissionRequest {
  rpcId: number | string;
  sessionId: string;
  toolCall: {
    toolCallId?: string;
    title?: string;
    kind?: string;
    rawInput?: unknown;
  };
  options: PermissionOption[];
  createdAt: number;
}

export interface ChatMessage {
  id: string;
  role: 'user' | 'assistant' | 'system';
  backend?: AgentBackend;
  text: string;
  thinking?: string;
  toolCalls?: ToolCallItem[];
  timestamp: number;
  streaming?: boolean;
  /** Local models load first: 'launching' until the model is up, then 'thinking' */
  phase?: 'launching' | 'thinking';
  error?: string;
}

export interface SlashCommand {
  name: string;
  description: string;
  hint?: string;
}

export interface SyncConfig {
  enabled: boolean;
  repoUrl: string;
  branch: string;
  geminiBranch?: string;
  syncGemini: boolean;
  autoSync?: boolean;
}

export interface CloudConfig {
  enabled: boolean;
  repoUrl: string;
  branch: string;
  autoSync?: boolean;
}

export interface CloudConversationMeta {
  id: string;
  title: string;
  backend: AgentBackend;
  cwd?: string;
  sourceHost?: string;
  createdAt: number;
  updatedAt: number;
  messageCount: number;
}

export interface AuthStatus {
  agy: boolean;
  claude: boolean;
  codex: boolean;
  local: boolean;
}

export interface PairingInfo {
  host: string;
  port: number;
  isLan: boolean;
  ips: string[];
  token: string;
  kind: TargetKind;
  label: string;
  primaryUrl: string;
  pairingUri: string;
}

export interface ClaudeRcStatus {
  available: boolean;
  running: boolean;
  url: string;
  log: string;
}

export interface EditorInfo {
  resolved: string;
  source: string;
  detected: string[];
}

declare global {
  interface Window {
    AndroidBridge?: {
      startTermuxBridge: () => boolean;
      restartTermuxBridge?: () => boolean;
      runTermuxSetup?: () => boolean;
      getAppBuildTag?: () => string;
      getBundledBridgeJson?: () => string;
      openTermux: () => boolean;
      openRemoteFile?: (downloadUrl: string, fileName: string, mimeType: string, authToken: string) => boolean;
      copyToClipboard: (text: string) => void;
      getPlatformInfo: () => string;
    };
  }
}
