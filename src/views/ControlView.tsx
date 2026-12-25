import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AccountAvatar } from "../components/ControlAccount";
import { formatClock } from "../lib/format";
import type { AuthStatus, ControlAuditEntry, CustomApp, DiscoveredApp } from "../types";

function ControlMemory({ activity, busy }: { activity: ControlAuditEntry[]; busy: boolean }) {
  const [open, setOpen] = useState(false);
  const [memory, setMemory] = useState<{drafts: string[]; suggestion: string | null}>();
  const drafts = memory?.drafts ?? [];
  const [notice, setNotice] = useState("");
  useEffect(() => {
    if (!open) { setMemory(undefined); return; }
    let active = true;
    const refresh = () => void invoke<NonNullable<typeof memory>>("recent_control_drafts")
      .then(rows => { if (active) setMemory(rows); })
      .catch(() => { if (active) { setMemory(undefined); setNotice("Couldn’t load drafts."); } });
    refresh();
    const timer = window.setInterval(refresh, 10000);
    return () => { active = false; window.clearInterval(timer); };
  }, [open, activity]);

  async function forget() {
    try {
      await invoke("forget_control_memory");
      setMemory(undefined);
      setNotice("Control memory cleared.");
    } catch { setNotice("Couldn’t clear memory. Try again."); }
  }
  return <section className="settings-section control-section control-writing">
    <div className="settings-section-head">
      <h2 className="settings-heading">Write with Control</h2>
      <p className="meta-line">Click in a text field. Say “Draft a meeting reminder”, “Make it shorter” or “Copy it to the clipboard”. Say “Type exactly” for dictation.</p>
    </div>
    <details onToggle={event => { setOpen(event.currentTarget.open); setNotice(""); }}>
      <summary>Recent drafts &amp; memory</summary>
      <p className="meta-line">Up to four recent commands and four drafts stay in this session for 10 minutes each. Relevant context can go to your AI provider. Say “Yes” within 90 seconds to accept an edit in the original field. Try “Combine both drafts” or “Copy the previous reply”. Sending needs a separate confirmation.</p>
      {memory?.suggestion && <div className="control-edit-tip">
        <strong>{memory.suggestion}</strong>
        <span>Return to the draft and say “Yes” in Control.</span>
      </div>}
      {drafts.map((draft, index) => <div className="control-memory-item" key={index}>
        <div><strong>{index === 0 ? "Latest draft" : `Draft ${index + 1} · earlier`}</strong>
          <button type="button" className="btn-link" onClick={async () => {
            try { await navigator.clipboard.writeText(draft); setNotice("Draft copied."); }
            catch { setNotice("Select the draft and press Ctrl+C."); }
          }}>Copy draft</button>
        </div>
        <p>{draft}</p>
      </div>)}
      <div className="actions-inline">
        <button type="button" className="btn-soft" disabled={busy} onClick={forget}>Clear Control memory</button>
        <span role="status" className="meta-line">{notice || (!drafts.length ? "No recent drafts." : "")}</span>
      </div>
    </details>
  </section>;
}

export function ControlView({
  voice,
  account,
  onAccount,
  customApps,
  controlLog,
  busy,
  onAddApp,
  onDeleteApp,
  onLaunchApp,
}: {
  voice: React.ReactNode;
  account: AuthStatus;
  onAccount: () => void;
  customApps: CustomApp[];
  controlLog: ControlAuditEntry[];
  busy: boolean;
  onAddApp: (name: string, alias: string, target: string, category: string) => Promise<boolean>;
  onDeleteApp: (id: number) => void;
  onLaunchApp: (id: number) => void;
}) {
  const [searchQuery, setSearchQuery] = useState("");
  const [found, setFound] = useState<DiscoveredApp[]>([]);
  const [message, setMessage] = useState("");
  const [searching, setSearching] = useState(false);

  const [name, setName] = useState("");
  const [alias, setAlias] = useState("");
  const [target, setTarget] = useState("");
  const [category, setCategory] = useState("App");

  async function runScan(e?: React.FormEvent) {
    e?.preventDefault();
    setMessage("");
    setSearching(true);
    try {
      const results = await invoke<DiscoveredApp[]>("search_installed_apps", {
        query: searchQuery,
      });
      setFound(results);
      if (!results.length) setMessage("No app found on this PC. Try a shorter name or add the full path below. Some Store apps may not appear here.");
    } catch {
      setFound([]);
      setMessage("Couldn’t search this PC. Enter the app’s path below.");
    } finally {
      setSearching(false);
    }
  }

  function fill(app: { name: string; target: string }, nextAlias = "", group = "App") {
    setName(app.name);
    setTarget(app.target);
    setAlias(nextAlias);
    setCategory(group);
    document.getElementById("spoken-name")?.focus();
  }

  const existing = customApps.find((a) => a.name.toLowerCase() === name.trim().toLowerCase());
  const conflict = customApps.some(
    (a) =>
      a !== existing &&
      [a.name, a.alias].some(
        (word) =>
          word &&
          [name.trim().toLowerCase(), alias.trim().toLowerCase()].includes(word.toLowerCase()),
      ),
  );

  async function submitManual(e: React.FormEvent) {
    e.preventDefault();
    if (!name.trim() || !target.trim()) return;
    if (conflict || busy || !(await onAddApp(name.trim(), alias.trim(), target.trim(), category))) {
      return;
    }
    setName("");
    setAlias("");
    setTarget("");
    setCategory("App");
  }

  return (
    <div className="control-page">
      <header className="control-head">
        <div className="control-head-primary">
          <div>
            <h1 className="view-title">Control</h1>
            <p className="view-sub">
              Open apps, dictate and draft replies without switching modes.
            </p>
          </div>
          {voice}
        </div>
        <div className="control-account">
          <div className="account-person">
            <AccountAvatar account={account} />
            <div><strong>{account.displayName || "Google account"}</strong><bdi>{account.email}</bdi></div>
          </div>
          <button type="button" className="btn-soft control-lock-btn" onClick={onAccount}>Sign out</button>
        </div>
      </header>

      <div className="control-sections">
        <ControlMemory activity={controlLog} busy={busy} />
        <section className="settings-section control-section" aria-label="Find apps">
          <div className="settings-section-head">
            <h2 className="settings-heading">Find apps</h2>
            <p className="meta-line">Search Windows tools and installed apps by name. You can say “Open Calculator” without saving a shortcut.</p>
          </div>
          <form className="control-find-row" onSubmit={runScan}>
            <label className="sr-only" htmlFor="control-find-app">
              Search installed apps
            </label>
            <input
              id="control-find-app"
              className="input"
              placeholder="e.g. Calculator, Notepad, VS Code"
              value={searchQuery}
              disabled={searching}
              onChange={(e) => { setSearchQuery(e.target.value); setFound([]); setMessage(""); }}
            />
            <button type="submit" className="btn btn--primary" disabled={searching}>
              {searching ? "Scanning…" : "Find apps"}
            </button>
          </form>
          {message && (
            <p className="meta-line" role="status">
              {message}
            </p>
          )}
          {found.length > 0 && (
            <div className="discover-list discover-list--bounded" role="region" aria-label="Installed app matches">
              <p className="meta-line tabular">
                {found.length} match{found.length === 1 ? "" : "es"} found · scroll to browse
              </p>
              {found.map((item) => (
                <div key={`${item.name}:${item.target}`} className="discover-row">
                  <div className="discover-copy">
                    <span className="discover-name">{item.name}</span>
                    <span className="discover-sub">{item.source}</span>
                  </div>
                  <button
                    type="button"
                    className="btn-soft"
                    disabled={busy}
                    onClick={() => fill(item)}
                  >
                    Choose
                  </button>
                </div>
              ))}
            </div>
          )}
        </section>

        <section className="settings-section control-section" aria-label="Saved apps and shortcuts">
          <div className="settings-section-head">
            <h2 className="settings-heading">
              Saved apps &amp; shortcuts <span className="count-pill tabular">{customApps.length}</span>
            </h2>
            <p className="meta-line">Say “Open” followed by a name below.</p>
          </div>

          {customApps.length === 0 ? (
            <div className="empty-inline">
              <p className="empty-state">No custom shortcuts yet. Common Windows apps work out of the box.</p>
            </div>
          ) : (
            <div className="timeline-ledger">
              {customApps.map((app) => (
                <div key={app.id} className="ledger-row control-app-row">
                  <div className="note-main">
                    <strong className="list-title">{app.name}</strong>
                    <span className="meta-line">Say “Open {app.alias || app.name}”</span>
                  </div>
                  <div className="panel-actions">
                    <button type="button" className="btn-soft" onClick={() => onLaunchApp(app.id)}>
                      Open
                    </button>
                    <button type="button" className="btn-soft" onClick={() => fill(app, app.alias, app.category)}>
                      Edit
                    </button>
                    <button type="button" className="btn-link btn-link--danger" onClick={() => onDeleteApp(app.id)}>
                      Remove
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}

          <details className="preferences-options control-add-shortcut" open={!!(name || target || alias)}>
            <summary>{existing ? "Edit shortcut" : "+ Add a shortcut"}</summary>
            <form className="form-stack control-shortcut-form" onSubmit={submitManual}>
              <div className="two-col">
                <label className="field" htmlFor="control-app-name">
                  <span className="field-label">Shortcut name</span>
                  <input
                    id="control-app-name"
                    className="input"
                    maxLength={60}
                    placeholder="e.g. Calculator"
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                  />
                </label>
                <label className="field" htmlFor="spoken-name">
                  <span className="field-label">Voice alias (optional)</span>
                  <input
                    className="input"
                    id="spoken-name"
                    maxLength={40}
                    placeholder="e.g. calc or hisaab"
                    value={alias}
                    onChange={(e) => setAlias(e.target.value)}
                  />
                </label>
              </div>
              <label className="field" htmlFor="control-app-target">
                <span className="field-label">Path or website URL</span>
                <input
                  id="control-app-target"
                  className="input"
                  placeholder="e.g. C:\Path\To\App.exe or https://example.com"
                  value={target}
                  onChange={(e) => setTarget(e.target.value)}
                />
              </label>
              {conflict ? (
                <p className="auth-err" role="alert">
                  That name is taken. Choose another voice shortcut.
                </p>
              ) : (
                name.trim() && <p className="meta-line">Say “Open {alias.trim() || name.trim()}”</p>
              )}
              <div className="actions-inline">
                <button
                  type="submit"
                  className="btn btn--primary"
                  disabled={busy || conflict || !name.trim() || !target.trim()}
                >
                  {existing ? "Update shortcut" : "Save shortcut"}
                </button>
                {(name || target || alias) && (
                  <button
                    type="button"
                    className="btn"
                    onClick={() => {
                      setName("");
                      setAlias("");
                      setTarget("");
                      setCategory("App");
                    }}
                  >
                    Cancel
                  </button>
                )}
              </div>
            </form>
          </details>
        </section>

        {controlLog.length > 0 && (
          <section className="settings-section control-section" aria-label="Recent actions">
            <div className="settings-section-head">
              <h2 className="settings-heading">Recent actions</h2>
              <p className="meta-line">Completed and stopped commands on this PC.</p>
            </div>
            <div className="timeline-ledger">
              {controlLog.slice(0, 12).map((row, idx) => (
                <div key={`${row.timestampMs}-${idx}`} className="ledger-row control-log-row">
                  <div className="note-main">
                    <span className="list-title">{row.summary}</span>
                    <span className="meta-line tabular">
                      {formatClock(row.timestampMs)} · {row.executedSteps} step{row.executedSteps === 1 ? "" : "s"} · {row.ok ? "Done" : "Stopped"}
                    </span>
                  </div>
                </div>
              ))}
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
