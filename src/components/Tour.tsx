import { useEffect, useLayoutEffect, useState } from "react";
import { useStore } from "../store";
import { keysOf } from "../lib/keys";
import { cannotListen, replyWait, waitInWords } from "../lib/hands";
import { isRtl, t, useLanguage } from "../i18n";

/** What a stop may say, from how George is set up now. */
interface Now {
  /** The talk key, as its keys. */
  talk: string[];
  /** "Hey George": on, off, or not possible yet (no listening set up on this computer). */
  hey: "on" | "off" | "unset";
}

interface Stop {
  /** The `data-tour` of what's shown; the next one along if it isn't there. */
  at: string[];
  /** English; translated where it is shown. */
  title: string;
  /** Already in the language shown: called at render. */
  text: (now: Now) => string;
}

const STOPS: Stop[] = [
  { at: ["ask"], title: "Ask for anything", text: () => t("Write what you want done, in any language, and press Return. George does it, or answers.") },
  { at: ["buddy"], title: "George by your pointer", text: () => t("A small George follows your pointer in every app and shows when he's listening, working or answering. Don't want it? This button hides it.") },
  {
    at: ["talk", "ask"],
    title: "Hold a key and talk",
    text: ({ talk }) =>
      talk.length
        ? t("From any app, hold {keys} and say what you want; let go and it's sent. A short tap brings up this window. The microphone button here only writes what you say into the box.", { keys: talk.join(" ") })
        : t("The microphone button writes what you say into the box. In Settings, Shortcuts you can choose a key to hold and talk from any app."),
  },
  {
    at: ["hey"],
    title: "Or no key at all: “Hey George”",
    text: ({ hey }) =>
      hey === "unset"
        ? t("Say his name and then your request, hands free. It needs listening on this computer: click here to set it up in Settings.")
        : t("Say “Hey George” and then your request, from across the room, while you work. After that just keep talking; he stops listening after {time} of quiet, or when you say “thanks, that's all”. What's heard is written down on this computer, and anything not for him is forgotten at once.", { time: waitInWords(replyWait()) }) +
          " " +
          (hey === "on" ? t("It's on: click to go back to holding a key.") : t("Click to turn it on.")),
  },
  {
    at: ["hey"],
    title: "Talking with him",
    text: () => t("You can talk over him: “stop” stops what he's doing or saying, and anything else is added to the work. Before he sends, pays or deletes anything he asks you first, and “yes” or Return says go."),
  },
  { at: ["screen"], title: "Your screen", text: () => t("On, George sees your screen and clicks, types, draws and builds pages over it for you. Off, he only talks. Move the mouse while he works and he stops, so you can take over.") },
  { at: ["model"], title: "Who does the thinking", text: () => t("The model, and how hard it thinks. Lighter is quicker for simple things; deeper is for hard ones.") },
  { at: ["record"], title: "Show him how", text: () => t("Record yourself doing something once, talking as you go. George learns it and can do it for you next time.") },
  { at: ["settings"], title: "Settings", text: () => t("Voices, the talk key, “Hey George”, your phone and the rest are here.") },
];

const PAD = 8;
/** Raised when the tour gains stops, so it's shown again to those who saw less. */
const TOUR = 3;

/** Five stops around the main screen, the first time it's seen: each lights up a part
 *  of it and says what it's for. */
export function Tour() {
  useLanguage();
  const toured = useStore((s) => (s.settings.toured ?? 0) >= TOUR);
  const talkKey = useStore((s) => s.settings.talkKey);
  const handsFree = useStore((s) => s.settings.handsFree);
  const setSetting = useStore((s) => s.setSetting);
  const [step, setStep] = useState(0);
  const [box, setBox] = useState<DOMRect | null>(null);

  // The stops whose part is on the screen now.
  const target = () => {
    const stop = STOPS[step];
    for (const name of stop?.at ?? []) {
      const el = document.querySelector<HTMLElement>(`[data-tour="${name}"]`);
      if (el && el.offsetParent) return el;
    }
    return null;
  };

  useLayoutEffect(() => {
    if (toured) return;
    const measure = () => setBox(target()?.getBoundingClientRect() ?? null);
    measure();
    // The screen settles, and the window may be resized.
    const again = setInterval(measure, 300);
    window.addEventListener("resize", measure);
    return () => {
      clearInterval(again);
      window.removeEventListener("resize", measure);
    };
  }, [step, toured]); // eslint-disable-line react-hooks/exhaustive-deps

  // A stop whose part isn't there is passed.
  useEffect(() => {
    if (toured || step >= STOPS.length) return;
    const t = setTimeout(() => !target() && setStep((s) => s + 1), 600);
    return () => clearTimeout(t);
  }, [step, box, toured]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!toured && step >= STOPS.length) setSetting("toured", TOUR);
  }, [step, toured, setSetting]);

  useEffect(() => {
    if (toured) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setSetting("toured", TOUR);
      // Forward is the way the text reads: left, in right-to-left languages.
      const [forward, backward] = isRtl() ? ["ArrowLeft", "ArrowRight"] : ["ArrowRight", "ArrowLeft"];
      if (e.key === forward || e.key === "Enter") {
        e.preventDefault();
        e.stopPropagation();
        setStep((s) => s + 1);
      }
      if (e.key === backward) setStep((s) => Math.max(0, s - 1));
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [toured, setSetting]);

  if (toured || step >= STOPS.length || !box) return null;
  const stop = STOPS[step];
  const last = step === STOPS.length - 1;
  const hole = { left: box.left - PAD, top: box.top - PAD, width: box.width + PAD * 2, height: box.height + PAD * 2 };
  // The card goes where there's more room: above the part or below it.
  const below = box.top + box.height / 2 < window.innerHeight / 2;
  const cardWidth = 330;
  const left = Math.min(Math.max(12, box.left + box.width / 2 - cardWidth / 2), window.innerWidth - cardWidth - 12);
  const card = below ? { left, top: hole.top + hole.height + 14 } : { left, bottom: window.innerHeight - hole.top + 14 };

  return (
    <div className="tour" role="dialog" aria-label={t("A short tour")}>
      <div className="tour-hole" style={hole} />
      <div className={"tour-card" + (below ? " below" : " above")} style={{ ...card, width: cardWidth }} key={step}>
        <div className="tour-count">
          {t("{n} of {total}", { n: step + 1, total: STOPS.length })}
        </div>
        <div className="tour-title">{t(stop.title)}</div>
        <p className="tour-text">{stop.text({ talk: keysOf(talkKey), hey: cannotListen() ? "unset" : handsFree ? "on" : "off" })}</p>
        <div className="tour-actions">
          <div className="tour-dots" aria-hidden>
            {STOPS.map((_, i) => (
              <i key={i} className={i === step ? "on" : ""} />
            ))}
          </div>
          {!last && (
            <button className="btn ghost small" onClick={() => setSetting("toured", TOUR)}>
              {t("Skip")}
            </button>
          )}
          <button className="btn primary small" onClick={() => setStep(step + 1)}>
            {last ? t("Got it") : t("Next")}
          </button>
        </div>
      </div>
    </div>
  );
}
