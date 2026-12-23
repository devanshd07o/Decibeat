import type { AppSettings, Capabilities, HistoryEntry, VoiceMode } from "../types";

// Keep the original settings keys so existing shortcuts and notes still work.
export const MODES = {
  dictate: { label: "Dictate", hint: "Type what you say", key: "modeDictateHotkey", view: "studio" },
  action: { label: "AI Action", hint: "Ask AI to write a reply, email or code", key: "modeActionHotkey", view: "action" },
  computer_use: { label: "Control", hint: "Open apps and manage files by voice", key: "modeControlHotkey", view: "control" },
  research: { label: "Quick Notes", hint: "Save what you say on this PC", key: "modeResearchHotkey", view: "scratchpad" },
} as const;

export const MODE_IDS = Object.keys(MODES) as VoiceMode[];

export function modeTip(mode: VoiceMode, settings: AppSettings | null, caps: Capabilities) {
  if (mode === "computer_use" && !caps.controlSignedIn) return "Sign in to unlock Control";
  const entry = MODES[mode];
  const shortcut = settings?.[entry.key];
  return shortcut ? entry.hint + " · " + shortcut : entry.hint;
}

export function isActionEntry(entry: HistoryEntry) {
  // Builds before 0.5.1 recorded the speech -> generation pipeline instead of the mode.
  return entry.mode ? entry.mode === "action" :
    entry.modelUsed === "local-command" || entry.modelUsed.includes(" -> ");
}
