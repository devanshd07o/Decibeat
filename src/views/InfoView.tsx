import { useEffect, useRef, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  HELP_GUIDE,
  QUICK_FIX_TOPICS,
  actionsForTopics,
  type HelpChatReply,
} from "../lib/helpGuide";
import type { AppSettings, VaultStatus, ViewId } from "../types";

type InfoPage = "website" | "privacy" | "terms";

interface ChatMessage {
  id: number;
  role: "user" | "assistant";
  text: string;
  citedTopics?: string[];
  guideVersion?: string;
}

interface DocSection {
  id: string;
  title: string;
  paragraphs?: ReactNode[];
  bullets?: ReactNode[];
  table?: {
    columns: [string, string, string];
    rows: [string, ReactNode, string][];
  };
  faqs?: [string, string][];
}

const PRIVACY_SECTIONS: DocSection[] = [
  {
    id: "local-data",
    title: "Data stored on this PC",
    bullets: [
      "Settings, dictation history, dictionary words, saved phrases, app writing styles, AI Action templates, optional profile details, Control shortcuts, and Quick Notes stay inside your Windows user account (%AppData%\\Decibeat\\).",
      "Unpinned Quick Notes expire after 30 days. Pin a note to keep it until you delete it.",
      "Provider API keys are saved only in Windows Credential Manager. Before saving a new Gemini key, Decibeat sends a short test request to verify it.",
    ],
  },
  {
    id: "data-map",
    title: "Where data goes",
    paragraphs: ["Summary of how Decibeat stores and transmits data on Windows."],
    table: {
      columns: ["Data", "Stored", "Sent off-device"],
      rows: [
        ["History, dictionary & notes", "%AppData%\\Decibeat\\", "Local only"],
        ["API keys (BYOK)", "Windows Credential Manager", "Request header only"],
        ["Raw microphone audio", "RAM only while active", "Direct to provider"],
        ["Saved phrase triggers", "Local Rust expander", "Zero network calls"],
        ["Google name & email", "RAM while Control unlocked", "Never sent to AI"],
        ["Analytics & telemetry", "None", "Not collected"],
      ],
    },
  },
  {
    id: "audio",
    title: "Microphone and audio",
    paragraphs: [
      "During a recording, Decibeat buffers microphone audio in memory and sends it directly to your configured speech provider. Raw audio clips are never written to disk.",
      "If a request fails, audio may stay in memory for a retry until you discard it or quit the app.",
    ],
  },
  {
    id: "providers",
    title: "AI services you connect",
    paragraphs: [
      "Your chosen providers process requests under their own privacy policies and limits. Requests may include audio, text, spelling preferences, writing instructions, and your active AI Action template. If you use a free Google Gemini AI Studio key, Google may use submitted audio and text to improve its products under Google’s terms.",
    ],
    bullets: [
      "Saved phrases expand locally inside Rust after transcription with zero network calls.",
      "Personal profile autofill stays opt-in inside AI Action.",
      "Quick Notes stores notes locally; AI cleanup runs through your provider only when enabled.",
      "Ask Decibeat (shown only when Use Groq is on and a Groq key is saved) sends your question and matching guide excerpts to Groq. Keep private information out of questions. Quick fixes work offline.",
    ],
  },
  {
    id: "google-signin",
    title: "Google sign-in and Control",
    paragraphs: [
      "Control can use AI Action to write and revise drafts. It keeps up to four recent command summaries and four drafts in session memory for 10 minutes each. Follow-ups can share relevant prior content with your configured AI provider. Clear this memory in Control, sign out or quit. Clearing it does not undo edits or remove copies from other apps.",
      "Dictate, AI Action, and Quick Notes require no sign-in. Only Computer Control requires Google sign-in over OAuth 2.0 loopback PKCE (openid, email, profile). Sign-in never requests Gmail, Drive, or contact access.",
      "The access token is used solely to fetch your profile and is never saved to disk. Your display name and verified email stay in memory until you lock Control or quit. Control may send spoken commands, app names, window titles, and relevant file details to your AI provider to plan actions.",
    ],
  },
  {
    id: "export-controls",
    title: "Export, deletion, and controls",
    paragraphs: [
      "In History, Save as file downloads only active (non-dismissed) History entries as decibeat-archive.md with each entry’s local timestamp, language label, target app title, and refined text. It does not export dismissed entries, raw transcription text, Quick Notes, dictionary words, writing styles, saved phrases, Control audit logs, settings, or API keys.",
    ],
    bullets: [
      "Clear History removes all history entries and AI Action follow-up context. Quick Notes, Control logs, usage counts, keys, downloaded files and provider records remain.",
      "Clear API keys in Settings to remove them from Windows Credential Manager.",
      "Lock Control or quit Decibeat to clear your Google sign-in session from memory immediately.",
      "Delete %AppData%\\Decibeat\\ to erase local settings and history completely.",
    ],
  },
  {
    id: "contact",
    title: "Questions and offline copy",
    paragraphs: [
      "This policy is bundled inside Decibeat so it remains readable offline. For privacy questions or security reports without keys or transcripts, visit github.com/devanshd07o/Decibeat/issues/new.",
    ],
    faqs: [
      [
        "Are recordings ever saved on disk?",
        "No. Audio lives only in RAM during a turn and clears after transcription or when discarded.",
      ],
      [
        "Does Decibeat operate tracking servers?",
        "No. Requests go straight from your PC to your chosen providers and Google Identity.",
      ],
      [
        "Do I need Google sign-in for Dictate?",
        "No. Only Computer Control asks for Google sign-in per app session.",
      ],
    ],
  },
];

const TERMS_SECTIONS: DocSection[] = [
  {
    id: "acceptance",
    title: "Using Decibeat",
    paragraphs: [
      "By installing or using Decibeat or its companion website, you agree to these terms. Decibeat is provided for lawful personal and commercial productivity on Windows 10 and 11. Microsoft Store installations are also subject to the Microsoft Store Standard Application License Terms.",
      "Third-party components and UI patterns remain subject to their respective open-source licenses (including Lucide under ISC and Uiverse Galaxy patterns under MIT).",
    ],
  },
  {
    id: "modes",
    title: "Modes and boundaries",
    paragraphs: [
      "Each mode separates voice typing, AI drafting, and desktop actions.",
    ],
    table: {
      columns: ["Mode", "Sign-in", "Behavior"],
      rows: [
        ["Dictate (Desk)", "None", "Raw text kept on failure"],
        ["AI Action", "None", "Profile autofill opt-in"],
        ["Computer Control", "Google required", "No file delete or overwrite tools"],
        ["Quick Notes", "None", "30-day unpinned expiry"],
      ],
    },
  },
  {
    id: "byok",
    title: "Your API keys",
    paragraphs: [
      "Decibeat requires a Gemini API key; extra providers are optional. You are responsible for securing your keys and following each provider’s terms, quotas, and billing limits. Decibeat adds no monthly usage limit of its own.",
    ],
  },
  {
    id: "ai-output",
    title: "Review AI output",
    paragraphs: [
      "Speech recognition and AI-generated text, summaries, or code can contain mistakes. Always review important factual, legal, medical, financial, or production-code output before relying on it or sharing it.",
    ],
  },
  {
    id: "control",
    title: "Computer Control",
    paragraphs: [
      "Control requires Google sign-in and uses shell-free allowlists with no file deletion or overwrite tools. Confirmation dialogs guard power, lock, close-window, and shell-input actions.",
      "You remain responsible for reviewing confirmation dialogs and checking any send, submit, or purchase action inside target apps before completing it.",
    ],
  },
  {
    id: "acceptable-use",
    title: "Acceptable use",
    bullets: [
      "Do not use Decibeat to violate laws or third-party service terms.",
      "Do not bypass OS access controls or confirmation prompts.",
      "Do not store passwords or API keys inside notes, templates, or personal profile fields.",
      "Do not distribute malicious or tampered builds of Decibeat.",
    ],
  },
  {
    id: "warranty",
    title: "Warranty and updates",
    paragraphs: [
      "Decibeat is provided “as is” without warranty of uninterrupted availability, fitness for a particular purpose, or compatibility with every third-party app or AI service.",
      "Updated terms ship with future app releases. File questions or reports without private keys or transcripts at github.com/devanshd07o/Decibeat/issues/new.",
    ],
  },
];

function extractError(err: unknown): string {
  if (typeof err === "string" && err.trim()) return err.trim();
  if (err instanceof Error && err.message.trim()) return err.message.trim();
  return "Couldn’t reach Groq right now. Try Quick fixes while you’re offline.";
}

export function InfoView({
  page,
  version = "0.5.8",
  settings = null,
  vault = null,
  onOpenPage,
}: {
  page: InfoPage;
  version?: string;
  settings?: AppSettings | null;
  vault?: VaultStatus | null;
  onOpenPage?: (next: ViewId) => void;
}) {
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState("");
  const [siteError, setSiteError] = useState("");
  const [openingSite, setOpeningSite] = useState(false);
  const [activeId, setActiveId] = useState<string>("");
  const [copiedVersion, setCopiedVersion] = useState(false);
  const [copyError, setCopyError] = useState("");

  // Ask Decibeat session state (strictly visible only when Groq is on + key configured)
  const askEnabled = Boolean(settings?.groqEnabled && vault?.groq?.configured && vault.groq.source === "vault");
  const [draft, setDraft] = useState("");
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [asking, setAsking] = useState(false);
  const [chatError, setChatError] = useState("");
  const nextMsgId = useRef(1);
  const chatInputRef = useRef<HTMLTextAreaElement | null>(null);
  const mobileTocRef = useRef<HTMLDetailsElement | null>(null);

  useEffect(() => {
    if (!askEnabled) {
      setChatError("");
      setAsking(false);
    }
  }, [askEnabled]);

  useEffect(() => {
    if (!copiedVersion) return;
    const t = window.setTimeout(() => setCopiedVersion(false), 1800);
    return () => window.clearTimeout(t);
  }, [copiedVersion]);

  const sendQuestion = async (raw?: string) => {
    if (!askEnabled || asking) return;
    const q = (raw ?? draft).trim();
    if (!q) {
      setChatError("Type a question first.");
      return;
    }
    setChatError("");
    setAsking(true);
    const userMsg: ChatMessage = { id: nextMsgId.current++, role: "user", text: q };
    setMessages((prev) => [...prev, userMsg]);
    setDraft("");
    try {
      const reply = await invoke<HelpChatReply>("ask_decibeat_help", { question: q });
      setMessages((prev) => [
        ...prev,
        {
          id: nextMsgId.current++,
          role: "assistant",
          text: reply.answer,
          citedTopics: reply.citedTopics,
          guideVersion: reply.guideVersion,
        },
      ]);
    } catch (err) {
      setChatError(extractError(err));
    } finally {
      setAsking(false);
    }
  };

  const copyBuildVersion = async () => {
    setCopyError("");
    const label = `Decibeat v${version}`;
    try {
      await navigator.clipboard.writeText(label);
      setCopiedVersion(true);
    } catch {
      setCopyError(`Couldn’t copy automatically. Build: ${label}`);
    }
  };

  if (page === "website") {
    const renderQuickFixes = (expandedByDefault: boolean) => (
      <section className="settings-section help-section" aria-label="Quick fixes">
        <div className="settings-section-head">
          <h2 className="settings-heading">Quick fixes</h2>
          <p className="meta-line">Offline steps for this build · Guide v{HELP_GUIDE.version}</p>
        </div>
        <div className="help-fixes">
          {QUICK_FIX_TOPICS.map((topic, idx) => (
            <details
              key={topic.id}
              className="help-fix"
              open={expandedByDefault && idx === 0}
            >
              <summary className="help-fix-summary">
                <span className="help-fix-title">{topic.title}</span>
                <span className="help-fix-sub">{topic.summary}</span>
              </summary>
              <div className="help-fix-body">
                <ol className="help-fix-steps">
                  {topic.steps.map((step) => (
                    <li key={step}>{step}</li>
                  ))}
                </ol>
                {onOpenPage && topic.actions.length > 0 && (
                  <div className="help-route-row">
                    {topic.actions.map((action) => (
                      <button
                        key={`${topic.id}-${action.view}-${action.label}`}
                        type="button"
                        className="btn-soft help-route-btn"
                        onClick={() => onOpenPage(action.view)}
                      >
                        {action.label}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            </details>
          ))}
        </div>
      </section>
    );

    const renderReportsAndAbout = () => (
      <>
        <section className="settings-section help-section" aria-label="Reports and links">
          <div className="settings-section-head">
            <h2 className="settings-heading">Reports &amp; links</h2>
          </div>
          <div className="timeline-ledger help-ledger">
            <div className="ledger-row help-row">
              <div className="note-main">
                <h3 className="list-title">Report inappropriate AI output</h3>
                <p className="list-sub">
                  Reports are public on GitHub (account required). Leave out personal details, transcripts, and API keys. Nothing is attached automatically.
                </p>
              </div>
              <button
                type="button"
                className="btn btn--primary help-action-btn"
                onClick={async () => {
                  setError("");
                  try {
                    await invoke("open_decibeat_link", { kind: "report" });
                  } catch {
                    setError("Visit github.com/devanshd07o/Decibeat/issues/new to report this.");
                  }
                }}
              >
                Report on GitHub ↗
              </button>
            </div>

            <div className="ledger-row help-row">
              <div className="note-main">
                <h3 className="list-title">Decibeat website</h3>
                <p className="list-sub">devanshd07o.github.io/Decibeat/ — opens in your browser when online.</p>
              </div>
              <button
                type="button"
                className="btn help-action-btn"
                disabled={checking}
                onClick={async () => {
                  setChecking(true);
                  setError("");
                  try {
                    await invoke("open_decibeat_link", { kind: "website" });
                  } catch {
                    setError("Couldn’t open the site. It may be offline or unpublished.");
                  } finally {
                    setChecking(false);
                  }
                }}
              >
                {checking ? "Checking…" : "Open website"}
              </button>
            </div>
          </div>
          {error && (
            <p className="meta-line" role="status">
              {error}
            </p>
          )}
        </section>

        <section className="settings-section help-section" aria-label="About this build">
          <div className="help-about-row">
            <div className="note-main">
              <h2 className="settings-heading">About this build</h2>
              <p className="meta-line tabular">Decibeat for Windows · v{version}</p>
            </div>
            <button
              type="button"
              className="btn-soft help-copy-btn"
              onClick={() => void copyBuildVersion()}
            >
              {copiedVersion ? "Copied" : "Copy version"}
            </button>
          </div>
          {copyError && (
            <p className="meta-line" role="status">
              {copyError}
            </p>
          )}
        </section>
      </>
    );

    return (
      <div className="help-page">
        <div className="view-head">
          <div>
            <h1 className="view-title">Help and reports</h1>
            <p className="view-sub">
              {askEnabled
                ? "Ask Decibeat using your Groq setup, or follow offline Quick fixes."
                : "Offline Quick fixes and public issue reporting for Decibeat for Windows."}
            </p>
          </div>
        </div>

        <div className={askEnabled ? "help-grid help-grid--ask" : "help-grid"}>
          {askEnabled ? (
            <>
              <section className="ask-panel" aria-label="Ask Decibeat">
                <div className="ask-head">
                  <div>
                    <h2 className="settings-heading">Ask Decibeat</h2>
                    <p className="meta-line tabular">
                      Grounded in bundled guide v{HELP_GUIDE.version} · Cannot run commands or change settings.
                    </p>
                  </div>
                  {messages.length > 0 && (
                    <button
                      type="button"
                      className="btn-link"
                      onClick={() => {
                        setMessages([]);
                        setChatError("");
                      }}
                    >
                      Clear chat
                    </button>
                  )}
                </div>

                <div className="ask-starters" role="group" aria-label="Starter questions">
                  {HELP_GUIDE.starters.map((starter) => (
                    <button
                      key={starter}
                      type="button"
                      className="ask-starter-chip"
                      onClick={() => {
                        setDraft(starter);
                        setChatError("");
                        chatInputRef.current?.focus();
                      }}
                    >
                      {starter}
                    </button>
                  ))}
                </div>
                <p className="meta-line ask-starter-hint">
                  Clicking a starter fills the question box — nothing is sent until you click Send.
                </p>

                {messages.length > 0 && (
                  <div className="ask-thread" role="log" aria-live="polite" aria-label="Conversation">
                    {messages.map((msg) => {
                      const actions =
                        msg.role === "assistant" && msg.citedTopics?.length
                          ? actionsForTopics(msg.citedTopics)
                          : [];
                      return (
                        <article
                          key={msg.id}
                          className={msg.role === "user" ? "ask-msg ask-msg--user" : "ask-msg ask-msg--assistant"}
                        >
                          <p className="ask-msg-text">{msg.text}</p>
                          {msg.role === "assistant" && (
                            <div className="ask-msg-meta">
                              {msg.citedTopics && msg.citedTopics.length > 0 ? (
                                <span className="ask-cite tabular">
                                  Guide: {msg.citedTopics.join(" · ")}
                                </span>
                              ) : (
                                <span className="ask-cite tabular">
                                  Not in bundled guide · v{msg.guideVersion ?? HELP_GUIDE.version}
                                </span>
                              )}
                              {onOpenPage && actions.length > 0 && (
                                <div className="help-route-row">
                                  {actions.map((action) => (
                                    <button
                                      key={`${msg.id}-${action.view}-${action.label}`}
                                      type="button"
                                      className="btn-soft help-route-btn"
                                      onClick={() => onOpenPage(action.view)}
                                    >
                                      {action.label}
                                    </button>
                                  ))}
                                </div>
                              )}
                            </div>
                          )}
                        </article>
                      );
                    })}
                  </div>
                )}

                {chatError && (
                  <div className="ask-error" role="alert">
                    <span>{chatError}</span>
                    {onOpenPage && (
                      <button
                        type="button"
                        className="btn-link"
                        onClick={() => onOpenPage("engine")}
                      >
                        Open Voice services
                      </button>
                    )}
                  </div>
                )}

                <form
                  className="ask-composer"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void sendQuestion();
                  }}
                >
                  <label className="sr-only" htmlFor="ask-decibeat-input">
                    Ask a question about Decibeat
                  </label>
                  <textarea
                    ref={chatInputRef}
                    id="ask-decibeat-input"
                    className="input ask-textarea"
                    rows={2}
                    maxLength={500}
                    placeholder="Ask about shortcuts, mic setup, pasting, or Control sign-in…"
                    value={draft}
                    onChange={(e) => setDraft(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        void sendQuestion();
                      }
                    }}
                  />
                  <div className="ask-composer-foot">
                    <p className="ask-privacy-note">
                      Groq receives your question and matching guide excerpts. Leave out private details and API keys.
                    </p>
                    <button
                      type="submit"
                      className="btn btn--primary ask-send-btn"
                      disabled={asking || !draft.trim()}
                    >
                      {asking ? "Sending…" : "Send"}
                    </button>
                  </div>
                </form>
              </section>

              <aside className="help-rail" aria-label="Offline fixes and build details">
                {renderQuickFixes(false)}
                {renderReportsAndAbout()}
              </aside>
            </>
          ) : (
            <>
              <div className="help-main">{renderQuickFixes(true)}</div>
              <aside className="help-rail" aria-label="Reports and build details">
                {renderReportsAndAbout()}
              </aside>
            </>
          )}
        </div>
      </div>
    );
  }

  const isPrivacy = page === "privacy";
  const sections = isPrivacy ? PRIVACY_SECTIONS : TERMS_SECTIONS;
  const currentActive = sections.some((s) => s.id === activeId) ? activeId : sections[0].id;
  const otherPage: InfoPage = isPrivacy ? "terms" : "privacy";
  const effectiveDate = isPrivacy ? "December 21, 2026" : "December 20, 2026";
  const websiteLabel = isPrivacy
    ? "View Privacy Policy on website"
    : "View Terms on website";
  const summaryText = isPrivacy
    ? "Settings, history, dictionary, phrases, and Quick Notes stay on this PC. Audio stays in memory during a turn and goes straight to your chosen speech provider."
    : "Ground rules for using Decibeat on Windows 10 and 11 with your own API keys. Review important output and confirm sensitive Computer Control actions.";

  const jumpTo = (id: string) => {
    setActiveId(id);
    if (mobileTocRef.current) mobileTocRef.current.open = false;
    document.getElementById(`policy-${page}-${id}`)?.scrollIntoView({
      behavior: "smooth",
      block: "start",
    });
  };

  const openOnWebsite = async () => {
    setOpeningSite(true);
    setSiteError("");
    try {
      await invoke("open_decibeat_link", { kind: isPrivacy ? "privacy" : "terms" });
    } catch {
      setSiteError("Couldn’t open the website right now. The full offline copy stays available below.");
    } finally {
      setOpeningSite(false);
    }
  };

  const renderTocLinks = () => (
    <nav aria-label="Contents">
      {sections.map((sec, idx) => (
        <button
          type="button"
          key={sec.id}
          className={currentActive === sec.id ? "is-active" : ""}
          onClick={() => jumpTo(sec.id)}
        >
          <span className="policy-toc-num tabular">{String(idx + 1).padStart(2, "0")}</span>
          <span>{sec.title}</span>
        </button>
      ))}
    </nav>
  );

  return (
    <div className="policy-reader">
      <header className="policy-header">
        <div className="policy-header-main">
          <p className="policy-meta tabular">
            {isPrivacy ? "Privacy Policy" : "Terms of Service"} · Effective {effectiveDate} · App v{version} · Offline copy
          </p>
          <h1 className="view-title">{isPrivacy ? "Privacy Policy" : "Terms of Service"}</h1>
          <p className="policy-summary">{summaryText}</p>
        </div>

        <div className="policy-actions">
          <button
            type="button"
            className="btn policy-site-btn"
            disabled={openingSite}
            onClick={() => void openOnWebsite()}
          >
            {openingSite ? "Opening…" : `${websiteLabel} ↗`}
          </button>
          {onOpenPage && (
            <div className="policy-switch" role="group" aria-label="Switch legal document">
              <button
                type="button"
                className={isPrivacy ? "is-current" : ""}
                onClick={() => {
                  setSiteError("");
                  onOpenPage("privacy");
                }}
                aria-pressed={isPrivacy}
              >
                Privacy
              </button>
              <button
                type="button"
                className={!isPrivacy ? "is-current" : ""}
                onClick={() => {
                  setSiteError("");
                  onOpenPage("terms");
                }}
                aria-pressed={!isPrivacy}
              >
                Terms
              </button>
            </div>
          )}
        </div>
        {siteError && (
          <p className="policy-site-error" role="status">
            {siteError}
          </p>
        )}
      </header>

      <div className="policy-layout">
        <article className="policy-prose">
          <details className="policy-toc-mobile" ref={mobileTocRef}>
            <summary>Contents ({sections.length})</summary>
            {renderTocLinks()}
          </details>

          {sections.map((sec, idx) => (
            <section
              className="policy-sec"
              id={`policy-${page}-${sec.id}`}
              key={sec.id}
            >
              <h2 className="policy-sec-title">
                <span className="policy-sec-num tabular">{String(idx + 1).padStart(2, "0")}</span>
                <span>{sec.title}</span>
              </h2>
              {sec.paragraphs?.map((para, pIdx) => (
                <p key={pIdx}>{para}</p>
              ))}
              {sec.bullets && (
                <ul>
                  {sec.bullets.map((item, bIdx) => (
                    <li key={bIdx}>{item}</li>
                  ))}
                </ul>
              )}
              {sec.table && (
                <div className="policy-table-wrap">
                  <table className="policy-table">
                    <thead>
                      <tr>
                        {sec.table.columns.map((col) => (
                          <th key={col}>{col}</th>
                        ))}
                      </tr>
                    </thead>
                    <tbody>
                      {sec.table.rows.map(([label, col2, col3]) => (
                        <tr key={label}>
                          <td>{label}</td>
                          <td>{col2}</td>
                          <td>{col3}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
              {sec.faqs && (
                <div className="policy-faq">
                  {sec.faqs.map(([q, a]) => (
                    <details key={q}>
                      <summary>{q}</summary>
                      <p>{a}</p>
                    </details>
                  ))}
                </div>
              )}
            </section>
          ))}

          <footer className="policy-footer">
            <span className="tabular">Offline copy included with Decibeat v{version}</span>
            {onOpenPage && (
              <button
                type="button"
                className="btn-link policy-next-link"
                onClick={() => {
                  setSiteError("");
                  onOpenPage(otherPage);
                }}
              >
                {isPrivacy ? "Read Terms of Service →" : "← Read Privacy Policy"}
              </button>
            )}
          </footer>
        </article>

        <aside className="policy-toc" aria-label="Contents">
          <div className="policy-toc-title">Contents</div>
          {renderTocLinks()}
        </aside>
      </div>
    </div>
  );
}
