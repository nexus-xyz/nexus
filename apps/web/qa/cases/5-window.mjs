// Scrolling, the keyboard, assistive technology, zoom and window sizes.
import { turns } from "../gateway.mjs";
import { DEVTOOLS, PHONE } from "../browser.mjs";

const same = async (app, act, clip = { x: 300, y: 60, width: 940, height: 560 }) => {
  await app.quiet();
  const before = (await app.page.screenshot({ clip })).toString("base64");
  await act(); await app.wait(200); await app.quiet();
  return before === (await app.page.screenshot({ clip })).toString("base64");
};

export default {
  async "the app is downloaded once"(t) {
    await t.open("/acme");
    for (const kind of [".js", ".wasm"]) { const got = t.gateway.files.filter((file) => file.startsWith("/assets/") && file.endsWith(kind)); t.check(got.length === 1, `one download of the app's ${kind}, got ${got.length}`); }
  },

  async "a 500-message chat"(t) {
    t.gateway.chats[0].messages = turns("cs_1", 500);
    const app = await t.open("/acme");
    const from = Date.now();
    await app.openChat("cs_1");
    const text = await app.until((x) => x.messages.length === 500, 30_000); await app.quiet(300, 60_000);
    t.note({ openMs: Date.now() - from });
    t.check(text.messages.length === 500, `500 messages, got ${text.messages.length}`);
    await t.shot("bottom");
    await app.page.mouse.move(760, 350);
    t.check(!(await same(app, () => app.page.mouse.wheel(0, -2000))), "the wheel scrolls");
    await app.click(290, 350); await app.page.keyboard.press("Home"); await app.wait(300); await app.quiet(); await t.shot("top");
    t.check(await same(app, () => app.page.mouse.wheel(0, -500)), "it stops at the first message");
  },

  async "scroll with the keyboard"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.quiet();
    await app.click(760, 300);
    for (const key of ["PageUp", "PageUp", "End", "Home"]) t.check(!(await same(app, () => app.page.keyboard.press(key))), `${key} moves the transcript after a click in it`);
  },

  async "keyboard only"(t) {
    const app = await t.open("/acme");
    await app.page.keyboard.type("no click first");
    await app.page.keyboard.press("Enter");
    await app.until(() => t.gateway.sent.length > 0);
    t.check(t.gateway.sent[0] === "no click first", `a new chat takes typing at once, got ${JSON.stringify(t.gateway.sent)}`);
    const here = app.url;
    const sidebar = { x: 0, y: 0, width: 256, height: 800 };
    await app.quiet();
    // Back from the composer: its "+", the answer's Copy, the gear, the person, then the chats.
    await app.page.keyboard.press("Shift+Tab"); await app.page.keyboard.press("Shift+Tab");
    t.check(!(await same(app, () => app.page.keyboard.press("Shift+Tab"), sidebar)), "Shift+Tab leaves the composer, and the row it reaches shows it");
    await t.shot("gear focused");
    await app.page.keyboard.press("Shift+Tab"); await app.page.keyboard.press("Shift+Tab"); await app.quiet();
    await t.shot("chat focused");
    await app.page.keyboard.press("Enter"); await app.wait(500);
    t.check(/sessions\/cs_/.test(app.url) && app.url !== here, `Enter opens the focused chat, got ${app.url}`);
  },

  async "screen reader tree"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.until((x) => x.messages.length > 0);
    const tree = await app.page.locator("body").ariaSnapshot();
    t.note({ tree: tree.split("\n").slice(0, 14) });
    for (const [role, name] of [["link", "Release plan"], ["textbox", "Message Nexus"]]) t.check(tree.includes(`${role} "${name}"`), `has the ${role} "${name}"`);
    for (const name of ["New session", "Sign out"]) t.check(tree.includes(`link "${name}"`), `has the link "${name}"`);
    await app.page.evaluate(() => document.querySelector("#nexus-a11y nav a").click());
    t.check((await app.until((x) => x.title === "New session")).title === "New session", "New session opens an empty chat in place");
    t.check((await app.page.evaluate(() => document.documentElement.lang)) !== "", "the page names its language");
  },

  async "an answer is announced once, when it ends"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.until((x) => x.messages.length === 12);
    await app.page.evaluate(() => { window.__added = 0; new MutationObserver((list) => { for (const one of list) window.__added += [...one.addedNodes].filter((node) => node.tagName === "ARTICLE").length; }).observe(document.querySelector("#nexus-a11y [role=log]"), { childList: true }); });
    await app.send("speak"); await app.until((x) => x.messages.length === 14, 15_000);
    t.check((await app.page.evaluate(() => window.__added)) === 2, `one question and one answer, got ${await app.page.evaluate(() => window.__added)}`);
  },

  async "find in page"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.until((x) => x.messages.length > 0);
    t.check(await app.page.evaluate(() => window.find("Question 4")), "the browser's find sees the messages");
  },

  async "resize"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    for (const [width, height] of [[900, 600], [640, 700], [639, 700], [400, 500], [1600, 1000], [1280, 800]]) {
      await app.page.setViewportSize({ width, height });
      await app.page.waitForFunction(([w, h]) => { const c = document.querySelector("canvas"); return c.width === w && c.height === h; }, [width, height], { timeout: 5000 }).catch(() => {});
      await app.quiet();
      const canvas = await app.page.evaluate(() => { const c = document.querySelector("canvas"); return [c.width, c.height]; });
      t.check(canvas[0] === width && canvas[1] === height, `the canvas is ${width}x${height}, got ${canvas}`);
      await t.shot(`${width}`);
    }
    await app.send("still works"); await app.until(() => t.gateway.sent.length > 0);
    t.check(t.gateway.sent[0] === "still works", "the composer works after resizing");
  },

  "page zoom": { skip: DEVTOOLS, async run(t) {
    for (const scale of [0.5, 1.5, 3]) {
      await t.browser("webgpu", [`--force-device-scale-factor=${scale}`]);
      const app = await t.open("/acme/sessions/cs_1", { context: { deviceScaleFactor: undefined, viewport: { width: Math.round(1280 / Math.max(1, scale)), height: Math.round(800 / Math.max(1, scale)) } } });
      await app.quiet(); await t.shot(`${scale}`);
      const canvas = await app.page.evaluate(() => { const c = document.querySelector("canvas"); return { px: c.width, css: c.clientWidth, dpr: devicePixelRatio }; });
      t.check(Math.abs(canvas.px / canvas.css - scale) < 0.02, `sharp at ${scale}x, got ${JSON.stringify(canvas)}`);
      await t.own.close();
    }
    t.own = null;
  } },

  async "phone"(t) {
    const app = await t.open("/acme", { context: PHONE });
    await app.quiet(); await t.shot("list");
    const rows = await app.lines({ x: 20, y: 60, width: 300, height: 700 });
    t.note({ rows });
    await app.openChat("cs_1");
    const text = await app.until((x) => x.messages.length > 0); await app.quiet();
    await t.shot("chat");
    t.check(text.messages.length === 12, "a chat opens");
    t.check(await app.page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), "the page does not scroll sideways");
    await app.page.touchscreen.tap(app.composer.x, app.composer.y); await app.wait(300);
    await app.page.keyboard.type("from a phone"); await app.page.keyboard.press("Enter"); await app.until(() => t.gateway.sent.length > 0);
    t.check(t.gateway.sent[0] === "from a phone", `a tap opens the composer, got ${JSON.stringify(t.gateway.sent)}`);
    await t.shot("sent");
  },

  "touch scroll": { skip: DEVTOOLS, async run(t) {
    const app = await t.open("/acme/sessions/cs_1", { context: PHONE });
    await app.until((x) => x.messages.length > 0); await app.quiet();
    const cdp = await app.page.context().newCDPSession(app.page);
    const before = (await app.page.screenshot()).toString("base64");
    await cdp.send("Input.synthesizeScrollGesture", { x: 195, y: 400, yDistance: 300, gestureSourceType: "touch", speed: 900 });
    await app.quiet();
    t.check(before !== (await app.page.screenshot()).toString("base64"), "a finger scrolls the transcript");
    await t.shot("scrolled");
  } },

  async "dark and light change live"(t) {
    const app = await t.open("/acme/sessions/cs_1", { context: { colorScheme: "light" } });
    await app.quiet(); await t.shot("light");
    const light = (await app.pixel(700, 60))[0];
    await app.page.emulateMedia({ colorScheme: "dark" }); await app.wait(500); await app.quiet();
    const dark = (await app.pixel(700, 60))[0];
    await t.shot("dark");
    t.check(light > 200 && dark < 60, `the window follows the system, got ${light} and ${dark}`);
  },
};
