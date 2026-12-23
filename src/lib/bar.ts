import { emit } from "@tauri-apps/api/event";
import { useStore } from "../store";
import { messageText } from "./chat";
import { useVoice } from "./voice";
import { useFlash } from "./local";
import { useConfirm } from "./confirm";
import { useEar } from "./hands";
import { elapsed, useRecording } from "./recording";
import type { ToolPart } from "../types";
import { t } from "../i18n";

/** What the bar shows. Sent from the main window, which is where everything happens. */
export interface BarState {
  /** idle: nothing to show · the rest say what George is doing. */
  phase: "idle" | "listening" | "transcribing" | "thinking" | "working" | "answer" | "recording" | "confirm";
  /** The answer so far, or what a step is doing. */
  text: string;
  /** Changes with each new answer, so the bar knows a fresh one from a longer one. */
  key: string;
  muted: boolean;
  speaking: boolean;
  /** An agent is working: the bar stays up for as long as that lasts. */
  busy: boolean;
  /** Asking before a step that can't be taken back: when time is up, and what happens then. */
  confirm?: { id: number; until: number; strict: boolean; enter?: boolean; held?: boolean };
  /** He's listening, whatever else he's doing: anything said now is for George. */
  awake: boolean;
  /** The main window has the user's eyes: the bar isn't needed. */
  watched: boolean;
}

/** The last line or two: the bar is a glance, not a page. */
function tail(text: string): string {
  const clean = text
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/[*_`#>]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  return clean.length > 220 ? "…" + clean.slice(-220) : clean;
}

export function current(): BarState {
  const st = useStore.getState();
  const voice = useVoice.getState();
  const ear = useEar.getState();
  // Being tried out while setting up, he's in the middle of that window already.
  const awake = ((ear.state === "awake" && !ear.problem) || voice.mic === "recording") && (st.settings.onboarded || !document.hasFocus());
  const base = { muted: st.settings.muted, speaking: !!voice.speaking, busy: false, awake, watched: document.hasFocus(), key: "", text: "" };
  const asking = useConfirm.getState().asking;
  if (asking) return { ...base, phase: "confirm", key: `confirm:${asking.id}`, text: asking.what, confirm: { id: asking.id, until: asking.until, strict: asking.strict, enter: asking.enter, held: asking.held } };
  if (voice.mic === "recording") return { ...base, phase: "listening" };
  if (voice.mic === "transcribing") return { ...base, phase: "transcribing" };
  // Something George just did itself: said in the bar, and gone again soon.
  const done = useFlash.getState();
  if (done.text && Date.now() - flashedAt < FLASH_MS) return { ...base, phase: "answer", key: `flash:${done.id}`, text: done.text };
  // Recording what the user does: up until they stop it, whatever else is going on.
  const rec = useRecording.getState();
  if (rec.active) {
    const steps = rec.steps === 1 ? t("1 step") : t("{n} steps", { n: rec.steps });
    return { ...base, phase: "recording", key: "recording", text: `${t("Recording")} · ${steps} · ${elapsed(rec.since)}` };
  }
  const busyId = busyConversation();
  if (busyId) lastBusy = busyId;
  // Once it's over, the answer shown is the one that was being worked on, whichever
  // chat is open. An old chat being opened is nothing to report.
  const conversation = st.conversations.find((c) => c.id === lastBusy);
  const last = conversation?.messages[conversation.messages.length - 1];
  if (!conversation || last?.role !== "assistant") return { ...base, phase: busyId ? "thinking" : "idle", busy: !!busyId };
  // Watching George only counts as watching this if it's the chat that's open.
  const watched = base.watched && st.activeId === conversation.id;
  const text = tail(messageText(last));
  if (busyId) {
    const now = { ...base, watched, busy: true, key: last.id };
    // A step may belong to an earlier answer, when a message was added meanwhile.
    const step = conversation.messages
      .flatMap((m) => m.parts)
      .reverse()
      .find((p): p is ToolPart => p.kind === "tool" && p.status === "running");
    if (step) return { ...now, phase: "working", text: step.detail.split("\n")[0] || step.name };
    // Between steps it's thinking: what it wrote before the last one is old news.
    const writing = last.parts[last.parts.length - 1]?.kind === "text" && text;
    return writing ? { ...now, phase: "answer", text } : { ...now, phase: "thinking" };
  }
  return { ...base, watched, phase: "answer", key: last.id, text: text || (last.error ? t(last.error) : "") };
}

/** The chat an agent is working in: the open one first, else any other. */
export function busyConversation(): string | null {
  const { activeId, running } = useStore.getState();
  return activeId && running[activeId] ? activeId : (Object.keys(running)[0] ?? null);
}
/** The chat last seen at work, which is the one the bar talks about. */
let lastBusy: string | null = null;
export const barConversation = () => lastBusy;

/** Closed by hand: the last answer isn't shown again. Whatever comes next opens it. */
export function closeBar(): void {
  lastBusy = null;
  flashedAt = 0;
}

/** How long the note about a local command stays, and when the last one came. */
const FLASH_MS = 2200;
let flashedAt = 0;

/** Keep the bar's window told of what's going on. */
export function startBar(): () => void {
  let sent = "";
  let frame = 0;
  const send = () => {
    frame = 0;
    const state = current();
    const packed = JSON.stringify(state);
    if (packed === sent) return;
    sent = packed;
    void emit("bar:state", state);
  };
  // Answers stream in word by word: once a frame is as often as it's worth telling.
  const soon = () => {
    if (!frame) frame = requestAnimationFrame(send);
  };
  const offStore = useStore.subscribe(soon);
  const offVoice = useVoice.subscribe(soon);
  const offConfirm = useConfirm.subscribe(soon);
  const offRecording = useRecording.subscribe(soon);
  const offEar = useEar.subscribe(soon);
  const offFlash = useFlash.subscribe(() => {
    flashedAt = Date.now();
    soon();
  });
  window.addEventListener("focus", soon);
  window.addEventListener("blur", soon);
  // A hidden window gets no animation frames; a slow tick keeps the bar honest.
  const tick = setInterval(send, 250);
  return () => {
    offStore();
    offVoice();
    offFlash();
    offRecording();
    offEar();
    offConfirm();
    window.removeEventListener("focus", soon);
    window.removeEventListener("blur", soon);
    clearInterval(tick);
  };
}
