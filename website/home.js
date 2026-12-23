'use strict';
(() => {
  const demos = Object.freeze({
    dictate: { label: 'VOICE / HINGLISH', spoken: '“Kal 4 baje design review hai.”', lang: 'hi-Latn', note: 'Speaks Hinglish, Hindi, or English straight to your cursor.', destination: 'Editor · Draft', status: 'ENGLISH', output: 'Design review is at 4 PM tomorrow.', foot: 'Inserted at cursor' },
    action: { label: 'VOICE / REQUEST', spoken: '“Short leave note for tomorrow.”', lang: 'en', note: 'Turns a quick cue into a crisp draft or code snippet.', destination: 'WhatsApp · Draft', status: 'DRAFT ONLY', output: 'Won’t be able to join tomorrow — I’ll catch up on notes.', foot: 'Draft ready to review' },
    control: { label: 'VOICE / COMMAND', spoken: '“Open Notepad and draft a reminder.”', lang: 'en', note: 'Opens supported apps and files. Sensitive steps ask first.', destination: 'Notepad · Untitled', status: 'APP ACTION', output: 'REMINDER\nDesign review · Friday, 4:00 PM', foot: 'Zero delete · Confirmed actions' },
    notes: { label: 'VOICE / THOUGHT', spoken: '“Check contrast and mobile header.”', lang: 'en', note: 'Saves the thought locally without leaving your active app.', destination: 'Decibeat · Quick Notes', status: 'SAVED NOTE', output: 'Design review\n• Check contrast\n• Test mobile menu', foot: 'Stored locally · 30-day auto-clean' }
  });
  const tabs = [...document.querySelectorAll('.db-tabs [role="tab"]')];
  if (!tabs.length) return;
  const fields = { label: 'db-input-label', spoken: 'db-spoken', note: 'db-mode-note', destination: 'db-dest', status: 'db-status', output: 'db-output', foot: 'db-output-foot' };
  const panel = document.getElementById('db-demo');
  function select(tab, shouldFocus) {
    const sample = demos[tab.dataset.mode];
    if (!sample) return;
    for (const item of tabs) {
      const selected = item === tab;
      item.setAttribute('aria-selected', String(selected));
      item.tabIndex = selected ? 0 : -1;
    }
    panel.setAttribute('aria-labelledby', tab.id);
    for (const [field, id] of Object.entries(fields)) document.getElementById(id).textContent = sample[field];
    document.getElementById('db-spoken').lang = sample.lang;
    if (shouldFocus) tab.focus();
  }
  tabs.forEach((tab, index) => {
    tab.addEventListener('click', () => select(tab, false));
    tab.addEventListener('keydown', (event) => {
      let next;
      if (event.key === 'ArrowRight') next = (index + 1) % tabs.length;
      if (event.key === 'ArrowLeft') next = (index - 1 + tabs.length) % tabs.length;
      if (event.key === 'ArrowDown' && window.matchMedia('(max-width: 580px)').matches) next = (index + 2) % tabs.length;
      if (event.key === 'ArrowUp' && window.matchMedia('(max-width: 580px)').matches) next = (index + 2) % tabs.length;
      if (event.key === 'Home') next = 0;
      if (event.key === 'End') next = tabs.length - 1;
      if (next === undefined) return;
      event.preventDefault();
      select(tabs[next], true);
    });
  });

  const headerCard = document.querySelector('.db-top');
  const menuBtn = document.getElementById('db-menu-btn');
  const nav = document.getElementById('db-nav');
  if (headerCard && menuBtn && nav) {
    const closeMenu = (restoreFocus) => {
      headerCard.classList.remove('is-open');
      menuBtn.setAttribute('aria-expanded', 'false');
      if (restoreFocus) menuBtn.focus();
    };
    menuBtn.addEventListener('click', () => {
      const open = headerCard.classList.toggle('is-open');
      menuBtn.setAttribute('aria-expanded', String(open));
    });
    nav.querySelectorAll('a').forEach((link) => {
      link.addEventListener('click', () => closeMenu(false));
    });
    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape' && headerCard.classList.contains('is-open')) {
        closeMenu(true);
      }
    });
    window.matchMedia('(min-width: 581px)').addEventListener('change', (e) => {
      if (e.matches) closeMenu(false);
    });
  }
})();