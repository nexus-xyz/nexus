// A browser with a software GPU, and a page object that uses the app as a person does: real mouse, keyboard and touch
// input on the canvas. Text is read from the app's accessibility copy (`src/a11y.rs`), positions from its pixels.
import { createRequire } from "node:module";
import path from "node:path";
import { pathToFileURL } from "node:url";

/** Playwright is not a dependency of this repository. It comes from this folder, or from `QA_NODE_MODULES`. */
async function playwright() {
  const from = process.env.QA_NODE_MODULES ? path.join(path.resolve(process.env.QA_NODE_MODULES), "x.js") : import.meta.url;
  const entry = createRequire(from).resolve("playwright");
  const module = await import(pathToFileURL(entry).href);
  return module.default ?? module;
}

const GPU = {
  webgpu: "--enable-unsafe-webgpu --enable-features=Vulkan --use-vulkan=swiftshader --use-webgpu-adapter=swiftshader --use-angle=vulkan".split(" "),
  webgl2: [],
  none: ["--disable-webgl", "--disable-3d-apis", "--disable-gpu"],
};

// Firefox hides its software graphics from pages, and lets no script use the clipboard without a press.
const FIREFOX = { "webgl.force-enabled": true, "gfx.webgpu.ignore-blocklist": true, "dom.events.testing.asyncClipboard": true };

/**
 * `engine`: chromium, firefox or webkit. Headless Firefox has no graphics on Linux, so it needs a display (`xvfb-run`).
 * Playwright's WebKit is not Safari: it draws with WebGL2 only, by Mesa and not by Apple's drivers.
 */
export async function launch(gpu = "webgpu", args = [], engine = "chromium") {
  const { chromium, firefox, webkit } = await playwright();
  if (engine === "webkit") return webkit.launch();
  if (engine === "firefox") return firefox.launch({ headless: false, firefoxUserPrefs: { ...FIREFOX, "dom.webgpu.enabled": gpu === "webgpu", "webgl.disabled": gpu === "none" } });
  // Playwright's default headless shell has no WebGPU; the full browser's new headless mode does.
  const options = { headless: true, args: [...GPU[gpu], "--js-flags=--expose-gc", "--enable-precise-memory-info", ...args] };
  return process.env.QA_CHROMIUM ? chromium.launch({ ...options, executablePath: process.env.QA_CHROMIUM }) : chromium.launch({ ...options, channel: "chromium" });
}

/** Runs in the page before the app: counts the app's frames and their cost, and keeps its WebAssembly memory. */
function instrument() {
  const qa = (window.__qa = { draws: 0, drawAt: [], frames: [], errors: [], keyAt: 0, latency: [] });
  const drew = () => {
    const now = performance.now();
    qa.first ??= now;
    qa.draws += 1;
    if (now - (qa.drawAt.at(-1) ?? -100) > 1) qa.drawAt.push(now);
    if (qa.keyAt) { qa.latency.push(now - qa.keyAt); qa.keyAt = 0; }
  };
  if (window.GPUQueue) { const submit = GPUQueue.prototype.submit; GPUQueue.prototype.submit = function (...args) { drew(); return submit.apply(this, args); }; }
  const gl = window.WebGL2RenderingContext?.prototype;
  for (const name of ["drawArrays", "drawElements", "drawArraysInstanced", "drawElementsInstanced"]) if (gl?.[name]) { const draw = gl[name]; gl[name] = function (...args) { drew(); return draw.apply(this, args); }; }
  const raf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (callback) => raf((time) => { const from = performance.now(); callback(time); qa.frames.push({ at: from, ms: performance.now() - from }); });
  for (const name of ["instantiateStreaming", "instantiate"]) {
    const make = WebAssembly[name];
    WebAssembly[name] = async function (...args) {
      const made = await make.apply(this, args);
      const memory = Object.values((made.instance ?? made).exports ?? {}).find((value) => value instanceof WebAssembly.Memory);
      if (memory) qa.memory = memory;
      return made;
    };
  }
  addEventListener("keydown", () => { qa.keyAt = performance.now(); }, true);
  addEventListener("error", (event) => qa.errors.push(String(event.message)));
  addEventListener("unhandledrejection", (event) => qa.errors.push(`unhandled: ${event.reason}`));
}

// Playwright's WebKit names a Mac, but on Linux it pastes with Ctrl. Under its own name the app expects Ctrl too.
const WEBKIT = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0 Safari/605.1.15";

/** Playwright's WebKit on Linux shows a canvas without antialiasing one frame late, in any page. A kept buffer does not. */
function keepFrames() {
  const get = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function (kind, options) { return get.call(this, kind, kind === "webgl2" ? { ...options, preserveDrawingBuffer: true } : options); };
}

/** For a case that drives Chromium's DevTools: the other browsers have no such door in Playwright. */
export const DEVTOOLS = { firefox: "needs Chromium's DevTools", webkit: "needs Chromium's DevTools" };

export const DESKTOP = { width: 1280, height: 800 };
export const PHONE = { viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, isMobile: true, hasTouch: true };

export async function context(browser, options = {}) {
  const engine = browser.browserType().name();
  const permissions = { chromium: ["clipboard-read", "clipboard-write"], webkit: ["clipboard-read"], firefox: [] }[engine];
  const { isMobile, ...known } = options;
  const made = await browser.newContext({ viewport: DESKTOP, permissions, ...(engine === "webkit" ? { userAgent: WEBKIT } : {}), ...(engine === "firefox" ? known : options) });
  if (engine === "webkit") await made.addInitScript(keepFrames);
  await made.addInitScript(instrument);
  return made;
}

export class App {
  constructor(page, gateway) {
    this.page = page;
    this.gateway = gateway;
    this.console = [];
    page.on("console", (message) => ["error", "warning"].includes(message.type()) && this.console.push(`${message.type()}: ${message.text().slice(0, 300)}`));
    page.on("pageerror", (error) => this.console.push(`pageerror: ${String(error).slice(0, 300)}`));
  }

  /** `moving`: a mark on this page never stands still, such as the one of a session that waits for an answer. */
  static async open(ctx, gateway, address = "/acme", { ready = true, moving = false } = {}) {
    const app = new App(await ctx.newPage(), gateway);
    app.moving = moving;
    await app.page.goto(gateway.origin + address);
    if (ready) await app.ready();
    return app;
  }

  /** The app drew, and the chat list came. */
  async ready() {
    await this.drawn();
    await this.page.waitForFunction(() => document.querySelector("#nexus-a11y nav[aria-label=Sessions] li a"), null, { timeout: 30_000 });
    await this.quiet();
  }

  async drawn() {
    await this.page.waitForFunction(() => window.__qa?.first !== undefined, null, { timeout: 60_000 });
  }

  /** No draw for `ms`. A caret that blinks (one draw each half second) is quiet too. A `moving` page is never quiet: it gets the time its changes take. */
  async quiet(ms = 250, timeout = this.moving ? 1_500 : 15_000) {
    await this.page.waitForFunction((ms) => { const { drawAt } = window.__qa; const now = performance.now(); return now - (drawAt.at(-1) ?? 0) > ms || (now > 1200 && drawAt.filter((at) => now - at < 1200).length <= 3); }, ms, { timeout, polling: 50 }).catch(() => {});
  }

  /** Presses `key` with Ctrl, or with Cmd on a Mac. */
  async command(key) { await this.page.keyboard.press(`${(await this.mac()) ? "Meta" : "Control"}+${key}`); }

  async mac() { return (this.isMac ??= await this.page.evaluate(() => /Mac/.test(navigator.userAgent))); }

  wait(ms) { return this.page.waitForTimeout(ms); }

  get url() { return new URL(this.page.url()).pathname; }

  /** What a screen reader gets: title, chats, messages, what is attached, alert. */
  text() {
    return this.page.evaluate(() => {
      const root = document.querySelector("#nexus-a11y");
      return root && {
        title: root.querySelector("h1")?.textContent ?? "",
        chats: [...root.querySelectorAll("nav[aria-label=Sessions] li a")].map((a) => a.textContent),
        messages: [...root.querySelectorAll("[role=log] article")].map((a) => ({ who: a.querySelector("h2")?.textContent, text: a.querySelector("p")?.textContent })),
        attached: root.querySelector("main [role=status]")?.textContent ?? "",
        alert: root.querySelector("[role=alert]")?.textContent ?? "",
      };
    });
  }

  /** Waits until `test(text)` holds and answers the last text read. */
  async until(test, timeout = 10_000) {
    const end = Date.now() + timeout;
    for (;;) {
      const text = await this.text();
      if ((text && test(text)) || Date.now() > end) return text;
      await this.wait(60);
    }
  }

  /** The first pixel of a box of the window, as `[red, green, blue, alpha]`. */
  async pixel(x, y) { return this.look({ x, y, width: 2, height: 2 }, ({ data }) => Array.from(data.slice(0, 4))); }

  /** The text lines in a box of the window, as `[top, bottom]` in window coordinates. A low `ink` also finds grey bars. */
  async lines({ x, y, width, height, ink = 110 }) {
    const found = await this.look({ x, y, width, height }, ({ data, width: w, height: h }, least) => {
      const ink = (row) => {
        const at = row * w * 4;
        for (let i = at + 4; i < at + w * 4; i += 4) if (Math.abs(data[i] - data[at]) + Math.abs(data[i + 1] - data[at + 1]) + Math.abs(data[i + 2] - data[at + 2]) > least) return true;
        return false;
      };
      const lines = [];
      for (let row = 0, from = -1; row <= h; row += 1) {
        const on = row < h && ink(row);
        if (on && from < 0) from = row;
        if (!on && from >= 0) { if (row - from > 3) lines.push([from, row]); from = -1; }
      }
      return lines;
    }, ink);
    return found.map(([top, bottom]) => [y + top, y + bottom]);
  }

  /** Runs `read` in the page on a screenshot's pixels: sending the pixels themselves out takes seconds. */
  async look(clip, read, extra) {
    const png = (await this.page.screenshot({ clip })).toString("base64");
    return this.page.evaluate(async ([png, read, extra]) => {
      const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${png}`)).blob());
      const g = new OffscreenCanvas(image.width, image.height).getContext("2d");
      g.drawImage(image, 0, 0);
      return new Function(`return (${read})(...arguments)`)(g.getImageData(0, 0, image.width, image.height), extra);
    }, [png, read.toString(), extra]);
  }

  /** A pointer that moves, rests, then presses, as a hand does. */
  async click(x, y, options) {
    await this.page.mouse.move(x, y, { steps: 3 });
    await this.wait(60);
    await this.page.mouse.click(x, y, options);
  }

  /** Selects from one point to another, with the short rests a hand makes. */
  async drag(x1, y1, x2, y2) {
    const { mouse } = this.page;
    await mouse.move(x1, y1); await this.wait(80); await mouse.down();
    await mouse.move(x2, y2, { steps: 12 }); await this.wait(80); await mouse.up();
  }

  get composer() {
    const { width, height } = this.page.viewportSize();
    const left = width < 640 ? 0 : 256;
    return { x: Math.round((left + width) / 2), y: height - 82 };
  }

  /** The model's chip, at the right end of the line under the composer of a chat with messages. */
  get modelChip() {
    const { width, height } = this.page.viewportSize();
    const column = Math.min(720, width < 640 ? width - 32 : width - 256 - 48);
    return { x: Math.round(this.composer.x + column / 2) - 30, y: height - 41 };
  }

  /** A click in the composer: at the window's foot, or in the middle of an empty chat. */
  async focusComposer() {
    const text = await this.text();
    const empty = text.title === "New session" && text.messages.length === 0;
    const { x, y } = this.composer;
    await this.click(x, empty ? Math.round(this.page.viewportSize().height / 2) + 70 : y);
  }

  async type(text) { await this.focusComposer(); await this.page.keyboard.type(text); }

  async send(text) { await this.type(text); await this.page.keyboard.press("Enter"); }

  async paste(text) { await this.page.evaluate((text) => navigator.clipboard.writeText(text), text); await this.command("v"); }

  /** Copies a picture of noisy stripes, with `text` when given, and pastes it. */
  async pasteImage(width, height, text) {
    await this.page.evaluate(async ([width, height, text]) => {
      const canvas = new OffscreenCanvas(width, height); const draw = canvas.getContext("2d");
      for (let y = 0; y < height; y += 4) { draw.fillStyle = `hsl(${(y * 7) % 360} 60% 50%)`; draw.fillRect((y * 13) % 40, y, width, 4); }
      const item = { "image/png": await canvas.convertToBlob({ type: "image/png" }) };
      if (text) item["text/plain"] = new Blob([text], { type: "text/plain" });
      await navigator.clipboard.write([new ClipboardItem(item)]);
    }, [width, height, text]);
    await this.command("v");
  }

  /** Presses the composer's "+", in a chat with messages. */
  async attachButton() {
    const { x, y } = this.composer;
    const { width } = this.page.viewportSize();
    const column = Math.min(720, width < 640 ? width - 32 : width - 256 - 48);
    await this.click(Math.round(x - column / 2 + 22), y);
  }

  /** What the browser tells the page when a person drags `files` (name, type, words) over it. */
  async dragFiles(kind, files) {
    await this.page.evaluate(([kind, files]) => {
      const dataTransfer = new DataTransfer();
      for (const [name, type, words] of files.length ? files : [["a.txt", "text/plain", "a"]]) dataTransfer.items.add(new File([words], name, { type }));
      document.querySelector("canvas").dispatchEvent(new DragEvent(kind, { dataTransfer, bubbles: true, cancelable: true }));
    }, [kind, files]);
  }

  clipboard() { return this.page.evaluate(() => navigator.clipboard.readText()); }

  /** What the composer holds: select all, copy, and put the caret back at the end. */
  async draft() {
    await this.focusComposer();
    await this.page.evaluate(() => navigator.clipboard.writeText("(empty)"));
    await this.command("a");
    await this.command("c");
    await this.wait(80);
    await this.page.keyboard.press("End");
    const text = await this.clipboard();
    return text === "(empty)" ? "" : text;
  }

  /** Follows a chat's link in the accessibility copy: the same path as a click on its row, at any scroll position. */
  async openChat(id) {
    const link = `#nexus-a11y nav a[href$="/${id}"]`;
    await this.page.waitForFunction((link) => document.querySelector(link), link);
    await this.page.evaluate((link) => document.querySelector(link).click(), link);
    // The app shows it on its next frame.
    await this.page.waitForFunction((link) => document.querySelector(link)?.getAttribute("aria-current") === "page", link);
  }

  async back() { await this.page.evaluate(() => history.back()); await this.wait(250); }
  async forward() { await this.page.evaluate(() => history.forward()); await this.wait(250); }
}
