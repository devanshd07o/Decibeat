import rawGuide from "./helpGuide.json";
import type { ViewId } from "../types";

export interface HelpAction {
  label: string;
  view: ViewId;
}

export interface HelpTopic {
  id: string;
  title: string;
  summary: string;
  keywords: string[];
  steps: string[];
  actions: HelpAction[];
}

export interface HelpGuide {
  version: string;
  starters: string[];
  topics: HelpTopic[];
}

export interface HelpChatReply {
  answer: string;
  modelUsed: string;
  guideVersion: string;
  citedTopics: string[];
}

export const HELP_GUIDE = rawGuide as HelpGuide;

export const QUICK_FIX_IDS = ["mic", "paste", "control-signin"] as const;

export const QUICK_FIX_TOPICS: HelpTopic[] = QUICK_FIX_IDS.map((id) =>
  HELP_GUIDE.topics.find((t) => t.id === id),
).filter((t): t is HelpTopic => Boolean(t));

export function actionsForTopics(topicTitles: string[]): HelpAction[] {
  const seen = new Set<string>();
  const out: HelpAction[] = [];
  for (const title of topicTitles) {
    const topic = HELP_GUIDE.topics.find(
      (t) => t.title.toLowerCase() === title.trim().toLowerCase() || t.id === title.trim().toLowerCase(),
    );
    if (!topic) continue;
    for (const action of topic.actions) {
      const key = `${action.view}:${action.label}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(action);
      if (out.length >= 3) return out;
    }
  }
  return out;
}
