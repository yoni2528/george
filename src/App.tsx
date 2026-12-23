import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { modelReady, usesLive, useStore } from "./store";
import { answerConfirm, beginAnswer, followConfirm, replyTo, useConfirm } from "./lib/confirm";
import { Onboarding } from "./components/Onboarding";
import { Sidebar } from "./components/Sidebar";
import { Chat } from "./components/Chat";
import { Settings } from "./components/Settings";
import { Tour } from "./components/Tour";
import { refreshMachine } from "./components/SetupPanels";
import { liveArgs, liveSession, sendMessage } from "./lib/chat";
import { WINDOWS } from "./lib/system";
import { canListen, cancelListening, finishListening, startListening, stopSpeaking, useVoice, warmUpWhisper, whyNotListening } from "./lib/voice";
import { stopTurn } from "./lib/chat";
import { busyConversation, closeBar, barConversation, startBar } from "./lib/bar";
import { followPhones, phoneTarget } from "./lib/phone";
import { explicitFact, memoryCommand } from "./lib/memory";
import { shortcutRequest } from "./lib/navigation";
import { flash, goesOn, matchLocal, namedThere, tryLocal, unsureLocal } from "./lib/local";
import { followRecording, recordingCommand, refreshRoutines, stopRecording, tryRecording, useRecording } from "./lib/recording";
import { endConversation, listenHandsFree } from "./lib/hands";
import { noteSound } from "./lib/timing";
import { heardInTrial, useTrial } from "./lib/trial";
import { currentSpeech, listenForPartials, spokenContext, spokenFrom, type FrontContext } from "./lib/voice";
import { language, t, useLanguage } from "./i18n";

/** The sound that says "heard you", the moment the key is let go. */
function chimeHeard(): void {
  if (useStore.getState().settings.chime && useVoice.getState().mic === "recording") void invoke("chime").catch(() => {});
}

/** The words of the request already handed to the agent while it was being spoken. */
let handedOver: string[] = [];
/** Whether what's being recorded is a request for the agent. Dictation into a text
 *  field is not, and must never reach it half-said. */
let forAgent = false;
/** The question in the bar that's being answered aloud, if that's what this is. */
let answering: number | null = null;

/** Start listening, for the agent or for plain dictation. */
function listen_(request: boolean): void {
  handedOver = [];
  heardBefore = [];
  // While showing George something, speech explains it and goes in the recording.
  // An answer to a question in the bar isn't a request either.
  answering = request ? beginAnswer() : null;
  forAgent = request && !useRecording.getState().active && answering === null;
  if (forAgent) {
    glanceNow();
    void invoke("names_ready").catch(() => {});
  }
  void startListening();
}
const words = (text: string) => text.toLowerCase().replace(/[.,!?;:"'“”״׳]+/g, " ").split(/\s+/).filter(Boolean);

/** The running transcript last time, to tell which words have stopped changing. */
let heardBefore: string[] = [];

/** The first `count` words of `text`, as they were written. */
function firstWords(text: string, count: number): string {
  const parts = text.trim().split(/\s+/);
  let seen = 0;
  let at = 0;
  while (at < parts.length && seen < count) seen += words(parts[at++]).length;
  return parts.slice(0, at).join(" ");
}

/** Heard so far, with the key still held: give the agent what's certain, so it's
 *  already working by the time the sentence ends. At a pause all of it is certain;
 *  mid-speech only the words that came out the same twice running, bar the last. */
function heardSoFar(heardNow: string, settled: boolean): void {
  const now = words(heardNow);
  let certain = now.length;
  if (!settled) {
    let same = 0;
    while (same < now.length && same < heardBefore.length && now[same] === heardBefore[same]) same++;
    certain = Math.max(0, same - 1);
  }
  heardBefore = now;
  const heard = firstWords(heardNow, certain);
  const say = (why: string) => void invoke("log_line", { line: `head start: ${why}` }).catch(() => {});
  if (!forAgent || !useStore.getState().settings.headStart) return say("off, or not a request for the agent");
  // The phone's user may have to allow it, and should see all of what that is.
  if (phoneTarget()) return settled ? say("for the phone, kept for the end") : undefined;
  const all = words(heard);
  // Too little to act on, or something George does itself once the sentence is over.
  if (all.length < 4) return settled ? say("too few words yet") : undefined;
  if (memoryCommand(heardNow) || explicitFact(heardNow) || /^(?:תזכור|זכור|תשמור בזיכרון|remember) /i.test(heardNow)) return;
  if (shortcutRequest(heardNow) !== undefined || recordingCommand(heardNow) || matchLocal(heardNow, spokenFrom())) return say("a local command, kept for the end");
  const rest = continuation(heard);
  if (rest === null || !rest.trim()) return settled ? say("nothing new since the last handover") : undefined;
  // Mid-speech, a few words at a time is too choppy to be of use: wait for a phrase.
  if (!settled && words(rest).length < 4) return;
  say(`handing over ${words(rest).length} words${settled ? " at a pause" : " mid-speech"}`);
  const first = handedOver.length === 0;
  handedOver = all;
  void sendMessage(rest, {
    spoken: true,
    from: first ? spokenContext() : undefined,
    joins: !first,
    note: first
      ? "[Spoken request, and the user may still be talking. Start now on what is already clear. If more follows, it continues this same request. Hold anything that can't be undone until it's complete.]"
      : "[The same spoken request continues]",
  });
}

/** What `heard` adds to what the agent already has. Empty when nothing; null when
 *  the transcript changed what came before, so there's no clean "rest" to send. */
function continuation(heard: string): string | null {
  const all = words(heard);
  if (handedOver.some((w, i) => all[i] !== w)) return null;
  // The original words, from where the handed-over ones end.
  const parts = heard.trim().split(/\s+/);
  let seen = 0;
  let at = 0;
  while (at < parts.length && seen < handedOver.length) seen += words(parts[at++]).length;
  return parts.slice(at).join(" ");
}

/** Someone has begun to speak to George. Sending a picture takes longer than anything else
 *  in a round with the model, so the screen goes to it now: when the words are known, it's
 *  there. Not when it's the phone's screen that's meant, or what's said is being recorded,
 *  and not if the user turned it off. */
function glanceNow(): void {
  if (!useStore.getState().settings.earlyLook || phoneTarget() || useRecording.getState().active) return;
  const session = liveSession();
  if (session) void invoke("live_glance", session).catch(() => {});
}

/** What's been heard so far reads as a whole request, though more may follow. If it's one
 *  for the model, it's asked now: all that George does itself, or that isn't work on this
 *  screen, waits for the end as before. Says whether the model was asked. */
async function askAhead(said: string, token: number): Promise<boolean> {
  if (phoneTarget() || useRecording.getState().active || recordingCommand(said)) return false;
  if (memoryCommand(said) || explicitFact(said) || /^(?:תזכור|זכור|תשמור בזיכרון|remember) /i.test(said)) return false;
  if (shortcutRequest(said) !== undefined) return false;
  const from = document.hasFocus() ? undefined : await invoke<FrontContext>("front_context").catch(() => undefined);
  const local = matchLocal(said, from?.app ?? "");
  if (local && !unsureLocal(local)) return false;
  const args = liveArgs(said, from);
  return !!args && (await invoke<boolean>("live_ahead", { token, ...args }).catch(() => false));
}

const notAtOnce = () => !!phoneTarget() || useRecording.getState().active || answering !== null || useTrial.getState().on;

/** A simple command, at the first pause after it: the app is in front by the time the silence
 *  would have shown that nothing more was coming. */
async function doAtOnce(said: string): Promise<boolean> {
  if (notAtOnce()) return false;
  if (recordingCommand(said) || memoryCommand(said) || explicitFact(said)) return false;
  return tryLocal(said, spokenFrom(), currentSpeech());
}

/** Said with the key held while a question was up. Held, it's for George for certain, so a
 *  plain yes is enough and silence is a no. */
function answerAloud(id: number, said: string): void {
  const reply = replyTo(said);
  if (reply === "wait") return;
  if (reply === "more") return void sayFirst(said);
  answerConfirm(id, reply === "approve" || reply === "yes");
}

/** Said to a question, and neither yes nor no: it's more for the work that asked, which has
 *  it before the question is put off. Nothing is done here meanwhile, however simple: the
 *  question is about what's on the screen now. */
async function sayFirst(said: string): Promise<void> {
  const chat = busyConversation();
  if (chat) await sendMessage(said, { spoken: true, chat });
}

/** What was just said, in full: done on the spot if it's one of the things George does
 *  itself, otherwise handed to the agent. If the agent already has the start of it,
 *  only what's new goes. */
async function heardRequest(heard: string): Promise<void> {
  const asking = useConfirm.getState().asking;
  if (answering !== null) {
    if (asking?.id === answering) return answerAloud(answering, heard);
    // It's over by now. What wasn't an answer to it is a request like any other.
    answering = null;
    if (replyTo(heard) !== "more") return;
  }
  heardInTrial(heard);
  if (asking) return sayFirst(heard);
  const given = handedOver.length > 0;
  const rest = given ? continuation(heard) : heard;
  handedOver = [];
  if (!given) {
    // None of these is asked of the model ahead; if one was all the same, it's dropped.
    const notAhead = () => void invoke("live_ahead_cancel", { token: null }).catch(() => {});
    if (tryRecording(heard, true)) return notAhead();
    const phone = phoneTarget();
    if (phone) return notAhead(), void sendMessage(heard, { spoken: true, phone });
    // "And go back to Claude", said while what came before it is still being done, comes after it.
    const later = goesOn(heard) && Object.keys(useStore.getState().running).length > 0;
    if (!later && (await tryLocal(heard, spokenFrom(), currentSpeech()))) return notAhead();
    return void sendMessage(heard, { spoken: true, from: spokenContext() });
  }
  // On a second listen the transcript read differently: the agent gets it whole.
  if (rest === null) {
    return void sendMessage(heard, { spoken: true, note: "[The whole request, as finally heard. It replaces what you were given before.]" });
  }
  if (rest.trim()) void sendMessage(rest, { spoken: true, joins: true, note: "[The same spoken request continues, and ends here]" });
}

/** Stop whatever George is saying or doing, in every chat. Says whether there was anything. */
function stopEverything(): boolean {
  const busy = Object.keys(useStore.getState().running);
  const talking = !!useVoice.getState().speaking;
  busy.forEach(stopTurn);
  stopSpeaking();
  return busy.length > 0 || talking;
}

/** Step to the chat before or after the open one, in the order the sidebar shows them. */
function stepChat(by: number) {
  const st = useStore.getState();
  const order = [...st.conversations].sort((a, b) => b.updatedAt - a.updatedAt);
  if (!order.length) return;
  const at = order.findIndex((c) => c.id === st.activeId);
  const next = at < 0 ? (by > 0 ? 0 : order.length - 1) : Math.max(0, Math.min(order.length - 1, at + by));
  st.openConversation(order[next].id);
}

/** Shorter than this, a press of the talk shortcut is a tap: it only shows the window. */
const TAP_MS = 350;

export function App() {
  const lang = useLanguage();
  const onboarded = useStore((s) => s.settings.onboarded);
  // Trying it out at the end of setting up counts as set up, for talking.
  const trial = useTrial((t) => t.on);
  const talkKey = useStore((s) => s.settings.talkKey);

  useEffect(() => {
    // Routines first: the agent is started knowing them.
    void refreshRoutines()
      .then(refreshMachine)
      .then(() => warmUpWhisper());
    return followRecording();
  }, []);

  // The tray menu speaks the language George is shown in.
  useEffect(() => {
    void invoke("set_tray_language", { hebrew: language() === "he" }).catch(() => {});
  }, [lang]);

  // The global shortcut only makes sense once George is set up.
  useEffect(() => {
    void invoke("set_talk_shortcut", { keys: onboarded || trial ? talkKey : "" }).catch(() => {});
  }, [onboarded, trial, talkKey]);

  // Newer versions are looked for a little after opening, and a few times a day.
  const updates = useStore((s) => s.settings.updates && s.settings.onboarded);
  useEffect(() => {
    if (!updates || import.meta.env.DEV) return;
    const look = () => void invoke("update_check").catch(() => {});
    const first = setTimeout(look, 20_000);
    const again = setInterval(look, 6 * 60 * 60 * 1000);
    return () => {
      clearTimeout(first);
      clearInterval(again);
    };
  }, [updates]);

  // A natural voice takes seconds to load: ready before there's something to say.
  const natural = useStore((s) => s.settings.voice.startsWith("blue:") && s.settings.autoSpeak && !s.settings.muted);
  useEffect(() => {
    if (natural) void invoke("blue_warm").catch(() => {});
  }, [natural]);

  // Hold the shortcut anywhere to talk; let go and it's sent.
  useEffect(() => {
    let downAt = 0;
    const off = listen<boolean>("talk:key", async ({ payload: down }) => {
      if (!useStore.getState().settings.onboarded && !useTrial.getState().on) return;
      if (down) {
        if (downAt) return; // key repeat
        downAt = Date.now();
        // Held, you stay where you are and the bar answers. With no way to listen,
        // the window is all there is to offer.
        if (canListen()) listen_(true);
        else {
          // Said, too: a key that only brings a window up looks like a key that's broken.
          flash(whyNotListening());
          void invoke("show_window");
        }
        return;
      }
      const held = Date.now() - downAt;
      downAt = 0;
      if (useVoice.getState().mic !== "recording") return;
      if (held < TAP_MS) {
        // A tap asks for the window.
        cancelListening();
        return void invoke("show_window");
      }
      chimeHeard();
      const heard = await finishListening();
      // Silence is an answer too, to a question: it isn't a yes.
      if (heard || answering !== null) void heardRequest(heard);
    });
    return () => void off.then((f) => f());
  }, []);

  // Or no key at all: "Hey George", and then just talk.
  const handsFree = useStore((s) => s.settings.handsFree && (s.settings.onboarded || trial) && s.settings.stt === "local");
  const sttModel = useStore((s) => s.settings.sttModel);
  const canHear = useStore(modelReady);
  useEffect(() => {
    if (!handsFree || !canHear) return;
    return listenHandsFree({
      canFinish: () => !phoneTarget() && !useRecording.getState().active && !Object.keys(useStore.getState().running).length,
      request: (said) => {
        handedOver = [];
        answering = null;
        void heardRequest(said);
      },
      stop: stopEverything,
      began: glanceNow,
      reflex: doAtOnce,
      there: async (said) => !notAtOnce() && namedThere(said),
      ahead: askAhead,
      dropAhead: (token) => void invoke("live_ahead_cancel", { token }).catch(() => {}),
    });
  }, [handsFree, canHear, sttModel]);

  // The controller: the native side says what was pressed, and here it's given meaning.
  const padMouse = useStore((s) => s.settings.padMouse);
  const padEnabled = useStore((s) => s.settings.padEnabled);
  const padButtons = useStore((s) => s.settings.padButtons);
  useEffect(() => {
    void invoke("controller_desktop_mouse", { enabled: onboarded && padEnabled && padMouse }).catch(() => {});
  }, [onboarded, padEnabled, padMouse]);
  useEffect(() => {
    void invoke("controller_map", { buttons: padButtons, enabled: onboarded && padEnabled }).catch(() => {});
  }, [onboarded, padEnabled, padButtons]);
  useEffect(() => {
    const ready = () => useStore.getState().settings.onboarded;
    const offs = [
      listen("pad:stop", () => void stopEverything()),
      // △ in George: hold to speak, let go and it's sent.
      listen<boolean>("pad:dictate", async ({ payload: down }) => {
        if (!ready() || !canListen()) return;
        if (down) return listen_(true);
        chimeHeard();
        const heard = await finishListening();
        if (heard || answering !== null) void heardRequest(heard);
      }),
      // △ in another app: what you say is typed into the field you're in there.
      listen<boolean>("pad:type", async ({ payload: down }) => {
        if (!ready() || !canListen()) return;
        if (down) return listen_(false);
        const heard = await finishListening();
        if (heard) void invoke("controller_type_text", { text: heard }).catch((e) => useVoice.setState({ error: t(String(e)) }));
      }),
      listen<string>("pad:button", ({ payload: button }) => {
        if (!ready()) return;
        // The native side has already turned the button into what it's set to do.
        if (button === "send") window.dispatchEvent(new Event("george:send"));
        else if (button === "cancel") {
          if (useVoice.getState().mic === "recording") cancelListening();
          else stopEverything();
        } else if (button === "prev") stepChat(-1);
        else if (button === "next") stepChat(1);
        else if (button === "new") useStore.getState().openConversation(null);
      }),
      listen<number>("pad:scroll", ({ payload: lines }) => {
        // Stick up is positive, and up the page is a smaller scrollTop.
        document.getElementById("conversation")?.scrollBy({ top: -lines * 42 });
      }),
    ];
    return () => offs.forEach((off) => void off.then((f) => f()));
  }, []);

  // The mark that follows the pointer, while George is set up and it's wanted.
  const buddy = useStore((s) => s.settings.buddy);
  const recording = useRecording((s) => s.active);
  useEffect(() => {
    // Out of the way while recording: it would be in every screenshot.
    void invoke("buddy_enabled", { on: onboarded && buddy && !recording }).catch(() => {});
  }, [onboarded, buddy, recording]);

  // What's heard at each pause goes to the agent while the user is still talking.
  useEffect(() => {
    listenForPartials(heardSoFar);
    return () => listenForPartials(null);
  }, []);

  // When an answer starts being heard, for the timings.
  useEffect(() => {
    const off = listen<{ at: number; madeIn: number }>("tts:playing", ({ payload }) => {
      const id = useVoice.getState().speaking;
      if (id) noteSound(id, payload.at, payload.madeIn);
    });
    return () => void off.then((f) => f());
  }, []);

  // The live loop: its session is open while that mode is on.
  const live = useStore(usesLive);
  const harness = useStore((s) => s.settings.harness);
  const model = useStore((s) => s.settings.models[s.settings.harness] ?? "");
  const effort = useStore((s) => s.settings.efforts?.[s.settings.harness] ?? "");
  useEffect(() => {
    if (!live) return;
    void invoke("live_warm", { engine: harness, model, effort }).catch((e) => invoke("log_line", { line: `live: ${e}` }));
    return () => void invoke("live_rest").catch(() => {});
  }, [live, harness, model, effort]);

  // While an agent works, the user's own mouse comes first, and Escape twice stops it.
  // Only for work that reaches other apps: noticing the mouse takes a permission, and
  // someone who only chats shouldn't be asked for it.
  const working = useStore((s) => s.settings.desktop && Object.keys(s.running).length > 0);
  useEffect(() => {
    void invoke("guard_arm", { on: working }).catch(() => {});
  }, [working]);
  useEffect(() => {
    const off = listen("guard:stop", () => {
      if (stopEverything()) flash(t("Stopped"));
    });
    const offConfirm = followConfirm();
    const offPhones = followPhones();
    // From another app there's no window to show what went wrong with the microphone.
    const offErrors = useVoice.subscribe((v, was) => {
      if (v.error && v.error !== was.error && !document.hasFocus()) flash(t(v.error));
    });
    return () => {
      void off.then((f) => f());
      offConfirm();
      offPhones();
      offErrors();
    };
  }, []);

  // The bar at the top of the screen: tell it what's going on, and do what it asks.
  useEffect(() => {
    const stop = startBar();
    const off = listen<string>("bar:action", ({ payload: action }) => {
      const st = useStore.getState();
      if (action === "open") {
        const shown = barConversation();
        if (shown && st.conversations.some((c) => c.id === shown)) st.openConversation(shown);
        void invoke("show_window");
      }
      else if (action === "close") {
        if (useVoice.getState().mic !== "idle") cancelListening();
        stopEverything();
        endConversation();
        closeBar();
      }
      else if (action.startsWith("confirm-")) answerConfirm(Number(action.split(":")[1]), action.startsWith("confirm-yes"));
      else if (action === "record-stop") void stopRecording();
      else if (action === "mute") {
        st.setSetting("muted", !st.settings.muted);
        if (!st.settings.muted) stopSpeaking();
      }
    });
    return () => {
      stop();
      void off.then((f) => f());
    };
  }, []);

  // ⌘N for a new chat, ⌘, for settings, like any Mac app. On a PC it's Ctrl that does it.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(WINDOWS ? e.ctrlKey && !e.altKey : e.metaKey)) return;
      if (e.key === "n") {
        e.preventDefault();
        useStore.getState().openConversation(null);
      } else if (e.key === ",") {
        e.preventDefault();
        useStore.setState({ settingsOpen: true });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const unsaved = useStore((s) => s.unsaved);
  if (!onboarded) return <Onboarding />;
  return (
    <div className="app">
      {unsaved && <div className="unsaved">{t("Your chats aren't being saved: {reason}", { reason: t(unsaved) })}</div>}
      <Sidebar />
      <Chat />
      <Settings />
      <Tour />
    </div>
  );
}
