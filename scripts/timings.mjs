// Sums up George's timings: where the time goes, and what's slowest.
//   node scripts/timings.mjs [--days 7] [--build <text>] [--file <path>] [--speed]
import { existsSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const arg = (name) => {
  const at = process.argv.indexOf(`--${name}`);
  return at < 0 ? undefined : process.argv[at + 1];
};
const folder = join(homedir(), "Library/Application Support/George");
const files = arg("file") ? [arg("file")] : [join(folder, "timings.old.jsonl"), join(folder, "timings.jsonl")];
const after = arg("days") ? Date.now() - Number(arg("days")) * 86_400_000 : 0;
const rows = files
  .filter(existsSync)
  .flatMap((f) => readFileSync(f, "utf8").split("\n"))
  .flatMap((line) => {
    try {
      return [JSON.parse(line)];
    } catch {
      return [];
    }
  })
  .filter((r) => Date.parse(r.time) >= after && (!arg("build") || r.build?.startsWith(arg("build"))));
if (!rows.length) {
  console.log("No timings yet.");
  process.exit();
}

const at = (sorted, q) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * q))];
const secs = (ms) => (ms / 1000).toFixed(2) + "s";
function stats(values) {
  const v = values.filter((x) => typeof x === "number").sort((a, b) => a - b);
  return v.length ? { n: v.length, mid: at(v, 0.5), slow: at(v, 0.9), sum: v.reduce((a, b) => a + b, 0) } : null;
}
const line = (label, s) => console.log(`  ${label.padEnd(34)} ${String(s.n).padStart(4)}  ${secs(s.mid).padStart(8)}  ${secs(s.slow).padStart(8)}`);
const head = (title) => console.log(`\n${title}\n  ${"".padEnd(34)}    n    typical  slow (90%)`);
const groups = (list, key) => Object.entries(Object.groupBy(list, key));

// Aggregate only. Avoid printing private tool details, destinations or transcripts.
if (process.argv.includes("--speed")) {
  const recent = rows.filter((r) => r.device === "computer");
  if (!recent.length) console.log("No instrumented computer requests yet.");
  for (const [label, all] of groups(recent, (r) => [
    r.build, r.finding || r.action, r.finding === "live" ? r.model : "",
    r.spoken ? r.short === undefined ? "voice" : r.short ? "short pause" : "full pause" : "typed",
    r.screen?.legacy ? "legacy" : r.screen?.captures ? r.screen.nativeFrames === r.screen.captures ? "native" : "fallback" : "",
  ].filter(Boolean).join(" · "))) {
    const done = all.filter((r) => r.end === "done");
    console.log(`\n${label}   ${done.length}/${all.length} completed, ${all.filter((r) => r.end === "stopped").length} stopped`);
    console.log("  milliseconds per request              n       p50       p90");
    const metric = (name, get) => {
      const s = stats(done.map(get).filter(Number.isFinite));
      if (s) console.log(`  ${name.padEnd(34)} ${String(s.n).padStart(4)} ${s.mid.toFixed(1).padStart(9)} ${s.slow.toFixed(1).padStart(9)}`);
    };
    for (const key of ["silence", "whisper", "afterSpeech", "firstStep", "tools", "act", "total"]) metric(key, (r) => r.ms[key]);
    metric("shortcut through verification", (r) => r.screen?.shortcutVerifiedUs / 1000);
    metric("capture + sampling", (r) => r.screen?.captureUs / 1000);
    metric("native JPEG", (r) => r.screen?.jpegUs / 1000);
    const reasons = all.filter((r) => r.pauseReason);
    if (reasons.length) console.log("  Pause decisions:", Object.fromEntries([...groups(reasons, (r) => r.pauseReason)].map(([k, rows]) => [k, rows.length])));
    metric("pauses between commands", (r) => r.screen?.betweenMs);
    metric("waiting for user control", (r) => r.screen?.quietMs);
    metric("settling sleeps", (r) => r.screen?.settleMs);
    metric("opening wait (part of tools)", (r) => r.screen?.openMs);
    metric("mean first token per reply", (r) => r.screen?.firstTokenMs / r.screen?.replies);
    if (all.some((r) => r.screen)) {
      const sum = (key) => all.reduce((n,r) => n + (r.screen?.[key] ?? 0), 0);
      if (all.some((r) => r.screen?.timeouts !== undefined)) {
        console.log(`  All attempts: ${sum("timeouts")} model timeouts (${sum("timeoutMs")} ms), ${sum("restarts")} retries, ${sum("trimmedWaits")} trailing waits omitted (${sum("trimmedWaitMs")} ms requested)`);
      }
      console.log(`  All attempts: ${sum("rounds")} model rounds, ${sum("nativeFrames")}/${sum("captures")} native frames, ${sum("unchanged")} similar screens, ${sum("openTimeout")} open timeouts`);
    }
  }
  process.exit();
}

const STAGES = {
  transcribe: "let go → transcript ready",
  toAgent: "ready → handed to the agent",
  agentStart: "  of it, starting the agent",
  firstSign: "handed over → first sign of life",
  firstStep: "waiting → first step",
  firstWord: "waiting → first word",
  firstSound: "waiting → first sound",
  makeVoice: "  of it, making the voice",
  model: "agent wall time outside tools",
  tools: "steps' time in all",
  act: "doing it",
  total: "waiting → finished",
};
const stages = (list) => {
  for (const [key, label] of Object.entries(STAGES)) {
    const s = stats(list.map((r) => r.ms[key]));
    if (s) line(label, s);
  }
};

// Stopped and failed ones would blur what a normal request takes.
const good = rows.filter((r) => r.end === "done");
const agent = good.filter((r) => r.kind === "agent");
console.log(`${rows.length} requests, ${rows[0].time.slice(0, 10)} to ${rows.at(-1).time.slice(0, 10)}; ${rows.length - good.length} stopped or failed, left out below.`);
for (const [name, list] of groups(agent, (r) => `${r.harness} ${r.model} · effort ${r.effort} · ${r.finding ?? "names"} · ${r.spoken ? "spoken" : "typed"}${r.headStart ? ", head start" : ""}`)) {
  head(name);
  stages(list);
}
const local = good.filter((r) => r.kind === "local");
if (local.length) {
  head("Done by George itself");
  stages(local);
}

const steps = agent.flatMap((r) => r.steps);
if (steps.length) {
  head("Steps, by what they cost in all");
  // Shell commands by the program they run, past any variables set for it.
  const kind = (s) => {
    if (!["Bash", "Shell"].includes(s.name)) return s.name;
    const words = s.detail.trim().split(/\s+/).filter((w) => !/^\w+=/.test(w));
    const program = (words[0] ?? "").split("/").at(-1);
    return `${s.name}: ${["agent-desktop", "george-act"].includes(program) ? `${program} ${words[1] ?? ""}` : program}`;
  };
  groups(steps, kind)
    .map(([name, list]) => [name, stats(list.map((s) => s.ms))])
    .sort((a, b) => b[1].sum - a[1].sum)
    .slice(0, 15)
    .forEach(([name, s]) => line(name.slice(0, 34), s));
  console.log("\nSlowest single steps");
  [...steps].sort((a, b) => b.ms - a.ms).slice(0, 8).forEach((s) => console.log(`  ${secs(s.ms).padStart(8)}  ${s.name}: ${s.detail.slice(0, 90)}`));
}
const missed = rows.filter((r) => r.kind === "local" && r.end === "error");
if (missed.length) {
  console.log("\nTried by George itself, and left to the agent");
  for (const r of missed) console.log(`  ${r.action} ${r.detail ?? ""}`);
}
console.log("\nSlowest requests");
[...good].sort((a, b) => b.ms.total - a.ms.total).slice(0, 5).forEach((r) =>
  console.log(`  ${secs(r.ms.total).padStart(8)}  ${r.time.slice(0, 19)}  ${r.kind === "local" ? r.action : `${r.harness}, ${r.steps.length} steps, model ${secs(r.ms.model ?? 0)}, steps ${secs(r.ms.tools)}`}`),
);
