import { invoke } from "@tauri-apps/api/core";
import type { LocalAction } from "./local";

/** How long everything takes, for finding what to speed up. One line per request goes
 *  to `timings.jsonl`, on this Mac only; `scripts/timings.mjs` sums them up. What the
 *  user said isn't in it, only how long it was; what the agent ran is, cut short. */

/** When this build was made: tells before an improvement from after it. */
declare const __BUILD__: string;

/** One hold of the talk key, filled in as it goes. Times are epoch milliseconds. */
export interface Speech {
  downAt: number;
  /** Let go: the user is now waiting. */
  upAt?: number;
  /** The whole transcript is there. */
  textAt?: number;
  /** The transcript was already under way from a pause before the key was let go. */
  early?: boolean;
  /** Hands-free: detector silence and the wall time of the final audio event. */
  quietMs?: number;
  endAt?: number;
  transcriptMs?: number;
  short?: boolean;
  pauseReason?: string;
}

interface Step {
  name: string;
  detail: string;
  from: number;
  to?: number;
  status: string;
}

export interface Meta {
  harness: string;
  model: string;
  effort: string;
  /** live: screen loop · agent: harness · shortcut: verified local navigation. */
  finding: string;
  device?: "computer" | "phone";
  spoken: boolean;
  /** Characters in the message, and how many messages came before it. */
  chars: number;
  before: number;
  /** It had to wait for the turn before it. */
  queued: boolean;
}

/** One request to the agent, from asking to the end of its turn. */
export interface Request {
  meta: Meta;
  speech?: Speech;
  askedAt: number;
  sentAt?: number;
  /** How long its agent took to start, if it wasn't running. */
  bootMs?: number;
  /** The first sign of life from the agent, whatever it is. */
  signAt?: number;
  wordAt?: number;
  soundAt?: number;
  /** How long the voice for the first words took to make. */
  voiceMs?: number;
  steps: Map<string, Step>;
  /** Messages added while it worked. */
  added: number[];
  overAt?: number;
  end: "done" | "stopped" | "error";
  /** The answers it writes, to know its voice from another's. */
  answers: Set<string>;
  written?: boolean;
  screen?: Record<string, number | boolean>;
}

/** Requests not yet written down. */
const open = new Set<Request>();

export function beginRequest(meta: Meta, answerId: string, speech?: Speech): Request {
  const request: Request = { meta, speech, askedAt: Date.now(), steps: new Map(), added: [], end: "done", answers: new Set([answerId]) };
  open.add(request);
  return request;
}

/** Something from the agent. `at` is when the native side saw it. */
export function noteEvent(
  request: Request,
  event: { type: string; at?: number; text?: string; id?: string; name?: string; detail?: string; status?: string; bootMs?: number },
): void {
  const at = event.at ?? Date.now();
  if (event.type === "sent") {
    request.sentAt = at;
    request.bootMs = event.bootMs;
    return;
  }
  if (event.type === "session" || event.type === "usage" || event.type === "unheard") return;
  request.signAt ??= at;
  if (event.type === "delta" && event.text?.trim()) request.wordAt ??= at;
  if (event.type === "error") request.end = "error";
  // A remark of Codex's is shown as a step, but nothing was done.
  if (event.type !== "tool" || !event.id || event.name === "Note") return;
  if (!request.steps.has(event.id)) {
    // The end of something a turn before this one began.
    if (!event.name) return;
    request.steps.set(event.id, { name: event.name ?? "", detail: event.detail ?? "", from: at, status: event.status ?? "" });
  }
  const step = request.steps.get(event.id)!;
  step.status = event.status ?? step.status;
  if (event.detail) step.detail = event.detail;
  if (event.status !== "running") step.to = at;
}

/** The voice began to play. Only the first time counts. */
export function noteSound(answerId: string, at: number, voiceMs: number): void {
  for (const request of open) {
    if (!request.answers.has(answerId) || request.soundAt) continue;
    request.soundAt = at;
    request.voiceMs = voiceMs;
    if (request.overAt) write(request);
  }
}

/** How long to wait for an answer's voice once the answer is over. */
const VOICE_WAIT_MS = 20_000;

/** The turn is over. If its answer is still about to be read out, that's waited for. */
export function endRequest(request: Request, at: number, voiceComing: boolean): void {
  request.overAt = at;
  // Even with no voice to wait for, the turn's last events may still be on their way.
  setTimeout(() => write(request), voiceComing && !request.soundAt ? VOICE_WAIT_MS : 500);
}

/** Time covered by at least one step: steps running side by side count once. */
function covered(steps: { from: number; to: number }[]): number {
  let total = 0;
  let until = -Infinity;
  for (const s of [...steps].sort((a, b) => a.from - b.from)) {
    total += Math.max(0, s.to - Math.max(s.from, until));
    until = Math.max(until, s.to);
  }
  return total;
}

function handsTiming(speech: Speech | undefined, end: number) {
  if (speech?.endAt === undefined || speech.quietMs === undefined) return {};
  return {
    silence: speech.quietMs,
    whisper: speech.transcriptMs,
    // Estimate from the last voiced frame, not from an adjustable pause threshold.
    afterSpeech: end - speech.endAt + speech.quietMs,
  };
}

/** The line that's written. Times count from when the user began to wait: the key let
 *  go, or the message sent. With a head start, some come out negative: done before
 *  the user had finished talking. */
export function summary(r: Request): Record<string, unknown> {
  const overAt = r.overAt ?? Date.now();
  const zero = r.speech?.upAt ?? r.askedAt;
  const since = (at?: number) => (at === undefined ? undefined : at - zero);
  const steps = [...r.steps.values()].map((s) => ({ ...s, to: s.to ?? overAt }));
  const tools = covered(steps);
  const headStart = !!r.speech && (r.speech.upAt === undefined || r.askedAt < r.speech.upAt);
  const ready = headStart ? r.askedAt : (r.speech?.textAt ?? r.askedAt);
  return {
    time: new Date(zero).toISOString(),
    build: __BUILD__,
    kind: "agent",
    ...r.meta,
    screen: r.screen,
    short: r.speech?.short,
    pauseReason: r.speech?.pauseReason,
    headStart,
    end: r.end,
    ms: {
      ...handsTiming(r.speech, overAt),
      // From the last sound said to the first thing done: what the user feels as the wait.
      stepAfterSpeech: steps.length && r.speech?.endAt !== undefined && r.speech.quietMs !== undefined ? Math.min(...steps.map((s) => s.from)) - r.speech.endAt + r.speech.quietMs : undefined,
      talking: r.speech?.upAt && r.speech.upAt - r.speech.downAt,
      transcribe: r.speech?.upAt && r.speech.textAt && r.speech.textAt - r.speech.upAt,
      toAgent: r.sentAt && r.sentAt - ready,
      agentStart: r.bootMs,
      firstSign: r.sentAt && r.signAt && r.signAt - r.sentAt,
      firstStep: since(steps.length ? Math.min(...steps.map((s) => s.from)) : undefined),
      firstWord: since(r.wordAt),
      firstSound: since(r.soundAt),
      makeVoice: r.voiceMs,
      tools,
      model: r.sentAt && overAt - r.sentAt - tools,
      total: overAt - zero,
    },
    earlyTranscript: r.speech?.early,
    added: r.added.map((at) => at - zero),
    steps: steps.map((s) => ({ name: s.name, detail: s.detail.split("\n")[0].slice(0, 200), from: s.from - zero, ms: s.to - s.from, status: s.status })),
  };
}

function save(line: Record<string, unknown>): void {
  void invoke("timing_write", { line }).catch(() => {});
}

function write(request: Request): void {
  if (request.written) return;
  request.written = true;
  open.delete(request);
  save(summary(request));
}

/** Something George did itself, with no agent. */
export function noteLocal(action: LocalAction, startedAt: number, ok: boolean, speech?: Speech): void {
  const now = Date.now();
  const zero = speech?.upAt ?? startedAt;
  save({
    time: new Date(zero).toISOString(),
    build: __BUILD__,
    kind: "local",
    device: "computer",
    short: speech?.short,
    pauseReason: speech?.pauseReason,
    spoken: !!speech,
    action: action.kind,
    // What it tried to open or press. Not what was typed: that's the user's own words.
    detail: "name" in action ? action.name : action.kind === "scroll" ? `${action.lines}` : action.kind === "tab" ? (action.left ? "left" : "right") : undefined,
    end: ok ? "done" : "error",
    ms: {
      ...handsTiming(speech, now),
      talking: speech?.upAt && speech.upAt - speech.downAt,
      transcribe: speech?.upAt && speech.textAt && speech.textAt - speech.upAt,
      act: now - startedAt,
      total: now - zero,
    },
    earlyTranscript: speech?.early,
  });
}
