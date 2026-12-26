// Measures a built bundle: `node measure.mjs <dist> [--out <file>] [--only <text>]`. Run it alone on a quiet machine:
// the software GPU shares the processor with everything else. Compare two bundles in one sitting, not across days.
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { App, context, launch } from "./browser.mjs";
import { Gateway, turns } from "./gateway.mjs";

const flag = (name, fallback) => { const i = process.argv.indexOf(`--${name}`); return i > 0 ? process.argv[i + 1] : fallback; };
const dist = process.argv[2];
const only = flag("only", "");
const runs = Number(flag("runs", 5));
const results = { at: new Date().toISOString(), load: fs.existsSync("/proc/loadavg") ? fs.readFileSync("/proc/loadavg", "utf8").trim() : "" };
const sorted = (list) => [...list].sort((a, b) => a - b);
const at = (list, part) => Math.round((sorted(list)[Math.min(list.length - 1, Math.floor(list.length * part))] ?? NaN) * 10) / 10;
const spread = (list) => ({ median: at(list, 0.5), p95: at(list, 0.95), max: at(list, 1), n: list.length });

/** Processor time the page's main thread used, and the app's draws, over `ms`. */
async function busy(app, ms) {
  const cdp = await app.page.context().newCDPSession(app.page);
  await cdp.send("Performance.enable");
  const read = async () => {
    const { metrics } = await cdp.send("Performance.getMetrics");
    return { task: metrics.find((one) => one.name === "TaskDuration").value, ...(await app.page.evaluate(() => ({ draws: window.__qa.draws, frames: window.__qa.frames.length }))) };
  };
  const before = await read(); await app.wait(ms); const after = await read();
  return { mainThreadPercent: Math.round(((after.task - before.task) / ms) * 10_000_000) / 100, draws: after.draws - before.draws, frames: after.frames - before.frames };
}

const memory = async (app) => app.page.evaluate(() => { window.gc?.(); window.gc?.(); return { wasmMB: Math.round((window.__qa.memory?.buffer.byteLength ?? 0) / 1e5) / 10, jsMB: Math.round(performance.memory.usedJSHeapSize / 1e5) / 10 }; });

/** Frame times while `act` runs. */
async function frames(app, act) {
  await app.page.evaluate(() => { window.__qa.frames = []; window.__qa.drawAt = []; });
  await act();
  const { cost, gaps } = await app.page.evaluate(() => ({ cost: window.__qa.frames.map((one) => one.ms).filter((ms) => ms > 0.3), gaps: window.__qa.drawAt.slice(1).map((time, i) => time - window.__qa.drawAt[i]).filter((gap) => gap < 1000) }));
  return { frameMs: spread(cost), betweenDrawsMs: spread(gaps) };
}

const parts = {
  size() {
    const files = {};
    for (const name of ["boot.js", ...fs.readdirSync(path.join(dist, "assets")).map((file) => `assets/${file}`)]) {
      const file = path.join(dist, name);
      if (!fs.statSync(file).isFile()) continue;
      const raw = fs.readFileSync(file);
      files[name.replace(/\.[0-9a-f]{16}/, "")] = { raw: raw.length, brotli: zlib.brotliCompressSync(raw, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 11, [zlib.constants.BROTLI_PARAM_LGWIN]: 24 } }).length };
    }
    return files;
  },

  async "first frame"({ gateway }) {
    const found = {};
    for (const gpu of ["webgpu", "webgl2"]) {
      const browser = await launch(gpu);
      for (const [net, limits] of [["local", null], ["4g", { offline: false, latency: 40, downloadThroughput: 20e6 / 8, uploadThroughput: 5e6 / 8 }]]) {
        const first = [], list = [];
        for (let i = 0; i < runs; i += 1) {
          const ctx = await context(browser);
          const page = await ctx.newPage();
          if (limits) await (await ctx.newCDPSession(page)).send("Network.emulateNetworkConditions", limits);
          const app = new App(page, gateway);
          await page.goto(`${gateway.origin}/acme`); await app.drawn();
          first.push(await page.evaluate(() => window.__qa.first));
          await page.waitForFunction(() => document.querySelector("#nexus-a11y nav li a"), null, { polling: 16 });
          list.push(await page.evaluate(() => performance.now()));
          await ctx.close();
        }
        found[`${gpu} ${net}`] = { firstFrameMs: at(first, 0.5), chatsListedMs: at(list, 0.5), runs: first.map(Math.round) };
      }
      await browser.close();
    }
    return found;
  },

  async idle({ open }) {
    const app = await open("/acme/sessions/cs_1");
    await app.page.mouse.move(700, 300); await app.wait(2500);
    const unfocused = await busy(app, 5000);
    await app.focusComposer(); await app.wait(1000);
    const caret = await busy(app, 5000);
    return { "composer not clicked": unfocused, "caret in composer": caret };
  },

  async typing({ open }) {
    const app = await open("/acme/sessions/cs_1");
    await app.focusComposer(); await app.quiet();
    const time = async () => { await app.page.evaluate(() => { window.__qa.latency = []; }); await app.page.keyboard.type("the quick brown fox jumps over", { delay: 60 }); return spread(await app.page.evaluate(() => window.__qa.latency)); };
    const short = await time();
    await app.paste("word ".repeat(2000)); await app.quiet(300, 20_000);
    return { "key to draw, short chat": short, "key to draw, 10 KB in the composer": await time() };
  },

  async "typing in a 500-message chat"({ gateway, open }) {
    gateway.chats[0].messages = turns("cs_1", 500);
    const app = await open("/acme/sessions/cs_1");
    await app.until((text) => text.messages.length === 500, 20_000); await app.focusComposer(); await app.quiet(300, 20_000);
    await app.page.evaluate(() => { window.__qa.latency = []; });
    await app.page.keyboard.type("the quick brown fox", { delay: 60 });
    return spread(await app.page.evaluate(() => window.__qa.latency));
  },

  async streaming({ gateway, open }) {
    gateway.stream = { words: Array(200).fill("words"), gapMs: 15, end: "finish" };
    const app = await open("/acme/sessions/cs_1");
    await app.type("go");
    return frames(app, async () => { await app.page.keyboard.press("Enter"); await app.until((text) => text.messages.length === 14, 20_000); });
  },

  async "streaming in a 500-message chat"({ gateway, open }) {
    gateway.chats[0].messages = turns("cs_1", 500);
    gateway.stream = { words: Array(100).fill("words"), gapMs: 15, end: "finish" };
    const app = await open("/acme/sessions/cs_1");
    await app.until((text) => text.messages.length === 500, 20_000); await app.type("go");
    return frames(app, async () => { await app.page.keyboard.press("Enter"); await app.until((text) => text.messages.length === 502, 30_000); });
  },

  async scrolling({ gateway, open }) {
    const found = {};
    for (const count of [12, 500]) {
      gateway.chats[0].messages = turns("cs_1", count);
      const app = await open("/acme/sessions/cs_1");
      await app.until((text) => text.messages.length === count, 20_000); await app.quiet(300, 20_000);
      await app.page.mouse.move(760, 400);
      found[`${count} messages`] = await frames(app, async () => { for (let i = 0; i < 60; i += 1) { await app.page.mouse.wheel(0, i < 40 ? -60 : 60); await app.wait(16); } });
    }
    return found;
  },

  async "memory over 30 chat switches"({ gateway, open }) {
    gateway.chats = Array.from({ length: 30 }, (_, i) => ({ id: `cs_${i}`, title: `Chat ${i}`, updatedAt: new Date().toISOString(), messages: turns(`cs_${i}`, 40) }));
    const app = await open("/acme/sessions/cs_0");
    const before = await memory(app); const steps = [];
    for (let round = 0; round < 3; round += 1) {
      for (let i = 0; i < 10; i += 1) { const id = `cs_${round * 10 + i}`; await app.openChat(id); await app.until((text) => text.messages[0]?.text.includes(id)); }
      await app.quiet(); steps.push(await memory(app));
    }
    return { before, "after 10, 20, 30": steps };
  },
};

const wanted = Object.entries(parts).filter(([name]) => name.includes(only));
const browser = wanted.some(([name]) => !["size", "first frame"].includes(name)) ? await launch(flag("gpu", "webgpu")) : null;
for (const [name, part] of wanted) {
  const gateway = await new Gateway(dist).listen();
  const opened = [];
  const open = async (address) => { const ctx = await context(browser); opened.push(ctx); return App.open(ctx, gateway, address); };
  results[name] = await part({ gateway, open });
  console.log(name, JSON.stringify(results[name]));
  for (const ctx of opened) await ctx.close();
  await gateway.close();
}
await browser?.close();
if (flag("out")) fs.writeFileSync(flag("out"), JSON.stringify(results, null, 2));
