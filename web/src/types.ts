export type TargetKind = 'phone' | 'pc';
export type AgentBackend = 'agy' | 'claude' | 'codex' | 'local';
export type FontMode = 'default' | 'system';
/** `full`: every moving blob, flowing edge and glass blur. `fast`: static decoration, no blur
 * (agent colour transitions stay, they're cheap). `<html data-effects>` */
export type EffectsMode = 'full' | 'fast';
export type SetupSyncAgent = 'claude' | 'gemini' | 'codex';
export type BranchSyncDirection = 'pull-into-base' | 'push-to-other' | 'bidirectional';

export interface AgentVersionEntry {
  id: AgentBackend;
  name: string;
  installed: boolean;
  version: string | null;
}

export interface SystemVersionInfo {
  appVersion: string;
  appBuildTag?: string | null;
  bridgeVersion: string;
  bridgeBuildTag?: string | null;
  hostKind?: 'termux' | 'pc' | string;
  nodeVersion?: string | null;
  termuxVersion?: string | null;
  termuxSetupVersion?: string | null;
  agents: Record<AgentBackend, { installed: boolean; version: string | null }>;
  editors?: { micro?: string | null };
}

export interface DirBrowseResult {
  cwd: string;
  parent: string | null;
  home?: string;
  dirs: Array<{ name: string; path: string }>;
  /** Only when files were requested (Editor tab file browser) */
  files?: Array<{ name: string; path: string }>;
  error?: string;
}

export interface BridgeTarget {
  id: string;
  kind?: TargetKind;
  label: string;
  url: string;
  token: string;
  defaultWorkspace: string;
  /** Mask this target's address in the sidebar (it can show a public IP). */
  hideUrl?: boolean;
}

export type ConnectionState =
  | 'disconnected'
  | 'starting_termux'
  | 'connecting'
  | 'connected'
  | 'error';

export type ViewTab = 'chat' | 'tui' | 'editor' | 'shell';

/** What a PTY tab runs on the bridge (one persistent PTY per kind). */
export type PtyKind = 'agent' | 'editor' | 'shell';

/** Where the file open in the Editor tab lives. */
export type EditorSource =
  | { kind: 'bridge'; path: string }
  | { kind: 'android'; uri: string; name: string; writable: boolean };

export interface SessionUsage {
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens?: number;
  costUsd?: number | null;
  contextWindow?: number | null;
  durationMs?: number | null;
  tokensPerSec?: number | null;
  /** Running totals for the whole conversation (cache reads counted separately). */
  totalInputTokens?: number;
  totalOutputTokens?: number;
  totalCacheReadTokens?: number;
  turns?: number;
}

export interface WindowUsageLimits {
  pct5h: number;
  pct7d: number;
  tokens5h?: number;
  tokens7d?: number;
  turns5h?: number;
  turns7d?: number;
  tokensOnly?: boolean;
  /** True when the % comes from the CLI itself (Claude rate-limit events, Codex rate_limits). */
  exact?: boolean;
  resets5hAt?: number | null;
  resets7dAt?: number | null;
  limitHit?: boolean;
  limitResetsAt?: number | null;
  limitMessage?: string;
  /** Local models: nothing to meter */
  noLimits?: boolean;
}

export interface SessionMeta {
  id: string;
  backend?: AgentBackend;
  title: string;
  customTitle?: boolean;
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
  /** Set on tool calls a sub-agent made: the id of its Task/Agent tool call */
  parentId?: string;
  /** What the sub-agent said (Task/Agent tool calls only) */
  agentText?: string;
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
  /** 'question': the agent asks multiple-choice questions (Claude's AskUserQuestion) */
  kind?: 'tool' | 'question';
  questions?: PermissionQuestion[];
  createdAt: number;
}

export interface PermissionQuestion {
  question: string;
  header?: string;
  multiSelect?: boolean;
  options: Array<{ label: string; description?: string }>;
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

export interface SetupSyncTarget {
  enabled: boolean;
  branch: string;
}

export interface SyncConfig {
  enabled: boolean;
  repoUrl: string;
  branch: string;
  geminiBranch?: string;
  syncGemini: boolean;
  autoSync?: boolean;
  baseAgent?: SetupSyncAgent;
  targets?: Record<SetupSyncAgent, SetupSyncTarget>;
  syncPeerBranch?: string;
}

export interface CloudLocation {
  id: string;
  name: string;
  repoUrl: string;
  branch: string;
  localPath?: string;
  enabled: boolean;
  autoSync?: boolean;
}

export interface CloudConfig {
  enabled: boolean;
  repoUrl: string;
  branch: string;
  autoSync?: boolean;
  locations?: CloudLocation[];
  activeLocationId?: string;
}

export interface CloudConversationMeta {
  id: string;
  title: string;
  backend: AgentBackend;
  cwd?: string;
  sourceHost?: string;
  locationId?: string;
  locationName?: string;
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

export interface AndroidOpenedFile {
  uri: string;
  name: string;
  mime?: string;
  text?: string;
  writable?: boolean;
  error?: string;
}

declare global {
  interface Window {
    AndroidBridge?: {
      startTermuxBridge: () => boolean;
      restartTermuxBridge?: () => boolean;
      runTermuxSetup?: () => boolean;
      /** First-time setup: sends the bundled bridge into a fresh Termux and runs termux-setup.sh there. */
      bootstrapTermux?: () => boolean;
      getAppBuildTag?: () => string;
      getBundledBridgeJson?: () => string;
      openTermux: () => boolean;
      openRemoteFile?: (downloadUrl: string, fileName: string, mimeType: string, authToken: string) => boolean;
      copyToClipboard: (text: string) => void;
      getPlatformInfo: () => string;
      openUrl?: (url: string) => boolean;
      /** Opens the system file picker; the result arrives via window.__orbitOpenFile. */
      pickFile?: () => boolean;
      /** Writes text back to a content:// URI the app was given; true on success. */
      writeContentUri?: (uri: string, text: string) => boolean;
      /** Returns a file shared to Orbit before the page loaded (JSON or ''). */
      takePendingFile?: () => string;
      /** Returns a hybrid tab launch request from Orbit Native (JSON or ''). */
      takeHybridLaunch?: () => string;
      /** Finishes the hybrid WebView activity to return to Orbit Native's Chat tab. */
      returnToNativeChat?: () => boolean;
    };
    /** Called by the Android app when a file is opened/shared with Orbit. */
    __orbitOpenFile?: (payload: AndroidOpenedFile) => void;
    /** Called by Orbit Native when opening Editor / Shell / TUI in the hybrid WebView. */
    __orbitHybridLaunch?: (payload: { tab?: string; backend?: string; file?: string; editorMode?: string }) => void;
    __orbitMicroReady?: () => void;
  }
}
