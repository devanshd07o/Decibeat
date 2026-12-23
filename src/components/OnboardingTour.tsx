import { MODE_IDS, MODES } from "../lib/modes";
import type { AppSettings } from "../types";

export function OnboardingTour({ open, settings, onClose }: {
  open: boolean;
  settings: AppSettings;
  onClose: () => void;
}) {
  if (!open) return null;
  return (
    <div className="confirm-backdrop" role="presentation">
      <div className="confirm-dialog tour-dialog" role="dialog" aria-modal="true" aria-labelledby="tour-title">
        <h2 id="tour-title" className="tour-title">Choose a voice mode</h2>
        <p className="confirm-sub">
          Open Desk to dictate or choose a mode in the sidebar. Press <strong>{settings.hotkey}</strong> to start and again to stop.
        </p>
        <div className="panel-list">
          {MODE_IDS.map(id => (
            <div key={id} className="discover-row">
              <div className="discover-copy">
                <strong>{id === "dictate" ? "Desk · Dictate" : MODES[id].label}</strong>
                <span className="discover-sub">{MODES[id].hint}{id === "computer_use" && " · Sign-in required"}</span>
              </div>
              {settings[MODES[id].key] && <kbd className="keycap">{settings[MODES[id].key]}</kbd>}
            </div>
          ))}
        </div>
        <button type="button" className="btn btn--primary" autoFocus onClick={onClose}>Got it</button>
      </div>
    </div>
  );
}
