export type LanguageMode =
  | "hinglish_roman"
  | "hinglish_devanagari"
  | "english"
  | "hindi";

export type DictationPhase = "idle" | "recording" | "refining" | "error";
export type VoiceMode = "dictate" | "action" | "computer_use";

export interface PendingControlPlan {
  summary: string;
  stepLabels: string[];
  executedCount: number;
}

export type ViewId =
  | "studio"
  | "archive"
  | "dictionary"
  | "snippets"
  | "styles"
  | "shortcuts"
  | "insights"
  | "scratchpad"
  | "transforms"
  | "engine";

export type HandleStyle = "bump" | "capsule";
export type HandleEdge = "top" | "bottom" | "left" | "right";
export type TransitionStyle = "nib_flow" | "sea_glass_swell" | "edge_morph" | "subtle";
export type Provider = "gemini" | "groq" | "openai" | "xai" | "anthropic" | "openrouter" | "cerebras" | "mistral";

export interface Writer {
  provider: Provider;
  model: string;
  useProviderAudio: boolean;
}

export interface AppSettings {
  writer: Writer | null;
  transitionStyle: TransitionStyle;
  languageMode: LanguageMode;
  primaryModel: string;
  fallbackModel: string;
  groqEnabled: boolean;
  groqModel: string;
  groqFallbackModel: string;
  groqSttModel: string;
  activeMode: VoiceMode;
  hotkey: string;
  rawHotkey: string;
  toggleLangHotkey: string;
  cycleLangHotkey: string;
  modeDictateHotkey: string;
  modeActionHotkey: string;
  modeControlHotkey: string;
  dictionary: string[];
  preferredCodingLang: string;
  autoPaste: boolean;
  overlayEnabled: boolean;
  petSize: number;
  handleStyle: HandleStyle;
  handleEdge: HandleEdge;
  autoHideFullscreen: boolean;
  overlayX: number | null;
  overlayY: number | null;
}

export interface KeyStatus {
  configured: boolean;
  keyCount: number;
  previews: string[];
  source: "vault" | "env" | "none" | string;
}

export type VaultStatus = Record<Provider, KeyStatus>;

export interface ConnectionTestResult {
  ok: boolean;
  provider: string;
  model: string;
  latencyMs: number;
  source: string;
  message: string;
}

export interface DictationStatus {
  phase: DictationPhase;
  lastError: string | null;
  targetWindowTitle: string | null;
  activeStyleName: string | null;
  recordingElapsedMs: number;
  audioLevel: number;
  canRetryLast: boolean;
}

export interface HistoryEntry {
  id: number;
  timestampMs: number;
  durationMs: number;
  latencyMs: number;
  modelUsed: string;
  languageLabel: string;
  targetApp: string;
  styleName: string;
  rawText: string;
  refinedText: string;
  pasted: boolean;
  dismissed: boolean;
}

export interface SnippetRule {
  id: number;
  trigger: string;
  expansion: string;
}

export interface AppStyleProfile {
  id: number;
  name: string;
  appKeywords: string;
  instruction: string;
  enabled: boolean;
}

export interface UsageStats {
  totalWords: number;
  totalSessions: number;
  avgLatencyMs: number;
  estimatedMinutesSaved: number;
  streakDays: number;
}

export type PetProgress = { xp: number; days: number[]; selected: number; until: number[] };

export interface Capabilities {
  configuredProviderCount: number;
  hasLlm: boolean;
  hasSpeech: boolean;
  actionModeReady: boolean;
  computerUseReady: boolean;
  noteAiReady: boolean;
}

export interface PersonalProfile {
  shareWithAi: boolean;
  fullName: string;
  role: string;
  company: string;
  email: string;
  phone: string;
  website: string;
  linkedin: string;
  github: string;
  extraNote: string;
}

export interface WorkspaceSnapshot {
  pets?: PetProgress;
  history: HistoryEntry[];
  snippets: SnippetRule[];
  styles: AppStyleProfile[];
  profile: PersonalProfile;
  dailyWords?: Record<string, number>;
  stats: UsageStats;
}

export interface BootstrapPayload {
  catalog: Record<Provider, string[]>;
  appName: string;
  version: string;
  os: string;
  arch: string;
  processId: number;
  uptimeMs: number;
  autostartEnabled: boolean;
  settings: AppSettings;
  vault: VaultStatus;
  capabilities: Capabilities;
  status: DictationStatus;
  workspace: WorkspaceSnapshot;
  availableGeminiModels: string[];
  availableGroqModels: string[];
  availableSpeechModels: string[];
  availableHotkeys: string[];
  taskbarEdge: HandleEdge | null;
}
