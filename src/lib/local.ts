import { invoke } from "@tauri-apps/api/core";
import { t } from "../i18n";
import { create } from "zustand";
import { differsFromLocal, explicitFact, memoryCommand, observe, remember } from "./memory";
import { shortcutRequest } from "./navigation";
import { noteLocal, type Speech } from "./timing";
import { WINDOWS } from "./system";

/** One of the things George does itself, with no model: see `local.rs`. */
export type LocalAction =
  | { kind: "scroll"; lines: number }
  | { kind: "keys"; combo: string }
  | { kind: "type"; text: string }
  | { kind: "click"; right: boolean; count: number }
  /** An app, a folder or a web address; `with` is the app to open an address in. */
  | { kind: "open"; name: string; with?: string }
  | { kind: "control"; app: string; name: string }
  /** George's drawings, off the screen. */
  | { kind: "erase" };

/** What a local command did, shown in the bar for a moment. */
export const useFlash = create<{ text: string; id: number }>(() => ({ text: "", id: 0 }));

export function flash(text: string): void {
  useFlash.setState((s) => ({ text, id: s.id + 1 }));
}

/** A full page, a nudge, and how long "again" still means the last scroll. */
const PAGE = 12;
const NUDGE = 4;
const AGAIN_MS = 15_000;
let lastScroll: { lines: number; at: number } | null = null;

/** Apps by the names people say, in Hebrew or loosely in English. Anything else is
 *  tried as it was said. */
const APPS: Record<string, string> = {
  chrome: "Google Chrome",
  כרום: "Google Chrome",
  "גוגל כרום": "Google Chrome",
  // What transcription makes of it as often as not.
  חרום: "Google Chrome",
  "גוגל חרום": "Google Chrome",
  קרום: "Google Chrome",
  "גוגל קרום": "Google Chrome",
  "google chrome": "Google Chrome",
  גוגל: "Google Chrome",
  "גוגל חום": "Google Chrome",
  קלוד: "Claude",
  claude: "Claude",
  "קלוד נסט 2": "ClaudeNest2",
  "cloudnest 2": "ClaudeNest2",
  "claudenest 2": "ClaudeNest2",
  claudenest2: "ClaudeNest2",
  safari: "Safari",
  calculator: "Calculator",
  "צ אט gpt": "ChatGPT",
  "צאט gpt": "ChatGPT",
  "צ אט ג יפיטי": "ChatGPT",
  "צאט גיפיטי": "ChatGPT",
  אובסידיאן: "Obsidian",
  קפקאט: "CapCut",
  סטים: "Steam",
  ספארי: "Safari",
  וואטסאפ: "WhatsApp",
  ווטסאפ: "WhatsApp",
  ספוטיפיי: "Spotify",
  פיינדר: "Finder",
  טרמינל: "Terminal",
  פתקים: "Notes",
  הערות: "Notes",
  מחשבון: "Calculator",
  הגדרות: "System Settings",
  settings: "System Settings",
  "הגדרות המערכת": "System Settings",
  "הגדרות מערכת": "System Settings",
  "העדפות המערכת": "System Settings",
  "העדפות מערכת": "System Settings",
  "system settings": "System Settings",
  "system preferences": "System Settings",
  מייל: "Mail",
  דואר: "Mail",
  יומן: "Calendar",
  לוח: "Calendar",
  הודעות: "Messages",
  סלאק: "Slack",
  טלגרם: "Telegram",
  דיסקורד: "Discord",
  זום: "zoom.us",
  zoom: "zoom.us",
  קרסר: "Cursor",
  "vs code": "Visual Studio Code",
  vscode: "Visual Studio Code",
  תמונות: "Photos",
  מוזיקה: "Music",
  מפות: "Maps",
  files: "Finder",
  browser: "Safari",
  דפדפן: "Safari",
};

/** What a PC has and a Mac doesn't, by the names said for it. The names they have in
 *  English are the ones Windows is asked for them by, whatever language it's in. */
if (WINDOWS) {
  Object.assign(APPS, {
    "פנקס רשימות": "Notepad",
    "פנקס הרשימות": "Notepad",
    נוטפד: "Notepad",
    notepad: "Notepad",
    "סייר הקבצים": "File Explorer",
    "סייר קבצים": "File Explorer",
    סייר: "File Explorer",
    קבצים: "File Explorer",
    explorer: "File Explorer",
    צייר: "Paint",
    מצלמה: "Camera",
    שעון: "Clock",
    חנות: "Microsoft Store",
    "לוח הבקרה": "Control Panel",
    "לוח בקרה": "Control Panel",
    "שורת הפקודה": "Command Prompt",
    "שורת פקודה": "Command Prompt",
    "כלי החיתוך": "Snipping Tool",
    "כלי חיתוך": "Snipping Tool",
    אדג: "Microsoft Edge",
    edge: "Microsoft Edge",
    וורד: "Word",
    אקסל: "Excel",
    פאוורפוינט: "PowerPoint",
    אאוטלוק: "Outlook",
    טימס: "Microsoft Teams",
    teams: "Microsoft Teams",
  });
}

/** Sites by the names people say. */
const SITES: Record<string, string> = {
  youtube: "https://www.youtube.com",
  יוטיוב: "https://www.youtube.com",
  gmail: "https://mail.google.com",
  "ג ימייל": "https://mail.google.com",
  גימייל: "https://mail.google.com",
  paypal: "https://www.paypal.com",
  פייפאל: "https://www.paypal.com",
  facebook: "https://www.facebook.com",
  פייסבוק: "https://www.facebook.com",
  instagram: "https://www.instagram.com",
  אינסטגרם: "https://www.instagram.com",
  tiktok: "https://www.tiktok.com",
  טיקטוק: "https://www.tiktok.com",
  github: "https://github.com",
  גיטהאב: "https://github.com",
  linkedin: "https://www.linkedin.com",
  לינקדאין: "https://www.linkedin.com",
  twitter: "https://x.com",
  טוויטר: "https://x.com",
  "google drive": "https://drive.google.com",
  "גוגל דרייב": "https://drive.google.com",
  דרייב: "https://drive.google.com",
  "google calendar": "https://calendar.google.com",
  "גוגל קלנדר": "https://calendar.google.com",
};
const BROWSERS = new Set(["Google Chrome", "Safari"]);
/** An address said or written out. Only endings that aren't also kinds of file. */
const ADDRESS = /^(?:https?:\/\/)?((?:[a-z0-9-]+\.)+(?:com|org|net|io|co|ai|dev|il|me|gov|edu|tv|gg))(\/\S*)?$/i;

const KEYS: Record<string, string> = {
  enter: "return",
  return: "return",
  אנטר: "return",
  escape: "escape",
  esc: "escape",
  אסקייפ: "escape",
  tab: "tab",
  טאב: "tab",
  space: "space",
  רווח: "space",
  delete: "delete",
  backspace: "delete",
  מחק: "delete",
};

/** Words that carry politeness and nothing else. */
const FILLER =
  /^(please|can you|could you|would you|hey george|george|ok|okay|hey|i want you to|אוקיי|אוקי|יאללה|טוב|אז|היי|תקשיב|בוא|בבקשה|אתה יכול|את יכולה|תוכל|תוכלי|אפשר|היי ג ורג|ג ורג|היי גורג|גורג|היי ג ורג |הי ג ורג|רגע|עכשיו)\s+|\s+(please|now|thanks|תודה|בבקשה|רגע|עכשיו|לי)$/;

const WANT = /^אני (רוצה|צריך|צריכה) ש(?=ת)/;

/** What was said, without punctuation, case or pleasantries. */
export function plain(text: string): string {
  let t = text
    .trim()
    .toLowerCase()
    .replace(/[\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, "")
    .replace(/[.,!?;:"'“”״׳]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  // Hebrew glues "that" onto the verb: "אני רוצה שתפתח" is "תפתח".
  for (let i = 0; i < 6 && (FILLER.test(t) || WANT.test(t)); i++) t = t.replace(FILLER, "").replace(WANT, "").trim();
  return t.replace(/ לי /g, " ");
}

/** The local command this is, if it is one. Anything it doesn't recognise word for
 *  word is left to the agent: a wrong guess here acts on the Mac with nobody to ask. */
export function matchLocal(said: string, frontApp: string): LocalAction | null {
  const t = plain(said);
  if (!t) return null;
  let m: RegExpMatchArray | null;

  if ((m = t.match(/^(?:תגלול|גלול|לגלול|תגללי|גללי) (?:קצת|טיפה) (למעלה|למטה)$/))) {
    return { kind: "scroll", lines: m[1] === "למעלה" ? NUDGE : -NUDGE };
  }

  if ((m = t.match(/^(?:scroll|תגלול|גלול|לגלול|תגללי|גללי|תרד|תעלה)\s*(down|up|למטה|למעלה)?(?:\s+(a bit|a little|קצת|טיפה))?(?:\s+(\d{1,3}))?$/))) {
    const verbUp = /תעלה/.test(t);
    const verbDown = /תרד/.test(t);
    if (!m[1] && !verbUp && !verbDown) return null;
    const up = m[1] ? m[1] === "up" || m[1] === "למעלה" : verbUp;
    const size = m[3] ? Math.max(1, Math.round(Number(m[3]) / 30)) : m[2] ? NUDGE : PAGE;
    return { kind: "scroll", lines: up ? size : -size };
  }
  if (/^(again|once more|שוב|עוד פעם|עוד)$/.test(t)) {
    return lastScroll && Date.now() - lastScroll.at < AGAIN_MS ? { kind: "scroll", lines: lastScroll.lines } : null;
  }
  if (/^(a little more|a bit more|עוד קצת|עוד טיפה)$/.test(t)) {
    return lastScroll && Date.now() - lastScroll.at < AGAIN_MS
      ? { kind: "scroll", lines: Math.sign(lastScroll.lines) * Math.max(1, Math.round(Math.abs(lastScroll.lines) / 2)) }
      : null;
  }

  if (/^(next tab|(תעבור |עבור )?(ל)?(ה)?(טאב|לשונית) הבא(ה)?)$/.test(t)) return { kind: "keys", combo: "ctrl+tab" };
  if (/^(previous tab|prev tab|last tab|(תעבור |עבור )?(ל)?(ה)?(טאב|לשונית) הקוד(ם|מת))$/.test(t)) return { kind: "keys", combo: "ctrl+shift+tab" };
  if (/^(new tab|(פתח |תפתח )?(טאב|לשונית) חדש(ה)?)$/.test(t)) return { kind: "keys", combo: "cmd+t" };
  if (/^(close tab|(סגור|תסגור) (את )?(ה)?(טאב|לשונית))$/.test(t)) return { kind: "keys", combo: "cmd+w" };
  if (/^(zoom in|זום אין|תגדיל|הגדל)$/.test(t)) return { kind: "keys", combo: "cmd+=" };
  if (/^(zoom out|זום אאוט|תקטין|הקטן)$/.test(t)) return { kind: "keys", combo: "cmd+-" };
  if (/^(go back|back|חזור|תחזור|אחורה)$/.test(t)) return { kind: "keys", combo: "cmd+[" };
  if (/^(go forward|forward|קדימה)$/.test(t)) return { kind: "keys", combo: "cmd+]" };
  if (/^(copy|העתק|תעתיק)$/.test(t)) return { kind: "keys", combo: "cmd+c" };
  if (/^(paste|הדבק|תדביק)$/.test(t)) return { kind: "keys", combo: "cmd+v" };
  if (/^(undo|בטל|תבטל)$/.test(t)) return { kind: "keys", combo: "cmd+z" };
  if (/^(select all|בחר הכל|תבחר הכל|סמן הכל)$/.test(t)) return { kind: "keys", combo: "cmd+a" };

  if (/^((clear|erase|remove) (the |your |all )?(the )?(drawings?|marks|screen)|(נקה|תנקה|מחק|תמחק|תוריד|הורד) (את )?(כל )?(ה)?(ציורים|ציור|סימונים|סימון|מסך))$/.test(t)) return { kind: "erase" };
  if (/^(double click|דאבל קליק|לחיצה כפולה)$/.test(t)) return { kind: "click", right: false, count: 2 };
  if (/^(right click|קליק ימני|לחיצה ימנית)$/.test(t)) return { kind: "click", right: true, count: 1 };
  if (/^(click|קליק|לחץ|תלחץ)$/.test(t)) return { kind: "click", right: false, count: 1 };

  // "press cmd+t", "press enter": a key. Otherwise "press Save" is a button, below.
  if ((m = t.match(/^(?:press|hit|לחץ על|תלחץ על|תלחץ|לחץ)\s+(.+)$/))) {
    const key = m[1].replace(/^(ה)?מקש\s+/, "").replace(/\s*\+\s*/g, "+").replace(/^command\b/, "cmd");
    if (KEYS[key]) return { kind: "keys", combo: KEYS[key] };
    if (/^[a-z]+(\+[a-z0-9=\-[\]]+)+$/.test(key)) return { kind: "keys", combo: key };
  }

  // What to type keeps its own case and punctuation: take it from what was said.
  // Only the verbs that mean typing: "write me an email" is a request, not dictation.
  if ((m = said.trim().match(/^(?:type|הקלד|תקליד|הקלידי)\s+(.+)$/i))) {
    const text = m[1].replace(/^["“״'](.*)["”״']$/, "$1").replace(/[.]$/, "");
    return text && !/^(לי|me)\s/i.test(text) ? { kind: "type", text } : null;
  }

  // An address keeps its dots, which `plain` takes out.
  const words = said.trim().split(/\s+/).map((w) => w.replace(/[,!?]+$|\.$/g, ""));
  const address = words.filter((w) => ADDRESS.test(w));
  if (address.length === 1) {
    const around = plain(words.filter((w) => !ADDRESS.test(w)).join(" ").replace(/ל$/, ""));
    if (/^(open|go to|פתח|תפתח|תפתחי|לפתוח|כנס|תיכנס|תכנס|היכנס|להיכנס)( רגע)?( את| אל| לאתר| את האתר)?$/.test(around)) {
      return { kind: "open", name: `https://${address[0].replace(/^https?:\/\//i, "")}` };
    }
  }

  // "go to YouTube", and "open Chrome and go to YouTube". Known sites only.
  if ((m = t.match(/^(?:go to|כנס|תיכנס|תכנס|היכנס|להיכנס)\s+(?:רגע\s+)?(?:ל|אל )?(?:אתר\s+(?:של\s+)?)?(.+)$/)) && SITES[m[1]]) {
    return { kind: "open", name: SITES[m[1]] };
  }
  if ((m = t.match(/^(?:open|פתח|תפתח|תפתחי|לפתוח)\s+(?:רגע\s+)?(?:את\s+)?(?:ה)?(.+?)\s+(?:(?:and )?go to |(?:ו)?(?:כנס|תיכנס|תכנס|היכנס|להיכנס)\s+(?:ל|אל ))(.+)$/))) {
    const app = APPS[m[1]];
    if (app && BROWSERS.has(app) && SITES[m[2]]) return { kind: "open", name: SITES[m[2]], with: app };
    return null;
  }

  // Only a complete, known app name may turn a spoken return into an open.
  if ((m = t.match(/^(?:(?:תחזורו?|תחזרו|חזור|תעבור|עבור) (?:אל |ל)|נפתח (?:את )?)(?:ה)?(?:אפליקציה של )?(.+)$/))) {
    const app = APPS[m[1]];
    if (typeof app === "string" && app !== "Terminal") return { kind: "open", name: app };
  }
  if ((m = t.match(/^(?:פתח|תפתח|לפתוח) (?:את )?ה?אפ(?:לי|רי)קציה של (.+)$/))) {
    const app = m[1] === "cloud" ? "Claude" : APPS[m[1]];
    if (typeof app === "string") return { kind: "open", name: app };
  }

  if ((m = t.match(/^(?:open|launch|start|פתח|תפתח|תפתחי|פתחי|לפתוח|הפעל|תפעיל)\s+(?:רגע\s+)?(?:את\s+)?(.+)$/))) {
    const asked = m[1].replace(/^the\s+/, "").replace(/\s+(app|folder|אפליקציה|תיקייה)$/, "").replace(/^(אפליקציית|תיקיית)\s+/, "");
    // A short name only: "open the last email from Dana" is a job for the agent.
    if (asked.split(" ").length > 3) return null;
    const bare = asked.replace(/^ה/, "");
    const site = SITES[asked] ?? SITES[bare];
    if (site) return { kind: "open", name: site };
    // As it was said if it isn't a name from the list: macOS knows apps and folders
    // by their own names, and an unknown one is left to the agent.
    return { kind: "open", name: APPS[asked] ?? APPS[bare] ?? asked };
  }

  if (frontApp && (m = t.match(/^(?:click|press|tap|hit)(?: on)?(?: the)?\s+(.+?)(?: button)?$/))) {
    return m[1].split(" ").length <= 4 ? { kind: "control", app: frontApp, name: m[1] } : null;
  }
  if (frontApp && (m = t.match(/^(?:תלחץ|לחץ|לחצי|תלחצי)\s+על\s+(?:ה)?(?:כפתור\s+)?(?:של\s+)?(.+)$/))) {
    return m[1].split(" ").length <= 4 ? { kind: "control", app: frontApp, name: m[1] } : null;
  }
  return null;
}

/** Only low-risk, complete phrases can shorten a hands-free pause. Never
 *  interpret a partial name, URL, dictation, key or control as a fast end. */
export function shortCommand(text: string): boolean {
  if (plain(text).split(/\s+/).length > 6) return false;
  const action = matchLocal(text, "");
  if (action?.kind === "scroll") return /^(scroll|תגלול|גלול|לגלול|תגללי|גללי|תרד|תעלה)/.test(plain(text));
  return action?.kind === "open" && !action.with && action.name !== "Terminal"
    && (Object.values(APPS).includes(action.name) || (action.name === SITES.youtube && !text.split(/\s+/).some((word) => ADDRESS.test(word.replace(/[.,!?]+$/, "")))));
}

/** Actions that act on whichever app has the keyboard and pointer. With George's own
 *  window in front they'd land on George, so they wait for another app. */
function needsAnotherApp(action: LocalAction): boolean {
  return action.kind !== "open";
}

/**
 * Do what was said without a model, if it's a local command. Says whether it was
 * handled; if not, the caller sends it to the agent as usual.
 * `frontApp` is the app that was in front when the user began to speak; empty when
 * that was George itself. `speech` is when it was said, if it was, for the timings.
 */
export async function tryLocal(said: string, frontApp: string, speech?: Speech): Promise<boolean> {
  if (shortcutRequest(said) !== undefined) return false;
  if (memoryCommand(said)) {
    const { useStore } = await import("../store");
    useStore.setState({ settingsOpen: true, settingsAt: "Memory" });
    await invoke("show_window");
    return true;
  }
  const fact = explicitFact(said);
  if (fact) {
    flash(t(await remember(fact)));
    return true;
  }
  const action = matchLocal(said, frontApp);
  if (action?.kind === "open" && differsFromLocal(said, action.name)) return false;
  if (!action) return false;
  if (needsAnotherApp(action) && !frontApp) return false;
  const startedAt = Date.now();
  try {
    const done = await invoke<string>("local_run", { action });
    if (action.kind === "scroll") lastScroll = { lines: action.lines, at: Date.now() };
    noteLocal(action, startedAt, true, speech);
    observe(said, action.kind === "open" && !action.with ? action.name : undefined);
    flash(t(done));
    return true;
  } catch (e) {
    noteLocal(action, startedAt, false, speech);
    // Couldn't open that name or find that button: an agent can work it out. A
    // missing permission is worth saying, since the agent would hit it too.
    if (String(e).includes("Accessibility")) {
      flash(t(String(e)));
      return true;
    }
    return false;
  }
}
