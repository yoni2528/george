export type HarnessId = "claude" | "codex" | "grok" | "gemini" | "opencode";

export interface TextPart {
  kind: "text";
  text: string;
}
export interface ToolPart {
  kind: "tool";
  id: string;
  name: string;
  detail: string;
  status: "running" | "done" | "error";
  /** A picture it made, by its path. */
  image?: string;
}
export type Part = TextPart | ToolPart;

export interface Message {
  id: string;
  role: "user" | "assistant";
  parts: Part[];
  /** Who answered, for an assistant message. */
  harness?: HarnessId;
  /** The model that did it in the live mode, which may not be the harness's. */
  by?: string;
  error?: string;
  /** The folder of the recording this message handed over. */
  recording?: string;
  /** Verified navigation offered for reuse. Named only by the user. */
  route?: string[];
  shortcut?: string;
  /** Stopped by the user before it finished. */
  stopped?: boolean;
}

/** Tokens a model took in for the first time, read back from its cache, and wrote. */
export interface TokenUse {
  fresh: number;
  reused: number;
  written: number;
}

export interface Conversation {
  id: string;
  title: string;
  updatedAt: number;
  messages: Message[];
  /** Each harness's own id for this conversation, once it has answered in it. */
  sessions: Partial<Record<HarnessId, string>>;
  /** How many of the messages each harness has already seen. */
  seen: Partial<Record<HarnessId, number>>;
  /** What it has used, per model by name. Chats from before this was counted have none. */
  tokens?: Record<string, TokenUse>;
}

export interface Harness {
  id: HarnessId;
  name: string;
  installed: boolean;
  version: string;
  path: string;
  install: string;
  /** What to run in Terminal to sign in. */
  sign_in: string;
}

export interface ModelInfo {
  id: string;
  name: string;
  note: string;
  bytes: number;
  downloaded: boolean;
  /** George runs it in itself: it needs no whisper.cpp. */
  own: boolean;
}

export interface AgentModel {
  id: string;
  name: string;
  efforts: string[];
  /** Whose it is, when the agent offers many companies' models. */
  provider: string;
  /** It can't be shown pictures. */
  blind: boolean;
}

/** What an agent that had to be asked said about its models. */
export interface Offer {
  id: HarnessId;
  models: AgentModel[];
  signed_in: boolean;
}

export interface Machine {
  claude_models: AgentModel[];
  codex_models: AgentModel[];
  harnesses: Harness[];
  whisper_server: boolean;
  homebrew: boolean;
  models: ModelInfo[];
  voices: [string, string][];
  /** agent-desktop's version; empty when it isn't installed. */
  agent_desktop: string;
  npm: boolean;
  home: string;
  language: string;
}

/** Something the agent learned from a recording and saved. */
export interface Routine {
  name: string;
  about: string;
}

export interface Settings {
  onboarded: boolean;
  /** Which version of the tour of the main screen has been shown, if any. */
  toured?: number;
  harness: HarnessId;
  /** A model name per harness; empty for its default. */
  models: Partial<Record<HarnessId, string>>;
  /** How hard each harness thinks; empty for its default. */
  efforts: Partial<Record<HarnessId, string>>;
  /** Act without asking: no sandbox and no approvals. */
  fullAccess: boolean;
  /** local: Whisper on this Mac · gemini: Google's API · off: typing only. */
  stt: "local" | "gemini" | "off";
  sttModel: string;
  /** Listening all the time, for "Hey George", rather than while a key is held. */
  handsFree: boolean;
  /** Seconds of quiet he goes on waiting for a reply in a conversation, before he waits for
   *  his name again. One of `REPLY_WAITS`. */
  replyWait: number;
  /** Looking for newer versions on GitHub. */
  updates: boolean;
  /** A language code like "he", or "auto". */
  language: string;
  /** The language George's own screens are in: "en", "he", or "auto" for the system's. */
  uiLanguage: string;
  geminiKey: string;
  /** A voice of the Mac's; empty for none. */
  voice: string;
  /** Read each answer aloud as it arrives. */
  autoSpeak: boolean;
  /** Spoken questions get written answers only. Set from the bar. */
  muted: boolean;
  /** Let George work on the screen. Pictures of it go to the model's company then. */
  desktop: boolean;
  /** On a Mac, the first picture goes as soon as the user begins to speak to George, before
   *  it's known what they'll ask. Off, none is taken until they've asked. */
  earlyLook: boolean;
  /** Codex was moved to GPT-6.1 Terra, the fast one at screen work. Once: what the user picks after stays. */
  movedToTerra?: boolean;
  /** Global hold-to-talk shortcut; empty for none. */
  talkKey: string;
  /** With a controller: its right stick moves the mouse in other apps. */
  padMouse: boolean;
  /** A small George mark that follows the pointer and shows what George is doing. */
  buddy: boolean;
  /** Hand the agent what's been said at each pause, so it starts before you finish. */
  headStart: boolean;
  /** A short sound the moment you stop talking, so you know you were heard. */
  chime: boolean;
  /** George listens to a game controller at all. */
  padEnabled: boolean;
  /** Controller button per action; empty for none. See PAD_ACTIONS. */
  padButtons: Record<string, string>;
}
