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
  return () => listeners.delete(name);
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
  assert.equal(speech[1].pauseReason, "resumed");
  assert.deepEqual(requests, [wav, "תחזור לקלוד"]);
  confirmation.asking = { strict: true };
  emit("start", 3);
  emit("pause", 3, { wav });
  await flush();
  assert.deepEqual(asked, [1]);
} finally {
  off();
}
console.log("Hands-free preview, correction and confirmation checks passed.");
