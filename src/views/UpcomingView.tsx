import type { ViewId } from "../types";

const INFO: Record<
  "insights" | "scratchpad" | "transforms",
  { title: string; summary: string; points: string[] }
> = {
  insights: {
    title: "Pulse",
    summary:
      "See how your dictation habits change over time.",
    points: [
      "Words per minute by app and language",
      "How long each service takes to type your words",
      "How much you can still dictate today",
    ],
  },
  scratchpad: {
    title: "Drafts",
    summary:
      "Talk through an idea and save it as a draft.",
    points: [
      "Continuous dictation with section breaks and bullet formatting",
      "One-click cleanup into email, summary, or task list",
      "Save drafts on this PC or export them to a file",
    ],
  },
  transforms: {
    title: "Rewrite",
    summary:
      "Select text and say how you want to change it.",
    points: [
      "Select text anywhere and reshape tone, length, or script",
      "Switch smoothly between Roman Hinglish, Devanagari, and English",
      "Open Rewrite from the floating microphone",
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
        <p className="upcoming-kicker">Planned features</p>
        <ul className="upcoming-list">
          {data.points.map((pt) => (
            <li key={pt}>{pt}</li>
          ))}
        </ul>
      </div>
    </div>
  );
}
