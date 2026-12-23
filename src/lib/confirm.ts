import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";

/** A step that can't be taken back, waiting for the user in the bar: see `confirm.rs`. */
export interface Asking {
  id: number;
  what: string;
  /** Money or a deletion: only a press lets it through, never the clock. */
  strict: boolean;
  /** When the countdown ends, in epoch milliseconds. */
  until: number;
  /** Return says yes now. It doesn't while the user is typing something else. */
  enter?: boolean;
  /** The clock stands still: the user is saying something. */
  held?: boolean;
}
export const useConfirm = create<{ asking: Asking | null }>(() => ({ asking: null }));

export function followConfirm(): () => void {
  const offs = [
    listen<Asking>("confirm:ask", ({ payload }) => useConfirm.setState({ asking: payload })),
    listen<{ id: number; on: boolean }>("confirm:enter", ({ payload }) =>
      useConfirm.setState(({ asking }) => ({ asking: asking?.id === payload.id ? { ...asking, enter: payload.on } : asking })),
    ),
    listen<{ id: number; on: boolean; until: number }>("confirm:held", ({ payload }) =>
      useConfirm.setState(({ asking }) => ({ asking: asking?.id === payload.id ? { ...asking, held: payload.on, until: payload.until } : asking })),
    ),
    listen<{ id: number }>("confirm:over", ({ payload }) => {
      if (useConfirm.getState().asking?.id === payload.id) useConfirm.setState({ asking: null });
    }),
  ];
  return () => offs.forEach((off) => void off.then((f) => f()));
}

/** `id` is the question the button belonged to: by now there may be another. */
export function answerConfirm(id: number, yes: boolean): void {
  const asking = useConfirm.getState().asking;
  if (asking?.id === id) void invoke("confirm_answer", { id: asking.id, yes }).catch(() => {});
}

/** Neither yes nor no: the user said what to change or add first. The step is put off, and
 *  whoever asked goes by those words, which it has been given by now, and asks again. */
export function putOff(id: number): void {
  if (useConfirm.getState().asking?.id === id) void invoke("confirm_answer", { id, yes: false, more: true }).catch(() => {});
}

const YES =
  /^(yes|yeah|yep|sure|ok|okay|go|go ahead|go for it|do it|send|send it|confirm|approved?|כן|תשלח|תשלחי|שלח|שלחי|אישור|מאשר|מאשרת|קדימה|יאללה|סבבה|בסדר|אוקיי|אוקי|תעשה את זה|oui|ja|s[ií]|да)( (yes|please|thanks|send|send it|do it|go ahead|כן|בבקשה|תודה|תשלח|שלח|את זה|אותו|אותה|מאשר|מאשרת))*$/;

/** "I approve", in so many words: nobody says that by the way, so it's enough for any step. */
const APPROVE =
  /^(אני |כן |אז |ג'?ורג |תשלח |שלח |אוקיי |אוקי |יאללה |סבבה |בסדר )*(מאשר|מאשרת|מאושר|מאשרים)( (את|זה|לך|לשלוח|את השליחה|השליחה|תשלח|שלח|תמשיך|בבקשה|תודה|גורג|כן|אישור|לו|לה|אותו|אותה|ההודעה))*$|^(כן )?יש (לך )?אישור( (לשלוח|תשלח|שלח|תודה|גורג))*$|^(yes |ok |okay )?(i |we )?(approve|approved|confirm|confirmed)( (it|that|this|the|message|send|please|george|yes|go|ahead|payment))*$/;

const wordsOf = (said: string) =>
  said
    .toLowerCase()
    .replace(/['’׳]/g, "")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();

export function approves(said: string): boolean {
  return APPROVE.test(wordsOf(said));
}

/** Whether this is plainly a yes. Everything else is a no: "no, don't", "wait, not him",
 *  a half-heard word. A step that can't be taken back isn't taken on a guess. */
export function saysYes(said: string): boolean {
  const t = said.toLowerCase().replace(/[^\p{L}\p{N}']+/gu, " ").trim();
  return YES.test(t) || approves(said);
}

const NO = /^(no|nope|אני לא|i dont|i do not|not approved|dont|do not|cancel|stop|wait|never mind|not|לא|אל|בטל|תבטל|תבטלי|עצור|תעצור|רגע|חכה|תחכה|עזוב)( |$)/;

/** Plainly a no, where not being sure has to mean waiting rather than no. */
export function saysNo(said: string): boolean {
  return NO.test(wordsOf(said));
}

/** A breath, a hum, or a noise written down as a word: "אה, אה", "אוווווו". */
const HUM = /^(uh|um|ah|oh|hmm+|mm+|אה+|אמ+|הממ*|מממ*)$|(.)\2{3,}/;
/** Only that it should wait. What comes next is what's meant. */
const WAIT = /^(רק |עוד |אז |גורג )*(רגע|שנייה|שניה|חכה|תחכה|חכי|תחכי|תמתין|wait|hold on|hang on|(just )?(a|one) (second|moment|minute|sec)|wait (a|one) (second|moment|minute|sec))( (רגע|אחד|אחת|שנייה|שניה|לי|בבקשה|גורג|please|george))*$/;
const REFUSES = /(^| )(לא|אל|no|nope|dont|do not|not|never mind|cancel|stop|בטל|תבטל|תבטלי|ביטול|עצור|תעצור|תעצרי|עזוב|תעזוב|תעזבי|אין צורך)( |$)/;
/** A no and nothing more. "No, write tomorrow" isn't one: that's what to do first. */
const ONLY_NO =
  /^((רגע|אה|אז|אוקיי|גורג|wait|hey|george|ok|okay|אני|i|לא|אל|no|nope|dont|do not|not|never mind|cancel|stop|בטל|תבטל|תבטלי|ביטול|עצור|תעצור|תעצרי|עזוב|תעזוב|תעזבי|אין צורך|לא צריך)( |$))+((תשלח|תשלחי|תשלחו|לשלוח|שולח|שולחים|תעשה|לעשות|תלחץ|ללחוץ|תמשיך|להמשיך|מאשר|מאשרת|מאושר|רוצה|צריך|צריכה|את|זה|אותו|אותה|ההודעה|הודעה|כלום|עכשיו|עדיין|בינתיים|בבקשה|תודה|גורג|לו|לה|להם|לא|אל|תבטל|עזוב|send|it|that|this|do|now|yet|please|thanks|thank you|the|message|approved?|want|to|george|no|dont|cancel)( |$))*$/;

/** What something said to a question comes to. `pass` isn't about it at all. */
export type Reply = "approve" | "yes" | "no" | "wait" | "more" | "pass";
export function replyTo(said: string): Reply {
  const words = wordsOf(said);
  if (!words) return "pass";
  if (approves(said)) return "approve";
  if (saysYes(said)) return "yes";
  if (WAIT.test(words)) return "wait";
  if (words.split(" ").every((word) => HUM.test(word))) return "pass";
  return REFUSES.test(words) && ONLY_NO.test(words) ? "no" : "more";
}

/** The user has begun to speak while a question waits: the clock stops, and what they
 *  say is the answer. Says which question, if there is one. */
export function beginAnswer(): number | null {
  const asking = useConfirm.getState().asking;
  if (!asking) return null;
  void invoke("confirm_hold").catch(() => {});
  return asking.id;
}

let draftBefore = false;
/** What's in the box in George's own window. While something is, with the caret in it,
 *  Return is for that and not a yes. `changed`: it was just written in, or emptied: the
 *  clock stops for someone writing as it does for someone speaking. */
export function writing(draft: boolean, changed?: boolean): void {
  const asked = !!useConfirm.getState().asking;
  if (draft === draftBefore && !(asked && changed !== undefined)) return;
  draftBefore = draft;
  void invoke("confirm_writing", { draft, changed: asked ? changed : undefined }).catch(() => {});
}

/** What's written in George's own window while a question waits, if it's an answer and no
 *  more. Anything else goes to whoever asked, as when it's said. */
export function answersInWriting(said: string): boolean {
  const { asking } = useConfirm.getState();
  if (!asking) return false;
  const reply = replyTo(said);
  if (reply === "wait") return beginAnswer() !== null;
  if (reply !== "approve" && reply !== "yes" && reply !== "no") return false;
  answerConfirm(asking.id, reply !== "no");
  return true;
}

/** What was heard wasn't an answer: the clock goes on. */
export function goOnAsking(): void {
  if (useConfirm.getState().asking) void invoke("confirm_release").catch(() => {});
}
