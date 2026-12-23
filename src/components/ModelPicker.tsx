import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { formatError, modelLabel } from "../lib/format";
import type { AppSettings, BootstrapPayload, Provider, VaultStatus, Writer } from "../types";

const NAMES: Record<Provider, string> = {
  gemini: "Google Gemini",
  xai: "Grok (xAI)",
  openai: "ChatGPT (OpenAI API)",
  anthropic: "Claude (Anthropic)",
  groq: "Groq",
  mistral: "Mistral",
  cerebras: "Cerebras",
  openrouter: "OpenRouter",
};

export function ModelPicker({
  catalog, settings, vault, busy, onVaultChange, onPersistSettings,
}: {
  catalog: BootstrapPayload["catalog"];
  settings: AppSettings;
  vault: VaultStatus;
  busy: boolean;
  onVaultChange: (vault: VaultStatus) => void;
  onPersistSettings: (patch: Partial<AppSettings>, notice?: string) => void;
}) {
  const active = settings.writer;
  const [provider, setProvider] = useState<Provider>(active?.provider ?? "gemini");
  const [selection, setSelection] = useState(active?.model ?? "");
  const [audio, setAudio] = useState(active?.useProviderAudio ?? false);
  const [key, setKey] = useState("");
  const [live, setLive] = useState<Partial<BootstrapPayload["catalog"]>>({});
  const [pending, setPending] = useState("");
  const [error, setError] = useState("");
  const locked = busy || !!pending;
  const persist = useRef<typeof onPersistSettings | null>(null);
  useEffect(() => {
    persist.current = busy ? null : onPersistSettings;
    return () => { persist.current = null; };
  }, [busy, onPersistSettings]);
  const current = active?.provider === provider ? active : null;
  const saved = vault[provider];
  const name = NAMES[provider];
  const dedicated = provider === "gemini" || provider === "groq";
  const models = live[provider] ?? [...new Set([
    ...(current ? [current.model] : []), ...(catalog[provider] ?? []),
  ])];
  const model = models.includes(selection) ? selection : models[0];
  const audioOption = provider === "openai" || provider === "xai";
  const speechReady = vault.gemini.configured ||
    (settings.groqEnabled && vault.groq.configured && !!settings.groqSttModel);

  function choose(next: Provider) {
    setProvider(next);
    setSelection(active?.provider === next ? active.model : "");
    setAudio(active?.provider === next && active.useProviderAudio);
    setKey("");
    setError("");
  }

  async function run(action: "save" | "remove" | "refresh" | "activate") {
    if (locked) return;
    setPending(action);
    setError("");
    try {
      if (action === "refresh") {
        const list = await invoke<string[]>("refresh_models", { provider });
        setLive((prev) => ({ ...prev, [provider]: list }));
        setSelection(list.includes(model) ? model : list[0]);
      } else if (action === "activate") {
        const writer: Writer = { provider, model, useProviderAudio: audioOption && audio };
        await invoke("test_writer", { writer });
        if (!persist.current) {
          setError("Settings changed during the test. Try again.");
          return;
        }
        persist.current({ writer }, "Writing model updated.");
      } else {
        const updated = action === "save"
          ? await invoke<VaultStatus>("save_api_keys", { provider, rawKeys: key.trim() })
          : await invoke<VaultStatus>("clear_api_keys", { provider });
        onVaultChange(updated);
        setLive((prev) => ({ ...prev, [provider]: undefined }));
        setKey("");
      }
    } catch (err) {
      setError(formatError(err));
    } finally {
      setPending("");
    }
  }

  return (
    <section className="settings-section">
      <div className="provider-head-row">
        <div className="toggle-copy">
          <h2 className="settings-heading">Custom writing model</h2>
          <p className="meta-line">
            {active ? `${NAMES[active.provider]} · ${modelLabel(active.model)}` : "Automatic (uses Gemini or Groq above)."}
          </p>
        </div>
        {active && (
          <button
            className="btn"
            type="button"
            disabled={locked}
            onClick={() => {
              setAudio(false);
              onPersistSettings({ writer: null }, "Automatic cleanup restored.");
            }}
          >
            Use automatic
          </button>
        )}
      </div>
      <div className="form-stack">
        <div className="two-col">
          <label className="field">
            <span className="field-label">Service</span>
            <select disabled={locked} value={provider} onChange={(e) => choose(e.target.value as Provider)}>
              {Object.entries(NAMES).map(([id, label]) => <option key={id} value={id}>{label}{vault[id as Provider]?.configured ? (vault[id as Provider].source === "vault" ? " · Saved" : " · Environment") : ""}</option>)}
            </select>
          </label>
          <label className="field">
            <span className="field-label">Writing model</span>
            <select disabled={locked} value={model} onChange={(e) => { setSelection(e.target.value); setError(""); }}>
              {models.map((id) => <option key={id} value={id}>{modelLabel(id)}</option>)}
            </select>
          </label>
        </div>
        {dedicated ? (
          !saved?.configured && <p className="meta-line">Add your {name} key below to use this service.</p>
        ) : (
          <details className="preferences-options" key={provider + saved?.source} open={!saved?.configured}>
            <summary>{saved?.configured ? "Manage key" : `Connect ${name}`}</summary>
            <div className="input-row">
              <input type="password" autoComplete="off" spellCheck={false} disabled={locked}
                className="input" aria-label={`${name} API key`} placeholder="Paste your API key"
                value={key} onChange={(e) => setKey(e.target.value)} />
              <button type="button" className="btn btn--primary" disabled={locked || !key.trim()}
                onClick={() => void run("save")}>{saved?.configured ? "Replace key" : "Save key"}</button>
              {saved?.source === "vault" && (
                <button type="button" className="btn" disabled={locked} onClick={() => void run("remove")}>
                  Remove key
                </button>
              )}
            </div>
          </details>
        )}
        {saved?.configured && (
          <>
            {audioOption && (
              <label className="provider-audio">
                <input type="checkbox" checked={audio} disabled={locked} onChange={(e) => setAudio(e.target.checked)} />
                Also send recordings to {name} for transcription
              </label>
            )}
            <p className="meta-line">
              {live[provider] && `${models.length} models found. `}
              {speechReady || audio
                ? "The selected service receives your transcript, dictionary and writing style. Usage fees may apply."
                : "Choose a speech service before using this writing model."}
            </p>
            <div className="actions-inline">
              <button type="button" className="btn" disabled={locked} onClick={() => void run("refresh")}>
                {pending === "refresh" ? "Checking…" : "Refresh models"}
              </button>
              <button type="button" className="btn btn--primary"
                disabled={locked || !model || (!speechReady && !audio)} onClick={() => void run("activate")}>
                {pending === "activate" ? "Testing…" : "Test & use"}
              </button>
            </div>
          </>
        )}
        {error && <p className="meta-line" role="alert">{error}</p>}
      </div>
    </section>
  );
}
