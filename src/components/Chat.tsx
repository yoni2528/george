import { Fragment, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { COMPUTER, WINDOWS } from "../lib/system";
import { Listening } from "./Listening";
import { phoneTarget, usePhones } from "../lib/phone";
import { cannotListen, useEar } from "../lib/hands";
import { invoke } from "@tauri-apps/api/core";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { companyOf, HARNESSES, HARNESS_NAMES, installedHarnesses, modelsOf, pickedModel, signedOut, usesLive, useStore } from "../store";
import { addUse, chatUse, NO_TOKENS, short, totalOf } from "../lib/tokens";
import type { HarnessId, Message, Part, ToolPart } from "../types";
import { harnessLabel, messageText, sendMessage, stopTurn, warmUp } from "../lib/chat";
import { answersInWriting, writing } from "../lib/confirm";
import { savedRoute, shortcutName } from "../lib/navigation";
import { tryLocal } from "../lib/local";
import { discardRecording, elapsed, startRecording, stopRecording, tryRecording, useRecording } from "../lib/recording";
import { canListen, cancelListening, finishListening, speak, startListening, stopSpeaking, useVoice } from "../lib/voice";
import {
  IconArrowUp,
  IconCheck,
  IconCursor,
  IconChevronDown,
  IconChevronRight,
  IconCopy,
  IconEdit,
  IconMic,
  IconRecord,
  IconSidebar,
  IconSpeaker,
  IconStop,
  IconX,
} from "./icons";
import { George } from "./George";
import { isRtl, t } from "../i18n";

/* ── Who answers ─────────────────────────────────────────────────────── */

const HARNESS_NOTES: Record<HarnessId, string> = {
  claude: "Claude Code, on your Anthropic account",
  codex: "Codex, on your OpenAI account",
  grok: "Grok CLI, on your xAI account",
  gemini: "Antigravity CLI, on your Google account",
  opencode: "Any model you've set up in OpenCode",
};

function HarnessPicker() {
  const harness = useStore((s) => s.settings.harness);
  const machine = useStore((s) => s.machine);
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const here = installedHarnesses(machine);
  const offers = useStore((s) => s.offers);

  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", away);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("mousedown", away);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);

  return (
    <div className="picker" ref={box}>
      <button className="picker-btn" onClick={() => setOpen(!open)} aria-haspopup="menu" aria-expanded={open}>
        George <span className="picker-sub">{HARNESS_NAMES[harness]}</span>
        <IconChevronDown size={15} />
      </button>
      {open && (
        <div className="menu" role="menu">
          {HARNESSES.map((id) => {
            const installed = here.includes(id);
            return (
              <button
                key={id}
                role="menuitemradio"
                aria-checked={harness === id}
                className="menu-item"
                disabled={!installed}
                onClick={() => {
                  useStore.getState().setSetting("harness", id);
                  setOpen(false);
                }}
              >
                <span className="menu-text">
                  <span className="menu-title">{HARNESS_NAMES[id]}</span>
                  <span className="menu-note">{!installed ? t("Not installed on this {computer}", { computer: COMPUTER }) : signedOut({ offers }, id) ? t("Not signed in. See Settings, Assistant") : t(HARNESS_NOTES[id])}</span>
                </span>
                {harness === id && installed && <IconCheck size={17} />}
              </button>
            );
          })}
          <div className="menu-sep" />
          <button
            className="menu-item"
            onClick={() => {
              useStore.setState({ settingsOpen: true });
              setOpen(false);
            }}
          >
            <span className="menu-title">{t("Settings…")}</span>
          </button>
        </div>
      )}
    </div>
  );
}

/** A small chip that opens a list to pick one value from. */
function Dropdown({
  label,
  title,
  value,
  options,
  onPick,
}: {
  label: string;
  title: string;
  value: string;
  options: { id: string; name: string; note?: string; group?: string }[];
  onPick: (id: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [find, setFind] = useState("");
  const box = useRef<HTMLDivElement>(null);
  // OpenCode can offer hundreds of models: those are searched, not scrolled through.
  const many = options.length > 12;
  const words = many ? find.toLowerCase().split(/\s+/).filter(Boolean) : [];
  const shown = words.length ? options.filter((o) => words.every((w) => `${o.name} ${o.id}`.toLowerCase().includes(w))) : options;
  useEffect(() => {
    if (!open) return setFind("");
    const away = (e: MouseEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", away);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("mousedown", away);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);
  return (
    <div className="picker" ref={box}>
      <button className="chip" title={title} onClick={() => setOpen(!open)} aria-haspopup="menu" aria-expanded={open}>
        {label} <IconChevronDown size={13} />
      </button>
      {open && (
        <div className={"menu up" + (many ? " many" : "")} role="menu">
          <div className="menu-head">{title}</div>
          {many && (
            <input
              className="field menu-find"
              autoFocus
              placeholder={t("Find a model")}
              aria-label={t("Find a model")}
              spellCheck={false}
              value={find}
              onChange={(e) => setFind(e.target.value)}
            />
          )}
          {shown.length === 0 && <div className="menu-head">{t("Nothing by that name")}</div>}
          {shown.map((o, i) => (
            <Fragment key={o.id}>
              {o.group && o.group !== shown[i - 1]?.group && <div className="menu-head">{o.group}</div>}
              <button
                role="menuitemradio"
                aria-checked={value === o.id}
                className="menu-item"
                onClick={() => {
                  onPick(o.id);
                  setOpen(false);
                }}
              >
                <span className="menu-text">
                  <span className="menu-title">{o.name}</span>
                  {o.note && <span className="menu-note">{o.note}</span>}
                </span>
                {value === o.id && <IconCheck size={16} />}
              </button>
            </Fragment>
          ))}
        </div>
      )}
    </div>
  );
}

const EFFORT_NAMES: Record<string, [string, string]> = {
  none: ["None", "Answers without thinking first"],
  minimal: ["Minimal", "Hardly thinks first"],
  low: ["Low", "Quickest answers"],
  medium: ["Medium", "A balance of speed and depth"],
  high: ["High", "Thinks longer on hard problems"],
  xhigh: ["Extra high", "Slower, for the hardest work"],
  max: ["Max", "As much thinking as it takes"],
  ultra: ["Ultra", "The most it can do, and the slowest"],
};

/** Whether George listens for his name, and whether he's in a conversation now. */
function EarSwitch() {
  const on = useStore((s) => s.settings.handsFree);
  const able = useStore(() => !cannotListen());
  const awake = useEar((s) => s.state === "awake");
  if (!able)
    return (
      <button className="chip screen-switch" data-tour="hey" title={t("Talk with no key: say “Hey George”. Click to set it up.")} onClick={() => useStore.setState({ settingsOpen: true, settingsAt: "Listening" })}>
        <span className="screen-dot" /> {t("Hey George")}
      </button>
    );
  return (
    <button
      className={"chip screen-switch" + (on ? " on" : "")}
      role="switch"
      aria-checked={on}
      aria-label={t("Listen for Hey George")}
      data-tour="hey"
      title={on ? t("The microphone is on, waiting for “Hey George”. Click to go back to holding a key.") : t("Talk with no key: say “Hey George”. Click to turn on.")}
      onClick={() => useStore.getState().setSetting("handsFree", !on)}
    >
      <span className="screen-dot" /> {on && awake ? t("Listening") : t("Hey George")}
    </button>
  );
}

/** Whether the small George mark follows the pointer in every app. */
function BuddySwitch() {
  const on = useStore((s) => s.settings.buddy);
  return (
    <button
      className={"round ghost cursor-switch" + (on ? "" : " off")}
      role="switch"
      aria-checked={on}
      aria-label={t("George by the pointer")}
      data-tour="buddy"
      title={on ? t("A small George follows your pointer in every app. Click to hide it.") : t("Show a small George by your pointer in every app.")}
      onClick={() => useStore.getState().setSetting("buddy", !on)}
    >
      <IconCursor size={19} off={!on} />
    </button>
  );
}

/** Whether George works on the screen. The model is the chat's own. */
function ScreenSwitch() {
  const on = useStore(usesLive);
  const company = useStore(companyOf);
  const blind = useStore((s) => !!pickedModel(s, s.settings.harness)?.blind);
  return (
    <button
      className={"chip screen-switch" + (on ? " on" : "")}
      role="switch"
      aria-checked={on}
      aria-label={t("Work on the screen")}
      data-tour="screen"
      disabled={blind}
      title={blind ? t("The model you picked can't see pictures. Pick another to work on the screen.") : on ? t("George can see and use your screen. Pictures of it go to {company} while it works. Click to turn off.", { company }) : t("Let George see and use your screen. Pictures of it will go to {company} while it works.", { company })}
      onClick={() => useStore.getState().setSetting("desktop", !on)}
    >
      <span className="screen-dot" /> {on ? t("Screen on") : t("Screen off")}
    </button>
  );
}

/** The model and effort the next message goes out with, for the agent in use. */
function ModelControls() {
  const harness = useStore((s) => s.settings.harness);
  const model = useStore((s) => s.settings.models[harness] ?? "");
  const effort = useStore((s) => s.settings.efforts?.[harness] ?? "");
  const models = useStore((s) => modelsOf(s, harness));
  const picked = useStore((s) => pickedModel(s, harness));
  const wantsScreen = useStore((s) => s.settings.desktop);
  const set = (key: "models" | "efforts", value: string) => {
    const st = useStore.getState();
    st.setSetting(key, { ...st.settings[key], [harness]: value });
  };
  // A model picked before that the list doesn't know stays selectable.
  const modelOptions = [
    { id: "", name: t("Default"), note: t("Whatever {harness} is set to use", { harness: HARNESS_NAMES[harness] }) },
    // Small models answer fast and miss small buttons: in a test, two tasks in six.
    ...models.map((m) => ({
      id: m.id,
      name: m.name,
      group: m.provider || undefined,
      note: !wantsScreen ? undefined : m.blind ? t("Can't see the screen") : /haiku|luna/i.test(m.id) ? t("Quick, but may miss buttons on the screen") : undefined,
    })),
    ...(model && !picked ? [{ id: model, name: model }] : []),
  ];
  // What OpenCode's own default is, isn't known here.
  const levels = (picked ?? (harness === "opencode" ? undefined : models[0]))?.efforts ?? [];
  const effortOptions = [
    { id: "", name: t("Default"), note: t("The model's own setting") },
    ...levels.map((e) => ({ id: e, name: EFFORT_NAMES[e] ? t(EFFORT_NAMES[e][0]) : e, note: EFFORT_NAMES[e] ? t(EFFORT_NAMES[e][1]) : undefined })),
  ];
  // An effort the newly picked model doesn't take falls back to its default.
  useEffect(() => {
    if (effort && levels.length && !levels.includes(effort)) set("efforts", "");
  }, [model, harness]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <div className="chips" data-tour="model">
      <Dropdown
        title={t("Model")}
        label={picked?.name ?? (model || `${HARNESS_NAMES[harness]} · ${t("Default")}`)}
        value={model}
        options={modelOptions}
        onPick={(id) => set("models", id)}
      />
      {levels.length > 0 && (
        <Dropdown
          title={t("Effort")}
          label={effort ? (EFFORT_NAMES[effort] ? t(EFFORT_NAMES[effort][0]) : effort) : t("Effort")}
          value={effort}
          options={effortOptions}
          onPick={(id) => set("efforts", id)}
        />
      )}
      <ScreenSwitch />
      <EarSwitch />
    </div>
  );
}

/* ── Messages ────────────────────────────────────────────────────────── */

function CodeBlock({ children }: { children?: ReactNode }) {
  const ref = useRef<HTMLPreElement>(null);
  const [copied, setCopied] = useState(false);
  // The fenced block's language rides on the <code> element Markdown put inside.
  const inner = children as { props?: { className?: string } } | undefined;
  const language = /language-(\w+)/.exec(inner?.props?.className ?? "")?.[1];
  return (
    <div className="code">
      <div className="code-head">
        <span>{language ?? "code"}</span>
        <button
          onClick={() => {
            void navigator.clipboard.writeText(ref.current?.innerText ?? "");
            setCopied(true);
            setTimeout(() => setCopied(false), 1400);
          }}
        >
          {copied ? <IconCheck size={14} /> : <IconCopy size={14} />} {copied ? t("Copied") : t("Copy")}
        </button>
      </div>
      <pre ref={ref}>{children}</pre>
    </div>
  );
}

/** A piece George cut out of the screen. */
function Cut({ path }: { path: string }) {
  const [src, setSrc] = useState("");
  const [gone, setGone] = useState(false);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    void invoke<string>("cut_read", { path }).then(setSrc, () => setGone(true));
  }, [path]);
  if (gone) return <div className="cut-gone">{t("The picture isn't there any more")}</div>;
  return (
    <div className="cut">
      {src && <img src={src} alt={t("A part of the screen")} />}
      <div className="cut-actions">
        <button
          className="btn small"
          onClick={() =>
            void invoke("cut_copy", { path }).then(() => {
              setCopied(true);
              setTimeout(() => setCopied(false), 1400);
            }, () => setGone(true))
          }
        >
          {copied ? t("Copied") : t("Copy")}
        </button>
        <button className="btn small" onClick={() => void invoke("cut_reveal", { path }).catch(() => setGone(true))}>
          {WINDOWS ? t("Show in folder") : t("Show in Finder")}
        </button>
      </div>
    </div>
  );
}

const TOOL_VERBS: Record<string, [string, string]> = {
  Draw: ["Drawing", "Drew"],
  Erase: ["Erasing", "Erased"],
  Cut: ["Cutting out a picture", "Cut out a picture"],
  // What Codex says before it acts: shown as it is.
  Note: ["", ""],
  Bash: ["Running", "Ran"],
  Shell: ["Running", "Ran"],
  Read: ["Reading", "Read"],
  Edit: ["Editing", "Edited"],
  Write: ["Writing", "Wrote"],
  Grep: ["Searching for", "Searched for"],
  Glob: ["Looking for", "Looked for"],
  WebSearch: ["Searching the web for", "Searched the web for"],
  WebFetch: ["Reading", "Read"],
  Task: ["Delegating", "Delegated"],
  Agent: ["Delegating", "Delegated"],
};

function toolLine(tool: ToolPart): string {
  const verbs = TOOL_VERBS[tool.name];
  const verb = verbs ? t(verbs[tool.status === "running" ? 0 : 1]) : tool.name;
  const detail = tool.detail.split("\n")[0];
  if (tool.status === "error") return t("Didn't work: {what}", { what: detail || tool.name });
  return detail ? `${verb} ${detail}`.trim() : verb;
}

/** A run of tool calls: one quiet line while working, folded away when done. */
function Activity({ tools, live }: { tools: ToolPart[]; live: boolean }) {
  const [open, setOpen] = useState(false);
  const current = tools[tools.length - 1];
  const busy = live && current.status === "running";
  const failed = tools.filter((t) => t.status === "error").length;
  const summary = busy
    ? toolLine(current)
    : tools.length === 1
      ? toolLine(current)
      : t("Worked through {n} steps", { n: tools.length }) + (failed ? ` · ${failed === 1 ? t("1 failed") : t("{n} failed", { n: failed })}` : "");
  return (
    <div className="activity">
      <button className={"activity-line" + (busy ? " busy" : "") + (!busy && tools.length === 1 && failed ? " failed" : "")} onClick={() => setOpen(!open)} aria-expanded={open}>
        <span className="activity-text" dir="auto">
          {summary}
        </span>
        {tools.length > 1 &&
          (open ? (
            <IconChevronDown size={14} />
          ) : (
            // The folded chevron points the way the text reads.
            <span style={{ display: "inline-flex", transform: isRtl() ? "scaleX(-1)" : undefined }}>
              <IconChevronRight size={14} />
            </span>
          ))}
      </button>
      {open && tools.length > 1 && (
        <div className="activity-steps">
          {tools.map((t) => (
            <div key={t.id} className={"activity-step" + (t.status === "error" ? " failed" : "")}>
              {toolLine(t)}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

/** Text as it is, tool calls gathered into runs. */
function blocks(parts: Part[]): ({ kind: "text"; text: string } | { kind: "tools"; tools: ToolPart[] })[] {
  const out: ({ kind: "text"; text: string } | { kind: "tools"; tools: ToolPart[] })[] = [];
  for (const part of parts) {
    const last = out[out.length - 1];
    if (part.kind === "tool") {
      if (last?.kind === "tools") last.tools.push(part);
      else out.push({ kind: "tools", tools: [part] });
    } else if (part.text.trim()) out.push({ kind: "text", text: part.text });
  }
  return out;
}

/** Shown under an answer whose steps were turned down because George may not act on
 *  its own yet: the one setting that fixes it, right where it's needed. */
function AccessNote() {
  return (
    <div className="access-note">
      <div>
        <div className="access-title">{t("George isn't allowed to run commands yet")}</div>
        <div className="access-text">
          {t("Allow it to act without asking and send the request again. It will be able to run any command on this {computer} with no confirmation.", { computer: COMPUTER })}
        </div>
      </div>
      <button className="btn small" onClick={() => useStore.getState().setSetting("fullAccess", true)}>
        {t("Allow")}
      </button>
    </div>
  );
}

function SaveRoute({ message }: { message: Message }) {
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState("");
  const key = shortcutName(name);
  const taken = !!key && !!savedRoute(useStore.getState().conversations, key);
  const change = (shortcut?: string) => {
    const st = useStore.getState();
    const chat = st.conversations.find((c) => c.messages.some((m) => m.id === message.id));
    if (!chat || (shortcut && savedRoute(st.conversations, shortcut))) return;
    st.patchMessage(chat.id, message.id, (m) => ({ ...m, shortcut }));
    setEditing(false);
  };
  if (message.shortcut) return (
    <div className="saved-route">
      <span>{t("Say or type “shortcut {name}”", { name: message.shortcut })}</span>
      <button className="btn small" onClick={() => change()}>{t("Forget shortcut")}</button>
    </div>
  );
  if (!editing) return <button className="btn small" onClick={() => setEditing(true)}>{t("Save navigation shortcut")}</button>;
  return (
    <form className="saved-route" onSubmit={(e) => { e.preventDefault(); if (key && !taken) change(key); }}>
      <div>{t("Only these destinations will open. Deleting this chat also removes the shortcut.")}</div>
      <ol>{message.route?.map((step, i) => <li key={i}><bdi>{step}</bdi></li>)}</ol>
      <input autoFocus dir="auto" aria-label={t("Shortcut name")} placeholder={t("Shortcut name")} maxLength={40}
        value={name} onChange={(e) => setName(e.target.value)} />
      <button className="btn small" disabled={!key || taken}>{t("Save")}</button>
      <button type="button" className="btn small" onClick={() => setEditing(false)}>{t("Cancel")}</button>
      {taken && <span>{t("That shortcut name is taken.")}</span>}
    </form>
  );
}

function AssistantMessage({ message, live, thinking, last }: { message: Message; live: boolean; thinking: boolean; last: boolean }) {
  const limited = useStore((s) => !s.settings.fullAccess);
  // A click that missed has nothing to do with what the agent may run.
  const refused = last && !live && limited && !message.by && message.parts.some((p) => p.kind === "tool" && p.status === "error");
  const speaking = useVoice((s) => s.speaking === message.id);
  const hasVoice = useStore((s) => !!s.settings.voice);
  const [copied, setCopied] = useState(false);
  const shown = blocks(message.parts);
  const text = messageText(message);
  return (
    <div className="msg assistant">
      {shown.map((block, i) =>
        block.kind === "tools" ? (
          <Fragment key={i}>
            <Activity tools={block.tools} live={live && i === shown.length - 1} />
            {block.tools.map((t) => t.image && <Cut key={t.id} path={t.image} />)}
          </Fragment>
        ) : (
          <div key={i} className="prose" dir="auto">
            <ReactMarkdown
              remarkPlugins={[remarkGfm]}
              components={{
                pre: ({ children }) => <CodeBlock>{children}</CodeBlock>,
                // Never fetched: an address alone can carry off what the agent knows.
                img: ({ alt, src }) => <span className="img-note">[{alt || t("image")}: {String(src ?? "").slice(0, 120)}]</span>,
                a: ({ href, children }) => (
                  <a
                    href={href}
                    title={href}
                    onClick={(e) => {
                      e.preventDefault();
                      if (href) void invoke("open_link", { url: href }).catch(() => {});
                    }}
                  >
                    {children}
                  </a>
                ),
              }}
            >
              {block.text}
            </ReactMarkdown>
          </div>
        ),
      )}
      {live && thinking && (
        <div className="thinking" aria-label={t("Thinking")}>
          <span className="thinking-dot" />
        </div>
      )}
      {message.error && <div className="msg-error">{t(message.error)}</div>}
      {message.stopped && <div className="msg-note">{t("Stopped")}</div>}
      {refused && <AccessNote />}
      {!live && message.route?.length && !message.stopped && !message.error ? <SaveRoute message={message} /> : null}
      {!live && text && (
        <div className="msg-actions">
          <button
            title={t("Copy")}
            onClick={() => {
              void navigator.clipboard.writeText(text);
              setCopied(true);
              setTimeout(() => setCopied(false), 1400);
            }}
          >
            {copied ? <IconCheck size={16} /> : <IconCopy size={16} />}
          </button>
          {hasVoice && (
            <button title={speaking ? t("Stop reading") : t("Read aloud")} onClick={() => (speaking ? stopSpeaking() : void speak(text, message.id))}>
              {speaking ? <IconStop size={16} /> : <IconSpeaker size={16} />}
            </button>
          )}
          <span className="msg-by">{message.by ? t("{name}, live", { name: message.by }) : harnessLabel(message.harness)}</span>
        </div>
      )}
    </div>
  );
}

function Messages({ conversationId }: { conversationId: string }) {
  const messages = useStore((s) => s.conversations.find((c) => c.id === conversationId)?.messages);
  const live = useStore((s) => !!s.running[conversationId]);
  const thinking = useStore((s) => !!s.thinking[conversationId]);
  const waiting = useStore((s) => s.waiting[conversationId]);
  const scroller = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);

  // Follow the answer down, unless the reader has scrolled up to look at something.
  useLayoutEffect(() => {
    const el = scroller.current;
    if (el && pinned.current) el.scrollTop = el.scrollHeight;
  }, [messages, thinking]);
  useLayoutEffect(() => {
    pinned.current = true;
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [conversationId]);

  const list = messages ?? [];
  return (
    <div
      className="scroller"
      id="conversation"
      ref={scroller}
      onScroll={(e) => {
        const el = e.currentTarget;
        pinned.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
      }}
    >
      <div className="column">
        {list.map((m, i) =>
          m.role === "user" ? (
            <div key={m.id} className="msg user">
              <div className="bubble" dir="auto">
                {messageText(m)}
              </div>
              {m.stopped && <div className="msg-note">{t("Not sent")}</div>}
            </div>
          ) : (
            <AssistantMessage key={m.id} message={m} live={live && i === list.length - 1} thinking={thinking} last={i === list.length - 1} />
          ),
        )}
        {waiting?.map((text, i) => (
          <div key={i} className="msg user waiting">
            <div className="bubble" dir="auto">
              {text}
            </div>
            <div className="msg-note">{t("Next, when this is done")}</div>
          </div>
        ))}
      </div>
    </div>
  );
}

/* ── Showing George how ────────────────────────────────────────────────── */

function RecordingStrip() {
  const { active, since, steps, busy, note } = useRecording();
  const [, tick] = useState(0);
  useEffect(() => {
    if (!active) return;
    const timer = setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(timer);
  }, [active]);
  if (!active) return note ? <div className="composer-error">{t(note)}</div> : null;
  return (
    <div className="recording-strip">
      <span className="rec-dot" />
      <div className="recording-text">
        <div>
          {t("Recording")} · {steps === 1 ? t("1 step") : t("{n} steps", { n: steps })} · {elapsed(since)}
        </div>
        <div className="recording-note">
          {note ? t(note) : t("Do it the way you normally would, in any app. Clicks, typing and screenshots are recorded; password fields aren't.")}
        </div>
      </div>
      <button className="btn small" disabled={busy} onClick={() => void discardRecording()}>
        {t("Discard")}
      </button>
      <button className="btn small primary" disabled={busy} onClick={() => void stopRecording()}>
        {t("Done")}
      </button>
    </div>
  );
}

/* ── Composer ────────────────────────────────────────────────────────── */

function Composer({ conversationId, hero }: { conversationId: string | null; hero?: boolean }) {
  const [text, setText] = useState("");
  const area = useRef<HTMLTextAreaElement>(null);
  const live = useStore((s) => !!conversationId && !!s.running[conversationId]);
  const harness = useStore((s) => s.settings.harness);
  const mic = useVoice((s) => s.mic);
  const voiceError = useVoice((s) => s.error);
  const recording = useRecording((s) => s.active || s.busy);
  // Re-read when the voice setup changes.
  useStore((s) => s.settings.stt + s.settings.sttModel + s.settings.geminiKey + (s.machine ? "1" : "0"));
  const listens = canListen();
  const onPhone = usePhones((s) => s.phones.find((p) => p.device === s.target));

  useLayoutEffect(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = Math.min(el.scrollHeight, 220) + "px";
  }, [text]);
  useEffect(() => {
    area.current?.focus();
    // Have its agent running by the time something is sent.
    warmUp(conversationId);
  }, [conversationId, harness]);
  const [here, setHere] = useState(false);
  const was = useRef(text);
  useEffect(() => {
    const changed = text === was.current ? undefined : !!text.trim();
    was.current = text;
    writing(here && mic === "idle" && !!text.trim(), changed);
  }, [text, here, mic]);
  useEffect(() => () => writing(false, false), []);
  // The controller's ✕ sends what's written, like Return.
  const sendRef = useRef(() => {});
  useEffect(() => {
    const onSend = () => sendRef.current();
    window.addEventListener("george:send", onSend);
    return () => window.removeEventListener("george:send", onSend);
  }, []);

  const submit = () => {
    // While the agent works, a message is added to what it's doing.
    if (!text.trim()) return;
    const said = text;
    setText("");
    if (answersInWriting(said) || tryRecording(said, false)) return;
    // "open Safari" needs no agent. Anything that would act on the app in front
    // isn't tried from here, where the app in front is George.
    const phone = phoneTarget();
    if (phone) return void sendMessage(said, { phone });
    void tryLocal(said, "").then((handled) => {
      if (!handled) void sendMessage(said);
    });
  };

  sendRef.current = submit;

  const dictate = async () => {
    if (mic === "idle") return void startListening();
    if (mic !== "recording") return;
    const heard = await finishListening();
    if (heard) setText((t) => (t.trim() ? t.trimEnd() + " " : "") + heard);
    area.current?.focus();
  };

  return (
    <div className={"composer-wrap" + (hero ? " hero" : "")}>
      <RecordingStrip />
      <div className={"composer" + (mic !== "idle" ? " listening" : "")} data-tour="ask">
        {mic === "idle" ? (
          <textarea
            ref={area}
            rows={1}
            // Empty, "auto" reads as left to right, and the placeholder would sit on the
            // wrong side in Hebrew: follow the page until something is written.
            dir={text ? "auto" : undefined}
            placeholder={onPhone ? t("Ask for something on {phone}", { phone: onPhone.name }) : t("Ask anything")}
            value={text}
            onChange={(e) => setText(e.target.value)}
            onFocus={() => setHere(true)}
            onBlur={() => setHere(false)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                submit();
              }
            }}
          />
        ) : (
          <div className="listening-line">
            <Listening size={34} hearing={mic === "recording"} />
          </div>
        )}
        <div className="composer-row">
          <ModelControls />
          <div className="composer-end">
            {mic === "recording" && (
              <button className="round ghost" title={t("Cancel")} onClick={cancelListening}>
                <IconX size={18} />
              </button>
            )}
            {mic === "idle" && <BuddySwitch />}
            {mic === "idle" && !recording && (
              <button className="round ghost" data-tour="record" title={t("Show George how: record what you do")} onClick={() => void startRecording()}>
                <IconRecord size={19} />
              </button>
            )}
            {listens && (
              <button
                className={"round ghost" + (mic === "recording" ? " rec" : "")}
                title={mic === "recording" ? t("Done") : t("Dictate")}
                data-tour="talk"
                disabled={mic === "transcribing"}
                onClick={() => void dictate()}
              >
                {mic === "recording" ? <IconCheck size={18} /> : mic === "transcribing" ? <span className="spinner" /> : <IconMic size={19} />}
              </button>
            )}
            {live && !text.trim() ? (
              <button className="round solid" title={t("Stop")} onClick={() => conversationId && stopTurn(conversationId)}>
                <IconStop size={18} />
              </button>
            ) : (
              <button
                className="round solid"
                title={live ? t("Add to what it's working on") : t("Send")}
                disabled={!text.trim() || mic !== "idle"}
                onClick={submit}
              >
                <IconArrowUp size={19} />
              </button>
            )}
          </div>
        </div>
      </div>
      {voiceError && <div className="composer-error">{t(voiceError)}</div>}
      {!hero && <div className="composer-foot">{onPhone ? t("George acts on {phone} through {harness}. Check important results.", { phone: onPhone.name, harness: HARNESS_NAMES[harness] }) : t("George acts on your {computer} through {harness}. Check important results.", { computer: COMPUTER, harness: HARNESS_NAMES[harness] })}</div>}
    </div>
  );
}

/* ── Tokens ──────────────────────────────────────────────────────────── */

/** What this chat has used so far, and by whom. */
function TokenCount({ conversationId }: { conversationId: string }) {
  const conversations = useStore((s) => s.conversations);
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("mousedown", away);
    return () => window.removeEventListener("mousedown", away);
  }, [open]);
  const conversation = conversations.find((c) => c.id === conversationId);
  const mine = chatUse(conversation);
  if (!totalOf(mine)) return null;
  const all = conversations.map(chatUse).reduce(addUse, NO_TOKENS);
  const models = Object.entries(conversation?.tokens ?? {}).sort((a, b) => totalOf(b[1]) - totalOf(a[1]));
  return (
    <div className="picker token-count" ref={box}>
      <button className="chip" onClick={() => setOpen(!open)} aria-expanded={open} title={t("Tokens used in this chat")}>
        {t("{n} tokens", { n: short(totalOf(mine)) })}
      </button>
      {open && (
        <div className="menu tokens" role="dialog" aria-label={t("Tokens")}>
          <table>
            <thead>
              <tr>
                <th>{t("This chat")}</th>
                <th>{t("New")}</th>
                <th>{t("Reused")}</th>
                <th>{t("Written")}</th>
              </tr>
            </thead>
            <tbody>
              {models.map(([name, use]) => (
                <tr key={name}>
                  <td>{name}</td>
                  <td>{short(use.fresh)}</td>
                  <td>{short(use.reused)}</td>
                  <td>{short(use.written)}</td>
                </tr>
              ))}
              <tr className="sum">
                <td>{t("All chats")}</td>
                <td>{short(all.fresh)}</td>
                <td>{short(all.reused)}</td>
                <td>{short(all.written)}</td>
              </tr>
            </tbody>
          </table>
          <p>{t("Reused tokens were read before, so they count for much less. In the live mode, each picture of the screen is new tokens.")}</p>
        </div>
      )}
    </div>
  );
}

/* ── The chat page ───────────────────────────────────────────────────── */

export function Chat() {
  const activeId = useStore((s) => s.activeId);
  const exists = useStore((s) => !!s.activeId && s.conversations.some((c) => c.id === s.activeId));
  const sidebarOpen = useStore((s) => s.sidebarOpen);
  const empty = !activeId || !exists;

  return (
    <main className="chat">
      <header className={"chat-head" + (sidebarOpen ? "" : " bare")} data-tauri-drag-region>
        {!sidebarOpen && (
          <>
            <button className="icon-btn" title={t("Open sidebar")} onClick={() => useStore.setState({ sidebarOpen: true })}>
              <IconSidebar size={19} />
            </button>
            <button className="icon-btn" title={t("New chat")} onClick={() => useStore.getState().openConversation(null)}>
              <IconEdit size={18} />
            </button>
          </>
        )}
        <HarnessPicker />
        {activeId && exists && <TokenCount conversationId={activeId} />}
      </header>
      {empty ? (
        <div className="hero-page">
          <div className="hero-mark">
            <George size={112} alive />
          </div>
          <h1>{t("What can I help with?")}</h1>
          <Composer conversationId={null} hero />
        </div>
      ) : (
        <>
          <Messages conversationId={activeId} />
          <Composer conversationId={activeId} />
        </>
      )}
    </main>
  );
}
