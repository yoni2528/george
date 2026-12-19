// Runs without a microphone, browser, desktop automation, model or network.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import ts from "typescript";
const require = createRequire(import.meta.url);
const modules = { "@tauri-apps/api/core": {}, "../i18n": {}, "./system": { WINDOWS: false } };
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
assert.deepEqual(matchLocal("תגלול קצת למטה", ""), { kind: "scroll", lines: -4 });
for (const phrase of ["מתי תחזור לגוגל קרום?", "הבטח את גוגל קרום", "תגיד לקלוד לחזור", "תחזור לקלוד ותשלח", "אל תפתח כרום", "תחזור לטרמינל"]) {
  assert.equal(matchLocal(phrase, ""), null, phrase);
}
for (const phrase of ["open www.youtube.com", "תפתח פייפאל", "תיכנס לגיטהאב", "open cloud"]) assert.equal(shortCommand(phrase), false, phrase);
for (const text of ["תפתח מחשבון", "פתח לי את כרום", "תגלול למטה", "scroll up"]) assert.equal(shortCommand(text), true, text);
for (const text of ["תפתח טרמינל", "תפתח מחשבון ואז", "שלח", "press return", "open example.com", "type hello", "קיצור עבודה", "תפתח את החשבון"]) {
  assert.equal(shortCommand(text), false, text);
}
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
const confirmation = { asking: null };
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
modules["./confirm"] = { useConfirm: { getState: () => confirmation }, beginAnswer: () => {} };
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
  confirmation.asking = { strict: true };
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
confirmation.asking = null;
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
  assert.deepEqual(asked, [13]);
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
