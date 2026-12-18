// Exercise the desktop store with an in-memory Tauri filesystem.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import ts from "typescript";
const require = createRequire(import.meta.url);
let disk = "", fail = false, writes = 0;
const invoke = async (cmd, payload) => {
  if (cmd === "memory_read") return disk;
  assert.equal(cmd, "memory_write");
  if (fail) throw Error("disk full");
  disk = payload.text;
  writes++;
};
const code = ts.transpile(readFileSync(new URL("../src/lib/memory.ts", import.meta.url), "utf8"), {
  target: ts.ScriptTarget.ES2021, module: ts.ModuleKind.CommonJS,
});
function start() {
  const mod = {};
  new Function("require", "exports", code)(k => k === "@tauri-apps/api/core" ? { invoke } : require(k), mod);
  return mod;
}
const tick = () => new Promise(r => setTimeout(r, 8));
let m = start();
const simulated = [
  { role: "user", parts: [{ kind: "text", text: "תחזור רגע לקלוד" }] },
  { role: "assistant", parts: [{ kind: "tool", name: "Open", status: "done" }], route: ["Claude"] },
];
await m.loadMemory([{ updatedAt: 1, messages: [...simulated, ...simulated, ...simulated, simulated[0], {...simulated[1], stopped: true, route:["Safari"]}] }]);
assert.equal(m.useMemory.getState().entries[0].count,3);
assert.match(m.recall("תגיד לקלוד שלום"), /Claude/);
assert.equal(m.recall("קלודיה"), "");
assert.equal(m.recall("תשלח לקלוד את הסיסמה"), "");
assert.deepEqual(m.observation("הדפדפן שלי הוא כרום"),{cue:"הדפדפן שלי",value:"כרום"});
assert.deepEqual(m.observation("אני מעדיפה ספארי"),{cue:"",value:"אני מעדיפה ספארי"});
assert.deepEqual(m.observation("תענה לי בקצרה"),m.observation("תענה בקצרה בבקשה"));
assert.equal(m.observation("תפתח דף","https://foo.com"), undefined);
assert.equal(m.observation("תכתוב לו שאני מעדיף טקסט"), undefined);
assert.equal(m.observation("אני מעדיף קוד אימות 321123"), undefined);
assert.equal(m.observation("תפתח כרום?","Google Chrome"),undefined);
assert.deepEqual(m.explicitFact("תזכור שכשאני אומר הבית, אני מתכוון לכרום."), { cue:"הבית",value:"כרום" });
assert.deepEqual(m.explicitFact("תזכור שאני מעדיף תשובות קצרות."),{cue:"",value:"אני מעדיף תשובות קצרות"});
assert.deepEqual(m.explicitFact("Remember that when I say studio, I mean my office."),{ cue:"studio",value:"my office" });
assert.equal(m.explicitFact("remember to call me"),undefined);
assert.equal(m.validFact({cue:"",value:"password is 1234"}),false);
const observe = () => m.observe("כשאני אומר הסטודיו אני מתכוון למשרד");
observe(); observe(); m.observe("תגלול למטה");
assert.equal(writes,1);
observe();
await tick();
assert.equal(writes,2);
assert.match(m.recall("תראה לי את הסטודיו"), /משרד/);
m.observe("כשאני אומר הסטודיו אני מתכוון לבית");
await m.flushMemory();
assert.equal(m.recall("הסטודיו"), "");
const id = m.useMemory.getState().entries[0].id;
assert.equal(m.saveMemory({cue:"הסטודיו",value:"חלל העבודה"},id),undefined);
observe(); observe(); observe();
await m.flushMemory();
await tick();
m = start();
await m.loadMemory();
assert.match(m.recall("הסטודיו"), /חלל העבודה/);
assert.equal(m.recall("שאלה אחרת"), "");
assert.equal(await m.remember(m.explicitFact("תזכור שאני אוהב הסברים קצרים")), "Saved to memory");
assert.match(m.recall("שאלה אחרת"), /הסברים קצרים/);
await m.toggleMemory(false);
assert.equal(m.recall("הסטודיו"), "");
m.observe("אני מעדיף ספארי");
await m.toggleMemory(true);
await m.removeMemory(id);
assert.doesNotMatch(disk, /חלל העבודה/);
observe();
await m.removeMemory();
await m.flushMemory();
m = start();
await m.loadMemory([{updatedAt:1,messages: simulated}]);
assert.deepEqual(m.useMemory.getState().entries,[]);
fail = true;
await m.remember({cue:"",value:"Short replies"});
assert.equal(m.useMemory.getState().error,true);
fail = false;
m.retryMemory();
await tick();
assert.match(disk,/Short replies/);
disk = "invalid";
m = start();
await m.loadMemory();
assert.equal(m.useMemory.getState().ready,false);
m.saveMemory({cue:"",value:"Test"});
await tick();
assert.equal(disk,"invalid");
console.log("Memory learning, corrections, explicit requests, persistence, errors and deletion passed.");
