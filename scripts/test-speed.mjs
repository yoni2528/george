// Runs without a microphone, browser, desktop automation, model or network.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import ts from "typescript";
const require = createRequire(import.meta.url);
const modules = { "@tauri-apps/api/core": {}, "../i18n": {}, "./system": { WINDOWS: false } };
// Before there's one to speak of, nothing on this side is native.
modules["@tauri-apps/api/core"].invoke = async () => {};
for (const file of ["navigation", "timing", "memory", "local"]) {
  const source = readFileSync(new URL(`../src/lib/${file}.ts`, import.meta.url), "utf8");
  const js = ts.transpile(source, { target: ts.ScriptTarget.ES2021, module: ts.ModuleKind.CommonJS });
  const exports = {};
  new Function("require", "exports", "__BUILD__", js)((key) => modules[key] ?? require(key), exports, "test");
  modules["./" + file] = exports;
}
const { savedRoute, shortcutName, shortcutRequest } = modules["./navigation"];
const { shortCommand, matchLocal } = modules["./local"];
for (const [phrase, name] of [
  ["תפתח את הגוגל חום", "Google Chrome"], ["תחזורו לגוגל קרום.", "Google Chrome"],
  ["\u202bנפתח לי את הגוגל קרום.", "Google Chrome"], ["נפתח את הגוגל חום", "Google Chrome"],
  ["תחזרו לקלוד.", "Claude"], ["תחזור לאפליקציה של קלוד", "Claude"],
  ["אתה יכול לפתוח את האפריקציה של Cloud", "Claude"], ["תפתח CloudNest 2", "ClaudeNest2"],
  ["תחזור לגוגל קרום.", "Google Chrome"], ["תיכנס ליוטיוב", "https://www.youtube.com"],
]) {
  assert.deepEqual(matchLocal(phrase, ""), { kind: "open", name }, phrase);
  assert.equal(shortCommand(phrase), true, phrase);
}
for (const [phrase, name] of [
  ["לך לקלוד.", "Claude"], ["תיכנס ל-cloud", "Claude"], ["כנס לוואטסאפ", "WhatsApp"], ["כנס לווצאפ", "WhatsApp"], ["ניכנס לכרום", "Google Chrome"],
  ["לך חזרה לקלוד", "Claude"], ["פתח לי בבקשה את הספוטיפיי.", "Spotify"], ["אתה יכול ללכת רגע", null], ["לך ליוטיוב", "https://www.youtube.com"],
]) {
  assert.equal(matchLocal(phrase, "")?.name ?? null, name, phrase);
  if (name) assert.equal(shortCommand(phrase), true, phrase);
}
// A place in what's on the screen as likely as an app, a name nobody knows, or more than a name.
for (const phrase of ["כנס להגדרות", "לך להודעות", "תיכנס ליומן", "לך לבאגס פיקסינג", "לך לקלוד ותכתוב לו שלום", "הוא נכנס לקלוד", "לא ללכת לקלוד", "לך לטרמינל", "כנס למייל", "אל תיכנס לוואטסאפ"]) {
  assert.equal(matchLocal(phrase, ""), null, phrase);
}
for (const [phrase, lines] of [["תגלול קצת למטה", -4], ["תגלול עוד קצת למטה", -4], ["תרד קצת", -4], ["תעלה קצת למעלה", 4], ["תגלול עוד", -12], ["תגלו למטה", -12], ["תגלול למטה עוד קצת", -4]]) {
  assert.deepEqual(matchLocal(phrase, ""), { kind: "scroll", lines }, phrase);
  assert.equal(shortCommand(phrase), true, phrase);
}
// "Put it online" begins like "go up".
for (const phrase of ["תעלה", "תרד", "עוד קצת", "תעלה את זה לאוויר"]) assert.equal(shortCommand(phrase), false, phrase);
for (const phrase of ["מתי תחזור לגוגל קרום?", "תגיד לקלוד לחזור", "תחזור לקלוד ותשלח", "אל תפתח כרום", "תחזור לטרמינל"]) {
  assert.equal(matchLocal(phrase, ""), null, phrase);
}
for (const phrase of ["open www.youtube.com", "תפתח פייפאל", "תיכנס לגיטהאב", "open cloud"]) assert.equal(shortCommand(phrase), false, phrase);
for (const text of ["תפתח מחשבון", "פתח לי את כרום", "תגלול למטה", "scroll up"]) assert.equal(shortCommand(text), true, text);
for (const text of ["תפתח טרמינל", "תפתח מחשבון ואז", "שלח", "press return", "open example.com", "type hello", "קיצור עבודה", "תפתח את החשבון"]) {
  assert.equal(shortCommand(text), false, text);
}
// What transcription makes of "open", "go" and "scroll", and what comes before the verb: all of
// it from real use.
for (const [phrase, name] of [
  ["הבטח את גוגל קרום", "Google Chrome"], ["הפתחת וואטסאפ?", "WhatsApp"], ["לא הבטח לי את הקלוד.", "Claude"], ["נפטר בבקשה את הוואטסאפ.", "WhatsApp"], ["תחזרו לגוגל אחרון.", "Google Chrome"],
  ["ותחזור לקלוד.", "Claude"], ["ואז תפתח את כרום", "Google Chrome"], ["לא, תחזור לגוגל חום.", "Google Chrome"], ["לך, לאקלוד", "Claude"], ["No, open Chrome", "Google Chrome"],
]) {
  assert.deepEqual(matchLocal(phrase, ""), { kind: "open", name }, phrase);
  assert.equal(shortCommand(phrase), true, phrase);
}
for (const phrase of ["תגנו לי למטה", "לא דגלו למטה", "לא, תגלול למטה"]) assert.deepEqual(matchLocal(phrase, ""), { kind: "scroll", lines: -12 }, phrase);
// "Don't" isn't "no", a name nobody knows doesn't make a promise into "open", and what "no,
// cancel" takes back is for whoever knows what was done.
for (const phrase of ["לא תפתח את כרום", "אל תחזור לקלוד", "הבטחת שתבוא", "הבטחת לי משהו", "נפטר מהבעיה", "לא, תבטל", "לא, חזור", "לא, תדביק", "לא, אל תפתח את כרום", "תגנו", "ואני חזרתי לקלוד"]) {
  assert.equal(matchLocal(phrase, "Notes"), null, phrase);
}
const { goesOn } = modules["./local"];
assert.ok(goesOn("ותחזור לקלוד.") && goesOn("ואז תפתח את כרום") && !goesOn("תחזור לקלוד") && !goesOn("וואטסאפ"));
// Back, and one tab over.
for (const phrase of ["תעשה פה חזור.", "תעשה חזרה", "תעשה לי אחורה"]) {
  assert.deepEqual(matchLocal(phrase, ""), { kind: "keys", combo: "cmd+[" }, phrase);
  assert.equal(shortCommand(phrase), true, phrase);
}
// These may yet be "go back to Claude".
for (const phrase of ["חזור", "תחזור", "go back"]) assert.equal(shortCommand(phrase), false, phrase);
for (const [phrase, left] of [["לך לשונית אחת שמאלה", true], ["תעבור לשונית אחת ימינה", false], ["לך לטאב מצד ימין", false], ["לשונית שמאלה", true], ["תעבור לטאב משמאל", true]]) {
  assert.deepEqual(matchLocal(phrase, ""), { kind: "tab", left }, phrase);
  assert.equal(shortCommand(phrase), true, phrase);
}
for (const phrase of ["אחד ימינה", "ועוד אחת", "לך לטאב של פלאשי מצד ימין", "לשונית"]) assert.equal(matchLocal(phrase, ""), null, phrase);
// What's asked for by its name on the screen.
const { namedRequest, firstStep, sameRequest } = modules["./local"];
for (const [said, name, more] of [
  ["לך לבאגס פיקסינג", "לבאגס פיקסינג"], ["תיכנס רגע ללקוחות.", "ללקוחות"], ["כנס לקוחות", "לקוחות"], ["תלחץ על שמור", "שמור"], ["תלחץ על הכפתור של ייצוא", "ייצוא"],
  ["לך לטאב של פלאשי", "פלאשי", { tab: true }], ["תעבור לסשן של מיין ליין", "מיין ליין"], ["תפתח את דנה כהן", "דנה כהן"], ["תחזור ל-4321", "ל-4321"], ["לך אל מסנג'ר וידאו", "מסנגר וידאו"],
  ["תלחץ על לקוחות בצד ימין", "לקוחות", { side: { right: true } }], ["תלחץ על צ'אט למעלה", "צאט", { side: { top: true } }], ["click on the Save button", "save button"], ["go to Settings", "settings"],
  ["הבטחת שיחה וייב קודינג", "וייב קודינג"], ["הבטחת שיחה עם הצוות המנצח?", "הצוות המנצח"], ["לא, תלחץ על לקוחות", "לקוחות"],
  ["כנס פה לאנשי קשר למעלה לצד ימין", "לאנשי קשר", { side: { top: true, right: true } }], ["לך בבקשה לפוטו אלבום מנג'ר 2 למעלה שם", "לפוטו אלבום מנגר 2", { side: { top: true } }], ["לך ל-4321 בסוף", "ל-4321"],
]) {
  const { go, ...asked } = namedRequest(said);
  assert.deepEqual(asked, { name, ...more }, said);
  // A place to go to may be a tab behind this window; a button is only ever here.
  assert.equal(!!go, !/^(לא, |)(תלחץ|תפתח|הבטחת|click)/.test(said), said);
}
for (const said of [
  "לך תבדוק את הדוח", "לך לשיחה האחרונה", "תלחץ על זה", "תפתח את השני", "תלחץ על אנטר", "תכתוב לו שלום", "מה יש בלקוחות", "לך למעלה", "תיכנס", "לקוחות",
  "תלחץ על", "תפתח את", "לך לטאב של", "לך לשיחה עם דנה מאתמול בערב על הקמפיין של חנוכה", "תגלול למטה", "תשלח", "תלחץ על הכפתור השני",
]) assert.equal(namedRequest(said), null, said);
assert.deepEqual(firstStep("לך לבאגס פיקסינג ותכתוב לו שהכל תקין"), { go: "לך לבאגס פיקסינג", rest: "ותכתוב לו שהכל תקין" });
assert.deepEqual(firstStep("תיכנס ללקוחות תחפש את דנה"), { go: "תיכנס ללקוחות", rest: "תחפש את דנה" });
assert.deepEqual(firstStep("תחזור לקלוד, תגיד לו שאישרנו הכל."), { go: "תחזור לקלוד,", rest: "תגיד לו שאישרנו הכל." });
assert.deepEqual(firstStep("להולך לקלוד ופתח את הסשן מיינליין"), { go: "להולך לקלוד", rest: "ופתח את הסשן מיינליין" });
assert.deepEqual(matchLocal("תגלול עד למטה", ""), { kind: "scroll", lines: -60 });
assert.deepEqual(matchLocal("תרענן את הדף", ""), { kind: "keys", combo: "cmd+r" });
assert.equal(matchLocal("לך רגע לוואטסאפ שלי.", "")?.name, "WhatsApp");
assert.equal(matchLocal("לך לאתר meet.example.org", "")?.name, "https://meet.example.org");
for (const said of ["תכתוב לו שלום ותשלח", "לך ללידים ותוכן", "תפתח את זה ותכתוב לו", "לך לבאגס פיקסינג"]) assert.equal(firstStep(said), null, said);
assert.ok(sameRequest("לך ללקוחות", "תיכנס ללקוחות") && !sameRequest("לך ללקוחות", "לך ללידים"));

const shortcut = { role: "assistant", shortcut: "בוקר טוב", route: ["Notes", "Calendar"] };
const chats = [{ messages: [shortcut] }];
assert.equal(shortcutName("  בוקר   טוב "), "בוקר טוב");
assert.equal(shortcutRequest("תפעיל קיצור בוקר טוב."), "בוקר טוב");
assert.equal(shortcutRequest("run shortcut Demo!"), "demo");
assert.equal(shortcutRequest("please don't run shortcut Demo"), undefined);
assert.equal(savedRoute(chats, "בוקר"), undefined);
assert.equal(savedRoute(chats, "בוקר טוב"), shortcut);
assert.equal(savedRoute([...chats, ...chats], "בוקר טוב"), undefined);
assert.equal(savedRoute([{ messages: [{ ...shortcut, stopped: true }] }], "בוקר טוב"), undefined);
const { summary } = modules["./timing"];
const record = summary({ askedAt: 2000, overAt: 2140, speech: { upAt: 1680, textAt: 2000, endAt: 2000, quietMs: 640, transcriptMs: 244, short: true, pauseReason: "short" },
  meta: { device: "computer", finding: "shortcut" }, steps: new Map(), added: [], screen: { rounds: 0, captures: 0 }, end: "done" });
assert.equal(record.ms.afterSpeech, 780);
assert.equal(record.ms.total, 460);
assert.equal(record.ms.whisper, 244);
assert.equal(record.screen.rounds, 0);
assert.equal(record.short, true);
assert.equal(record.pauseReason, "short");
console.log("Short command, exact shortcut and audio timing checks passed.");

// Drive the actual hands-free listeners with fake Tauri events. The early
// transcript may request a shorter pause but must never execute any command.
const listeners = new Map(), asked = [], speech = [], requests = [];
const voice = { mic: "idle", speaking: false };
modules["@tauri-apps/api/core"].invoke = async (name, arg) => {
  if (name === "transcribe") return arg.audioB64;
  if (name === "ear_short_command") asked.push(arg.id);
};
modules["@tauri-apps/api/event"] = { listen: async (name, fn) => {
  listeners.set(name, fn);
  // Only its own: a second listener may have taken the name by the time this one lets go.
  return () => void (listeners.get(name) === fn && listeners.delete(name));
} };
modules["../store"] = { useStore: { getState: () => ({ settings: {}, running: {} }) } };
{
  const js = ts.transpile(readFileSync(new URL("../src/lib/confirm.ts", import.meta.url), "utf8"), { target: ts.ScriptTarget.ES2021, module: ts.ModuleKind.CommonJS });
  const exports = {};
  new Function("require", "exports", js)((key) => modules[key] ?? require(key), exports);
  modules["./confirm"] = exports;
}
const { replyTo, useConfirm } = modules["./confirm"];
const question = (asking) => useConfirm.setState({ asking });
modules["./voice"] = {
  useVoice: { getState: () => voice, subscribe: () => () => {} },
  isOwnVoice: () => false, stopSpeaking: () => {}, noteSpeech: async (s) => speech.push(s),
};
const hands = {};
const code = ts.transpile(readFileSync(new URL("../src/lib/hands.ts", import.meta.url), "utf8"), {
  target: ts.ScriptTarget.ES2021, module: ts.ModuleKind.CommonJS,
});
new Function("require", "exports", code)((key) => modules[key] ?? require(key), hands);
const off = hands.listenHandsFree({ request: (s) => requests.push(s), stop: () => {}, canFinish: () => true });
hands.useEar.setState({ state: "awake" });
const emit = (name, id, more = {}) => listeners.get("ear:" + name)({ payload: { id, ...more } });
const flush = () => new Promise((resolve) => setImmediate(resolve));
try {
  const wav = "תחזור לגוגל קרום.";
  emit("start", 1);
  emit("pause", 1, { wav });
  await flush();
  assert.deepEqual(asked, [1]);
  assert.deepEqual(requests, []);
  emit("end", 1, { quiet: 640, short: true });
  await flush();
  assert.deepEqual(requests, [wav]);
  assert.equal(speech[0].pauseReason, "short");
  emit("start", 2);
  emit("pause", 2, { wav });
  emit("more", 2);
  emit("pause", 2, { wav: "תחזור לקלוד" });
  await flush();
  emit("end", 2, { quiet: 860, short: false });
  await flush();
  // A pause after more was said is asked about afresh, like the first.
  assert.equal(speech[1].pauseReason, "requested");
  assert.deepEqual(requests, [wav, "תחזור לקלוד"]);
  assert.deepEqual(asked, [1, 2]);
  question({ id: 1, strict: true });
  emit("start", 3);
  emit("pause", 3, { wav });
  await flush();
  assert.deepEqual(asked, [1, 2]);
} finally {
  off();
}

// With a head start: a request is asked of the model at the pause and the longer silence
// is kept; what was asked is dropped the moment more is said, and taken up, not dropped,
// when the end brings the same words.
const began = [], aheads = [], dropped = [], sent = [];
asked.length = 0;
question(null);
let starts = true;
const off2 = hands.listenHandsFree({
  request: (s) => sent.push(s), stop: () => {}, canFinish: () => true,
  began: () => began.push(1),
  ahead: async (said, token) => { aheads.push([said, token]); return starts; },
  dropAhead: (token) => dropped.push(token),
});
hands.useEar.setState({ state: "awake" });
const settle = async () => { await flush(); await flush(); };
try {
  emit("start", 11);
  assert.equal(began.length, 1);
  emit("pause", 11, { wav: "תלחץ על לידים" });
  await settle();
  assert.deepEqual(aheads.map((a) => a[0]), ["תלחץ על לידים"]);
  assert.deepEqual(asked, []);
  emit("end", 11, { quiet: 860, short: false });
  await settle();
  assert.deepEqual(sent, ["תלחץ על לידים"]);
  assert.deepEqual(dropped, []);
  emit("start", 12);
  emit("pause", 12, { wav: "תפתח את" });
  await settle();
  emit("more", 12);
  assert.deepEqual(dropped, [aheads[1][1]]);
  emit("pause", 12, { wav: "תפתח את הדוח" });
  await settle();
  assert.equal(aheads.length, 3);
  emit("end", 12, { quiet: 860, short: false });
  await settle();
  assert.deepEqual(sent, ["תלחץ על לידים", "תפתח את הדוח"]);
  assert.equal(dropped.length, 1);
  // Nothing could be started for it, so the silence is all there is to wait for.
  starts = false;
  emit("start", 13);
  emit("pause", 13, { wav: "תפתח מחשבון" });
  await settle();
  // "The report" may be an app for all that's known, and those get the shorter silence too.
  assert.deepEqual(asked, [12, 13]);
  emit("end", 13, { quiet: 640, short: true });
  await settle();
  assert.equal(dropped.length, 1);
  // Asleep, his name with a request after it wakes him and is asked ahead like any other.
  starts = true;
  hands.useEar.setState({ state: "asleep" });
  emit("start", 14);
  assert.equal(began.length, 3);
  emit("pause", 14, { wav: "היי ג׳ורג׳ תלחץ על לידים" });
  await settle();
  assert.equal(hands.useEar.getState().state, "awake");
  assert.equal(aheads.at(-1)[0], "תלחץ על לידים");
} finally {
  off2();
}
assert.equal(dropped.at(-1), null);
console.log("Hands-free preview, correction, confirmation and head start checks passed.");

// A simple command is done at the first pause, from words written down since the quiet
// began, and once only, whatever is said after it.
{
  const [done, sent, full, aheads] = [[], [], [], []];
  const spoken = { 1: "לך לקלוד", 2: "לך לקלוד ותכתוב לו שלום", 3: "תגלול למטה", 4: "תגלול למטה ותלחץ על שמור", 5: "תלחץ על לידים", 6: "לשונית אחת שמאלה", 7: "לשונית אחת שמאלה ותלחץ על שמור" };
  let works = true;
  const invoke = modules["@tauri-apps/api/core"].invoke;
  modules["@tauri-apps/api/core"].invoke = async (name, arg) => {
    if (name !== "ear_text") return invoke(name, arg);
    if (!arg.quick) full.push(arg.hush);
    return spoken[arg.hush];
  };
  const off = hands.listenHandsFree({
    request: (s) => sent.push(s), stop: () => {}, canFinish: () => true,
    reflex: async (s) => { done.push(s); return works; },
    ahead: async (s) => { aheads.push(s); return true; }, dropAhead: () => {},
  });
  hands.useEar.setState({ state: "awake" });
  const quiet = async (id, hush) => { emit("hush", id, { hush }); await settle(); };
  const pause = async (id, hush) => { emit("pause", id, { hush, wav: "" }); await settle(); };
  const end = async (id) => { emit("end", id, { quiet: 640, short: true }); await settle(); };
  try {
    // Nothing is done while it's only a stop between two sounds.
    emit("start", 101);
    await quiet(101, 1);
    assert.deepEqual(done, []);
    await pause(101, 1);
    assert.deepEqual(done, ["לך לקלוד"]);
    assert.deepEqual(full, []);
    await end(101);
    assert.deepEqual(sent, []);
    // More is said after it: that goes to the model whole, and an app is only open.
    emit("start", 102);
    await quiet(102, 1), await pause(102, 1);
    emit("more", 102);
    await quiet(102, 2), await pause(102, 2);
    await end(102);
    assert.deepEqual(done, ["לך לקלוד", "לך לקלוד"]);
    assert.deepEqual(sent, [spoken[2]]);
    assert.deepEqual(aheads, [spoken[2]]);
    // A scroll that's been done isn't asked for again.
    emit("start", 103);
    await quiet(103, 3), await pause(103, 3);
    emit("more", 103);
    await quiet(103, 4), await pause(103, 4);
    await end(103);
    assert.equal(done.at(-1), "תגלול למטה");
    assert.equal(sent.at(-1), "ותלחץ על שמור");
    assert.equal(aheads.at(-1), "ותלחץ על שמור");
    // Nor is a step to the next tab, which would go two.
    emit("start", 107);
    await quiet(107, 6), await pause(107, 6);
    emit("more", 107);
    await quiet(107, 7), await pause(107, 7);
    await end(107);
    assert.deepEqual([done.at(-1), sent.at(-1)], [spoken[6], "ותלחץ על שמור"]);
    // One for the model is written down in full, and asked ahead as before.
    emit("start", 104);
    await quiet(104, 5), await pause(104, 5);
    assert.equal(full.at(-1), 5);
    assert.equal(aheads.at(-1), spoken[5]);
    await end(104);
    assert.equal(sent.at(-1), spoken[5]);
    // It couldn't be done: it goes on as a request, as it always did.
    works = false;
    emit("start", 105);
    await quiet(105, 1), await pause(105, 1);
    await end(105);
    assert.equal(sent.at(-1), "לך לקלוד");
    // Words from an earlier stop are never taken for the pause's own.
    works = true;
    const before = done.length;
    emit("start", 106);
    await quiet(106, 1);
    emit("pause", 106, { hush: 2, wav: "תלחץ על לידים" });
    await settle();
    assert.equal(done.length, before);
    await end(106);
    assert.equal(sent.at(-1), "תלחץ על לידים");
  } finally {
    off();
    modules["@tauri-apps/api/core"].invoke = invoke;
  }
  console.log("What's done at the first pause is done once, and only when it's safe to.");
}

// Something on the screen is pressed by its name at the pause, if it's clear which it is.
{
  const [done, sent, aheads, looked] = [[], [], [], []];
  const spoken = { 1: "לך לבאגס פיקסינג", 2: "לך לבאגס פיקסינג ותכתוב לו שהכל תקין", 3: "לך לפלוני", 4: "לך לבאגס פיקסינג של אתמול", 5: "לך לבאגס פיקסינג עכשיו" };
  let works = true;
  const invoke = modules["@tauri-apps/api/core"].invoke;
  modules["@tauri-apps/api/core"].invoke = async (name, arg) => (name === "ear_text" ? spoken[arg.hush] : name === "names_ready" ? undefined : invoke(name, arg));
  const off = hands.listenHandsFree({
    request: (s) => sent.push(s), stop: () => {}, canFinish: () => true,
    reflex: async (s) => { done.push(s); return works; },
    there: async (s) => { looked.push(s); return s === spoken[1]; },
    ahead: async (s) => { aheads.push(s); return true; }, dropAhead: () => {},
  });
  hands.useEar.setState({ state: "awake" });
  const settle = async () => { for (let i = 0; i < 5; i++) await flush(); };
  const quiet = async (id, hush) => { emit("hush", id, { hush }); await settle(); };
  const pause = async (id, hush) => { emit("pause", id, { hush, wav: "" }); await settle(); };
  const end = async (id) => { emit("end", id, { quiet: 640, short: true }); await settle(); };
  try {
    // All that was asked: pressed once, and the model never hears of it.
    emit("start", 201);
    await quiet(201, 1);
    assert.deepEqual(done, []);
    await pause(201, 1), await end(201);
    assert.deepEqual([done, sent, aheads], [[spoken[1]], [], []]);
    // The way there at once, and only what's to be done there is asked.
    emit("start", 202);
    await quiet(202, 2), await pause(202, 2);
    assert.deepEqual(done, [spoken[1], spoken[1]]);
    await end(202);
    assert.deepEqual([sent, aheads], [["ותכתוב לו שהכל תקין"], []]);
    // Not on the screen: asked of the model at the pause, as ever.
    emit("start", 203);
    await quiet(203, 3), await pause(203, 3), await end(203);
    assert.equal(done.length, 2);
    assert.deepEqual([sent.at(-1), aheads.at(-1)], [spoken[3], spoken[3]]);
    // More of the same name after a pause: the model gets all of it.
    emit("start", 204);
    await quiet(204, 1), await pause(204, 1);
    emit("more", 204);
    await quiet(204, 4), await pause(204, 4), await end(204);
    assert.equal(done.length, 3);
    assert.equal(sent.at(-1), spoken[4]);
    // Said again in other words: once was enough.
    const before = sent.length;
    emit("start", 205);
    await quiet(205, 1), await pause(205, 1);
    emit("more", 205);
    await quiet(205, 5), await pause(205, 5), await end(205);
    assert.deepEqual([done.length, sent.length], [4, before]);
    // It wouldn't be pressed after all: it's a request like any other.
    works = false;
    emit("start", 206);
    await quiet(206, 1), await pause(206, 1);
    assert.equal(aheads.at(-1), spoken[1]);
    await end(206);
    assert.equal(sent.at(-1), spoken[1]);
  } finally {
    off();
    modules["@tauri-apps/api/core"].invoke = invoke;
  }
  console.log("What's on the screen is pressed by its name once, and only when it's clear.");
}

// He waits for a reply as long as Settings says, counted from when he has nothing left to
// do or say. The clock here is the test's own, so none of that time really passes.
let at = 1_000_000, tick = () => {};
const saved = { replyWait: 60 }, turns = {}, waiting = {};
new Function("require", "exports", "Date", "setInterval", "clearInterval", code)(
  (key) =>
    key === "../store" ? { useStore: { getState: () => ({ settings: saved, running: turns }) } }
    : key === "../i18n" ? { t: (text, vars = {}) => text.replace(/\{(\w+)\}/g, (_, name) => vars[name]) }
    : modules[key] ?? require(key),
  waiting, { now: () => at }, (fn) => ((tick = fn), 1), () => (tick = () => {}),
);
const off3 = waiting.listenHandsFree({ request: () => {}, stop: () => {}, canFinish: () => true });
const state = () => waiting.useEar.getState().state;
const after = (seconds) => { at += seconds * 1000; tick(); return state(); };
let heyId = 20;
const hey = async () => {
  emit("start", ++heyId);
  emit("pause", heyId, { wav: "היי ג׳ורג׳" });
  await settle();
  emit("end", heyId, { quiet: 450, short: false });
  await settle();
  assert.equal(after(0), "awake");
};
try {
  assert.equal(state(), "asleep");
  await hey();
  assert.equal(after(59), "awake");
  assert.equal(after(2), "asleep");
  // Changed in Settings while he waits: it holds from the next look at the clock.
  saved.replyWait = 300;
  await hey();
  assert.equal(after(299), "awake");
  saved.replyWait = 10;
  assert.equal(after(0), "asleep");
  // While he works the wait hasn't begun.
  await hey();
  turns.chat = "turn";
  assert.equal(after(120), "awake");
  delete turns.chat;
  assert.equal(after(9), "awake");
  assert.equal(after(2), "asleep");
  // Nothing saved, or something that isn't one of the times: twenty seconds, as it always was.
  for (const odd of [undefined, null, 0, -5, "60", 45, NaN]) {
    saved.replyWait = odd;
    assert.equal(waiting.replyWait(), 20, String(odd));
    await hey();
    assert.equal(after(19), "awake", String(odd));
    assert.equal(after(2), "asleep", String(odd));
  }
  for (const seconds of waiting.REPLY_WAITS) assert.equal(waiting.replyWait(seconds), seconds);
  assert.deepEqual(waiting.REPLY_WAITS.map(waiting.waitInWords), ["10 seconds", "20 seconds", "30 seconds", "1 minute", "2 minutes", "5 minutes"]);
} finally {
  off3();
}
console.log("The wait for a reply follows Settings, and is twenty seconds where nothing valid is saved.");

// What's said to "shall I send it?": a yes, a no and nothing more, or what to change first.
for (const [reply, all] of Object.entries({
  approve: ["אני מאשר.", "אני מאשר לשלוח", "יש אישור", "תשלח אני מאשר", "כן אני מאשר אישור", "I approve", "yes, I approve it"],
  yes: ["כן", "תשלח", "כן, תשלח", "יאללה", "yes please", "send it"],
  no: ["לא", "לא, לא", "אני לא מאשר.", "אל תשלח", "לא, אל תשלח את זה", "לא עכשיו", "רגע, אל תשלח", "עזוב", "ביטול", "לא צריך", "don't send it", "no thanks", "cancel"],
  wait: ["רגע", "רגע רגע", "רק שנייה", "חכה רגע", "wait", "hold on", "one second"],
  more: ["תוסיף גם שאני מגיע מחר", "לא, תשנה את מחר לשבוע הבא", "רגע, תוסיף בסוף תודה", "כן אבל תמחק את השורה האחרונה", "תכתוב לו שאני מאשר.", "אל תשלח לדנה, תשלח ליוסי", "אני רוצה את זה באנגלית", "תתקן את השם", "no, change it to Monday", "add that I'll be late", "לא, זה לא מה שביקשתי"],
  pass: ["", "אה... אה...", "אוווווווווווו", "hmm"],
})) for (const said of all) assert.equal(replyTo(said), reply, said);
// Nothing that turns a step down, or changes it, is ever a yes.
for (const said of ["לא מאשר", "אני לא מאשר לשלוח", "כן לא", "מאשר רק אם תמחק את הסוף", "תשלח מחר", "I don't approve"]) assert.ok(!["approve", "yes"].includes(replyTo(said)), said);

// With a question up he goes on listening: the clock stops at the first sound, what's said
// goes to the work that asked, and a noise lets the clock go on.
{
  const native = [], sent = [];
  let stops = 0;
  const invoke = modules["@tauri-apps/api/core"].invoke;
  modules["@tauri-apps/api/core"].invoke = async (name, arg) => {
    if (name.startsWith("confirm_")) native.push(name === "confirm_answer" ? (arg.yes ? "yes" : arg.more ? "more" : "no") : name.slice(8));
    return invoke(name, arg);
  };
  const off = hands.listenHandsFree({ request: (s) => sent.push(s), stop: () => (stops++, true), canFinish: () => false });
  hands.useEar.setState({ state: "awake" });
  let id = 200;
  const start = () => emit("start", ++id);
  const end = async (wav) => { emit("pause", id, { wav }); await settle(); emit("end", id, { quiet: 860, short: false }); await settle(); };
  const say = async (wav) => { start(); await end(wav); };
  const answers = () => native.splice(0).filter((n, i, all) => n !== all[i - 1]);
  let asked = 0;
  const ask = (strict = false) => question({ id: ++asked, strict, until: 0, what: "" });
  try {
    ask();
    start();
    assert.deepEqual(answers(), ["hold"]);
    await end("תוסיף גם שאני מגיע מחר");
    // Handed over as it was said. Putting the question off is for whoever takes it, once it's there.
    assert.deepEqual([answers(), sent.splice(0)], [["hold"], ["תוסיף גם שאני מגיע מחר"]]);
    ask();
    await say("לא, תשנה את מחר לשבוע הבא");
    assert.deepEqual([answers(), sent.splice(0)], [["hold"], ["לא, תשנה את מחר לשבוע הבא"]]);
    // A no is only a no, and a yes a yes.
    ask();
    await say("לא");
    assert.deepEqual([answers(), sent.splice(0)], [["hold", "no"], []]);
    ask();
    await say("כן, תשלח");
    assert.deepEqual([answers(), sent.splice(0)], [["hold", "yes"], []]);
    // For money it takes "I approve"; a yes in passing leaves the question as it was.
    ask(true);
    await say("כן");
    assert.deepEqual(answers(), ["hold", "release"]);
    await say("אני מאשר");
    assert.deepEqual(answers(), ["hold", "yes"]);
    // A cough, a hum and a thank you aren't answers: the clock goes on.
    ask();
    start();
    emit("nothing", id);
    assert.deepEqual(answers(), ["hold", "release"]);
    await say("אה... אה...");
    assert.deepEqual(answers(), ["hold", "release"]);
    await say("תודה");
    assert.deepEqual([answers(), sent.splice(0)], [["hold", "release"], []]);
    // Told to wait, it waits, whatever else is heard.
    await say("רגע");
    start();
    emit("nothing", id);
    assert.deepEqual(answers(), ["hold"]);
    await say("תוסיף בסוף תודה");
    assert.deepEqual([answers(), sent.splice(0)], [["hold"], ["תוסיף בסוף תודה"]]);
    // Begun before the question came up: the question is held for it all the same.
    question(null);
    start();
    assert.deepEqual(answers(), []);
    ask();
    assert.deepEqual(answers(), ["hold"]);
    await end("תמחק את המילה האחרונה");
    assert.deepEqual([answers(), sent.splice(0)], [["hold"], ["תמחק את המילה האחרונה"]]);
    // "Stop" stops the work, not only this step.
    ask();
    await say("תעצור");
    assert.deepEqual([answers(), stops, sent.splice(0)], [["hold", "no"], 1, []]);
    // Asleep, what's said in the room is no answer and holds nothing. His name wakes him.
    hands.useEar.setState({ state: "asleep" });
    ask();
    await say("תוסיף גם את דנה");
    assert.deepEqual([answers(), sent.splice(0)], [[], []]);
    await say("היי ג׳ורג׳ תוסיף גם את דנה");
    assert.deepEqual([answers(), sent.splice(0)], [["hold"], ["תוסיף גם את דנה"]]);
  } finally {
    off();
    question(null);
    modules["@tauri-apps/api/core"].invoke = invoke;
  }
}
console.log("Answers to a question, and what's said instead of one, checks passed.");

// The work that asked has the words before its question is put off: spoken or typed.
{
  const calls = [];
  const invoke = modules["@tauri-apps/api/core"].invoke;
  modules["@tauri-apps/api/core"].invoke = (name, arg) => {
    if (name === "live_run") return new Promise(() => {});
    if (["live_add", "confirm_answer"].includes(name)) calls.push([name, arg.text ?? arg.more]);
    return Promise.resolve();
  };
  modules["@tauri-apps/api/core"].Channel = class {};
  const { create } = require("zustand");
  const patch = (id, how) => useStore.setState((s) => ({ conversations: s.conversations.map((c) => (c.id === id ? how(c) : c)) }));
  let made = 0;
  const useStore = create(() => ({
    settings: { harness: "claude", models: {}, desktop: true }, activeId: "a", running: {}, thinking: {}, waiting: {},
    conversations: [{ id: "a", title: "", updatedAt: 0, messages: [], sessions: {}, seen: {} }],
    patchConversation: patch,
    patchMessage: (id, message, how) => patch(id, (c) => ({ ...c, messages: c.messages.map((m) => (m.id === message ? how(m) : m)) })),
  }));
  const own = {
    "../store": { useStore, HARNESS_NAMES: { claude: "Claude" }, makeId: () => `id${++made}`, pickedModel: () => undefined, usesLive: () => true },
    "./recording": { refreshRoutines: async () => {} },
    "./voice": { currentSpeech: () => undefined, isBeingSaid: () => false, sayMore: () => {}, useVoice: { getState: () => voice } },
    "./tokens": { addUse: (a) => a, NO_TOKENS: {} },
  };
  const js = ts.transpile(readFileSync(new URL("../src/lib/chat.ts", import.meta.url), "utf8"), { target: ts.ScriptTarget.ES2021, module: ts.ModuleKind.CommonJS });
  const chat = {};
  new Function("require", "exports", js)((key) => own[key] ?? modules[key] ?? require(key), chat);
  void chat.sendMessage("תכתוב לדנה שאני מגיע", { spoken: true });
  await settle();
  // With no question up, what's added is only added.
  await chat.sendMessage("בשעה חמש", { spoken: true, chat: "a" });
  assert.deepEqual(calls.splice(0), [["live_add", "בשעה חמש"]]);
  question({ id: 77, strict: false, until: 0, what: "" });
  await chat.sendMessage("תוסיף גם שלום", { spoken: true, chat: "a" });
  assert.deepEqual(calls.splice(0), [["live_add", "תוסיף גם שלום"], ["confirm_answer", true]]);
  question(null);
  modules["@tauri-apps/api/core"].invoke = invoke;
}
console.log("What's said to a question reaches the work that asked before the question goes.");

// Written in George's own window while a question is up: Return is the box's, the clock
// stops, and a plain answer answers it.
{
  const { writing, answersInWriting } = modules["./confirm"];
  const calls = [];
  const core = modules["@tauri-apps/api/core"], invoke = core.invoke;
  core.invoke = (name, arg) => (calls.push([name, ...Object.values(arg ?? {})]), Promise.resolve());
  writing(true, true); writing(true, true);
  assert.deepEqual(calls.splice(0), [["confirm_writing", true, undefined]], "with no question only the box's state is told, once");
  assert.equal(answersInWriting("yes"), false);
  question({ id: 78, strict: false, until: 0, what: "" });
  writing(true, true); writing(true, true); writing(false, undefined); writing(false, false);
  assert.deepEqual(calls.splice(0), [["confirm_writing", true, true], ["confirm_writing", true, true], ["confirm_writing", false, undefined], ["confirm_writing", false, false]]);
  assert.equal(answersInWriting("add thank you at the end"), false);
  assert.equal(answersInWriting("לא, תכתוב מחר"), false);
  assert.deepEqual(calls.splice(0), []);
  assert.ok(answersInWriting("כן") && answersInWriting("no") && answersInWriting("רגע"));
  assert.deepEqual(calls.splice(0), [["confirm_answer", 78, true], ["confirm_answer", 78, false], ["confirm_hold"]]);
  question(null);
  core.invoke = invoke;
}
console.log("Writing to George while he waits for an answer checked.");
