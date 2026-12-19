import type { ViewId } from "../types";

const INFO: Record<
  "insights" | "scratchpad" | "transforms",
  { title: string; summary: string; points: string[] }
> = {
  insights: {
    title: "Pulse",
    summary:
      "Deep speaking-rhythm metrics planned for a future release — kept separate so Desk stays calm and fast.",
    points: [
      "Speaking speed (WPM) trends by app and language mode",
      "Provider latency breakdown (Groq LPU vs Gemini Flash-Lite)",
      "Daily quota headroom tracker across configured keys",
    ],
  },
  scratchpad: {
    title: "Drafts",
    summary:
      "A distraction-free voice memo canvas for long brainstorming sessions before pasting into any app.",
    points: [
      "Continuous dictation with section breaks and bullet formatting",
      "One-click cleanup into email, summary, or task list",
      "Strictly local persistence with optional Markdown export",
    ],
  },
  transforms: {
    title: "Rewrite",
    summary:
      "Voice commands and one-tap rewrites using Windows UI Automation (no computer vision or screenshots).",
    points: [
      "Select text anywhere and reshape tone, length, or script",
      "Switch smoothly between Roman Hinglish, Devanagari, and English",
      "Accessible straight from the extra slot on the Jelly Edge Bump",
    ],
  },
};

export function UpcomingView({
  view,
  onBack,
}: {
  view: "insights" | "scratchpad" | "transforms";
  onBack: (next: ViewId) => void;
}) {
  const data = INFO[view];
  return (
    <div className="subview">
      <div className="subview-head">
        <div>
          <h1 className="subview-title">{data.title}</h1>
          <p className="subview-sub">{data.summary}</p>
        </div>
        <button type="button" className="btn-soft" onClick={() => onBack("studio")}>
          Back to Desk
        </button>
      </div>

      <div className="glass-card upcoming-card">
        <p className="upcoming-kicker">Planned Scope</p>
        <ul className="upcoming-list">
          {data.points.map((pt) => (
            <li key={pt}>{pt}</li>
          ))}
        </ul>
      </div>
    </div>
  );
}
