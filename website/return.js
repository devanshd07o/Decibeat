(() => {
  const states = {
    success: {
      kicker: "SIGN-IN COMPLETE", title: "You’re signed in.",
      text: "Return to Decibeat to use Control for this session. You can close this tab once the app opens.",
      button: "Open Decibeat", next: "blocked", secondary: true, icon: "m8 16 5 5 11-11",
    },
    pending: {
      kicker: "WAITING FOR DECIBEAT", title: "Finishing sign-in…",
      text: "Keep this tab open until Decibeat confirms sign-in. This can take a moment.",
      icon: "M8 16h1m6.5 0h1m6.5 0h1",
    },
    blocked: {
      kicker: "BROWSER → APP", title: "Open Decibeat manually.",
      text: "If Decibeat didn’t open, launch it from the Windows Start menu. Check whether Control is signed in before closing this tab.",
      button: "Try opening again", next: "blocked", icon: "M9 23 23 9M11 9h12v12",
    },
    cancelled: {
      kicker: "SIGN-IN CANCELLED", title: "Sign-in was cancelled.",
      text: "If you still want to use Control, return to the desktop app and start sign-in again.",
      button: "Try signing in again", next: "pending", icon: "m10 10 12 12m0-12L10 22",
    },
    expired: {
      kicker: "SESSION EXPIRED", title: "This sign-in expired.",
      text: "Start a fresh sign-in from the desktop app. Refreshing this tab won’t restart it.",
      button: "Try signing in again", next: "pending", icon: "M16 9v7l4 3m5-3a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z",
    },
    error: {
      kicker: "SIGN-IN INCOMPLETE", title: "Couldn’t finish signing in.",
      text: "Control is still locked. Return to the desktop app and try again.",
      button: "Try signing in again", next: "pending", icon: "M16 9v8m0 5h.01M25 16a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z",
    },
  };
  const byId = (id) => document.getElementById(id);
  const primary = byId("rv-primary");
  const secondary = byId("rv-secondary");
  const feedback = byId("rv-feedback");
  const selectors = Array.from(document.querySelectorAll("[data-state]"));
  let active = "success";

  function render(id, message = "") {
    const state = states[id];
    if (!state) return;
    active = id;
    byId("rv-kicker").textContent = state.kicker;
    byId("rv-title").textContent = state.title;
    byId("rv-text").textContent = state.text;
    byId("rv-icon-path").setAttribute("d", state.icon);
    byId("rv-primary-text").textContent = state.button || "";
    primary.hidden = !state.button;
    secondary.hidden = !state.secondary;
    feedback.hidden = !message;
    feedback.textContent = message;
    selectors.forEach((button) => button.setAttribute("aria-pressed", String(button.dataset.state === id)));
  }

  selectors.forEach((button) => button.addEventListener("click", () => render(button.dataset.state)));
  primary.addEventListener("click", () => {
    const next = states[active].next;
    if (!next) return;
    render(next, next === "blocked" ? "Preview only: no desktop app was opened." : "Preview only: no sign-in was started.");
    if (primary.hidden) selectors.find((button) => button.dataset.state === next)?.focus();
  });
  byId("rv-secondary-action").addEventListener("click", () => {
    render("blocked");
    primary.focus();
  });
})();
