import type { LanguageMode, WorkspaceSnapshot } from "../types";

export const LANGUAGE_OPTIONS: {
  id: LanguageMode;
  label: string;
  example: string;
}[] = [
  { id: "hinglish_roman", label: "Hinglish · Roman", example: "Aaj meeting hai" },
  { id: "hinglish_devanagari", label: "Hinglish · देव", example: "आज meeting है" },
  { id: "english", label: "English", example: "Clean international" },
  { id: "hindi", label: "Hindi", example: "शुद्ध हिन्दी" },
];

export const EMPTY_WORKSPACE: WorkspaceSnapshot = {
  history: [],
  snippets: [],
  styles: [],
  stats: {
    totalWords: 0,
    totalSessions: 0,
    avgLatencyMs: 0,
    estimatedMinutesSaved: 0,
    streakDays: 0,
  },
};

export function groqModelLabel(id: string): string {
  switch (id) {
    case "openai/gpt-oss-20b":
      return "openai/gpt-oss-20b (~1000 t/s · Free)";
    case "openai/gpt-oss-120b":
      return "openai/gpt-oss-120b (~500 t/s · Free)";
    case "openai/gpt-oss-safeguard-20b":
      return "openai/gpt-oss-safeguard-20b (Free)";
    default:
      return id;
  }
}

export function geminiModelLabel(id: string): string {
  switch (id) {
    case "gemini-3.5-flash-lite":
      return "gemini-3.5-flash-lite (Fast · ~1.4s)";
    case "gemini-3.1-flash-lite":
      return "gemini-3.1-flash-lite (Fast · ~1.8s)";
    case "gemini-3.8-flash":
      return "gemini-3.8-flash (Slow / reasoning)";
    case "gemini-3.6-flash":
      return "gemini-3.6-flash (Slower fallback)";
    case "gemini-4-argon":
      return "gemini-4-argon (Paid flagship)";
    default:
      return id;
  }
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
