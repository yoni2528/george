import { invoke } from "@tauri-apps/api/core";
import { t } from "../i18n";
import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { modelReady, useStore } from "../store";
import { answerConfirm, approves, beginAnswer, saysNo, saysYes, useConfirm } from "./confirm";
import { flash } from "./local";
import { isOwnVoice, noteSpeech, stopSpeaking, useVoice } from "./voice";

/** Talking to George with no key held. Asleep he waits for "Hey George"; awake, whatever is
 *  said is for him, until it's been quiet for a while. Everything is written down by the
 *  model on this computer, and what isn't for him is forgotten at once. */
export const useEar = create<{ state: "off" | "asleep" | "awake"; hearing: boolean; problem: string }>(() => ({ state: "off", hearing: false, problem: "" }));

/** A conversation is over after this long with nothing said, done or read out. */
const DOZE_MS = 20_000;

const HEY = /^(hey|hi|hay|hello|ok|okay|היי|הי|הייי|הלו|אוקיי|אוקי|שלום)$/;
const NAME = /^(george|georg|georges|jorge|גורג|גורגי|גורגה|גורגא|גורגו|גורגס|גיורג|גיורגי|גיורגה|גאורג|גורז|גורש|גורד|דורג|צורג|צורץ|גורץ|זורז|זורג|ורג)$/;
const BYE =
  /^(thanks|thank you|thats all|thats it|bye|goodbye|go to sleep|stop listening|never mind|תודה|זהו|זה הוא|זה הכל|זה הכול|ביי|להתראות|לילה טוב|לך לישון|תפסיק להקשיב|תפסיק להאזין|אין צורך|לא צריך)( (thanks|george|very much|thats all|for now|תודה|רבה|זהו|זה הוא|זה הכל|זה הכול|גורג|ביי|בינתיים|לך))*$/;
const STOP = /^((לא|רגע|אוקיי|no|ok|hey|היי|george|גורג) )*(stop|stop it|stop that|enough|cancel that|עצור|תעצור|תעצרי|עצרי|די|מספיק|תפסיק|תפסיקי)( (please|now|it|george|רגע|עכשיו|בבקשה|גורג|עם זה|את זה))*$/;
/** What the model writes for a breath or a hum. */
const NOISE = /^(you|uh|um|hmm+|mm+|אה+|אמ+|הממ*|מממ*)?$/;

const bare = (word: string) => word.toLowerCase().replace(/['’׳`"״]/g, "").replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "");
export const plain = (text: string) => text.split(/\s+/).map(bare).filter(Boolean).join(" ");

/** What follows "Hey George" at the start of this, as it was said; null if that isn't there.
 *  A word or two may come first: "so, hey George…". */
export function afterTheName(said: string): string | null {
  const parts = said.trim().split(/\s+/).filter((p) => bare(p));
  for (let i = 0; i < Math.min(parts.length - 1, 4); i++) {
    if (HEY.test(bare(parts[i])) && NAME.test(bare(parts[i + 1]))) return parts.slice(i + 2).join(" ");
  }
  return null;
}

/** In a conversation the name may be said or not. */
function withoutTheName(said: string): string {
  const after = afterTheName(said);
  if (after !== null) return after;
  const parts = said.trim().split(/\s+/);
  return NAME.test(bare(parts[0] ?? "")) ? parts.slice(1).join(" ") : said;
}

/** What something overheard comes to. `text` is the request, without the name. */
export type Made = { as: "nothing" | "wake" | "stop" | "bye" } | { as: "request"; text: string };

/** Whether these words are for George, and what they ask. Asleep, only his name counts. */
export function judge(said: string, awake: boolean): Made {
  const after = afterTheName(said);
  if (!said || (!awake && after === null)) return { as: "nothing" };
  const text = (after ?? withoutTheName(said)).trim();
  const short = plain(text);
  // Only his name: he's listening.
  if (NOISE.test(short)) return { as: after === null ? "nothing" : "wake" };
  if (STOP.test(short)) return { as: "stop" };
  if (BYE.test(short)) return { as: "bye" };
  return { as: "request", text };
}

/** Why this can't be turned on now; empty when it can. */
export function cannotListen(): string {
  const { settings, machine } = useStore.getState();
  if (settings.stt !== "local") return t("It needs transcription on this computer, so that nothing you say around George leaves it.");
  if (!machine) return "";
  if (modelReady({ machine, settings })) return "";
  // A model George runs in itself has nothing else to wait for, and where there's one of
  // those it's the one to get.
  return machine.models.some((m) => m.own) ? t("It needs its model, below.") : t("It needs whisper.cpp and a model, below.");
}

interface Hooks {
  canFinish: () => boolean;
  /** Something said to George, in full. */
  request: (said: string) => void;
  /** Stop everything. Says whether there was anything to stop. */
  stop: () => boolean;
  /** Someone has begun to speak in a conversation: the screen may as well be on its way. */
  began?: () => void;
  /** What's been said so far reads as a whole request. Start on it now; it's dropped if
   *  more is said. Says whether anything was started. */
  ahead?: (said: string, token: number) => Promise<boolean>;
  /** Drop what was started ahead: that one, or with null whatever there is. */
  dropAhead?: (token: number | null) => void;
}

/** The conversation is closed by hand: back to waiting for the name. What's being said or
 *  written down at this moment isn't for George any more either. */
export function endConversation(): void {
  closedAt = Date.now();
  if (useEar.getState().state !== "awake") return;
  useEar.setState({ state: "asleep" });
  void invoke("ear_awake", { on: false });
}
let closedAt = 0;

interface Utterance {
  id: number;
  began: number;
  /** When it was last quiet, and the words up to then. */
  ended: number;
  transcriptMs?: number;
  quiet?: number;
  short?: boolean;
  pauseReason?: string;
  endAt?: number;
  text: Promise<string> | null;
  /** How many times it's gone quiet. */
  pauses?: number;
  /** What the model was asked ahead of the end, and under which number. */
  ahead?: { token: number; text: string };
}

/** Listen until what's returned is called. */
export function listenHandsFree({ request, stop, canFinish, began, ahead, dropAhead }: Hooks): () => void {
  let now: Utterance | null = null;
  let quietFrom = Date.now();
  let over = false;

  const write = (wav: string): Promise<string> => {
    const { sttModel, language } = useStore.getState().settings;
    const spoken = language === "auto" && sttModel === "hebrew" ? "he" : language;
    return invoke<string>("transcribe", { engine: "local", audioB64: wav, language: spoken, apiKey: "", model: sttModel }).catch(() => "");
  };
  const awake = () => useEar.getState().state === "awake";
  const doze = () => {
    if (!awake()) return;
    useEar.setState({ state: "asleep" });
    void invoke("ear_awake", { on: false });
  };
  const wake = () => {
    quietFrom = Date.now();
    if (awake()) return;
    useEar.setState({ state: "awake" });
    void invoke("ear_awake", { on: true });
    if (useStore.getState().settings.chime) void invoke("chime").catch(() => {});
  };

  /** At a pause, before it's known to be the end: what can't wait for that. */
  const soon = (it: Utterance, said: string) => {
    if (over || it.began <= closedAt || !said || isOwnVoice(said)) return;
    if (!awake()) {
      it.pauseReason = "wake";
      if (afterTheName(said) === null) return;
      // His name wakes him, and what follows it in the same breath is a request like any other.
      wake();
    }
    quietFrom = Date.now();
    if (NOISE.test(plain(said))) return;
    if (useConfirm.getState().asking) beginAnswer();
    else if (now !== it) it.pauseReason = "late";
    else {
      const made = judge(said, true);
      if (made.as !== "request") it.pauseReason = "other";
      else if (byKey() || useVoice.getState().speaking || !canFinish()) it.pauseReason = "busy";
      else {
        // The shorter wait for the end, for any request: 220 ms on each was worth more to
        // the user than the odd sentence cut at a thought.
        const shorter = () => {
          it.pauseReason = "requested";
          void invoke("ear_short_command", { id: it.id }).catch(() => { it.pauseReason = "unavailable"; });
        };
        if (!ahead) shorter();
        else {
          // One for the model is asked of it now. By the time it has an answer the silence
          // will have shown whether that was all, so nothing waits on the silence and the
          // longer one is kept, which cuts into fewer sentences. What's done here with no
          // model has only the silence to wait for, and gets the shorter.
          const token = Date.now();
          const pause = it.pauses;
          it.ahead = { token, text: made.text };
          it.pauseReason = "ahead";
          void ahead(made.text, token).catch(() => false).then((started) => {
            if (started) return;
            if (it.ahead?.token === token) it.ahead = undefined;
            if (now === it && it.pauses === pause && it.text !== null) shorter();
          });
        }
      }
    }
    // Talked over: he lets the user speak, as a person would.
    if (useVoice.getState().speaking) stopSpeaking();
  };

  const heard = async (it: Utterance, said: string) => {
    // Asked ahead at the last pause: taken up below if this is that request to the word,
    // and dropped on every other way out.
    const kept = it.ahead;
    it.ahead = undefined;
    let used = false;
    try {
      used = await heardWhole(it, said, kept?.text);
    } finally {
      if (kept && !used) dropAhead?.(kept.token);
    }
  };

  /** Says whether it was sent on as a request in these very words. */
  const heardWhole = async (it: Utterance, said: string, asked?: string): Promise<boolean> => {
    if (over || it.began <= closedAt || !said || isOwnVoice(said)) return false;
    // A question is up: agreeing to it needs no name first, whoever it was asked by.
    const question = useConfirm.getState().asking;
    if (question && !awake() && approves(withoutTheName(said))) return void answerConfirm(question.id, true), false;
    const made = judge(said, awake());
    if (made.as === "nothing") return false;
    wake();
    if (made.as === "wake") return false;
    const words = made.as === "request" ? made.text : withoutTheName(said);
    const asking = useConfirm.getState().asking;
    if (asking) {
      // Anyone in the room may be talking, and only a plain answer is taken for one. For
      // money and deletions a "yes" in passing isn't enough: it takes "I approve".
      if (saysNo(words)) answerConfirm(asking.id, false);
      else if (approves(words)) answerConfirm(asking.id, true);
      else if (saysYes(words)) asking.strict ? flash(/[א-ת]/.test(words) ? "תגיד ״אני מאשר״, או תלחץ Enter" : t("Say “I approve”, or press Return")) : answerConfirm(asking.id, true);
      return false;
    }
    if (made.as === "stop") {
      stop();
      return false;
    }
    if (made.as === "bye") {
      stopSpeaking();
      doze();
      return false;
    }
    stopSpeaking();
    await noteSpeech({
      downAt: it.began, upAt: it.ended, textAt: Date.now(), early: true,
      quietMs: it.quiet, short: it.short, pauseReason: it.short ? "short" : it.pauseReason ?? "noPreview", transcriptMs: it.transcriptMs, endAt: it.endAt,
    });
    if (over || it.began <= closedAt) return false;
    request(words);
    return words === asked;
  };

  // While a key is held, that's how George is being talked to.
  const byKey = () => useVoice.getState().mic !== "idle";
  const offs = [
    listen<{ id: number }>("ear:start", ({ payload }) => {
      if (byKey()) return;
      now = { id: payload.id, began: Date.now(), ended: 0, text: null };
      useEar.setState({ hearing: true, problem: "" });
      // Not for his own voice read out loud, which the microphone hears too.
      if (awake() && canFinish() && !useConfirm.getState().asking && !useVoice.getState().speaking) began?.();
    }),
    listen<{ id: number; wav: string }>("ear:pause", ({ payload }) => {
      if (now?.id !== payload.id) return;
      const it = now;
      it.ended = Date.now();
      it.pauses = (it.pauses ?? 0) + 1;
      const text = write(payload.wav).then((said) => {
        if (it.text === text) it.transcriptMs = Date.now() - it.ended;
        return said;
      });
      it.text = text;
      void text.then((said) => it.text === text && soon(it, said.trim()));
    }),
    listen<{ id: number }>("ear:more", ({ payload }) => {
      if (now?.id === payload.id) {
        now.text = null;
        now.transcriptMs = undefined;
        now.pauseReason = "resumed";
        if (now.ahead) dropAhead?.(now.ahead.token);
        now.ahead = undefined;
      }
    }),
    listen<{ id: number; wav: string | null; quiet: number; short: boolean }>("ear:end", ({ payload }) => {
      useEar.setState({ hearing: false });
      if (now?.id !== payload.id) return;
      const it = now;
      now = null;
      it.endAt = Date.now();
      it.quiet = payload.quiet;
      it.short = payload.short;
      if (payload.wav) {
        it.ended = Date.now();
        it.text = write(payload.wav);
      }
      if (byKey() || !it.text) {
        if (it.ahead) dropAhead?.(it.ahead.token);
        return;
      }
      void it.text.then((said) => heard(it, said.trim()));
    }),
    listen("ear:nothing", () => {
      now = null;
      useEar.setState({ hearing: false });
    }),
    listen<string>("ear:problem", ({ payload }) => useEar.setState({ problem: payload })),
  ];
  // A key pressed in the middle of a sentence takes over from here.
  const offKey = useVoice.subscribe((v) => {
    if (v.mic !== "idle") {
      if (now?.ahead) dropAhead?.(now.ahead.token);
      now = null;
      quietFrom = Date.now();
    }
  });
  const clock = setInterval(() => {
    const busy = Object.keys(useStore.getState().running).length > 0 || !!useVoice.getState().speaking || byKey() || !!useConfirm.getState().asking || useEar.getState().hearing;
    if (busy) quietFrom = Date.now();
    else if (Date.now() - quietFrom > DOZE_MS) doze();
  }, 500);

  useEar.setState({ state: "asleep", hearing: false, problem: "" });
  const { settings, machine } = useStore.getState();
  const loaded = invoke("whisper_start", { id: settings.sttModel });
  // A model George runs in itself takes a while to load the first time, on some PCs a
  // quarter of a minute. He listens meanwhile: what's said then is written down as soon
  // as it has loaded, rather than not heard at all.
  const own = !!machine?.models.find((m) => m.id === settings.sttModel)?.own;
  void (own ? Promise.resolve() : loaded).then(() => (over ? undefined : invoke("ear_start"))).catch((e) => useEar.setState({ problem: String(e) }));
  if (own) loaded.catch((e) => useEar.setState({ problem: String(e) }));

  return () => {
    over = true;
    dropAhead?.(null);
    clearInterval(clock);
    offKey();
    offs.forEach((off) => void off.then((f) => f()));
    void invoke("ear_stop");
    useEar.setState({ state: "off", hearing: false });
  };
}
