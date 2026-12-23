import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import type { BarState } from "../lib/bar";
import { IconSpeaker, IconStop, IconX } from "./icons";
import { Listening } from "./Listening";
import { t } from "../i18n";

/** How long an answer stays up after it's finished. */
const LINGER_MS = 9000;

const LABELS: Record<BarState["phase"], string> = {
  idle: "",
  listening: "Listening…",
  transcribing: "Transcribing…",
  thinking: "Thinking…",
  working: "",
  answer: "",
  recording: "",
  confirm: "",
};

/** The seconds left before a step goes ahead, or is dropped. */
function Countdown({ until }: { until: number }) {
  const [, tick] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => tick((n) => n + 1), 200);
    return () => clearInterval(timer);
  }, []);
  return <>{Math.max(0, Math.ceil((until - Date.now()) / 1000))}</>;
}

/** The strip of glass at the top of the screen. Lives in its own window. */
export function Bar() {
  const [state, setState] = useState<BarState | null>(null);
  const [lingering, setLingering] = useState(false);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    void invoke("log_line", { line: "bar: window ready" });
    const off = listen<BarState>("bar:state", (e) => setState(e.payload));
    return () => void off.then((f) => f());
  }, []);

  // A finished answer stays a while, and longer while it's still being read out.
  const done = state?.phase === "answer";
  const busy = !!state?.busy;
  const stamp = `${state?.key}:${state?.text.length}:${state?.speaking}`;
  useEffect(() => {
    if (!done && !busy) return setLingering(false);
    setLingering(true);
    if (busy || state?.speaking) return;
    const timer = setTimeout(() => setLingering(false), LINGER_MS);
    return () => clearTimeout(timer);
  }, [done, busy, stamp]); // eslint-disable-line react-hooks/exhaustive-deps

  const news = !!state && state.phase !== "idle" && (busy || state.phase !== "answer" || (lingering && !!state.text));
  // A recording is stopped from here, so it stays up even over George itself.
  const told = news && (!state.watched || state.phase === "recording" || state.phase === "confirm");
  // Nothing to tell, or it's told in his own window, but he's listening: that's always shown.
  const waiting = !told && !!state?.awake;
  const shown = told || waiting;

  // Told once it can be seen: a question nobody sees isn't answered by waiting.
  const asking = shown ? state?.confirm?.id : undefined;
  useEffect(() => {
    if (asking === undefined) return;
    const seen = requestAnimationFrame(() => void invoke("confirm_shown", { id: asking }).catch(() => {}));
    return () => cancelAnimationFrame(seen);
  }, [asking]);

  // The window is as big as what it says.
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const report = () => {
      const r = el.getBoundingClientRect();
      void invoke("bar_frame", { width: Math.ceil(r.width), height: Math.ceil(r.height), shown }).catch((e) =>
        invoke("log_line", { line: `bar: frame failed: ${e}` }),
      );
    };
    report();
    const observer = new ResizeObserver(report);
    observer.observe(el);
    return () => observer.disconnect();
  }, [shown]);

  const phase = state?.phase;
  useEffect(() => {
    void invoke("log_line", { line: `bar: ${phase} shown=${shown} watched=${state?.watched}` });
  }, [phase, shown]); // eslint-disable-line react-hooks/exhaustive-deps

  // The question comes in the user's language, so its buttons do too.
  const hebrew = /[\u05d0-\u05ea]/.test(state?.text ?? "");
  const text = waiting ? t(LABELS.listening) : state ? state.text || t(LABELS[state.phase]) : "";
  const words = text.split(/(\s+)/);
  // Himself rather than the word for it, while he hears and then writes down.
  const ears = waiting || phase === "listening" || phase === "transcribing";
  // And beside whatever he's saying, doing or asking, for as long as he's listening.
  const hears = !ears && !!state?.awake;
  return (
    <div className={"bar" + (waiting ? " listening" : state ? ` ${state.phase}` : "") + (busy ? " busy" : "") + (ears ? " ears" : "") + (hears ? " hears" : "")} ref={box} data-tauri-drag-region>
      {hears ? (
        <span className="bar-george" data-tauri-drag-region>
          <Listening size={30} />
        </span>
      ) : (
        !ears && <span className="bar-dot" data-tauri-drag-region />
      )}
      <button className="bar-text" dir="auto" title={t("Open George")} onClick={() => void emit("bar:action", "open")}>
        {/* Keyed by the answer, so new words fade in and the ones already there stay put. */}
        {ears ? (
          <Listening size={38} hearing={phase !== "transcribing" || waiting} />
        ) : words.map((word, i) =>
          word.trim() ? (
            <span key={`${state?.key}:${i}`} className="bar-word">
              {word}
            </span>
          ) : (
            " "
          ),
        )}
      </button>
      {phase === "confirm" && state?.confirm ? (
        <span className="bar-confirm">
          <button className="bar-no" title={t("Don't do it")} onClick={() => void emit("bar:action", `confirm-no:${state.confirm!.id}`)}>
            {state.confirm.strict ? (
              <>
                {hebrew ? "לא" : t("No")} {!state.confirm.held && <Countdown until={state.confirm.until} />}
              </>
            ) : (
              hebrew ? "ביטול" : t("Cancel")
            )}
          </button>
          <button
            className={"bar-yes" + (state.confirm.strict ? " strict" : "")}
            title={state.confirm.strict ? t("Only happens if you press this") : t("Goes by itself when the time is up")}
            onClick={() => void emit("bar:action", `confirm-yes:${state.confirm!.id}`)}
          >
            {state.confirm.strict ? (
              hebrew ? "כן, תמשיך" : t("Yes, go on")
            ) : (
              <>
                {hebrew ? "שליחה" : t("Send")} {!state.confirm.held && <Countdown until={state.confirm.until} />}
              </>
            )}
            {state.confirm.enter && <kbd className="bar-key" aria-label="Return">⏎</kbd>}
          </button>
        </span>
      ) : phase === "recording" ? (
        <button className="bar-btn rec-stop" title={t("Done: give it to George")} onClick={() => void emit("bar:action", "record-stop")}>
          <IconStop size={22} />
        </button>
      ) : (
        <>
          {!ears && <button
            className={"bar-btn" + (state?.muted ? " off" : "")}
            title={state?.muted ? t("Read answers aloud") : t("Don't read answers aloud")}
            aria-pressed={!!state?.muted}
            onClick={() => void emit("bar:action", "mute")}
          >
            <IconSpeaker size={15} />
          </button>}
          <button className="bar-btn" title={t("Stop and close")} onClick={() => void emit("bar:action", "close")}>
            <IconX size={15} />
          </button>
        </>
      )}
    </div>
  );
}
