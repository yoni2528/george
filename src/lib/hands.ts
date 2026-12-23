import { invoke } from "@tauri-apps/api/core";
import { t } from "../i18n";
import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { modelReady, useStore } from "../store";
import { answerConfirm, approves, beginAnswer, goOnAsking, replyTo, useConfirm } from "./confirm";
import { firstStep, flash, matchLocal, namedRequest, NEXT, sameRequest, shortCommand, unsureLocal } from "./local";
import { isOwnVoice, noteSpeech, stopSpeaking, useVoice } from "./voice";

/** Talking to George with no key held. Asleep he waits for "Hey George"; awake, whatever is
 *  said is for him, until it's been quiet for a while. Everything is written down by the
 *  model on this computer, and what isn't for him is forgotten at once. */
export const useEar = create<{ state: "off" | "asleep" | "awake"; hearing: boolean; problem: string }>(() => ({ state: "off", hearing: false, problem: "" }));

/** A conversation is over after this long with nothing said, done or read out: one of
 *  these, in seconds, chosen in Settings. All that while, whatever is heard is a request. */
export const REPLY_WAITS = [10, 20, 30, 60, 120, 300];
/** The one chosen, and twenty seconds where what's saved isn't one of them. */
export const replyWait = (saved: unknown = useStore.getState().settings.replyWait): number => (REPLY_WAITS.includes(saved as number) ? (saved as number) : 20);
/** One of those times in words: "20 seconds", "2 minutes". */
export const waitInWords = (seconds: number): string => (seconds < 60 ? t("{n} seconds", { n: seconds }) : seconds === 60 ? t("1 minute") : t("{n} minutes", { n: seconds / 60 }));

const HEY = /^(hey|hi|hay|hello|ok|okay|היי|הי|הייי|הלו|אוקיי|אוקי|שלום)$/;
const NAME = /^(george|georg|georges|jorge|גורג|גורגי|גורגה|גורגא|גורגו|גורגס|גיורג|גיורגי|גיורגה|גאורג|גורז|גורש|גורד|דורג|צורג|צורץ|גורץ|זורז|זורג|ורג)$/;
const BYE =
  /^(thanks|thank you|thats all|thats it|bye|goodbye|go to sleep|stop listening|never mind|תודה|זהו|זה הוא|זה הכל|זה הכול|ביי|להתראות|לילה טוב|לך לישון|תפסיק להקשיב|תפסיק להאזין|אין צורך|לא צריך)( (thanks|george|very much|thats all|for now|תודה|רבה|זהו|זה הוא|זה הכל|זה הכול|גורג|ביי|בינתיים|לך))*$/;
const STOP = /^((לא|רגע|אוקיי|no|ok|hey|היי|george|גורג) )*(stop|stop it|stop that|enough|cancel that|עצור|תעצור|תעצרי|עצרי|די|מספיק|תפסיק|תפסיקי)( (please|now|it|george|רגע|עכשיו|בבקשה|גורג|עם זה|את זה))*$/;
/** How long it's been quiet when a pause is told of, in a conversation: `PAUSE_AWAKE_MS` in `ear.rs`. */
const PAUSE_MS = 200;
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
  /** A simple command that harms nothing if there's more to the sentence, such as opening an
   *  app: done at the first pause, without waiting to see whether that was all. Says whether
   *  it was done. */
  reflex?: (said: string) => Promise<boolean>;
  /** Whether what's asked for by its name is on the screen, and it's clear which it is. */
  there?: (said: string) => Promise<boolean>;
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
  /** The last moment of quiet, by its number, and the words up to it. */
  hush?: { number: number; text: Promise<string> };
  /** What was done at a pause already, and at which. */
  did?: { text: string; pause?: number; done: Promise<boolean>; ok?: boolean; /** Only the start of what was asked. */ part?: boolean };
}

/** Listen until what's returned is called. */
export function listenHandsFree({ request, reflex, there, stop, canFinish, began, ahead, dropAhead }: Hooks): () => void {
  let now: Utterance | null = null;
  /** How many are over and still being written down. */
  let unread = 0;
  /** The clock of the question that's up was stopped for what's being said. */
  let held = false;
  /** They said to wait: it isn't to go by itself any more, whatever else is heard. */
  let toWait = false;
  let quietFrom = Date.now();
  let over = false;

  const how = () => {
    const { sttModel, language } = useStore.getState().settings;
    return { language: language === "auto" && sttModel === "hebrew" ? "he" : language, model: sttModel };
  };
  const write = (wav: string): Promise<string> => invoke<string>("transcribe", { engine: "local", audioB64: wav, apiKey: "", ...how() }).catch(() => "");
  /** The words up to a moment of quiet. First quickly: if that's already a command that can
   *  be done at the pause, it's all that's needed. Otherwise once more, in full. */
  const writeEarly = async (id: number, hush: number): Promise<string> => {
    const words = (quick: boolean) => invoke<string>("ear_text", { id, hush, quick, ...how() }).catch(() => "");
    const first = reflex ? (await words(true)).trim() : "";
    const asked = withoutTheName(first);
    if (first && shortCommand(asked)) return first;
    const full = words(false);
    return first && there && namedRequest(asked) && (await there(asked)) ? first : full;
  };
  const awake = () => useEar.getState().state === "awake";
  const namesReady = () => there && void invoke("names_ready").catch(() => {});
  const doze = () => {
    if (!awake()) return;
    useEar.setState({ state: "asleep" });
    void invoke("ear_awake", { on: false });
  };
  const wake = () => {
    quietFrom = Date.now();
    if (awake()) return;
    useEar.setState({ state: "awake" });
    namesReady();
    void invoke("ear_awake", { on: true });
    if (useStore.getState().settings.chime) void invoke("chime").catch(() => {});
  };

  const hold = () => {
    held = beginAnswer() !== null;
  };
  /** It wasn't an answer, or wasn't for George. */
  const letGo = () => {
    if (held && !toWait) goOnAsking();
    held = false;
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
    if (useConfirm.getState().asking) hold();
    else if (now !== it) it.pauseReason = "late";
    else {
      const made = judge(said, true);
      if (made.as !== "request") it.pauseReason = "other";
      else if (byKey() || useVoice.getState().speaking || !canFinish()) it.pauseReason = "busy";
      else if (reflex && !it.did && shortCommand(made.text)) {
        atOnce(it, made.text);
        void invoke("ear_short_command", { id: it.id }).catch(() => {});
      } else {
        const step = reflex && there && !it.did ? firstStep(made.text) ?? (namedRequest(made.text) && { go: made.text, rest: "" }) : null;
        if (!step) toModel(it, made.text);
        else {
          const still = stillAt(it);
          it.pauseReason = "looking";
          void (shortCommand(step.go) ? Promise.resolve(true) : there!(step.go).catch(() => false)).then((found) => {
            if (!still() || it.did) return;
            if (!found) return toModel(it, made.text);
            atOnce(it, step.go, !!step.rest);
            // What's to be done there is asked once the sentence is over: by then the
            // place it's about is on the screen.
            if (step.rest) return;
            void invoke("ear_short_command", { id: it.id }).catch(() => {});
            void it.did!.done.then((ok) => ok || !still() || toModel(it, made.text));
          });
        }
      }
    }
    // Talked over: he lets the user speak, as a person would.
    if (useVoice.getState().speaking) stopSpeaking();
  };

  /** Whether it's still the same moment of quiet. */
  const stillAt = (it: Utterance) => {
    const pause = it.pauses;
    return () => !over && now === it && it.pauses === pause && it.text !== null;
  };

  /** Done now, at the pause. `part`: more was asked than this. */
  const atOnce = (it: Utterance, words: string, part = false) => {
    it.pauseReason = "reflex";
    const did: NonNullable<Utterance["did"]> = { text: words, pause: it.pauses, part, done: doNow(it, words) };
    it.did = did;
    void did.done.then((ok) => (did.ok = ok));
  };

  /** Asked of the model at a pause, ahead of the end. */
  const toModel = (it: Utterance, said: string) => {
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
      const still = stillAt(it);
      const words = left(it, said);
      // It may be an app after all, which has only the silence to wait for.
      const local = matchLocal(said, "any");
      const either = local?.kind === "open" && unsureLocal(local);
      it.ahead = { token, text: words };
      it.pauseReason = "ahead";
      void ahead(words, token).catch(() => false).then((started) => {
        if (!started && it.ahead?.token === token) it.ahead = undefined;
        if ((!started || either) && still()) shorter();
      });
    }
  };

  /** What's left to ask when the start of it has been done: a second scroll or step would go
   *  twice as far, and a second press may undo the first. An app opened twice is only open. */
  const left = (it: Utterance, said: string): string => {
    if (!it.did) return said;
    const kind = matchLocal(it.did.text, "any")?.kind;
    const twice = kind === "scroll" || kind === "tab" || kind === "keys";
    if (!twice && !(it.did.ok && !shortCommand(it.did.text))) return said;
    const [done, all] = [plain(it.did.text).split(" "), said.trim().split(/\s+/)];
    if (!done.every((word, i) => bare(all[i] ?? "") === word)) return said;
    const rest = all.slice(done.length).join(" ");
    // "Go to customers… of Flashy" is one thing: only what comes next is what's left.
    return rest && (twice || NEXT.test(rest)) ? rest : said;
  };

  const doNow = async (it: Utterance, words: string): Promise<boolean> => {
    // Timed from the last sound, as everything is: this much of the quiet has gone by.
    const now = Date.now();
    await noteSpeech({ downAt: it.began, upAt: it.ended, textAt: now, early: true, quietMs: it.quiet ?? PAUSE_MS, short: true, pauseReason: "reflex", transcriptMs: it.transcriptMs, endAt: it.ended });
    return !!(await reflex?.(words).catch(() => false));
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
      unread--;
      // Someone may have begun again since: it's held for them now.
      if (!now) letGo();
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
    let words = made.as === "request" ? made.text : withoutTheName(said);
    const asking = useConfirm.getState().asking;
    if (asking) {
      // For money and deletions a "yes" in passing isn't enough: it takes "I approve".
      // Anything that's neither yes nor no is what to change or add first. Anyone in the room
      // may be talking: then the work that asked sees it isn't about this, and asks again.
      const reply = replyTo(words);
      if (made.as === "stop") {
        stop();
        answerConfirm(asking.id, false);
      } else if (reply === "no") answerConfirm(asking.id, false);
      else if (reply === "approve" || (reply === "yes" && !asking.strict)) answerConfirm(asking.id, true);
      else if (reply === "yes") return flash(/[א-ת]/.test(words) ? "תגיד ״אני מאשר״, או תלחץ Enter" : t("Say “I approve”, or press Return")), false;
      else if (reply === "more" && made.as === "request") {
        stopSpeaking();
        await noteSpeech({ downAt: it.began, upAt: it.ended, textAt: Date.now(), early: true, quietMs: it.quiet, short: it.short, pauseReason: "question", transcriptMs: it.transcriptMs, endAt: it.endAt });
        if (over || it.began <= closedAt) return false;
        request(words);
      } else if (reply === "wait") toWait = true;
      else return false;
      // Answered: there's no clock to go on.
      held = false;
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
    if (it.did && (await it.did.done)) {
      // That was all of it; or it was said again in other words, and doing it twice is too much.
      if ((it.did.pause === it.pauses && !it.did.part) || sameRequest(it.did.text, words)) return false;
      words = left(it, words);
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
      // From the first sound: a message that goes by itself isn't to go while the user is
      // still saying what's wrong with it.
      if (awake() && useConfirm.getState().asking) hold();
      // Not for his own voice read out loud, which the microphone hears too.
      if (awake() && canFinish() && !useConfirm.getState().asking && !useVoice.getState().speaking) began?.();
      if (awake()) namesReady();
    }),
    listen<{ id: number; hush: number }>("ear:hush", ({ payload }) => {
      if (now?.id !== payload.id || byKey()) return;
      now.hush = { number: payload.hush, text: writeEarly(payload.id, payload.hush) };
    }),
    listen<{ id: number; hush?: number; wav: string }>("ear:pause", ({ payload }) => {
      if (now?.id !== payload.id) return;
      const it = now;
      it.ended = Date.now();
      it.pauses = (it.pauses ?? 0) + 1;
      // Being written down since the quiet began. Whatever became of that, the sound is here.
      const early = payload.hush && it.hush?.number === payload.hush ? it.hush.text : Promise.resolve("");
      const text = early.then((said) => said || write(payload.wav)).then((said) => {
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
        if (!byKey()) letGo();
        return;
      }
      unread++;
      void it.text.then((said) => heard(it, said.trim()));
    }),
    listen("ear:nothing", () => {
      now = null;
      useEar.setState({ hearing: false });
      if (!unread && !byKey()) letGo();
    }),
    listen<string>("ear:problem", ({ payload }) => useEar.setState({ problem: payload })),
  ];
  // A question that comes up while something is being said, or written down, may be just
  // what that's about.
  let asked: number | undefined;
  const offAsking = useConfirm.subscribe(({ asking }) => {
    if (asking?.id === asked) return;
    asked = asking?.id;
    held = toWait = false;
    if (asking && awake() && !byKey() && (now || unread)) hold();
  });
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
    else if (Date.now() - quietFrom > replyWait() * 1000) doze();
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
    offAsking();
    offs.forEach((off) => void off.then((f) => f()));
    void invoke("ear_stop");
    useEar.setState({ state: "off", hearing: false });
  };
}
