import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { modelReady, useStore } from "../store";
import { t } from "../i18n";
import type { Speech } from "./timing";

/** What the user was looking at when they began to speak. */
export interface FrontContext {
  app: string;
  window: string;
  selected: string;
  focused: string;
}
const NOWHERE: FrontContext = { app: "", window: "", selected: "", focused: "" };

/** Read when listening began; empty when George itself was in front. A request spoken
 *  from another app is about that app. */
let heardIn: FrontContext = NOWHERE;
export const spokenFrom = () => heardIn.app;
export const spokenContext = () => heardIn;

/** When the latest hold of the talk key began, ended and was understood. */
let speechNow: Speech | undefined;
export const currentSpeech = () => speechNow;

/** For what's said with no key held: when it was, and what was in front meanwhile. */
export async function noteSpeech(speech: Speech): Promise<void> {
  speechNow = speech;
  heardIn = document.hasFocus() ? NOWHERE : await invoke<FrontContext>("front_context").catch(() => NOWHERE);
}

/** A transcript begun while still listening, during a pause: if nothing more is said
 *  before the key is let go, it's already done and nothing waits for it. */
let early: { text: Promise<string>; quietSince: number } | null = null;
let watcher: ReturnType<typeof setInterval> | undefined;
/** Told what's been heard so far at each pause, while the user is still holding the
 *  key: whoever listens can get the agent started before the sentence is over. */
let onHeardSoFar: ((text: string, settled: boolean) => void) | null = null;
/** `settled` is true at a pause, when what was heard is unlikely to change; while
 *  the user is mid-word the last of it may still be revised. */
export function listenForPartials(handler: ((text: string, settled: boolean) => void) | null): void {
  onHeardSoFar = handler;
}
/** Each recording has a number, so a partial that arrives late knows it's stale. */
let take = 0;

/** How long a silence counts as a pause. */
const PAUSE_MS = 330;
/** While speaking, how often what's been said so far is transcribed. */
const RUNNING_MS = 450;

/** For the log: why a recording did or didn't get a head start. */
const diary = (line: string) => void invoke("log_line", { line: `voice: ${line}` }).catch(() => {});

export function transcribeNow(audio: string): Promise<string> {
  const { stt, sttModel, language, geminiKey } = useStore.getState().settings;
  // The Hebrew model has nothing to detect: telling it so skips a pass over the audio.
  const spoken = language === "auto" && stt === "local" && sttModel === "hebrew" ? "he" : language;
  return invoke<string>("transcribe", { engine: stt, audioB64: audio, language: spoken, apiKey: geminiKey, model: sttModel });
}

/** While recording, notice a pause after speech and start on the transcript then. */
function watchForPause(): void {
  clearInterval(watcher);
  early = null;
  const mine = ++take;
  // Only the local model: it costs nothing to ask twice, and it's on this Mac.
  if (useStore.getState().settings.stt !== "local") return;
  let spoke = false;
  let quietAt = 0;
  // Microphones differ a great deal in how loud they are, so "speech" and "quiet"
  // are judged against this recording's own background and its own loudest moment.
  let floor = Infinity;
  let peak = 0;
  let pauses = 0;
  // A running transcript while the user talks, so the agent needn't wait for a pause.
  let lastRunning = Date.now();
  let transcribing = false;
  const running = () => {
    if (transcribing || !onHeardSoFar) return;
    transcribing = true;
    lastRunning = Date.now();
    void invoke<string>("record_snapshot")
      .then(transcribeNow)
      .then((heard) => {
        if (heard.trim() && take === mine && useVoice.getState().mic === "recording") onHeardSoFar?.(heard.trim(), false);
      })
      .catch(() => {})
      .finally(() => {
        transcribing = false;
      });
  };
  watcher = setInterval(async () => {
    if (useVoice.getState().mic !== "recording" || take !== mine) {
      if (take === mine + 1) diary(`floor ${floor.toFixed(4)} peak ${peak.toFixed(4)} pauses ${pauses}`);
      return clearInterval(watcher);
    }
    const { level } = await invoke<{ level: number }>("record_spectrum").catch(() => ({ level: 0 }));
    if (level <= 0) return;
    const now = Date.now();
    floor = Math.min(floor, level);
    peak = Math.max(peak, level);
    // Speech stands well clear of the background; a pause falls most of the way back.
    const loud = level > floor * 3 + 0.002 && level > peak * 0.25;
    const quiet = level < Math.max(floor * 2 + 0.0015, peak * 0.12);
    if (loud) {
      spoke = true;
      quietAt = 0;
      // More was said: the early transcript is of half a sentence.
      early = null;
      if (now - lastRunning > RUNNING_MS) running();
      return;
    }
    if (!spoke || !quiet) return;
    if (!quietAt) quietAt = now;
    if (early || now - quietAt < PAUSE_MS) return;
    pauses++;
    const quietSince = quietAt;
    const text = invoke<string>("record_snapshot")
      .then(transcribeNow)
      .catch(() => "");
    early = { text, quietSince };
    // Still holding the key when it's ready: that much of the request can go ahead.
    void text.then((heard) => {
      const still = take === mine && useVoice.getState().mic === "recording";
      diary(`at a pause heard ${heard.trim().split(/\s+/).filter(Boolean).length} words, ${still ? "still listening" : "already let go"}`);
      if (heard.trim() && still) onHeardSoFar?.(heard.trim(), true);
    });
  }, 70);
}

interface VoiceState {
  /** idle · recording · transcribing */
  mic: "idle" | "recording" | "transcribing";
  /** The message being read aloud, if any. */
  speaking: string | null;
  error: string;
}

export const useVoice = create<VoiceState>(() => ({ mic: "idle", speaking: null, error: "" }));

/** Whether there's a way to transcribe set up. */
export function canListen(): boolean {
  const { stt, geminiKey } = useStore.getState().settings;
  if (stt === "gemini") return !!geminiKey.trim();
  if (stt === "local") return modelReady(useStore.getState());
  return false;
}

/** What's missing when `canListen` says no, in words for the bar. */
export function whyNotListening(): string {
  const { stt } = useStore.getState().settings;
  if (stt === "off") return t("Listening is off. Turn it on in Settings, Listening.");
  if (stt === "gemini") return t("Listening needs a Gemini API key. Add one in Settings, Listening.");
  return t("Listening isn't ready yet: its model is missing. Finish it in Settings, Listening.");
}

/** Load the local model ahead of time, so the first words don't wait for it. */
export function warmUpWhisper(): void {
  const { stt, sttModel } = useStore.getState().settings;
  if (stt === "local" && canListen()) void invoke("whisper_start", { id: sttModel }).catch(() => {});
}

/** The key came up while the microphone was still opening: it's closed again at once. */
let opening = false;
let letGo = false;

export async function startListening(): Promise<void> {
  if (useVoice.getState().mic !== "idle" || opening) return;
  opening = true;
  letGo = false;
  stopSpeaking();
  speechNow = { downAt: Date.now() };
  try {
    // Asked before the microphone opens, while the other app is still in front.
    heardIn = document.hasFocus() ? NOWHERE : await invoke<FrontContext>("front_context").catch(() => NOWHERE);
    await invoke("record_start", { deviceName: null });
    if (letGo) {
      void invoke("record_cancel").catch(() => {});
      return;
    }
    useVoice.setState({ mic: "recording", error: "" });
    warmUpWhisper();
    watchForPause();
  } catch (e) {
    useVoice.setState({ mic: "idle", error: String(e) });
  } finally {
    opening = false;
  }
}

/** Stop recording and return what was said; empty if nothing usable. */
export async function finishListening(): Promise<string> {
  letGo = true;
  if (useVoice.getState().mic !== "recording") return "";
  useVoice.setState({ mic: "transcribing" });
  const timing = speechNow;
  if (timing) timing.upAt = Date.now();
  clearInterval(watcher);
  take++;
  const { stt, sttModel } = useStore.getState().settings;
  const ready = early;
  early = null;
  try {
    const audio = await invoke<string>("record_stop");
    // Nothing was said after the pause: the transcript begun then is the whole of it.
    const head = ready ? (await ready.text).trim() : "";
    if (head) {
      if (timing) Object.assign(timing, { textAt: Date.now(), early: true });
      useVoice.setState({ mic: "idle" });
      return head;
    }
    if (stt === "local") await invoke("whisper_start", { id: sttModel });
    const text = await transcribeNow(audio);
    if (timing) timing.textAt = Date.now();
    useVoice.setState({ mic: "idle" });
    return text.trim();
  } catch (e) {
    useVoice.setState({ mic: "idle", error: String(e) });
    return "";
  }
}

export function cancelListening(): void {
  letGo = true;
  clearInterval(watcher);
  early = null;
  take++;
  if (useVoice.getState().mic === "recording") void invoke("record_cancel").catch(() => {});
  useVoice.setState({ mic: "idle" });
}

/** Markdown read aloud sounds like punctuation soup: keep the words. */
export function speakable(text: string): string {
  return text
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/`([^`]*)`/g, "$1")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/^\s{0,3}(#{1,6}|[-*+]|\d+\.|>)\s+/gm, "")
    .replace(/[*_~|]/g, "")
    .replace(/\s+\n/g, "\n")
    .trim();
}

/** Sentences, gathered into pieces big enough to sound natural and small enough
 *  that the first one is ready quickly. */
function pieces(text: string): string[] {
  const sentences = text.match(/[^.!?\n]+[.!?]*\s*/g) ?? [text];
  const out: string[] = [];
  for (const sentence of sentences) {
    const last = out[out.length - 1];
    // The first piece stays one sentence, so speech starts as soon as it can.
    if (last !== undefined && out.length > 1 && last.length + sentence.length < 220) out[out.length - 1] = last + sentence;
    else out.push(sentence);
  }
  return out.map((p) => p.trim()).filter(Boolean);
}

/** Counts every stop; a line waiting to be said from before a stop is dropped. */
let speech = 0;
/** What's waiting to be said, in order. */
let lines: { id: string; text: string; voice: string }[] = [];
let saying = false;

/** What George said aloud lately, and until when it may still be in the air. */
let saidAloud: { words: string[]; until: number }[] = [];
const plainWords = (text: string) => text.toLowerCase().replace(/['’׳"״]/g, "").split(/[^\p{L}\p{N}]+/u).filter(Boolean);

/** Whether what the microphone heard is George's own voice from the speakers, rather than
 *  someone talking to him. */
export function isOwnVoice(heard: string): boolean {
  const now = Date.now();
  saidAloud = saidAloud.filter((s) => s.until > now);
  return echoes(heard, saidAloud.flatMap((s) => s.words));
}

/** Whether most of what was heard is in what was said. */
function echoes(heard: string, said: string[]): boolean {
  const among = new Set(said);
  const words = plainWords(heard);
  return among.size > 0 && words.length > 0 && words.filter((w) => among.has(w)).length / words.length >= 0.55;
}
export const isEchoOf = (heard: string, said: string) => echoes(heard, plainWords(said));

/** What was heard without the words George was saying at the time, in the order heard. Over
 *  a phone's loudspeaker the two come in together. */
export function besides(heard: string, said: string): string {
  const his = new Set(plainWords(said));
  return heard
    .split(/\s+/)
    .filter((word) => {
      const plain = plainWords(word);
      return plain.length > 0 && !plain.every((w) => his.has(w));
    })
    .join(" ");
}

/** Say what's waiting, one line after another. */
async function sayLines(): Promise<void> {
  if (saying) return;
  saying = true;
  const mine = speech;
  while (lines.length && speech === mine) {
    const line = lines.shift()!;
    useVoice.setState({ speaking: line.id });
    const aloud = { words: plainWords(line.text), until: Infinity };
    saidAloud.push(aloud);
    try {
      await invoke("tts_speak", { text: line.text, voice: line.voice, rate: 0 });
    } catch {
      lines = []; // nothing to say about a voice that wouldn't start
    }
    // It's heard, and written down, a little after it was said.
    aloud.until = Date.now() + 2500;
  }
  saying = false;
  // Lines added by a newer request while this one was winding down.
  if (lines.length) return void sayLines();
  if (speech === mine) useVoice.setState({ speaking: null });
}

/** Whether this message is being read out, or about to be. */
export const isBeingSaid = (messageId: string) => useVoice.getState().speaking === messageId || lines.some((l) => l.id === messageId);

/** Add to what's being said, without cutting it off: an answer read out as it's
 *  written arrives a sentence at a time. */
export function sayMore(text: string, messageId: string): void {
  const voice = useStore.getState().settings.voice;
  const words = speakable(text);
  if (!voice || !words) return;
  lines.push({ id: messageId, text: words, voice });
  void sayLines();
}

/** Say this now, in place of whatever was being said. */
export async function speak(text: string, messageId: string, voice?: string): Promise<void> {
  const chosen = voice ?? useStore.getState().settings.voice;
  const words = speakable(text);
  if (!chosen || !words) return;
  stopSpeaking();
  // A generated voice takes longer the more it's given: piece by piece, the first
  // words come out while the rest is still being made.
  lines = (chosen.startsWith("blue:") ? pieces(words) : [words]).map((piece) => ({ id: messageId, text: piece, voice: chosen }));
  useVoice.setState({ speaking: messageId });
  await sayLines();
}

export function stopSpeaking(): void {
  speech++;
  lines = [];
  // Always told, even with nothing marked as playing: a voice may still be on its way.
  void invoke("tts_stop").catch(() => {});
  useVoice.setState({ speaking: null });
}
