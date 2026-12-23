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
  /** The browser tab beside the open one. */
  | { kind: "tab"; left: boolean }
  | { kind: "type"; text: string }
  | { kind: "click"; right: boolean; count: number }
  /** An app, a folder or a web address; `with` is the app to open an address in. */
  | { kind: "open"; name: string; with?: string }
  | { kind: "control"; app: string; name: string }
  /** George's drawings, off the screen. */
  | { kind: "erase" }
  /** Something on the screen, pressed by its name. */
  | ({ kind: "named" } & Named);

/** What a local command did, shown in the bar for a moment. */
export const useFlash = create<{ text: string; id: number }>(() => ({ text: "", id: 0 }));

export function flash(text: string): void {
  useFlash.setState((s) => ({ text, id: s.id + 1 }));
}

/** A full page, a nudge, and how long "again" still means the last scroll. */
const PAGE = 12;
const NUDGE = 4;
const ALL_THE_WAY = 60;
const AGAIN_MS = 15_000;
let lastScroll: { lines: number; at: number } | null = null;
let lastTab: { left: boolean; at: number } | null = null;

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
  "גוגל אחרון": "Google Chrome",
  קלוד: "Claude",
  קלאוד: "Claude",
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
  ווצאפ: "WhatsApp",
  וואצאפ: "WhatsApp",
  ווטצאפ: "WhatsApp",
  וואטצאפ: "WhatsApp",
  whatsapp: "WhatsApp",
  ספוטיפיי: "Spotify",
  ספוטיפי: "Spotify",
  spotify: "Spotify",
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

/** Names that a page or another app has a place of its own by. "Open" one of these and it's
 *  the app; "go to" one may well mean the place, so that's for whoever sees the screen. */
const PLACES = new Set(["הגדרות", "settings", "מייל", "דואר", "יומן", "לוח", "הודעות", "הערות", "תמונות", "מוזיקה", "מפות", "files", "browser", "קבצים", "חנות", "שעון", "מצלמה"]);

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
  return t.replace(/ (?:לי|בבקשה|רגע|שנייה)(?= )/g, "");
}

/** "No, go back to Chrome": what was just done is put right. With the pause that's written as
 *  a comma, which is all that tells it from "don't". */
const CORRECTS = /^[\s\u200e\u200f\u202a-\u202e\u2066-\u2069,.]*(?:לא|no)[,.!]\s*(?=\p{L})/iu;
/** "And go back to Claude": the end of something longer, said after a breath. */
const GOES_ON = /^ו(?:אז )?(?=(?:לך|לכי|נלך|כנסי?|תיכנסי?|תכנסי?|ניכנס|היכנס|תעבורי?|נעבור|תחזורי?|נחזור|תפתחי?|פתחי?|נפתח|תגלול|תגללי|תרד|תעלה|תלחצי?) )/;
/** What transcription makes of "open the…", of "go" and of "scroll", as often as not. Nobody
 *  says any of these to George and means it. */
const OPEN_MISHEARD = /^(?:לא )?(?:(?:הבטחת|הבטח|הפתחת|הפתח)(?: לי)?(?: את)?|נפטר(?: בבקשה)? את) (?=\S)/;
const GO_MISHEARD = /^(?:להולך|ללכת) (?=\S)/;
const SCROLL_MISHEARD = /^(?:לא )?(?:דגלו|תגנו)(?= (?:\S+ )*(?:למעלה|למטה)$)/;

/** What was asked, as it was meant: without what comes before it, and with what's usually
 *  written down wrong put right. Only for telling what it is; a model gets what was said. */
function meant(said: string): string {
  return plain(said.replace(CORRECTS, "")).replace(GOES_ON, "").replace(OPEN_MISHEARD, "תפתח את ").replace(GO_MISHEARD, "לך ").replace(SCROLL_MISHEARD, "תגלול");
}

/** Whether it goes on from what was asked before it. While that's still being done, this
 *  waits its turn. */
export const goesOn = (said: string): boolean => GOES_ON.test(plain(said));

/** An app by a name from the list. Written down in Hebrew, "Claude" often comes out as "cloud",
 *  and "to Claude" as "לאקלוד". */
function known(name: string, hebrew = true): string | undefined {
  const said = name.replace(/^-/, "");
  const app = hebrew && said === "cloud" ? "Claude" : (APPS[said] ?? APPS[said.replace(/^א/, "")]);
  return typeof app === "string" ? app : undefined;
}

/** Ends in a word that has another after it. */
const UNFINISHED = /(?:^| )(?:את|על|אל|של|עם|the|of|on|to|ל|ה)$/;

/** The local command this is, if it is one. Anything it doesn't recognise word for
 *  word is left to the agent: a wrong guess here acts on the Mac with nobody to ask. */
export function matchLocal(said: string, frontApp: string): LocalAction | null {
  const action = match(said, frontApp);
  // "No, cancel", "no, back": what that puts right is for whoever knows what was done.
  return action && CORRECTS.test(said) && action.kind !== "open" && action.kind !== "scroll" ? null : action;
}

function match(said: string, frontApp: string): LocalAction | null {
  const t = meant(said);
  if (!t) return null;
  let m: RegExpMatchArray | null;

  if ((m = t.match(/^(?:תגלול|תגלו|גלול|לגלול|תגללי|גללי|תרד|תעלה)((?: (?:פה|עוד|קצת|טיפה))*)(?: (למעלה|למטה))?((?: (?:עוד|קצת|טיפה))*)$/)) && (m[1] || m[2] || m[3])) {
    const back = lastScroll && Date.now() - lastScroll.at < AGAIN_MS && lastScroll.lines > 0;
    const up = m[2] ? m[2] === "למעלה" : /^תעלה/.test(t) || (!/^תרד/.test(t) && !!back);
    const size = /קצת|טיפה/.test(m[1] + m[3]) ? NUDGE : PAGE;
    return { kind: "scroll", lines: up ? size : -size };
  }

  if ((m = t.match(/^(?:scroll|תגלול|גלול|לגלול|תגללי|גללי|תרד|תעלה)\s*(down|up|למטה|למעלה)?(?:\s+(a bit|a little|קצת|טיפה))?(?:\s+(\d{1,3}))?$/))) {
    const verbUp = /תעלה/.test(t);
    const verbDown = /תרד/.test(t);
    if (!m[1] && !verbUp && !verbDown) return null;
    const up = m[1] ? m[1] === "up" || m[1] === "למעלה" : verbUp;
    const size = m[3] ? Math.max(1, Math.round(Number(m[3]) / 30)) : m[2] ? NUDGE : PAGE;
    return { kind: "scroll", lines: up ? size : -size };
  }
  // All the way.
  if ((m = t.match(/^(?:scroll|go|תגלול|תגלו|גלול|לגלול|תרד|תעלה) (?:all the way |to the |עד |עד ל|הכי |ממש )(?:ה)?(down|up|bottom|top|למטה|למעלה|סוף|התחלה)$/))) {
    return { kind: "scroll", lines: /^(up|top|למעלה|התחלה)$/.test(m[1]) ? ALL_THE_WAY : -ALL_THE_WAY };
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
  // "One tab to the left", and then "one to the right".
  if ((m = t.match(/^(?:(?:לך|לכי|נלך|תעבור|תעברי|עבור|נעבור|תזוז|זוז) )?(?:ל|אל )?ה?(?:לשונית|טאב)(?: אחת| אחד)? (?:ש?(?:ב?צד |מצד |מ|ל))?(ימין|ימינה|שמאל|שמאלה)$/))
    || (lastTab && Date.now() - lastTab.at < AGAIN_MS && (m = t.match(/^(?:ו?עוד )?(?:אחת|אחד) (ימינה|שמאלה)$/)))) {
    return { kind: "tab", left: m[1].startsWith("שמאל") };
  }
  if (lastTab && Date.now() - lastTab.at < AGAIN_MS && /^ו?עוד (?:אחת|אחד)$/.test(t)) return { kind: "tab", left: lastTab.left };
  if (/^(go back|back|חזור|תחזור|אחורה|תעשה(?: פה)? (?:חזור|חזרה|אחורה|back))$/.test(t)) return { kind: "keys", combo: "cmd+[" };
  if (/^(go forward|forward|קדימה)$/.test(t)) return { kind: "keys", combo: "cmd+]" };
  if (/^(refresh|reload|refresh the page|reload the page|(תרענן|רענן|תרענני)( את)?( הדף| העמוד| האתר)?)$/.test(t)) return { kind: "keys", combo: "cmd+r" };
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
    if (/^(open|go to|פתח|תפתח|תפתחי|לפתוח|לך|לכי|כנס|תיכנס|תכנס|ניכנס|נכנס|היכנס|להיכנס)( רגע)?( את| אל| לאתר| את האתר)?$/.test(around)) {
      return { kind: "open", name: `https://${address[0].replace(/^https?:\/\//i, "")}` };
    }
  }

  // "go to YouTube", and "open Chrome and go to YouTube". Known sites only.
  if ((m = t.match(/^(?:go to|לך|לכי|כנס|תיכנס|תכנס|ניכנס|נכנס|היכנס|להיכנס)\s+(?:רגע\s+)?(?:ל|אל )?(?:אתר\s+(?:של\s+)?)?(.+)$/)) && SITES[m[1]]) {
    return { kind: "open", name: SITES[m[1]] };
  }
  if ((m = t.match(/^(?:open|פתח|תפתח|תפתחי|לפתוח)\s+(?:רגע\s+)?(?:את\s+)?(?:ה)?(.+?)\s+(?:(?:and )?go to |(?:ו)?(?:כנס|תיכנס|תכנס|היכנס|להיכנס)\s+(?:ל|אל ))(.+)$/))) {
    const app = APPS[m[1]];
    if (app && BROWSERS.has(app) && SITES[m[2]]) return { kind: "open", name: SITES[m[2]], with: app };
    return null;
  }

  // "Go to Claude", with a whole, known name and nothing after it.
  if ((m = t.match(/^(?:לך|לכי|נלך|כנס|תיכנס|תכנס|ניכנס|נכנס|היכנס|להיכנס|נעבור|נחזור) (?:חזרה )?(?:אל |ל)(?:ה)?(?:אפליקציה של )?(.+?)(?: חזרה| שלי)?$/)) && !PLACES.has(m[1])) {
    const app = known(m[1]);
    if (app && app !== "Terminal") return { kind: "open", name: app };
  }
  // Only a complete, known app name may turn a spoken return into an open.
  if ((m = t.match(/^(?:(?:תחזורו?|תחזרו|חזור|תעבור|עבור) (?:אל |ל)|נפתח (?:את )?)(?:ה)?(?:אפליקציה של )?(.+)$/))) {
    const app = known(m[1]);
    if (app && app !== "Terminal") return { kind: "open", name: app };
  }
  if ((m = t.match(/^(?:פתח|תפתח|לפתוח) (?:את )?ה?אפ(?:לי|רי)קציה של (.+)$/))) {
    const app = known(m[1]);
    if (app) return { kind: "open", name: app };
  }

  if ((m = t.match(/^(?:open|launch|start|פתח|תפתח|תפתחי|פתחי|לפתוח|הפעל|תפעיל)\s+(?:רגע\s+)?(?:את\s+)?(.+)$/))) {
    const asked = m[1].replace(/^the\s+/, "").replace(/\s+(app|folder|אפליקציה|תיקייה)$/, "").replace(/^(אפליקציית|תיקיית)\s+/, "");
    // The name is still to come.
    if (UNFINISHED.test(asked)) return null;
    // A short name only: "open the last email from Dana" is a job for the agent.
    if (asked.split(" ").length > 3) return null;
    const bare = asked.replace(/^ה/, "");
    const site = SITES[asked] ?? SITES[bare];
    if (site) return { kind: "open", name: site };
    // As it was said if it isn't a name from the list: macOS knows apps and folders
    // by their own names, and an unknown one is left to the agent.
    const hebrew = /[א-ת]/.test(t);
    const app = known(asked, hebrew) ?? known(bare, hebrew);
    if (app) return { kind: "open", name: app };
    // Taken for "open" when something else was written: a name nobody knows is no proof of it.
    return OPEN_MISHEARD.test(plain(said.replace(CORRECTS, ""))) ? null : { kind: "open", name: asked };
  }

  if (frontApp && (m = t.match(/^(?:click|press|tap|hit)(?: on)?(?: the)?\s+(.+?)(?: button)?$/))) {
    return m[1].split(" ").length <= 4 ? { kind: "control", app: frontApp, name: m[1] } : null;
  }
  if (frontApp && (m = t.match(/^(?:תלחץ|לחץ|לחצי|תלחצי)\s+על\s+(?:ה)?(?:כפתור\s+)?(?:של\s+)?(.+)$/))) {
    return m[1].split(" ").length <= 4 ? { kind: "control", app: frontApp, name: m[1] } : null;
  }
  return null;
}

/** Something on the screen, by what it's called: see `names.rs`. */
export interface Named {
  name: string;
  side?: { left?: boolean; right?: boolean; top?: boolean; bottom?: boolean };
  tab?: boolean;
  /** A place to go to, which may be a tab of a browser that's behind this window. */
  go?: boolean;
}

const SIDES: [RegExp, NonNullable<Named["side"]>][] = [
  [/ (?:ש?[במל]?צד ימין|מימין|on the right)$/, { right: true }],
  [/ (?:ש?[במל]?צד שמאל|משמאל|on the left)$/, { left: true }],
  [/ (?:מ?למעלה|at the top)$/, { top: true }],
  [/ (?:מ?למטה|at the bottom)$/, { bottom: true }],
];
/** What says which one only to someone looking: "that", "the last one", "the second". */
const POINTING = /(?:^| )(?:ל|ב|ה|לה|מה)?(?:זה|זאת|זו|אלה|שם|פה|כאן|אחרון|אחרונה|אחרונים|ראשון|ראשונה|שני|שנייה|שניה|שלישי|שלישית|רביעי|רביעית|הבא|הבאה|קודם|קודמת|חדש|חדשה|אחר|אחרת|למעלה|למטה|אחורה|קדימה|this|that|it|here|there|last|first|second|third|next|previous|other|new)(?= |$)/;
/** What kind of thing it is, which is no part of its name. */
const KIND = /^(ל|אל |)ה?(כפתור|טאב|לשונית|שיחה|סשן|סיישן|צאט|קבוצה|עמוד|דף|תפריט|לינק|קישור|button|tab|chat|session|page|link)(?: (?:של|עם|על שם|of|with))? /;

/** What was asked for by its name, if all that was asked is to go to it, open it or press
 *  it. Whether there is such a thing is for whoever looks at the screen. */
export function namedRequest(said: string): Named | null {
  // Inside a word it's part of how it's written: "צ'אט" is one word.
  const t = meant(said.replace(/(?<=\p{L})['’׳"״](?=\p{L})/gu, "")).replace(/^(\S+)(?: (?:פה|שם))+(?= )/, "$1");
  const go =
    t.match(/^(?:לך|לכי|נלך|כנס|כנסי|תיכנס|תכנס|תיכנסי|ניכנס|נכנס|היכנס|להיכנס|תעבור|תעברי|עבור|נעבור|תחזור|תחזרי|חזור|נחזור)(?: חזרה)? (?:אל )?(ל?.+)$/) ??
    t.match(/^(?:go(?: back)? to|switch to)(?: the)? (.+)$/);
  const m =
    go ??
    t.match(/^(?:open|click(?: on)?|press|tap(?: on)?)(?: the)? (.+)$/) ??
    t.match(/^(?:תפתח|תפתחי|פתח|פתחי|לפתוח|נפתח|תבחר|תבחרי|בחר)(?: את)? (.+)$/) ??
    t.match(/^(?:תלחץ|תלחצי|לחץ|לחצי|ללחוץ)(?: על)? (.+)$/);
  if (!m) return null;
  // "Go check the…" is work, not a place: a place comes with "to".
  if (/^(?:לך|לכי|נלך)(?: חזרה)? (?!אל |ל|חזרה )/.test(t)) return null;
  // "That ends in 2810": the end of it is all that was said.
  const tail = / (?:בסוף|שם|פה|כאן|here|there)$/;
  let name = m[1].replace(tail, "");
  const named: Named = { name };
  // Two of them may come in either order: "at the top, on the right".
  for (const [words, side] of [...SIDES, ...SIDES]) {
    if (!words.test(name)) continue;
    name = name.replace(words, "").replace(tail, "");
    named.side = { ...named.side, ...side };
  }
  const kind = name.match(KIND);
  if (kind) {
    name = name.slice(kind[0].length);
    if (/^(טאב|לשונית|tab)$/.test(kind[2])) named.tab = true;
  }
  name = name.trim();
  if (!name || UNFINISHED.test(name) || name.split(" ").length > 6 || POINTING.test(name) || KEYS[name.replace(/^ל/, "")]) return null;
  named.name = name;
  if (go) named.go = true;
  return named;
}

/** Whether what's asked for by name is on the screen now, and clear. Asked twice within a
 *  moment about the same words, it's looked for once. */
let lookedFor: { key: string; at: number; found: Promise<boolean> } | null = null;
export function namedThere(said: string): Promise<boolean> {
  if (WINDOWS) return Promise.resolve(false);
  const asked = namedRequest(said);
  if (!asked) return Promise.resolve(false);
  const key = JSON.stringify(asked);
  if (lookedFor?.key === key && Date.now() - lookedFor.at < 400) return lookedFor.found;
  const found = invoke<boolean>("named_there", { asked }).catch(() => false);
  lookedFor = { key, at: Date.now(), found };
  return found;
}

/** What comes after a first thing asked for is a second one: "and write…", or only "write…". */
export const NEXT = /^(?:ו?(?:אז |אחר כך )?(?=(?:לך|תיכנס|תכנס|כנס|תעבור|תכתוב|תכתבי|תגיד|תגידי|תלחץ|תחפש|תשאל|תבדוק|תוסיף|תפתח|תשלח|תעשה|תמחק|תקרא|תראה|תסמן|תבחר|תגלול|תענה|תסכם|תעתיק|תדביק|תבקש|תעדכן|תשנה)(?:[ ,.]|$))|ו(?:אז )?(?=(?:פתח|כתוב|שלח|חפש|לחץ|בדוק|שאל|הוסף|סכם|העתק|הדבק)(?:[ ,.]|$))|and (?:then )?|then )/i;

/** "Go to X and write to him…": the way there, which can be gone at once, and what's to be
 *  done there. Null when it isn't clearly two things. */
export function firstStep(said: string): { go: string; rest: string } | null {
  const parts = said.trim().split(/\s+/);
  for (let i = 2; i < Math.min(parts.length, 9); i++) {
    const rest = parts.slice(i).join(" ");
    if (!NEXT.test(rest)) continue;
    const go = parts.slice(0, i).join(" ");
    return shortCommand(go) || namedRequest(go) ? { go, rest } : null;
  }
  return null;
}

/** Only low-risk, complete phrases can shorten a hands-free pause. Never
 *  interpret a partial name, URL, dictation, key or control as a fast end. */
export function shortCommand(text: string): boolean {
  const t = meant(text);
  if (t.split(/\s+/).length > 6) return false;
  const action = matchLocal(text, "");
  if (action?.kind === "tab") return true;
  // "Go back" by itself may be the start of "go back to Claude". This isn't.
  if (action?.kind === "keys") return action.combo === "cmd+[" && t.startsWith("תעשה ");
  // "תעלה" by itself may be the start of "put it online": it takes "up" or "a bit" too.
  if (action?.kind === "scroll") return /^(scroll|תגלול|תגלו|גלול|לגלול|תגללי|גללי|(תרד|תעלה) )/.test(t);
  return action?.kind === "open" && !action.with && action.name !== "Terminal"
    && (Object.values(APPS).includes(action.name) || (action.name === SITES.youtube && !text.split(/\s+/).some((word) => ADDRESS.test(word.replace(/[.,!?]+$/, "")))));
}

/** Whether it may yet turn out not to be George's to do: a button that may not be there, or
 *  an app that may not be one. The model can be asked meanwhile. */
export function unsureLocal(action: LocalAction): boolean {
  return action.kind === "control" || (action.kind === "open" && !/^https:/.test(action.name) && !Object.values(APPS).includes(action.name));
}

/** Two ways of asking for the same thing. */
export function sameRequest(a: string, b: string): boolean {
  const [first, second] = [matchLocal(a, "any") ?? namedRequest(a), matchLocal(b, "any") ?? namedRequest(b)];
  return !!first && JSON.stringify(first) === JSON.stringify(second);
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
  // By its name on the screen: what isn't a command of its own, and before the slower way
  // to a button. An app that's asked for is opened, whatever else is called that.
  const asked = !WINDOWS && frontApp && (!action || action.kind === "control") ? namedRequest(said) : null;
  if (asked && (await pressNamed(asked, speech))) return true;
  if (!action) return false;
  // Not found by its name, or not clear which: a slower look through the same names finds no more.
  if (action.kind === "control" && !WINDOWS) return false;
  if (needsAnotherApp(action) && !frontApp) return false;
  const startedAt = Date.now();
  try {
    const done = await invoke<string>("local_run", { action });
    if (action.kind === "scroll") lastScroll = { lines: action.lines, at: Date.now() };
    if (action.kind === "tab") lastTab = { left: action.left, at: Date.now() };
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
    // No app by that name: it may be something on the screen that's to be opened.
    const other = !WINDOWS && frontApp && action.kind === "open" ? namedRequest(said) : null;
    return !!other && pressNamed(other, speech);
  }
}

async function pressNamed(asked: Named, speech?: Speech): Promise<boolean> {
  const startedAt = Date.now();
  try {
    const done = await invoke<string>("named_press", { asked });
    noteLocal({ kind: "named", ...asked }, startedAt, true, speech);
    flash(t(done));
    return true;
  } catch {
    // Not there, not clear which, or not to be pressed unasked: whoever sees the screen decides.
    return false;
  }
}
