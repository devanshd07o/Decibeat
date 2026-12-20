import type { Capabilities, LanguageMode, PersonalProfile, WorkspaceSnapshot } from "../types";

export const LANGUAGE_OPTIONS: {
  id: LanguageMode;
  label: string;
  example: string;
}[] = [
  { id: "hinglish_roman", label: "Hinglish · Roman", example: "Hindi words in English script" },
  { id: "hinglish_devanagari", label: "Hinglish · देव", example: "Devanagari Hindi with English terms" },
  { id: "english", label: "English", example: "Clean English output" },
  { id: "hindi", label: "Hindi", example: "Devanagari Hindi output" },
];

export const EMPTY_PROFILE: PersonalProfile = {
  shareWithAi: false,
  fullName: "",
  role: "",
  company: "",
  email: "",
  phone: "",
  website: "",
  linkedin: "",
  github: "",
  extraNote: "",
};

export const EMPTY_CAPABILITIES: Capabilities = {
  configuredProviderCount: 0,
  hasLlm: false,
  hasSpeech: false,
  actionModeReady: false,
  computerUseReady: false,
  noteAiReady: false,
};

export const EMPTY_WORKSPACE: WorkspaceSnapshot = {
  history: [],
  snippets: [],
  styles: [],
  profile: EMPTY_PROFILE,
  stats: {
    totalWords: 0,
    totalSessions: 0,
    avgLatencyMs: 0,
    estimatedMinutesSaved: 0,
    streakDays: 0,
  },
};

const MODEL_LABELS: Record<string, string> = {
  "openai/gpt-oss-20b": "GPT-OSS 20B",
  "openai/gpt-oss-120b": "GPT-OSS 120B",
  "gemini-3.5-flash-lite": "Gemini 3.5 Flash-Lite",
  "gemini-3.1-flash-lite": "Gemini 3.1 Flash-Lite",
  "gemini-3.8-flash": "Gemini 3.8 Flash",
  "gemini-3.6-flash": "Gemini 3.6 Flash",
  "whisper-large-v3-turbo": "Groq · Whisper Turbo",
  "whisper-large-v3": "Groq · Whisper Large v3",
};

export function modelLabel(id: string): string {
  return MODEL_LABELS[id] ?? id;
}

export function formatDuration(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export function formatClock(ms: number): string {
  return new Date(ms).toLocaleTimeString([], {
    hour: "numeric",
    minute: "2-digit",
  });
}

export function dateBucket(ms: number): string {
  const d = new Date(ms);
  const today = new Date();
  const startToday = new Date(
    today.getFullYear(),
    today.getMonth(),
    today.getDate(),
  ).getTime();
  const startYesterday = startToday - 86_400_000;
  if (ms >= startToday) return "Today";
  if (ms >= startYesterday) return "Yesterday";
  return d.toLocaleDateString([], {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

export function formatError(err: unknown): string {
  if (err instanceof Error) return err.message;
  return typeof err === "string" ? err : "Unexpected error";
}
