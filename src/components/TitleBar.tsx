import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import wordmark from "../assets/decibeat-wordmark-ui.png";
import { PanelLeftIcon } from "./Icons";

function safeWindow() {
  try {
    return getCurrentWindow();
  } catch {
    return null;
  }
}

export function TitleBar({
  sidebarOpen,
  onToggleSidebar,
  onError,
}: {
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  onError: (msg: string) => void;
}) {
  const handleMinimize = () => {
    const win = safeWindow();
    if (!win) return;
    void win.minimize().catch((e) => onError(String(e)));
  };

  const handleToggleMax = () => {
    const win = safeWindow();
    if (!win) return;
    void win.toggleMaximize().catch((e) => onError(String(e)));
  };

  const handleCloseToTray = () => {
    void invoke("close_to_tray").catch((e) => onError(String(e)));
  };

  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="titlebar-left">
        <button
          type="button"
          className={sidebarOpen ? "tb-btn tb-sidebar tb-sidebar--on" : "tb-btn tb-sidebar"}
          aria-label={sidebarOpen ? "Collapse sidebar" : "Expand sidebar"}
          aria-expanded={sidebarOpen}
          onClick={onToggleSidebar}
        >
          <PanelLeftIcon />
        </button>
        <div className="titlebar-drag" data-tauri-drag-region>
          <img src={wordmark} alt="Decibeat" className="titlebar-title" draggable={false} />
        </div>
      </div>
      <div className="titlebar-controls">
        <button
          type="button"
          className="tb-btn"
          aria-label="Minimize window"
          onClick={handleMinimize}
        >
          <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.4">
            <path d="M2 6h8" strokeLinecap="round" />
          </svg>
        </button>
        <button
          type="button"
          className="tb-btn"
          aria-label="Maximize or restore window"
          onClick={handleToggleMax}
        >
          <svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.3">
            <rect x="2" y="2" width="8" height="8" rx="1.6" />
          </svg>
        </button>
        <button
          type="button"
          className="tb-btn tb-btn--close"
          aria-label="Hide window to system tray"
          onClick={handleCloseToTray}
        >
          <svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.4">
            <path d="M2.5 2.5 9.5 9.5M9.5 2.5 2.5 9.5" strokeLinecap="round" />
          </svg>
        </button>
      </div>
    </header>
  );
}
