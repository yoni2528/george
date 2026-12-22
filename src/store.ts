import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { setLanguage, t } from "./i18n";
import type { AgentModel, Conversation, HarnessId, Machine, Message, Offer, Routine, Settings } from "./types";

const SETTINGS_KEY = "george.settings";
const CHATS_KEY = "george.conversations";

const DEFAULT_SETTINGS: Settings = {
  onboarded: false,
  harness: "claude",
  // What works well for most: quick on Claude, and Terra thinking a little more.
  models: { claude: "claude-sonnet-5-5", codex: "gpt-6.1-terra" },
  efforts: { claude: "low", codex: "medium" },
  fullAccess: false,
  stt: "off",
  sttModel: "turbo",
  handsFree: false,
  updates: true,
  language: "auto",
  uiLanguage: "auto",
  geminiKey: "",
  voice: "",
  autoSpeak: false,
  muted: false,
  desktop: false,
  talkKey: "alt+shift+Space",
  padMouse: true,
  buddy: true,
  headStart: true,
  chime: true,
  padEnabled: true,
  padButtons: {
    talk: "circle",
    stop: "square",
    dictate: "triangle",
    send: "cross",
    cancel: "circle",
    prev: "l1",
    next: "r1",
    new: "options",
  },
};

function load<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

function save(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* storage full or unavailable: the session still works */
  }
}

export const makeId = () => Math.random().toString(36).slice(2, 10) + Date.now().toString(36);

interface State {
  settings: Settings;
  machine: Machine | null;
  /** The models of the agents that have to be asked for them, once they've answered. */
  offers: Offer[];
  conversations: Conversation[];
  /** The open conversation; null for a new, empty chat. */
  activeId: string | null;
  /** Conversation id → the turn running in it. */
  running: Record<string, string>;
  /** Conversation id → messages waiting for its turn to end, as they were written. */
  waiting: Record<string, string[]>;
  /** Why the chats can't be saved; empty when they are. */
  unsaved: string;
  /** Conversations whose agent is thinking rather than writing. */
  thinking: Record<string, boolean>;
  routines: Routine[];
  settingsOpen: boolean;
  /** The page Settings is to open at, when something there is wanted. */
  settingsAt: string | null;
  sidebarOpen: boolean;

  setSetting: <K extends keyof Settings>(key: K, value: Settings[K]) => void;
  setMachine: (machine: Machine) => void;
  openConversation: (id: string | null) => void;
  deleteConversation: (id: string) => void;
  renameConversation: (id: string, title: string) => void;
  /** Change a conversation in place; creates nothing. */
  patchConversation: (id: string, change: (c: Conversation) => Conversation) => void;
  addConversation: (conversation: Conversation) => void;
  patchMessage: (conversationId: string, messageId: string, change: (m: Message) => Message) => void;
}

let saveTimer: ReturnType<typeof setTimeout> | undefined;
/** Nothing is written before what's there has been read: it would be written over. */
let chatsRead = false;

/** Write the chats to their file. They used to live in localStorage, which is small,
 *  and full it drops what it's given without a word. */
async function saveChats(): Promise<void> {
  clearTimeout(saveTimer);
  saveTimer = undefined;
  if (!chatsRead) return;
  try {
    await invoke("chats_write", { text: JSON.stringify(useStore.getState().conversations) });
    if (useStore.getState().unsaved) useStore.setState({ unsaved: "" });
  } catch (e) {
    useStore.setState({ unsaved: String(e) });
  }
}

/** Answers stream in word by word: write at most once a second, but do write. */
function saveChatsSoon() {
  saveTimer ??= setTimeout(() => void saveChats(), 1000);
}

/** Read the chats back, before the window is drawn. */
export async function loadChats(): Promise<void> {
  let chats: Conversation[] | null = null;
  try {
    const text = await invoke<string>("chats_read");
    if (text) chats = JSON.parse(text) as Conversation[];
  } catch (e) {
    // Unreadable isn't empty: it's left as it is, and the user is told.
    useStore.setState({ unsaved: String(e) });
    return;
  }
  const moving = !chats;
  chats ??= load<Conversation[]>(CHATS_KEY, []);
  useStore.setState({
    // A turn that was running when the app closed is over now.
    conversations: chats.map((c) => ({
      ...c,
      messages: c.messages.map((m) => ({
        ...m,
        parts: m.parts.map((p) => (p.kind === "tool" && p.status === "running" ? { ...p, status: "done" as const } : p)),
      })),
    })),
  });
  chatsRead = true;
  if (!moving) return;
  await saveChats();
  if (!useStore.getState().unsaved) localStorage.removeItem(CHATS_KEY);
}

/** Saved settings over the defaults; nested maps too, so a new action gets its default. */
function loadSettings(): Settings {
  // "milo" is what it was called before it was let out.
  const saved = load<Partial<Settings>>(SETTINGS_KEY, load("milo.settings", {}));
  const settings = {
    ...DEFAULT_SETTINGS,
    ...saved,
    // A model or effort chosen, even "Default", stays; one never chosen gets the default.
    models: { ...DEFAULT_SETTINGS.models, ...saved.models },
    efforts: { ...DEFAULT_SETTINGS.efforts, ...saved.efforts },
    padButtons: { ...DEFAULT_SETTINGS.padButtons, ...saved.padButtons },
  };
  // Only someone who had George before it: on a new Mac that model may not be available.
  if (!settings.movedToTerra && saved.onboarded) {
    settings.models = { ...settings.models, codex: "gpt-6.1-terra" };
    settings.movedToTerra = true;
    save(SETTINGS_KEY, settings);
  }
  return settings;
}

export const DEFAULT_PAD_BUTTONS = DEFAULT_SETTINGS.padButtons;

export const useStore = create<State>((set, get) => ({
  settings: loadSettings(),
  machine: null,
  offers: [],
  conversations: [],
  waiting: {},
  unsaved: "",
  activeId: null,
  running: {},
  thinking: {},
  routines: [],
  settingsOpen: false,
  settingsAt: null,
  sidebarOpen: true,

  setSetting: (key, value) => {
    const settings = { ...get().settings, [key]: value };
    set({ settings });
    save(SETTINGS_KEY, settings);
    if (key === "uiLanguage") setLanguage(String(value));
  },
  setMachine: (machine) => set({ machine }),
  openConversation: (id) => set({ activeId: id }),
  deleteConversation: (id) => {
    set((s) => ({
      conversations: s.conversations.filter((c) => c.id !== id),
      activeId: s.activeId === id ? null : s.activeId,
    }));
    saveChatsSoon();
  },
  renameConversation: (id, title) => get().patchConversation(id, (c) => ({ ...c, title })),
  patchConversation: (id, change) => {
    set((s) => ({ conversations: s.conversations.map((c) => (c.id === id ? change(c) : c)) }));
    saveChatsSoon();
  },
  addConversation: (conversation) => {
    set((s) => ({ conversations: [conversation, ...s.conversations], activeId: conversation.id }));
    saveChatsSoon();
  },
  patchMessage: (conversationId, messageId, change) =>
    get().patchConversation(conversationId, (c) => ({
      ...c,
      messages: c.messages.map((m) => (m.id === messageId ? change(m) : m)),
    })),
}));

export const HARNESS_NAMES: Record<HarnessId, string> = { claude: "Claude", codex: "Codex", grok: "Grok", gemini: "Gemini", opencode: "OpenCode", cursor: "Cursor" };
export const HARNESSES = Object.keys(HARNESS_NAMES) as HarnessId[];

const NO_MODELS: AgentModel[] = [];

/** The models an agent offers this user. Empty until it has been asked. */
export function modelsOf(s: Pick<State, "machine" | "offers">, harness: HarnessId): AgentModel[] {
  if (harness === "claude") return s.machine?.claude_models ?? NO_MODELS;
  if (harness === "codex") return s.machine?.codex_models ?? NO_MODELS;
  return s.offers.find((o) => o.id === harness)?.models ?? NO_MODELS;
}

/** The model that's picked for an agent, if its list knows it. The short names ("sonnet")
 *  still mean the newest of that kind. */
export function pickedModel(s: Pick<State, "machine" | "offers" | "settings">, harness: HarnessId): AgentModel | undefined {
  const id = s.settings.models[harness];
  if (!id) return undefined;
  const models = modelsOf(s, harness);
  return models.find((m) => m.id === id) ?? models.find((m) => m.id === `claude-${id}-5-5`);
}

/** Whether the agent is known not to be signed in. */
export function signedOut(s: Pick<State, "offers">, harness: HarnessId): boolean {
  return s.offers.some((o) => o.id === harness && !o.signed_in);
}

/** Who gets what's said, and the pictures of the screen. */
export function companyOf(s: Pick<State, "machine" | "offers" | "settings">): string {
  const { harness } = s.settings;
  if (harness !== "opencode") return { claude: "Anthropic", codex: "OpenAI", grok: "xAI", gemini: "Google", cursor: "Cursor" }[harness];
  const provider = pickedModel(s, harness)?.provider;
  return provider ? t("{provider} (through OpenCode)", { provider }) : t("the company whose model OpenCode uses");
}

/** Whether requests go to the live loop first. It runs on the
 *  same harness and model as the rest of the chat, if that can be shown pictures. */
export function usesLive(s: Pick<State, "machine" | "offers" | "settings">): boolean {
  const { settings, machine } = s;
  return settings.desktop && !!machine?.harnesses.some((h) => h.id === settings.harness && h.installed) && !pickedModel(s, settings.harness)?.blind;
}

/** The harnesses on this Mac that can answer. */
/** Whether the model that's picked can write speech down on this computer now: all of it
 *  is here, and so is whisper.cpp when it's one of Whisper's. */
export function modelReady(s: Pick<State, "machine" | "settings">): boolean {
  const model = s.machine?.models.find((m) => m.id === s.settings.sttModel);
  return !!model?.downloaded && (model.own || !!s.machine?.whisper_server);
}

export function installedHarnesses(machine: Machine | null): HarnessId[] {
  return (machine?.harnesses ?? []).filter((h) => h.installed).map((h) => h.id);
}
