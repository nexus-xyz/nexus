// Runs the cases against a built bundle: `node run.mjs <dist> [--out <dir>] [--only <text>] [--browser chromium|firefox|webkit]
// [--gpu webgpu|webgl2] [--jobs <n>]`.
import fs from "node:fs";
import path from "node:path";
import { App, context, launch } from "./browser.mjs";
import { Gateway } from "./gateway.mjs";

const flag = (name, fallback) => { const i = process.argv.indexOf(`--${name}`); return i > 0 ? process.argv[i + 1] : fallback; };
const dist = process.argv[2];
if (!dist || !fs.existsSync(path.join(dist, "boot.js"))) {
  console.error("usage: node run.mjs <dist> [--out <dir>] [--only <text>] [--browser chromium|firefox|webkit] [--gpu webgpu|webgl2] [--jobs <n>]\n<dist> is what scripts/build.sh writes.");
  process.exit(2);
}
const out = path.resolve(flag("out", "qa-out"));
const only = flag("only", "").split(",").filter(Boolean);
const engine = flag("browser", "chromium");
const gpu = flag("gpu", engine === "webkit" ? "webgl2" : "webgpu");
const jobs = Number(flag("jobs", 2));
fs.mkdirSync(out, { recursive: true });

const cases = [];
const here = path.dirname(new URL(import.meta.url).pathname);
for (const file of fs.readdirSync(path.join(here, "cases")).sort()) {
  const area = path.basename(file, ".mjs");
  const { default: list } = await import(`./cases/${file}`);
  for (const [name, one] of Object.entries(list)) cases.push({ id: `${area}/${name}`, ...(typeof one === "function" ? { run: one } : one) });
}

/** What a case gets. `check` notes a wrong answer and goes on, so one run shows everything that is wrong. */
class Trial {
  constructor(id, gateway, shared) { this.shared = shared; this.id = id; this.gateway = gateway; this.wrong = []; this.notes = {}; this.shots = []; this.contexts = []; }
  check(holds, message) { if (!holds) this.wrong.push(message); return holds; }
  note(values) { Object.assign(this.notes, values); }
  async browser(kind = gpu, args) { this.own = await launch(kind, args, engine); return this.own; }
  async context(options) { const made = await context(this.own ?? this.shared, options); this.contexts.push(made); return made; }
  async open(address, options = {}) { const ctx = options.ctx ?? (await this.context(options.context)); this.app = await App.open(ctx, this.gateway, address, options); return this.app; }
  async shot(name, app = this.app) { const file = `${this.id.replace(/[^\w-]+/g, "-")}-${name}.png`; await app.page.screenshot({ path: path.join(out, file) }); this.shots.push(file); }
}

const results = [];
const chosen = cases.filter((one) => !only.length || only.some((text) => one.id.includes(text)));
const waiting = chosen.filter((one) => !one.skip?.[engine]);
for (const one of chosen) if (one.skip?.[engine]) console.log(`skip    ${one.id}
          ${one.skip[engine]}`);

async function work() {
  let shared = await launch(gpu, [], engine);
  for (let one = waiting.shift(); one; one = waiting.shift()) {
    if (!shared.isConnected()) shared = await launch(gpu, [], engine);
    results.push(await run(one, shared));
    results.sort((a, b) => (a.id < b.id ? -1 : 1));
    fs.writeFileSync(path.join(out, "results.json"), JSON.stringify(results, null, 2));
  }
  await shared.close();
}

async function run(one, shared) {
  const gateway = await new Gateway(dist).listen();
  const trial = new Trial(one.id, gateway, shared);
  const from = Date.now();
  const seconds = one.seconds ?? 60;
  let limit;
  try {
    const late = new Promise((_, fail) => { limit = setTimeout(() => fail(new Error(`the case took over ${seconds} seconds`)), seconds * 1000); });
    await Promise.race([one.run(trial), late]);
  } catch (error) {
    trial.wrong.push(`stopped: ${String(error.message ?? error).split("\n")[0]}`);
  }
  clearTimeout(limit);
  // An icon the bundle leaves out draws nothing (web_icons, crates/nexus-desktop-ui/src/assets.rs). Only the console says it.
  const absent = trial.app?.console.find((line) => line.includes("is not in the browser app's icons"));
  if (absent) trial.wrong.push(absent);
  if (trial.wrong.length && trial.app) await trial.shot("failed").catch(() => {});
  const result = trial.wrong.length ? (one.missing ? "missing" : "fail") : "pass";
  console.log(`${result.padEnd(7)} ${one.id}${trial.wrong.map((text) => `\n          ${text}`).join("")}${Object.keys(trial.notes).length ? `\n          ${JSON.stringify(trial.notes)}` : ""}`);
  for (const ctx of trial.contexts) await ctx.close().catch(() => {});
  await trial.own?.close().catch(() => {});
  await gateway.close();
  return { id: one.id, result, wrong: trial.wrong, notes: trial.notes, shots: trial.shots, console: (trial.app?.console ?? []).slice(0, 10), ms: Date.now() - from };
}

await Promise.all(Array.from({ length: Math.min(jobs, waiting.length) }, work));
const count = (result) => results.filter((one) => one.result === result).length;
console.log(`\n${count("pass")} pass, ${count("fail")} fail, ${count("missing")} missing, ${chosen.length - results.length} skipped. Shots and results.json: ${out}`);
process.exit(count("fail") ? 1 : 0);
