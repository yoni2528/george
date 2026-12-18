import { useEffect, useRef, useState, type ReactNode } from "react";
import { COMPUTER, WINDOWS } from "../lib/system";
import { keysOf } from "../lib/keys";
import { installedHarnesses, modelReady, useStore } from "../store";
import { DesktopPanel, FIRST_MODELS, HarnessPanel, ListenPanel, SpeakPanel, refreshMachine } from "./SetupPanels";
import { useTrial } from "../lib/trial";
import { useFlash } from "../lib/local";
import { useVoice } from "../lib/voice";
import { useEar } from "../lib/hands";
import { IconArrowUp, IconCheck, IconMic, IconScreen, IconSpeaker } from "./icons";
import { George } from "./George";
import { Listening } from "./Listening";
import { t, useLanguage } from "../i18n";
import { LanguageSelect } from "./LanguageSelect";

/** One thing found on the computer, as a tile. */
function Found({ ok, name, detail }: { ok: boolean; name: string; detail: string }) {
  return (
    <div className={"found" + (ok ? " ok" : "")}>
      <span className="found-mark">{ok ? <IconCheck size={13} /> : null}</span>
      <span className="found-text">
        <span className="found-name">{name}</span>
        {/* A version such as "2.1.352 (Claude Code)" keeps its own order in Hebrew. */}
        <span className="found-detail" dir="auto">{detail}</span>
      </span>
    </div>
  );
}

/** First look at the machine: what's here already, before any choices. */
function Welcome() {
  const machine = useStore((s) => s.machine);
  if (!machine) {
    return (
      <div className="scanning">
        <span className="spinner" /> {t("Looking at what's on this {computer}…", { computer: COMPUTER })}
      </div>
    );
  }
  const ready = machine.models.filter((m) => m.downloaded).length;
  const agents = machine.harnesses.filter((h) => h.installed).length;
  return (
    <>
      <div className="found-head">
        {agents
          ? agents > 1
            ? t("{n} agents found on this {computer}", { n: agents, computer: COMPUTER })
            : t("1 agent found on this {computer}", { computer: COMPUTER })
          : t("No agent on this {computer} yet. The next step says how to get one.", { computer: COMPUTER })}
      </div>
      <div className="found-grid">
        {machine.harnesses.map((h) => (
          <Found key={h.id} ok={h.installed} name={h.name} detail={h.installed ? h.version || t("Installed") : t("Not installed")} />
        ))}
        <Found
          ok={machine.whisper_server}
          name={t("Speech to text")}
          detail={
            machine.whisper_server
              ? ready
                ? ready > 1
                  ? t("Whisper · {n} models", { n: ready })
                  : t("Whisper · 1 model")
                : t("Whisper · no model yet")
              : t("Not installed")
          }
        />
        <Found ok={machine.voices.length > 0} name={t("Voices")} detail={t("{n} on this {computer}", { n: machine.voices.length, computer: COMPUTER })} />
      </div>
    </>
  );
}

/** Try it once, for real: call him the way that was chosen and give a short command,
 *  and see each stage as it happens. */
function TryIt() {
  const talkKey = useStore((s) => s.settings.talkKey);
  const keys = keysOf(talkKey);
  const settings = useStore((s) => s.settings);
  const canHear = useStore((s) => s.settings.stt !== "off" && (s.settings.stt !== "local" || modelReady(s)));
  const handsFree = settings.handsFree && settings.stt === "local";
  const mic = useVoice((v) => v.mic);
  const ear = useEar((e) => e.state);
  const heard = useTrial((t) => t.heard);
  const heardAt = useTrial((t) => t.at);
  const flash = useFlash((f) => f);
  const [flashBefore] = useState(() => useFlash.getState().id);
  // An answer the agent wrote, if it was something only the agent could do.
  const answer = useStore((s) => {
    if (!heardAt) return "";
    const c = s.conversations.find((x) => x.updatedAt >= heardAt);
    if (!c || s.running[c.id]) return "";
    const last = c.messages[c.messages.length - 1];
    return last?.role === "assistant" ? last.parts.map((p) => (p.kind === "text" ? p.text : "")).join(" ").trim() || last.error || "" : "";
  });

  useEffect(() => {
    useTrial.setState({ on: true, heard: "", at: 0 });
    return () => useTrial.setState({ on: false });
  }, []);

  const done = heardAt ? (flash.id > flashBefore ? flash.text : answer) : "";
  const stage = done ? "done" : heard ? "doing" : mic === "transcribing" ? "writing" : mic === "recording" || ear === "awake" ? "listening" : "waiting";
  const say = "Open Calculator";

  if (!canHear) {
    return (
      <div className="tryit">
        <p className="hint">{t("Listening isn't set up, so there's nothing to try yet. Go back to Listening, or carry on and type to George instead.")}</p>
      </div>
    );
  }
  return (
    <div className="tryit">
      <div className="tryit-how">
        <div className="tryit-way">
          <span className="ready-label">{t("Hold")}</span>
          <span className="ready-keys">{keys.map((k, i) => <kbd key={i}>{k}</kbd>)}</span>
          <span className="ready-label">{t("and say")}</span>
          <span className="tryit-said">“{t(say)}”</span>
        </div>
        {handsFree && (
          <div className="tryit-way">
            <span className="ready-label">{t("or just say")}</span>
            <span className="tryit-said">“{t("Hey George, open Calculator")}”</span>
          </div>
        )}
      </div>
      <div className={"tryit-live " + stage}>
        <Listening size={64} hearing={stage === "listening"} />
        <ol className="tryit-stages">
          <li className={stage !== "waiting" ? "on" : ""}>{stage === "waiting" ? t("Waiting for you…") : t("Listening")}</li>
          <li className={heard || stage === "writing" ? "on" : ""}>{heard ? <>{t("Heard “{heard}”", { heard })}</> : t("Writing down what you said")}</li>
          <li className={heard ? "on" : ""}>{done ? <>{t(done)}</> : t("Doing it")}</li>
        </ol>
        {done && (
          <div className="tryit-ok">
            <IconCheck size={16} /> {t("It works. Press Continue.")}
          </div>
        )}
      </div>
    </div>
  );
}

/** The last step: how to call him, and things to try. */
function Ready() {
  const talkKey = useStore((s) => s.settings.talkKey);
  const keys = keysOf(talkKey);
  return (
    <div className="ready">
      <div className="ready-key">
        <span className="ready-label">{t("Hold to talk, from any app")}</span>
        <span className="ready-keys">
          {keys.length ? keys.map((k, i) => <kbd key={i}>{k}</kbd>) : <span className="hint">{t("Choose a key in Settings, Shortcuts")}</span>}
        </span>
      </div>
      <div className="ready-label">{t("Things to try")}</div>
      <div className="tries">
        {[
          ["Open the calculator and work out 37 times 24", "He clicks the keys himself"],
          ["Mark the total on this page and explain it", "He draws on the screen"],
          ["Write to Dana that I'm on my way", "He asks before anything is sent"],
        ].map(([said, what]) => (
          <div className="try" key={said}>
            <span className="try-said">“{t(said)}”</span>
            <span className="try-what">{t(what)}</span>
          </div>
        ))}
      </div>
    </div>
  );
}

/** Names, titles and leads are English keys, translated where they are shown. */
interface Step {
  id: string;
  name: string;
  title: string;
  lead: string;
  icon: ReactNode;
  body: () => ReactNode;
}
const STEPS: Step[] = [
  {
    id: "hello",
    name: "Hello",
    title: "Hi, I'm George.",
    lead: "Say what you want, and I do it in the apps on your {computer}: I look at the screen, then click, type and scroll while you watch. I think with the AI agent you already have, on your own account.",
    icon: <George size={18} />,
    body: () => <Welcome />,
  },
  {
    id: "agent",
    name: "Thinking",
    title: "Who does the thinking?",
    lead: "Pick the agent I work through. You can switch at any time, even in the middle of a conversation.",
    icon: <IconArrowUp size={17} />,
    body: () => <HarnessPanel />,
  },
  {
    id: "listen",
    name: "Listening",
    title: "How will you talk to me?",
    lead: "Hold a key while you speak, or just say “Hey George”. Your voice can become text right here, offline.",
    icon: <IconMic size={17} />,
    body: () => <ListenPanel few />,
  },
  { id: "voice", name: "Voice", title: "Should I answer aloud?", lead: "Pick a voice for reading answers, or keep them in writing.", icon: <IconSpeaker size={17} />, body: () => <SpeakPanel /> },
  {
    id: "screen",
    name: "Your screen",
    title: "May I use your screen?",
    lead: "To work in your apps I need to see the screen and use the mouse and keyboard. It's off until you turn it on.",
    icon: <IconScreen size={17} />,
    body: () => <DesktopPanel />,
  },
  {
    id: "try",
    name: "Try it",
    title: "Let's try it once.",
    lead: "Call me the way you chose, give a short command, and watch it happen.",
    icon: <IconMic size={17} />,
    body: () => <TryIt />,
  },
  { id: "ready", name: "Ready", title: "You're all set.", lead: "Everything here can be changed later, in Settings.", icon: <IconCheck size={17} />, body: () => <Ready /> },
];

export function Onboarding() {
  useLanguage();
  const [step, setStep] = useState(0);
  const machine = useStore((s) => s.machine);
  const setSetting = useStore((s) => s.setSetting);
  const page = useRef<HTMLDivElement>(null);
  const last = step === STEPS.length - 1;
  const current = STEPS[step];

  // Sensible starting choices from what's on the machine.
  useEffect(() => {
    void refreshMachine().then((m) => {
      if (!m) return;
      const st = useStore.getState();
      const here = installedHarnesses(m);
      if (here.length && !here.includes(st.settings.harness)) st.setSetting("harness", here[0]);
      // Listening here on the computer, and "Hey George", unless changed: the model is
      // recommended, and downloaded on the Listening step. A PC has one for Hebrew that
      // it can keep up with; Whisper's own takes it half a minute a sentence.
      const ready = m.models.find((x) => x.downloaded && FIRST_MODELS.includes(x.id));
      st.setSetting("stt", "local");
      st.setSetting("handsFree", true);
      st.setSetting("sttModel", ready?.id ?? (m.language === "he" ? (WINDOWS ? "hebrew-live" : "hebrew") : "turbo"));
    });
  }, []);
  useEffect(() => void page.current?.scrollTo(0, 0), [step]);

  const blocked = !machine || (current.id === "agent" && installedHarnesses(machine).length === 0);
  const go = (to: number) => to <= step && setStep(to);
  return (
    <div className="onboarding">
      <aside className="onboard-rail" data-tauri-drag-region>
        <div className="onboard-brand" data-tauri-drag-region>
          {current.id === "hello" || current.id === "ready" ? <George size={44} alive /> : <Listening size={44} hearing={false} />}
          <span>George</span>
        </div>
        <ol className="onboard-steps">
          {STEPS.map((s, i) => (
            <li key={s.id}>
              <button className={i === step ? "on" : i < step ? "past" : ""} disabled={i > step} aria-current={i === step ? "step" : undefined} onClick={() => go(i)}>
                <span className="onboard-num">{i < step ? <IconCheck size={13} /> : i + 1}</span>
                {t(s.name)}
              </button>
            </li>
          ))}
        </ol>
        <p className="onboard-note">{t("Nothing is sent anywhere while you set up.")}</p>
        <label className="onboard-lang">
          <span>{t("App language")}</span>
          <LanguageSelect />
        </label>
      </aside>
      <main className="onboard-main" ref={page}>
        <div className={"onboard-page" + (current.id === "hello" ? " hello" : "")} key={current.id}>
          {current.id === "hello" && (
            <div className="onboard-hero">
              <George size={132} alive />
            </div>
          )}
          <div className="onboard-kicker">
            {t("Step {n} of {total}", { n: step + 1, total: STEPS.length })}
          </div>
          <h1>{t(current.title)}</h1>
          <p className="onboard-lead">{t(current.lead, { computer: COMPUTER })}</p>
          <div className="onboard-body">{current.body()}</div>
        </div>
        <footer className="onboard-foot">
          <div className="onboard-progress" aria-hidden>
            <span style={{ width: `${((step + 1) / STEPS.length) * 100}%` }} />
          </div>
          <div className="onboard-actions">
            {step > 0 && (
              <button className="btn ghost" onClick={() => setStep(step - 1)}>
                {t("Back")}
              </button>
            )}
            <button className="btn primary big" disabled={blocked} onClick={() => (last ? setSetting("onboarded", true) : setStep(step + 1))}>
              {last ? t("Start") : step === 0 ? t("Let's set up") : t("Continue")}
            </button>
          </div>
        </footer>
      </main>
    </div>
  );
}
