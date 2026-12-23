import { invoke } from "@tauri-apps/api/core";
import { XIcon } from "./Icons";

export function GroqNudge({
  onOpenSettings,
  onDismiss,
}: {
  onOpenSettings: () => void;
  onDismiss: () => void;
}) {
  return (
    <aside className="groq-nudge" aria-label="Optional speed boost suggestion">
      <span className="groq-nudge-dot" aria-hidden="true" />
      <span className="groq-nudge-text">Faster replies with free Groq</span>
      <button type="button" className="groq-nudge-action" onClick={onOpenSettings}>
        Add key
      </button>
      <button
        type="button"
        className="groq-nudge-link"
        onClick={() => void invoke("open_decibeat_link", { kind: "groq_key" }).catch(() => {})}
      >
        Get ↗
      </button>
      <button
        type="button"
        className="groq-nudge-close"
        aria-label="Dismiss Groq suggestion"
        onClick={onDismiss}
      >
        <XIcon />
      </button>
    </aside>
  );
}
