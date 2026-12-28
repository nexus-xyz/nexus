// Networks and servers that fail.

import { DEVTOOLS } from "../browser.mjs";
const answered = (n) => (text) => text.messages.length >= n;
const RAW = /JsValue|TypeError|undefined|\{"|panicked/;
const cases = {};

for (const status of [403, 404, 429, 500, 503]) {
  cases[`${status} on the chat list`] = async (t) => {
    // It fails until the person can have read why: the app asks again by itself.
    t.gateway.core.fail("watchSessions", status, { times: Infinity, retryAfterMs: status === 429 ? 2000 : undefined });
    const app = await t.open("/acme", { ready: false });
    await app.drawn();
    const text = await app.until((x) => x.alert !== "", 15_000);
    await app.quiet(); await t.shot("list");
    t.note({ alert: text?.alert });
    t.check(text?.alert && !RAW.test(text.alert), `says what went wrong, got "${text?.alert}"`);
    t.gateway.core.faults = [];
    const again = await app.until((x) => x.chats.length > 0 && x.alert === "", 25_000);
    t.check(again?.chats.length > 0, "the list comes back by itself");
    t.check(again?.alert === "", `the message goes away, got "${again?.alert}"`);
  };
  cases[`${status} on sending`] = async (t) => {
    t.gateway.core.fail("sendSessionMessage", status, { times: 1, retryAfterMs: status === 429 ? 2000 : undefined });
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("hello there");
    const text = await app.until((x) => x.alert !== "", 15_000);
    await app.quiet(); await t.shot("send");
    t.note({ alert: text.alert });
    t.check(text.alert && !RAW.test(text.alert), `says what went wrong, got "${text.alert}"`);
    await app.send("second try");
    t.check((await app.until((x) => x.messages.at(-1)?.text?.startsWith("Here is"), 12_000)).messages.at(-1).text.startsWith("Here is"), "the next message works");
  };
}

Object.assign(cases, {
  async "a timer that rings early"(t) {
    t.gateway.core.fail("watchSessions", 503, { times: Infinity });
    const ctx = await t.context();
    // A browser may ring a timer just before its time. Here it always does, by more.
    await ctx.addInitScript(() => {
      const real = globalThis.setTimeout;
      globalThis.setTimeout = (run, ms, ...rest) => real(run, ms > 5000 ? ms - 3 : ms, ...rest);
    });
    const app = await t.open("/acme", { ctx, ready: false });
    await app.drawn();
    const text = await app.until((x) => x.alert !== "", 15_000);
    t.check(text?.alert.startsWith("Your sessions are taking a while"), `it still says that the sessions take a while, got "${text?.alert}"`);
  },

  async "500 on opening a chat"(t) {
    t.gateway.core.fail("watchSession", 500, { times: 1 });
    const app = await t.open("/acme");
    await app.openChat("cs_1");
    await app.until((x) => x.alert !== "", 15_000); await app.quiet(); await t.shot("open");
    // The same row again is what a person tries first.
    await app.openChat("cs_1");
    const text = await app.until((x) => x.messages.length > 0, 15_000);
    t.check(text.messages.length === 12, "pressing the chat again, or a Try again button, reads it again");
  },

  async "500 on starting a chat keeps the text"(t) {
    t.gateway.fail("POST", /sessions$/, 500, { times: 1 });
    const app = await t.open("/acme");
    await app.send("a long and careful question");
    await app.until((x) => x.alert !== "", 15_000); await app.quiet(); await t.shot("start");
    const text = await app.text();
    t.check((await app.draft()) === "a long and careful question" || text.messages.some((x) => x.text.includes("careful")), "the text is still there");
    await app.openChat("cs_2"); await app.back(); await app.wait(300);
    const kept = (await app.text()).messages.some((x) => x.text.includes("careful")) || (await app.draft()).includes("careful");
    t.check(kept, "it is still there after a look at another chat");
  },

  async "a page of HTML in place of an answer"(t) {
    t.gateway.fail("UPGRADE", /core$/, 502, { times: Infinity, body: "<html><h1>Bad gateway</h1></html>" });
    const app = await t.open("/acme", { ready: false });
    await app.drawn();
    const text = await app.until((x) => x.alert !== "", 15_000); await app.quiet(); await t.shot("html");
    t.note({ alert: text.alert });
    t.check(text.alert && !/</.test(text.alert) && !RAW.test(text.alert), `a sentence, not HTML, got "${text.alert}"`);
    t.gateway.faults = [];
    const again = await app.until((x) => x.chats.length > 0 && x.alert === "", 25_000);
    t.check(again.chats.length > 0 && again.alert === "", `it connects by itself, got "${again.alert}"`);
  },

  async "an answer with fields missing"(t) {
    t.gateway.chats.push({ id: "cs_bare", events: [{ kind: "text" }, { kind: "hologram", beam: 3 }, { kind: "user", text: null }, { kind: "user", text: "still here" }] });
    const app = await t.open("/acme");
    await app.openChat("cs_bare"); await app.quiet(); await t.shot("bare");
    const text = await app.text();
    t.note({ alert: text.alert, title: text.title, messages: text.messages.length });
    t.check(!RAW.test(text.alert) && !/unreadable answer/.test(text.alert), `one odd message does not hide the chat, got "${text.alert}"`);
    t.check(text.messages.some((one) => one.text === "still here"), "the message after the odd ones shows");
  },

  async "a new kind of event in a stream"(t) {
    t.gateway.stream.end = "unknown";
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("hi");
    const text = await app.until((x) => x.messages.at(-1)?.text.length > 200, 15_000);
    t.check(text.messages.at(-1)?.text.startsWith("Here is an answer") && text.alert === "", `skips what it does not know, got "${text.alert}"`);
  },
});

cases["machine: a machine's own error is said in plain words"] = async (t) => {
  t.gateway.stream.end = "machine";
  const app = await t.open("/acme/sessions/cs_1");
  await app.send("hi");
  const text = await app.until((x) => x.messages.at(-1)?.text.length > 200, 15_000); await app.quiet(); await t.shot("said");
  const words = text.messages.map((one) => one.text);
  t.check(words.includes("Nexus couldn't finish this answer."), `a plain sentence, got ${JSON.stringify(words.slice(12))}`);
  t.check(!words.some((one) => RAW.test(one)), "none of the machine's text");
};

for (const [end, what] of [["error", "the model fails"], ["early", "it ends early"]]) {
  cases[`${end}: ${what} in mid-answer`] = async (t) => {
    t.gateway.stream.end = end;
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("cut me off");
    const text = await app.until((x) => x.alert !== "", 8000); await app.quiet(); await t.shot("cut");
    t.note({ alert: text.alert });
    t.check(text.messages.at(-1)?.text?.startsWith("Here is an answer"), "the part that came stays");
    t.check(text.alert && !RAW.test(text.alert) && !/unreadable|stream/.test(text.alert), `a plain sentence, got "${text.alert}"`);
    t.gateway.stream.end = "finish";
    await app.send("go on");
    t.check((await app.until(answered(16), 12_000)).messages.length === 16, "the next message works");
  };
}

Object.assign(cases, {
  async "drop: the connection breaks in mid-answer"(t) {
    t.gateway.stream.end = "drop";
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("cut me off");
    const text = await app.until((x) => x.messages.at(-1)?.text.length > 250, 12_000); await t.shot("cut");
    t.note({ connections: t.gateway.core.calls.filter(({ call }) => call === "watchSessions").length });
    t.check(text.messages.length === 14 && text.messages.at(-1).text.startsWith("Here is an answer"), `the whole answer comes, once, got ${text.messages.length} messages`);
    t.check(text.alert === "", `a short drop goes unsaid, got "${text.alert}"`);
  },

  "a Gateway without the core protocol": { seconds: 90, async run(t) {
    t.gateway.core.on = false;
    const app = await t.open("/acme/sessions/cs_1", { ready: false });
    await app.drawn();
    const text = await app.until((x) => x.alert !== "", 15_000); await app.quiet(); await t.shot("no-core");
    t.note({ alert: text.alert });
    t.check(/can't open Nexus on the web yet/.test(text.alert), `says so, got "${text.alert}"`);
    t.gateway.core.on = true;
    t.check((await app.until((x) => x.messages.length === 12 && x.alert === "", 45_000)).messages.length === 12, "opens by itself once the server can");
  } },

  "the socket is at another address": { seconds: 90, async run(t) {
    // As on nexus.inc, whose host carries no WebSocket. A browser hides what another address answers to a plain request.
    t.gateway.boot.core = `${t.gateway.origin.replace("http://127.0.0.1", "ws://localhost")}/v1/core`;
    t.gateway.core.on = false;
    const app = await t.open("/acme/sessions/cs_1", { ready: false });
    await app.drawn();
    const text = await app.until((x) => x.alert !== "", 15_000);
    t.check(/can't open Nexus on the web yet/.test(text.alert), `says that this server can't, got "${text.alert}"`);
    t.gateway.core.on = true;
    const back = await app.until((x) => x.messages.length === 12 && x.alert === "", 45_000);
    t.check(back.messages.length === 12, "opens once the server can");
  } },

  "stall: an answer that stops without an end": { seconds: 90, async run(t) {
    t.gateway.stream.end = "stall";
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("hang"); await app.wait(1200);
    await app.page.keyboard.type("anyone there?"); await app.page.keyboard.press("Enter");
    await app.until((x) => x.alert !== "" || x.messages.length > 13, 60_000); await t.shot("stalled");
    const text = await app.text();
    t.check(text.alert !== "" || t.gateway.sent.length > 1, "within a minute the app gives up, or offers Stop; the composer stays locked");
  } },

  async "offline in mid-answer, then back"(t) {
    t.gateway.stream.gapMs = 80;
    const ctx = await t.context();
    const app = await t.open("/acme/sessions/cs_1", { ctx });
    await app.send("on a train"); await app.wait(900);
    await ctx.setOffline(true);
    for (const socket of t.gateway.sockets) socket.destroy();
    const text = await app.until((x) => x.alert !== "", 8000); await app.quiet(); await t.shot("offline");
    t.note({ alert: text.alert });
    t.check(/offline/i.test(text.alert), `says the person is offline, got "${text.alert}"`);
    await ctx.setOffline(false); await app.wait(1500);
    const back = await app.until((x) => x.alert === "", 6000); await t.shot("back");
    t.check(back.alert === "", "the message goes away once online");
    const whole = await app.until((x) => (x.messages.at(-1)?.text?.length ?? 0) > 200, 8000);
    t.check((whole.messages.at(-1)?.text?.length ?? 0) > 200, "the rest of the answer, which Gateway kept, shows without a reload");
  },

  async "a browser that says it is offline and is not"(t) {
    const ctx = await t.context();
    // WebKit says so on some Linux computers with a working network.
    await ctx.addInitScript(() => Object.defineProperty(Navigator.prototype, "onLine", { get: () => false }));
    const app = await t.open("/acme/sessions/cs_1", { ctx });
    const text = await app.until((x) => x.alert === "", 6000); await t.shot("works");
    t.check(text.alert === "", `the connection works, so nothing is said, got "${text.alert}"`);
  },

  async "slow network"(t) {
    t.gateway.core.fail("watchSession", 0, { times: 1, delayMs: 8000 });
    const app = await t.open("/acme");
    await app.openChat("cs_1"); await app.wait(900);
    // One column of pixels across the loading lines. They are too faint for `lines`, and far from as dark as text.
    const depth = await app.look({ x: 600, y: 130, width: 1, height: 200 }, ({ data }) => { const reds = data.filter((_, i) => i % 4 === 0); return Math.max(...reds) - Math.min(...reds); });
    t.check(depth > 2 && depth < 60, `something says the chat is loading, got a depth of ${depth}`);
    await t.shot("waiting");
    t.check((await app.until(answered(12), 12_000)).messages.length === 12, "the chat comes");
  },

  "a huge answer": { seconds: 90, async run(t) {
    const words = Array.from({ length: 30_000 }, (_, i) => (i % 40 === 39 ? "end.\n\n" : `word${i}`));
    t.gateway.stream = { words, gapMs: 0, end: "finish" };
    const app = await t.open("/acme/sessions/cs_1");
    const from = Date.now();
    await app.send("write a book");
    const text = await app.until(answered(14), 70_000);
    t.note({ doneMs: Date.now() - from, chars: text.messages.at(-1)?.text?.length });
    t.check(text.messages.length === 14, "the answer ends");
    const idle = Date.now(); await app.quiet(300, 60_000); t.note({ settleMs: Date.now() - idle });
    await t.shot("huge");
  } },

  async "an account with no chats"(t) {
    t.gateway.chats = [];
    const app = await t.open("/acme", { ready: false });
    await app.drawn(); await app.until((x) => x.title === "New session"); await app.quiet(500); await t.shot("empty");
    await app.send("my first message");
    const text = await app.until(answered(2), 12_000);
    t.check(text.messages.length === 2 && text.chats.length === 1, "the first message makes the first chat");
  },

  "a tab that slept": { skip: DEVTOOLS, async run(t) {
    t.gateway.stream.gapMs = 60;
    const ctx = await t.context();
    const app = await t.open("/acme/sessions/cs_1", { ctx });
    await app.send("before sleep"); await app.wait(500);
    const cdp = await ctx.newCDPSession(app.page);
    await cdp.send("Page.setWebLifecycleState", { state: "frozen" });
    await new Promise((done) => setTimeout(done, 6000));
    for (const socket of t.gateway.sockets) socket.destroy();
    await cdp.send("Page.setWebLifecycleState", { state: "active" });
    await app.wait(1500); await t.shot("awake");
    const text = await app.until((x) => (x.messages.at(-1)?.text?.length ?? 0) > 200, 8000);
    t.note({ alert: text.alert, messages: text.messages.length });
    t.check(text.messages.length === 14 && text.messages.at(-1).text.length > 200, "the whole answer, which Gateway finished, shows after waking");
    t.check(text.alert === "", `no stale error, got "${text.alert}"`);
  } },

  async "no WebGPU"(t) {
    await t.browser("webgl2");
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("on WebGL2");
    t.check((await app.until(answered(14), 15_000)).messages.length === 14, "works on WebGL2");
    await app.quiet(); await t.shot("webgl2");
  },

  "no GPU at all": { skip: { webkit: "WebKit has no switch for it" }, async run(t) {
    await t.browser("none");
    const app = await t.open("/acme", { ready: false });
    await app.wait(6000); await t.shot("none");
    const text = await app.page.evaluate(() => document.body.innerText);
    t.note({ text: text.slice(0, 200) });
    t.check(/reload/i.test(text) && !RAW.test(text), `says so in plain words, got "${text.slice(0, 120)}"`);
  } },

  async "the GPU goes away and comes back"(t) {
    await t.browser("webgl2");
    const ctx = await t.context();
    await ctx.addInitScript(() => { const get = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (kind, ...rest) { const made = get.call(this, kind, ...rest); if (kind === "webgl2" && made) window.__gl = made; return made; }; });
    const app = await t.open("/acme/sessions/cs_1", { ctx });
    await app.quiet();
    await app.page.evaluate(() => { window.__lose = window.__gl.getExtension("WEBGL_lose_context"); window.__lose.loseContext(); });
    await app.wait(1000); await t.shot("gone");
    if (/reload/i.test(await app.page.evaluate(() => document.body.innerText))) return;
    await app.page.evaluate(() => window.__lose.restoreContext()); await app.wait(1500);
    await app.openChat("cs_2"); await app.wait(1500); await t.shot("lost");
    const text = await app.page.evaluate(() => document.body.innerText);
    const lines = /reload/i.test(text) ? [1] : await app.lines({ x: 300, y: 70, width: 940, height: 600 });
    t.check(lines.length > 0, "the window draws again, or asks for a reload; the canvas is blank");
  },

  async "the download fails"(t) {
    const ctx = await t.context();
    await ctx.route("**/*.wasm", (route) => route.abort("internetdisconnected"));
    const app = await t.open("/acme", { ctx, ready: false });
    await app.wait(2500); await t.shot("download");
    t.check(/reload/i.test(await app.page.evaluate(() => document.body.innerText)), "says so, with a Reload button");
  },
});

export default cases;
