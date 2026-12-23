export type LanguageMode =
  | "hinglish_roman"
  | "hinglish_devanagari"
  | "english"
  | "hindi";

export type DictationPhase = "idle" | "recording" | "refining" | "error";
export type VoiceMode = "dictate" | "action" | "computer_use" | "research";

export interface PendingControlPlan {
  summary: string;
  stepLabels: string[];
  executedCount: number;
}

export type ViewId =
  | "studio"
  | "action"
  | "website"
  | "privacy"
  | "terms"
  | "archive"
  | "dictionary"
  | "snippets"
  | "styles"
  | "control"
  | "shortcuts"
  | "scratchpad"
  | "engine";

export type HandleStyle = "bump" | "capsule";
export type HandleEdge = "top" | "bottom" | "left" | "right";
export type TransitionStyle = "off" | "nib_flow" | "sea_glass_swell" | "edge_morph" | "subtle";
export type Provider = "gemini" | "groq" | "openai" | "xai" | "anthropic" | "openrouter" | "cerebras" | "mistral";

export interface Writer {
  provider: Provider;
  model: string;
  useProviderAudio: boolean;
}

export interface ActionTemplate {
  name: string;
  instruction: string;
}

export interface AppSettings {
  actionTemplates: ActionTemplate[];
  activeActionTemplate: string;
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
  modeResearchHotkey: string;
  dictionary: string[];
  preferredCodingLang: string;
  autoPaste: boolean;
  overlayEnabled: boolean;
  petSize: number;
  handleStyle: HandleStyle;
  handleEdge: HandleEdge;
  autoHideFullscreen: boolean;
  notesEnhance: boolean;
  overlayX: number | null;
  overlayY: number | null;
  onboardingCompleted: boolean;
}

export interface KeyStatus {
  configured: boolean;
  keyCount: number;
  environmentFallback?: boolean;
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
  mode?: VoiceMode | null;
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
  controlSignedIn: boolean;
  noteAiReady: boolean;
}

export interface AuthStatus {
  email: string;
  signedIn: boolean;
  displayName: string;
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

export interface ResearchNote {
  id: number;
  timestampMs: number;
  title: string;
  prompt: string;
  body: string;
  rawBody?: string;
  tags: string[];
  pinned: boolean;
  modelUsed: string;
}

export interface CustomApp {
  id: number;
  name: string;
  alias: string;
  target: string;
  category: string;
}

export interface DiscoveredApp {
  name: string;
  target: string;
  source: string;
}

export interface ControlAuditEntry {
  timestampMs: number;
  summary: string;
  executedSteps: number;
  ok: boolean;
}

export interface WorkspaceSnapshot {
  pets?: PetProgress;
  history: HistoryEntry[];
  snippets: SnippetRule[];
  styles: AppStyleProfile[];
  profile: PersonalProfile;
  dailyWords?: Record<string, number>;
  notes: ResearchNote[];
  customApps: CustomApp[];
  controlLog: ControlAuditEntry[];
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
  auth: AuthStatus;
  availableGeminiModels: string[];
  availableGroqModels: string[];
  availableSpeechModels: string[];
  availableHotkeys: string[];
  hotkeyConflicts: string[];
  taskbarEdge: HandleEdge | null;
}
