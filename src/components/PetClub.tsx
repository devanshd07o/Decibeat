import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { XIcon } from "./Icons";
import type { HistoryEntry, PetProgress } from "../types";

const names = ["Tempo", "Lyra", "Riff", "Orion", "Zenith"];
const ranks = ["Rookie", "Scout", "Pilot", "Guardian", "Legend"];
const goals = [0, 30, 90, 180, 300];
const PET_ABILITIES: { label: string; action: "latest" | "bullets" | "raw" | "wordcount" | "last3" | "rawclean" | "today" | "todaystat" | "all" | "export" }[][] = [
  [
    { label: "Copy latest", action: "latest" },
    { label: "Copy as bullets", action: "bullets" },
  ],
  [
    { label: "Copy original", action: "raw" },
    { label: "Word count", action: "wordcount" },
  ],
  [
    { label: "Copy last 3", action: "last3" },
    { label: "Raw + clean", action: "rawclean" },
  ],
  [
    { label: "Copy today", action: "today" },
    { label: "Today summary", action: "todaystat" },
  ],
  [
    { label: "Copy all", action: "all" },
    { label: "Export today (.md)", action: "export" },
  ],
];
const PET_TRAITS = [
  "Double-hop laugh",
  "Twinkle spin",
  "Rock-tilt laugh",
  "Orbital visor nod",
  "Royal crown hover",
];

const ZENITH_NORMAL_DAYS = 8;
const ZENITH_HEAVY_DAYS = 5;
const ZENITH_HEAVY_XP = 500;
const day = 86400000;
const calendarDate = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric", timeZone: "UTC" });
function localDay(ms: number) {
  const d = new Date(ms);
  return Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / day;
}

function avatar(i: number) {
  return <span className="pet-face" style={{ backgroundPositionX: `${25 * i}%` }} />;
}

export function PetClub({ progress, history, enabled, onEnable, onChange }: {
  progress: PetProgress;
  history: HistoryEntry[];
  enabled: boolean;
  onEnable: () => void;
  onChange: (p: PetProgress) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const { xp, selected, until } = progress;
  const [now, setNow] = useState(Date.now);
  const [message, say] = useState("");
  const [busy, setBusy] = useState(false);
  const [beat, play] = useState<"Play a beat" | "Wait…" | "Tap!">("Play a beat");
  const today = localDay(now);
  const days = new Set((progress.days ?? []).filter(d => d > today - 30 && d <= today));
  const goal = until[4] ? 7 : ZENITH_NORMAL_DAYS;
  const start = until[4] ? localDay(until[4] - 30 * day) : today - 30;
  const count = [...days].filter(d => d > start).length;
  const renewed = start > today;
  const unlockedZenith = until[4] > now;
  const level = unlockedZenith ? 5 : Math.min(4, goals.filter(g => xp >= g).length);
  const next = goals[level];
  const remaining = Math.max(0, goal - count);
  const heavyLeft = Math.max(0, ZENITH_HEAVY_DAYS - count);
  const heavyReady = !until[4] && xp >= ZENITH_HEAVY_XP && heavyLeft > 0;
  const target = unlockedZenith && renewed ? "Zenith renewed" : unlockedZenith ? "Zenith unlocked" :
    (!remaining && xp >= 300) || (until[4] && !remaining) || (heavyLeft === 0 && xp >= ZENITH_HEAVY_XP)
      ? (until[4] ? "Dictate or win to renew Zenith" : "Dictate or win to unlock Zenith")
      : until[4]
        ? `${remaining} more ${remaining === 1 ? "day" : "days"} to renew Zenith`
        : `${count}/${ZENITH_NORMAL_DAYS} days · or ${heavyLeft}d at ${ZENITH_HEAVY_XP} XP`;
  const available = (i: number) => !i || until[i] > now;
  const pet = available(selected) ? selected : 0;

  function lockReason(i: number): string {
    if (i === 4) {
      if (until[4]) {
        return `${remaining} more active ${remaining === 1 ? "day" : "days"} needed to renew Zenith.`;
      }
      return `Zenith unlocks at 300 XP + ${ZENITH_NORMAL_DAYS} active days (or ${ZENITH_HEAVY_XP} XP + ${ZENITH_HEAVY_DAYS} days). You have ${xp} XP and ${count} active ${count === 1 ? "day" : "days"}.`;
    }
    if (xp < goals[i]) {
      return `${names[i]} unlocks at ${goals[i]} XP (${goals[i] - xp} XP left).`;
    }
    return `Win one beat game below to renew ${names[i]} for 30 days.`;
  }

  useEffect(() => {
    const tomorrow = new Date(now).setHours(24,0,0,0);
    const next = Math.min(tomorrow, ...until.filter(end => end > now));
    const timer = setTimeout(() => setNow(Date.now()), Math.min(next - Date.now(), 2e9));
    return () => clearTimeout(timer);
  }, [now, until]);

  async function update(choice: number | null) {
    setBusy(true);
    try {
      const result = await invoke<PetProgress>("pet_action", { choice });
      onChange(result);
      setNow(Date.now());
      say(choice === null ? `On beat! +${result.xp - xp} XP` : `${names[choice]} selected.`);
    } catch (e) { say(String(e)); }
    finally { setBusy(false); }
  }

  useEffect(() => {
    if (beat === "Play a beat") return;
    const wait = beat === "Wait…";
    const timer = setTimeout(() => {
      play(wait ? "Tap!" : "Play a beat");
      if (!wait) say("Missed it. Try again!");
    }, wait ? 800 + Math.random() * 1200 : 550);
    return () => clearTimeout(timer);
  }, [beat]);

  function tap() {
    if (beat === "Play a beat") {
      play("Wait…");
      say("Tap when the button turns teal.");
    } else {
      play("Play a beat");
      if (beat === "Tap!") void update(null);
      else say("Too soon. Try again!");
    }
  }

  async function runAbility(action: (typeof PET_ABILITIES)[number][number]["action"]) {
    const notes = history.filter(h => !h.dismissed);
    const todayNotes = notes.filter(h => h.timestampMs >= new Date().setHours(0, 0, 0, 0));
    const words = (text: string) => text.trim() ? text.trim().split(/\s+/).length : 0;
    if (action === "wordcount") {
      if (!notes[0]) return say("No dictations yet.");
      return say(`Latest: ${words(notes[0].refinedText)} words.`);
    }
    if (action === "todaystat") {
      const total = todayNotes.reduce((sum, h) => sum + words(h.refinedText), 0);
      return say(`Today: ${todayNotes.length} dictations · ${total} words.`);
    }
    if (action === "export") {
      if (!todayNotes.length) return say("No dictations today.");
      const md = todayNotes
        .map(h => `### ${new Date(h.timestampMs).toLocaleTimeString()} (${h.targetApp})\n\n${h.refinedText}\n`)
        .join("\n---\n\n");
      const blob = new Blob([`# Decibeat Today\n\n${md}`], { type: "text/markdown;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "decibeat-today.md";
      a.click();
      URL.revokeObjectURL(url);
      return say(`Exported ${todayNotes.length} capture${todayNotes.length === 1 ? "" : "s"}.`);
    }
    let text = "";
    if (action === "latest") text = notes[0]?.refinedText ?? "";
    else if (action === "bullets") text = notes.slice(0, 5).map(h => `- ${h.refinedText}`).join("\n");
    else if (action === "raw") text = notes[0]?.rawText ?? "";
    else if (action === "last3") text = notes.slice(0, 3).map(h => h.refinedText).join("\n\n");
    else if (action === "rawclean") text = notes[0] ? `Raw: ${notes[0].rawText}\n\nClean: ${notes[0].refinedText}` : "";
    else if (action === "today") text = todayNotes.map(h => h.refinedText).join("\n\n");
    else if (action === "all") text = notes.map(h => h.refinedText).join("\n\n");
    if (!text) return say("No matching dictations.");
    try { await navigator.clipboard.writeText(text); say("Copied."); }
    catch { say("Couldn't copy. Try again."); }
  }

  return (
    <>
      <button className="pet-club" aria-haspopup="dialog" onClick={() => dialog.current?.showModal()}>
        <span className="pet-summary">
          {avatar(pet)}
          <span className="pet-progress">
            <strong>{names[pet]} <small>Level {level} · {ranks[level-1]}</small></strong>
            <span className="pet-track"><span style={{width: `${Math.min(100, xp < 300 ? xp / (next || 300) * 100 : unlockedZenith ? 100 : (count / goal) * 100)}%`}} /></span>
            <small><b>{xp} XP</b>{next && xp < next ? ` · ${next-xp} to ${names[level]}` : ` · ${target}`}{heavyReady ? " (ready soon!)" : ""}</small>
          </span>
          <span className="pet-open">Pets & play ›</span>
        </span>
        <span className="month-head">Monthly streak <b>{days.size} / 30 days</b></span>
        <span className="month-grid" aria-label="Last 30 days">
          {Array.from({length:30}, (_,i) => {
            const date = today - 29 + i;
            const label = calendarDate.format(date * day);
            return <span key={date} data-active={days.has(date)} data-tip={`${label} · ${days.has(date) ? "Active" : "Rest"}`} />;
          })}
        </span>
        <span className="month-foot">{target} · {days.has(today) ? "Today complete" : "+15 XP today"}</span>
        <span className="pet-trail">
          {names.map((name,i) => <span key={name} data-open={available(i)} aria-current={i === pet}
            data-tip={available(i) ? (i === pet ? "Selected" : "Unlocked") : i === 4 ? target : xp < goals[i] ? `${goals[i]-xp} XP to unlock` : "Win a beat to renew"}>
            {avatar(i)}{name}
          </span>)}
        </span>
      </button>
      <dialog className="pet-dialog" ref={dialog} aria-label="Pets & play"
        onClose={() => { play("Play a beat"); say(""); }}>
        <div className="recent-head">
          <h2>Pets & play</h2>
          <button className="btn-ghost-round" aria-label="Close" onClick={() => dialog.current?.close()}><XIcon /></button>
        </div>
        <p>{enabled ? "Hover over the edge bar. Click your pet to record, then click again to finish. Click the strip beside your pet to tuck it away in Decibeat." : "Enable the edge bar to use your pet for dictation."}</p>
        <div className="pet-list">
          {names.map((name, i) => {
            const open = available(i);
            return (
              <button type="button" key={name} disabled={busy} aria-disabled={!open}
                className={!open ? "pet-btn--locked" : undefined}
                aria-pressed={pet === i} data-tip={open ? PET_TRAITS[i] : lockReason(i)}
                onClick={() => open ? void update(i) : say(lockReason(i))}>
                {avatar(i)}{name}
                <small>{!i ? "Always" : open ? `${Math.ceil((until[i]-now)/86400000)}d left` : i === 4 ? (until[4] ? `${remaining}d left` : `${count}/${ZENITH_NORMAL_DAYS}d`) : xp < goals[i] ? `${goals[i]} XP` : "Renew"}</small>
              </button>
            );
          })}
        </div>
        <p>Earn 5 XP per dictation or 10 per win, plus 15 for your first activity each day. Pets last 30 days. One win renews Lyra, Riff and Orion.</p>
        <p>Unlock Zenith with <strong>300 XP + {ZENITH_NORMAL_DAYS} active days</strong> (normal use) or <strong>{ZENITH_HEAVY_XP} XP + {ZENITH_HEAVY_DAYS} active days</strong> (heavy use). Any 7 active days in the next term renew it for 30 more days.</p>
        {!enabled && <button className="btn" onClick={onEnable}>Enable pets on the edge bar</button>}
        <button className="btn beat-game" data-hit={beat === "Tap!"} disabled={busy} onClick={tap}>
          {beat}
        </button>
        <span role="status">{message || `Level ${level} · ${xp} XP · ${PET_TRAITS[pet]}`}</span>
        <div className="actions-inline">
          {PET_ABILITIES[pet].map((ability) => (
            <button key={ability.action} type="button" className="btn-link" onClick={() => void runAbility(ability.action)}>
              {ability.label}
            </button>
          ))}
        </div>
      </dialog>
    </>
  );
}
