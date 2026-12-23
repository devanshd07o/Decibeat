/* Decibeat Legal Document Interactions: scrollspy TOC, copy-section link,
 * and automatic collapse of mobile TOC drawer. Zero external dependencies. */
(() => {
  const tocLinks = Array.from(document.querySelectorAll(".doc-toc nav a[href^='#']"));
  const sections = tocLinks
    .map((link) => {
      const id = link.getAttribute("href").slice(1);
      return { link, el: document.getElementById(id) };
    })
    .filter((entry) => entry.el);

  const tocPanel = document.querySelector(".doc-toc-panel");
  const mobileMq = window.matchMedia("(max-width: 960px)");

  function syncTocDrawer() {
    if (!tocPanel) return;
    tocPanel.open = !mobileMq.matches;
  }

  syncTocDrawer();
  if (typeof mobileMq.addEventListener === "function") {
    mobileMq.addEventListener("change", syncTocDrawer);
  }

  tocLinks.forEach((link) => {
    link.addEventListener("click", () => {
      if (mobileMq.matches && tocPanel) tocPanel.open = false;
    });
  });

  function setActive(id) {
    tocLinks.forEach((link) => {
      const match = link.getAttribute("href") === `#${id}`;
      link.classList.toggle("is-active", match);
      if (match) {
        link.setAttribute("aria-current", "true");
      } else {
        link.removeAttribute("aria-current");
      }
    });
  }

  if (sections.length) {
    let ticking = false;
    const updateActive = () => {
      ticking = false;
      const anchor = window.scrollY + 148;
      let current = sections[0].el.id;
      for (const item of sections) {
        if (item.el.getBoundingClientRect().top + window.scrollY <= anchor) {
          current = item.el.id;
        }
      }
      setActive(current);
    };
    window.addEventListener("scroll", () => {
      if (!ticking) {
        ticking = true;
        window.requestAnimationFrame(updateActive);
      }
    }, { passive: true });
    updateActive();
  }

  // Copy section deep-link buttons
  document.querySelectorAll(".doc-copy-btn[data-copy-hash]").forEach((btn) => {
    const tip = btn.querySelector(".doc-copy-tip");
    let resetTimer = null;

    btn.addEventListener("click", async () => {
      const hash = btn.getAttribute("data-copy-hash");
      const url = `${window.location.origin}${window.location.pathname}#${hash}`;
      try {
        if (navigator.clipboard && navigator.clipboard.writeText) {
          await navigator.clipboard.writeText(url);
        } else {
          window.location.hash = hash;
        }
      } catch {
        window.location.hash = hash;
      }
      btn.classList.add("is-copied");
      if (tip) tip.textContent = "Copied!";
      if (resetTimer) window.clearTimeout(resetTimer);
      resetTimer = window.setTimeout(() => {
        btn.classList.remove("is-copied");
        if (tip) tip.textContent = "Copy link";
      }, 1600);
    });
  });
})();
