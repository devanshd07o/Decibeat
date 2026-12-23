import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import decibeatLogo from "../assets/decibeat-logo.png";
import wordmark from "../assets/decibeat-wordmark-ui.png";
import { CircleAlertIcon, MicIcon } from "./Icons";
import { InfoView } from "../views/InfoView";
import { formatError } from "../lib/format";
import type { VaultStatus } from "../types";

const samples = {
  Hinglish: "Kal 10 baje meeting hai. Please latest design share kar dena.",
  Hindi: "कल 10 बजे मीटिंग है। कृपया नया डिज़ाइन शेयर कर देना।",
  English: "The meeting is at 10 tomorrow. Please share the latest design.",
};

export function GeminiSetupGate({
  hotkey,
  compact = false,
  onExplore,
  onComplete,
}: {
  hotkey: string;
  compact?: boolean;
  onExplore: () => void;
  onComplete: (vault: VaultStatus, notice: string) => void;
}) {
  const [sample, setSample] = useState<keyof typeof samples>("Hinglish");
  const [keyDraft, setKeyDraft] = useState("");
  const [busy, setBusy] = useState<"open" | "save" | null>(null);

  const [error, setError] = useState<string | null>(null);
  const [showPrivacy, setShowPrivacy] = useState(false);

  const openGeminiPortal = async () => {
    setBusy("open");
    setError(null);
    try {
      await invoke("open_decibeat_link", { kind: "gemini_key" });
    } catch (err) {
      setError(`Could not open browser: ${formatError(err)}. Visit aistudio.google.com/app/apikey manually.`);
    } finally {
      setBusy(null);
    }
  };

  const handleConnect = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = keyDraft.trim();
    if (!trimmed) return;
    setBusy("save");
    setError(null);
    try {
      const updated = await invoke<VaultStatus>("save_api_keys", {
        provider: "gemini",
        rawKeys: trimmed,
      });
      setKeyDraft("");
      onComplete(updated, "Gemini key saved. Try your first dictation.");
    } catch (err) {
      setError(formatError(err));
    } finally {
      setBusy(null);
    }
  };

  const form = (
          <form className="setup-form" onSubmit={handleConnect}>
            <div className="voice-key-label">
              <label htmlFor="voice-key">Gemini API key</label>
              <button type="button" disabled={busy !== null} onClick={openGeminiPortal}>
                {busy === "open" ? "Opening…" : "Get a key ↗"}
              </button>
            </div>
            <input id="voice-key" type="password" className="input" autoComplete="off"
              placeholder="Paste your key here" value={keyDraft} disabled={busy !== null} spellCheck={false}
              onChange={e => { setKeyDraft(e.target.value); setError(null); }} />
            <button type="submit" className="btn btn--primary" disabled={busy !== null || !keyDraft.trim()}>
              {busy === "save" ? "Connecting…" : "Connect Gemini"}
            </button>
            {error && <div className="setup-err" role="alert"><CircleAlertIcon /><span>{error}</span></div>}
          </form>
  );

  if (compact) return <section className="desk-key" aria-label="Gemini connection">
    <div><strong>Connect Gemini to start</strong>
      <p>Choose Get a key, create one in Google AI Studio and paste it here. Windows Credential Manager saves it on this PC. Google processes audio and text. Usage limits and charges may apply.</p>
      <button type="button" className="btn-link" onClick={onExplore}>Privacy policy</button>
    </div>
    {form}
  </section>;

  if (showPrivacy) {
    return (
      <div className="setup-gate-scroll">
        <div className="setup-privacy-wrap">
          <div className="actions-inline">
            <button
              type="button"
              className="btn"
              onClick={() => setShowPrivacy(false)}
            >
              ← Back to setup
            </button>
          </div>
          <InfoView page="privacy" />
        </div>
      </div>
    );
  }

  return (
    <div className="setup-gate-scroll">
      <main className="voice-welcome" aria-labelledby="setup-title">
        <section className="voice-preview" aria-label="Example dictation">
          <div className="voice-brand">
            <img src={decibeatLogo} alt="" width={32} height={32} />
            <img src={wordmark} alt="Decibeat" width={108} />
          </div>
          <h1 id="setup-title">Speak freely.<br /><em>Write clearly.</em></h1>
          <svg className="voice-ribbon" aria-hidden="true" viewBox="0 0 480 138" preserveAspectRatio="none">
            {Array.from({length: 30}, (_,i) => (
              <path key={i} fill="none" stroke={i < 16 ? "#71efdb" : "#9aceff"}
                opacity={0.24 + Math.abs(i - 15) / 55} strokeWidth=".95"
                d={`M-6 ${69+i*.7} C92 ${-12+i*5},125 ${172-i*6},205 ${78-i*1.7} S305 ${-35+i*8},380 ${64+i} S440 ${82-i*3},498 66`} />
            ))}
          </svg>
          <div className="voice-example">
            <div className="sample-picker" role="group" aria-label="Example output">
              {(Object.keys(samples) as (keyof typeof samples)[]).map(language =>
                <button type="button" key={language} aria-pressed={sample === language}
                  onClick={() => setSample(language)}>{language}</button>)}
            </div>
            <p className="sample-result" aria-live="polite" lang={sample === "Hindi" ? "hi" : "en"}>{samples[sample]}</p>
          </div>
          <div className="voice-hotkey"><MicIcon /><kbd>{hotkey}</kbd> to start and stop</div>
        </section>
        <section className="voice-connect" aria-labelledby="connect-title">
          <h2 id="connect-title">Set up voice typing</h2>
          <p>Voice typing requires your own Gemini API key. Select <strong>Get a key</strong>, sign in to Google AI Studio, create a key and paste it below.</p>
          {form}
          <button type="button" className="voice-skip" disabled={busy !== null} onClick={onExplore}>
            Continue to Desk and add the key there
          </button>
          <footer>
            <strong>Storage</strong> · Your key is saved on this PC in Windows Credential Manager.<br />
            <strong>Data</strong> · Google processes audio and text online and may use free-tier data to improve its products.<br />
            <strong>Cost</strong> · Google sets usage limits. If billing is enabled, requests may cost money.{" "}
            <button type="button" onClick={() => setShowPrivacy(true)}>Privacy policy</button>
          </footer>
        </section>
      </main>
    </div>
  );
}
