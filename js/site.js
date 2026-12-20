/* Decibeat website interactions: mobile menu, 4-mode demo simulator,
 * output script switcher, edge-bar placement, synced companion showcase,
 * screenshot slider (with keyboard support), and SHA-256 hash copy. */

(() => {
  if (typeof window.hydrateIcons === "function") window.hydrateIcons();

  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // 1. Mobile navigation menu
  const navShell = document.querySelector(".site-header");
  const navToggle = document.querySelector(".nav-toggle");
  if (navShell && navToggle) {
    const closeMenu = () => {
      navShell.classList.remove("menu-open");
      navToggle.setAttribute("aria-expanded", "false");
    };
    navToggle.addEventListener("click", () => {
      const open = navShell.classList.toggle("menu-open");
      navToggle.setAttribute("aria-expanded", String(open));
    });
    navShell.querySelectorAll(".nav-links a").forEach((link) => {
      link.addEventListener("click", closeMenu);
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && navShell.classList.contains("menu-open")) {
        closeMenu();
        navToggle.focus();
      }
    });
  }

  // 2. Interactive 4-mode simulator (generic everyday examples only)
  const simDesktop = document.getElementById("sim-desktop");
  if (simDesktop) {
    const simModeLabel = document.getElementById("sim-mode-label");
    const simReplyCard = document.getElementById("sim-reply-card");
    const simReplyClose = document.getElementById("sim-reply-close");
    const simReplyText = document.getElementById("sim-reply-text");
    const typedTargets = {
      chat: document.getElementById("sim-out-chat"),
      editor: document.getElementById("sim-out-editor"),
      document: document.getElementById("sim-out-document"),
    };
    const fileStepEl = document.getElementById("sim-file-step");

    const SCENARIOS = {
      dictate: {
        pane: "chat",
        label: "Dictate · English output",
        target: "chat",
        text: "I'm running about ten minutes late for the meeting. Please go ahead and start without me.",
        spoken: "“Message likh do, main das minute late pahunchunga, meeting start kar lo.”",
      },
      action: {
        pane: "editor",
        label: "Action · Plain code output",
        target: "editor",
        text: "def average(values):\n    if not values:\n        return 0\n    return sum(values) / len(values)",
        spoken: "“Write a helper function that calculates an average safely.”",
      },
      control: {
        pane: "files",
        label: "Control · Delete disabled",
        spoken: "“Downloads mein latest PDF dhoondo, Archive folder banao aur copy kar do.”",
        steps: [
          "1. Found Report.pdf in Downloads",
          "2. Created Downloads\\Archive",
          "3. Copied Report.pdf — original untouched (delete disabled)",
        ],
      },
      research: {
        pane: "document",
        label: "Research · Editor untouched",
        target: "document",
        text: "Existing draft text stays completely untouched while you look something up.",
        reply: "Salted iterative SHA-256 stores only a one-way hash inside Windows Credential Manager — your passphrase is never written as plaintext.",
        spoken: "“Local passphrase safety kaise store hoti hai?”",
      },
    };

    const PANE_TO_KEY = {
      chat: "dictate",
      editor: "action",
      files: "control",
      document: "research",
    };

    let typeTimer = null;
    let speakTimer = null;

    function setPane(name) {
      simDesktop.querySelectorAll("[data-sim-pane]").forEach((p) => {
        p.hidden = p.getAttribute("data-sim-pane") !== name;
      });
      simDesktop.querySelectorAll("[data-sim-tab]").forEach((t) => {
        t.setAttribute("aria-selected", String(t.getAttribute("data-sim-tab") === name));
      });
    }

    function runScenario(key) {
      const sc = SCENARIOS[key];
      if (!sc) return;
      if (typeTimer) {
        window.clearInterval(typeTimer);
        typeTimer = null;
      }
      if (speakTimer) {
        window.clearTimeout(speakTimer);
        speakTimer = null;
      }
      document.querySelectorAll("[data-sim-prompt]").forEach((btn) => {
        btn.setAttribute("aria-pressed", String(btn.getAttribute("data-sim-prompt") === key));
      });
      setPane(sc.pane);
      if (simModeLabel) simModeLabel.textContent = sc.label;
      const spokenEl = document.getElementById(`sim-spoken-${sc.pane}`);
      if (spokenEl) spokenEl.textContent = sc.spoken;

      if (simReplyCard) simReplyCard.hidden = key !== "research";
      if (key === "research" && simReplyText) simReplyText.textContent = sc.reply;

      if (key === "control") {
        simDesktop.setAttribute("data-speaking", "true");
        if (fileStepEl) fileStepEl.textContent = sc.steps.join("\n");
        speakTimer = window.setTimeout(() => simDesktop.setAttribute("data-speaking", "false"), 1100);
        return;
      }

      const out = typedTargets[sc.target];
      if (!out) return;
      if (reducedMotion || key === "research") {
        out.textContent = sc.text;
        simDesktop.setAttribute("data-speaking", "false");
        return;
      }

      simDesktop.setAttribute("data-speaking", "true");
      out.textContent = "";
      let i = 0;
      const step = key === "action" ? 3 : 2;
      typeTimer = window.setInterval(() => {
        i += step;
        out.textContent = sc.text.slice(0, i);
        if (i >= sc.text.length) {
          window.clearInterval(typeTimer);
          typeTimer = null;
          simDesktop.setAttribute("data-speaking", "false");
        }
      }, 24);
    }

    document.querySelectorAll("[data-sim-prompt]").forEach((btn) => {
      btn.addEventListener("click", () => runScenario(btn.getAttribute("data-sim-prompt")));
    });
    simDesktop.querySelectorAll("[data-sim-tab]").forEach((tab) => {
      tab.addEventListener("click", () => {
        const key = PANE_TO_KEY[tab.getAttribute("data-sim-tab")];
        if (key) runScenario(key);
      });
    });
    if (simReplyClose && simReplyCard) {
      simReplyClose.addEventListener("click", () => {
        simReplyCard.hidden = true;
      });
    }
    runScenario("dictate");
  }

  // 3. Output script switcher
  const morphOut = document.getElementById("morph-output");
  const morphNote = document.getElementById("morph-note");
  if (morphOut) {
    const OUTPUTS = {
      english: {
        text: "Today's meeting is at 4 PM — let's get the report ready before then.",
        note: "Writes natural English at your cursor whether you speak Hindi, Hinglish, or English.",
      },
      hinglish: {
        text: "Aaj shaam 4 baje meeting hai — usse pehle report tayyar kar dete hain.",
        note: "Roman Hinglish keeps everyday phrasing readable in chat apps.",
      },
      hinglish_dev: {
        text: "आज शाम 4 बजे meeting है — उससे पहले report तैयार कर देते हैं।",
        note: "Hindi words render in Devanagari while everyday English terms remain English.",
      },
      hindi: {
        text: "आज शाम 4 बजे बैठक है — उससे पहले रिपोर्ट तैयार कर लेते हैं।",
        note: "Full Hindi output rendered using Windows Nirmala UI Devanagari typography.",
      },
    };
    document.querySelectorAll("[data-script]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const entry = OUTPUTS[btn.getAttribute("data-script")];
        if (!entry) return;
        document.querySelectorAll("[data-script]").forEach((b) => {
          b.setAttribute("aria-pressed", String(b === btn));
        });
        morphOut.textContent = entry.text;
        if (morphNote) morphNote.textContent = entry.note;
      });
    });
  }

  // 4. Edge-bar placement + synced dedicated companion showcase
  const monitor = document.getElementById("edge-monitor");
  const petPreview = document.getElementById("pet-preview");
  if (monitor || petPreview) {
    const petImg = document.getElementById("edge-pet-img");
    const petNameEl = document.getElementById("edge-pet-name");
    const previewImg = document.getElementById("pet-preview-img");
    const previewTitle = document.getElementById("pet-preview-title");
    const previewRole = document.getElementById("pet-preview-role");
    const previewDesc = document.getElementById("pet-preview-desc");

    const PET_META = {
      tempo: {
        label: "Tempo",
        role: "Default companion",
        full: "Tempo · Default",
        desc: "Warm amber trim on the edge bar. Active on the handle preview above.",
        color: "var(--pet-tempo)",
        pos: "0% 50%",
        classic: false,
      },
      lyra: {
        label: "Lyra",
        role: "Harmonic companion",
        full: "Lyra · Harmonic",
        desc: "Sea-teal trim that matches the calm mineral workspace palette.",
        color: "var(--pet-lyra)",
        pos: "25% 50%",
        classic: false,
      },
      riff: {
        label: "Riff",
        role: "Groove companion",
        full: "Riff · Groove",
        desc: "Bright tangerine accent for clear visibility on dark or cluttered wallpapers.",
        color: "var(--pet-riff)",
        pos: "50% 50%",
        classic: false,
      },
      orion: {
        label: "Orion",
        role: "Sky companion",
        full: "Orion · Sky",
        desc: "Crisp sky-blue trim suited for high-contrast desktop edges.",
        color: "var(--pet-orion)",
        pos: "75% 50%",
        classic: false,
      },
      zenith: {
        label: "Zenith",
        role: "Crown companion",
        full: "Zenith · Crown",
        desc: "Muted violet handle border for quick peripheral recognition.",
        color: "var(--pet-zenith)",
        pos: "100% 50%",
        classic: false,
      },
      classic: {
        label: "Classic",
        role: "App icon",
        full: "Classic · App icon",
        desc: "Uses the fountain-pen nib and sound-wave emblem instead of a companion character.",
        color: "var(--pet-classic)",
        pos: "50% 50%",
        classic: true,
      },
    };

    function applyPetSprite(el, meta, classicClass) {
      if (!el) return;
      if (meta.classic) {
        el.src = "assets/decibeat-logo.png";
        el.alt = "Decibeat classic app icon";
        el.style.objectFit = "";
        el.style.objectPosition = "";
        el.classList.add(classicClass);
      } else {
        el.src = "assets/pets.png";
        el.alt = meta.full;
        el.style.objectFit = "cover";
        el.style.objectPosition = meta.pos;
        el.classList.remove(classicClass);
      }
    }

    function bindGroup(attr, apply) {
      document.querySelectorAll(`[${attr}]`).forEach((btn) => {
        btn.addEventListener("click", () => {
          apply(btn.getAttribute(attr));
          document.querySelectorAll(`[${attr}]`).forEach((b) => {
            b.setAttribute("aria-pressed", String(b === btn));
          });
        });
      });
    }

    if (monitor) {
      bindGroup("data-set-edge", (edge) => monitor.setAttribute("data-edge", edge));
      bindGroup("data-set-style", (style) => monitor.setAttribute("data-style", style));
    }

    bindGroup("data-set-pet", (id) => {
      const meta = PET_META[id];
      if (!meta) return;
      if (monitor) monitor.style.setProperty("--active-pet-color", meta.color);
      if (petPreview) petPreview.style.setProperty("--active-pet-color", meta.color);
      if (petNameEl) petNameEl.textContent = meta.full;
      if (previewTitle) previewTitle.textContent = meta.label;
      if (previewRole) previewRole.textContent = meta.role;
      if (previewDesc) previewDesc.textContent = meta.desc;
      applyPetSprite(petImg, meta, "edge-pet-img--classic");
      applyPetSprite(previewImg, meta, "pet-preview-img--classic");
    });
  }

  // 5. Screenshot slider (tabs + prev/next + keyboard ArrowLeft/ArrowRight)
  const tourSection = document.getElementById("tour");
  const tourImg = document.getElementById("tour-shot");
  if (tourSection && tourImg) {
    const SLIDES = [
      {
        src: "assets/screens/desk.webp",
        alt: "Decibeat Desk showing the four-mode switcher, recent dictations, and Tempo companion",
        title: "01 · Desk",
        desc: "Switch between Dictate, Action, Control, and Research, pick the output script, and scroll history while the command panel stays fixed.",
      },
      {
        src: "assets/screens/macros.webp",
        alt: "Decibeat Macros showing local offline slash command expansion",
        title: "02 · Macros",
        desc: "Say or type /signature or your own trigger. Rust expands the saved text locally with zero AI calls and editable [PLACEHOLDER] fallbacks.",
      },
      {
        src: "assets/screens/control.webp",
        alt: "Decibeat Control panel with Start Menu app discovery and saved apps",
        title: "03 · Control",
        desc: "Search installed Start Menu apps by name, assign spoken aliases or URLs, and inspect recent actions. No shell spawning, no file deletion.",
      },
      {
        src: "assets/screens/research.webp",
        alt: "Decibeat Research view with a 30-day rolling archive and pinned notes",
        title: "04 · Research",
        desc: "Ask private questions beside your companion without touching the active window. Unpinned notes expire after 30 days; pinned notes stay.",
      },
      {
        src: "assets/screens/tour.webp",
        alt: "Decibeat 12-card interactive first-launch tour",
        title: "05 · First-launch tour",
        desc: "Preferences stays at 4 essentials. A separate 12-card interactive tour runs once on first launch to walk through every mode and safety control.",
      },
    ];

    let activeIdx = 0;
    const titleEl = document.getElementById("tour-slide-title");
    const descEl = document.getElementById("tour-slide-desc");
    const counterEl = document.getElementById("tour-counter");
    const railFill = document.getElementById("tour-rail-fill");
    const prevBtn = document.getElementById("tour-prev");
    const nextBtn = document.getElementById("tour-next");

    function showSlide(nextIdx) {
      activeIdx = (nextIdx + SLIDES.length) % SLIDES.length;
      const slide = SLIDES[activeIdx];
      tourImg.src = slide.src;
      tourImg.alt = slide.alt;
      if (titleEl) titleEl.textContent = slide.title;
      if (descEl) descEl.textContent = slide.desc;
      if (counterEl) {
        const current = String(activeIdx + 1).padStart(2, "0");
        const total = String(SLIDES.length).padStart(2, "0");
        counterEl.textContent = `${current} / ${total}`;
      }
      if (railFill) {
        railFill.style.transform = `scaleX(${(activeIdx + 1) / SLIDES.length})`;
      }
      document.querySelectorAll("[data-tour-idx]").forEach((tab) => {
        tab.setAttribute("aria-selected", String(Number(tab.getAttribute("data-tour-idx")) === activeIdx));
      });
    }

    document.querySelectorAll("[data-tour-idx]").forEach((tab) => {
      tab.addEventListener("click", () => showSlide(Number(tab.getAttribute("data-tour-idx"))));
    });
    if (prevBtn) prevBtn.addEventListener("click", () => showSlide(activeIdx - 1));
    if (nextBtn) nextBtn.addEventListener("click", () => showSlide(activeIdx + 1));
    tourSection.addEventListener("keydown", (e) => {
      if (e.key === "ArrowLeft") showSlide(activeIdx - 1);
      if (e.key === "ArrowRight") showSlide(activeIdx + 1);
    });
    showSlide(0);
  }

  // 6. Copy SHA-256 build checksum helper
  const copyBtn = document.getElementById("btn-copy-hash");
  const hashBox = document.getElementById("build-hash");
  const copyStatus = document.getElementById("copy-status");
  if (copyBtn && hashBox) {
    copyBtn.addEventListener("click", async () => {
      const value = hashBox.textContent.trim();
      if (!navigator.clipboard || typeof navigator.clipboard.writeText !== "function") {
        if (copyStatus) copyStatus.textContent = "Clipboard API unavailable — select text above to copy.";
        return;
      }
      try {
        await navigator.clipboard.writeText(value);
        if (copyStatus) copyStatus.textContent = "Copied build checksum to clipboard.";
        window.setTimeout(() => {
          if (copyStatus) copyStatus.textContent = "";
        }, 2400);
      } catch (err) {
        if (copyStatus) copyStatus.textContent = "Copy blocked by browser — select text above to copy manually.";
      }
    });
  }
})();
