import type { AuthStatus, Capabilities, ViewId } from "../types";

export function SetupChecklist({
  capabilities,
  auth,
  customAppsCount,
  onJumpView,
  onOpenAuth,
  onOpenTour,
}: {
  capabilities: Capabilities;
  auth: AuthStatus;
  customAppsCount: number;
  onJumpView: (view: ViewId) => void;
  onOpenAuth: () => void;
  onOpenTour: () => void;
}) {
  return (
    <section className="settings-band" aria-label="Quick setup checklist">
      <div className="settings-side">
        <h2 className="settings-heading">Voice setup</h2>
        <p className="settings-desc">{capabilities.hasSpeech ? "Voice input is connected." : "Connect Gemini or Groq below to start."}</p>
      </div>
      <div className="actions-inline">
        <button type="button" className="btn" onClick={onOpenTour}>How modes work</button>
        <button type="button" className="btn" onClick={() => onJumpView("shortcuts")}>Shortcuts</button>
        <button type="button" className="btn" onClick={auth.signedIn ? () => onJumpView("control") : onOpenAuth}>
          {auth.signedIn ? `Control apps (${customAppsCount})` : "Sign in for Control"}
        </button>
      </div>
    </section>
  );
}
