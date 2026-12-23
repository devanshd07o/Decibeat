/* Local browser companion dashboard for Decibeat.
 * Zero tracking, zero server upload — all state stays inside localStorage.
 * Mirrors the desktop app's Control-only safety sign-in. */
(function () {
  var STORE_SETUP = "decibeat_web_setup_v1";
  var STORE_NOTES = "decibeat_web_notes_v1";
  var STORE_APPS = "decibeat_web_apps_v1";
  var STORE_AUTH = "decibeat_web_auth_v1";

  var SETUP_STEPS = [
    "1. Install Decibeat on Windows 10/11",
    "2. Choose default language (English / Hinglish / Hindi)",
    "3. Add Gemini or Groq API key in Windows Credential Manager",
    "4. Test connection & verify fast model route (~1.4s)",
    "5. Review global hotkeys (Ctrl+Shift+Space, Ctrl+Alt+R/L)",
    "6. Pick Edge Bar or Floating Button placement (avoids taskbar)",
    "7. Select Pet Companion (Tempo/Lyra/Riff/Orion/Zenith) or Classic",
    "8. Try Mode 1 Dictate & Raw verbatim fallback",
    "9. Add personal /signature macro & optional opt-in profile",
    "10. Sign in at bottom-left to unlock Mode 3 Computer Control",
    "11. Add custom installed apps inside the Control tab",
    "12. Try Mode 4 Safe Research & side Reply Card"
  ];

  function loadJson(key, fallback) {
    try {
      var raw = localStorage.getItem(key);
      return raw ? JSON.parse(raw) : fallback;
    } catch (e) {
      return fallback;
    }
  }

  function saveJson(key, val) {
    try {
      localStorage.setItem(key, JSON.stringify(val));
      return true;
    } catch (e) {
      return false;
    }
  }

  function initPanels() {
    document.querySelectorAll("[data-dash-nav]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        var target = btn.getAttribute("data-dash-nav");
        document.querySelectorAll("[data-dash-nav]").forEach(function (b) {
          b.setAttribute("aria-current", String(b === btn));
        });
        document.querySelectorAll("[data-dash-panel]").forEach(function (p) {
          p.hidden = p.getAttribute("data-dash-panel") !== target;
        });
      });
    });
  }

  function initSetupChecklist() {
    var box = document.getElementById("setup-checklist");
    var pctEl = document.getElementById("setup-pct");
    if (!box) return;
    var state = loadJson(STORE_SETUP, {});
    function render() {
      box.innerHTML = "";
      var done = 0;
      SETUP_STEPS.forEach(function (label, idx) {
        var row = document.createElement("label");
        row.className = "check-row";
        var cb = document.createElement("input");
        cb.type = "checkbox";
        cb.checked = !!state[idx];
        if (cb.checked) done++;
        cb.addEventListener("change", function () {
          state[idx] = cb.checked;
          saveJson(STORE_SETUP, state);
          render();
        });
        var mark = document.createElement("span");
        mark.className = "cbx";
        mark.setAttribute("aria-hidden", "true");
        var span = document.createElement("span");
        span.className = "check-text";
        span.textContent = label;
        row.appendChild(cb);
        row.appendChild(mark);
        row.appendChild(span);
        box.appendChild(row);
      });
      if (pctEl) pctEl.textContent = Math.round((done / SETUP_STEPS.length) * 100) + "%";
    }
    render();
  }

  function initNotes() {
    var form = document.getElementById("web-note-form");
    var list = document.getElementById("web-note-list");
    var input = document.getElementById("web-note-input");
    if (!form || !list || !input) return;
    var notes = loadJson(STORE_NOTES, []);
    function render() {
      list.innerHTML = "";
      if (!notes.length) {
        var p = document.createElement("p");
        p.className = "empty-note";
        p.textContent = "No local notes yet.";
        list.appendChild(p);
        return;
      }
      notes.forEach(function (n, idx) {
        var card = document.createElement("div");
        card.className = "note-card";
        var head = document.createElement("div");
        head.className = "note-card-head";
        var title = document.createElement("span");
        title.textContent = n.date;
        var del = document.createElement("button");
        del.type = "button";
        del.className = "btn btn-quiet btn-sm";
        del.textContent = "Delete";
        del.addEventListener("click", function () {
          notes.splice(idx, 1);
          saveJson(STORE_NOTES, notes);
          render();
        });
        head.appendChild(title);
        head.appendChild(del);
        var body = document.createElement("p");
        body.className = "note-card-body";
        body.textContent = n.text;
        card.appendChild(head);
        card.appendChild(body);
        list.appendChild(card);
      });
    }
    form.addEventListener("submit", function (e) {
      e.preventDefault();
      var txt = input.value.trim();
      if (!txt) return;
      notes.unshift({ text: txt, date: new Date().toLocaleDateString() });
      saveJson(STORE_NOTES, notes.slice(0, 50));
      input.value = "";
      render();
    });
    render();
  }

  function initCustomApps() {
    var form = document.getElementById("web-app-form");
    var nameIn = document.getElementById("web-app-name");
    var list = document.getElementById("web-app-list");
    if (!form || !nameIn || !list) return;
    var apps = loadJson(STORE_APPS, ["Browser", "Notes", "Mail"]);
    function render() {
      list.innerHTML = "";
      apps.forEach(function (name, idx) {
        var row = document.createElement("div");
        row.className = "app-row";
        var span = document.createElement("span");
        span.textContent = name;
        var rem = document.createElement("button");
        rem.type = "button";
        rem.className = "btn btn-quiet btn-sm";
        rem.textContent = "Remove";
        rem.addEventListener("click", function () {
          apps.splice(idx, 1);
          saveJson(STORE_APPS, apps);
          render();
        });
        row.appendChild(span);
        row.appendChild(rem);
        list.appendChild(row);
      });
    }
    form.addEventListener("submit", function (e) {
      e.preventDefault();
      var val = nameIn.value.trim();
      if (!val) return;
      apps.push(val);
      saveJson(STORE_APPS, apps.slice(0, 40));
      nameIn.value = "";
      render();
    });
    render();
  }

  function initAuth() {
    var trigger = document.getElementById("dash-auth-btn");
    var label = document.getElementById("dash-auth-label");
    var note = document.getElementById("control-lock-note");
    var modal = document.getElementById("dash-auth-modal");
    var form = document.getElementById("dash-auth-form");
    var nameIn = document.getElementById("dash-auth-name");
    var passIn = document.getElementById("dash-auth-pass");
    var outBtn = document.getElementById("dash-signout-btn");
    var cancelBtn = document.getElementById("dash-auth-cancel");
    var authErr = document.getElementById("dash-auth-err");
    if (!trigger || !modal) return;

    function getAuth() {
      return loadJson(STORE_AUTH, { signedIn: false, name: "" });
    }
    function sync() {
      var st = getAuth();
      if (label) label.textContent = st.signedIn ? (st.name || "Signed in") : "Sign in";
      if (note) {
        note.textContent = st.signedIn
          ? "Control unlocked for this local companion session (" + (st.name || "User") + ")."
          : "Basic features work without sign-in. Sign in at the bottom-left to unlock Control.";
      }
      if (outBtn) outBtn.hidden = !st.signedIn;
      if (form) form.hidden = !!st.signedIn;
    }
    trigger.addEventListener("click", function () {
      if (authErr) authErr.textContent = "";
      if (passIn) passIn.value = "";
      sync();
      modal.hidden = false;
    });
    if (cancelBtn) cancelBtn.addEventListener("click", function () { modal.hidden = true; });
    modal.addEventListener("click", function (e) {
      if (e.target === modal) modal.hidden = true;
    });
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape" && !modal.hidden) modal.hidden = true;
    });
    if (outBtn) outBtn.addEventListener("click", function () {
      saveJson(STORE_AUTH, { signedIn: false, name: "" });
      sync();
      modal.hidden = true;
    });
    if (form) form.addEventListener("submit", function (e) {
      e.preventDefault();
      var p = passIn ? passIn.value.trim() : "";
      if (p.length < 4) {
        if (authErr) authErr.textContent = "Use at least 4 characters.";
        return;
      }
      saveJson(STORE_AUTH, {
        signedIn: true,
        name: (nameIn && nameIn.value.trim()) || "Local User"
      });
      sync();
      modal.hidden = true;
    });
    sync();
  }

  initPanels();
  initSetupChecklist();
  initNotes();
  initCustomApps();
  initAuth();
})();
