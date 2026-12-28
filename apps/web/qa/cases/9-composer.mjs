// The composer's pickers.
import { PHONE } from "../browser.mjs";

const MODELS = [
  { id: "anthropic/claude-opus-5", name: "Claude Opus 5" }, { id: "anthropic/claude-haiku-5", name: "Claude Haiku 5" },
  { id: "openai/gpt-6", name: "GPT-6" }, { id: "google/gemini-4-pro", name: "Gemini 4 Pro" }, { id: "xai/grok-5", name: "Grok 5" },
];
const configured = (t) => t.gateway.core.calls.filter(({ call }) => call === "configureSession").map(({ args }) => args.model);

export default {
  async "pick a chat's model"(t) {
    t.gateway.models = MODELS;
    const app = await t.open("/acme/sessions/cs_1");
    await app.quiet(); await t.shot("auto");
    // The chip is under the box, at its right, and says "Auto".
    const chip = app.modelChip;
    await app.click(chip.x, chip.y); await app.quiet(); await t.shot("menu");
    await app.page.keyboard.type("haiku"); await app.quiet(); await t.shot("searched");
    await app.page.keyboard.press("Enter"); await app.quiet(); await t.shot("picked");
    t.check(configured(t).join() === "anthropic/claude-haiku-5", `the server hears of it once, got ${configured(t)}`);
    await app.page.keyboard.type("Hello"); await app.page.keyboard.press("Enter");
    await app.until(() => t.gateway.sent.length > 0);
    t.check(t.gateway.sent.join() === "Hello", `the caret is back in the message, got ${t.gateway.sent}`);
  },

  async "a new chat takes the picked model, with the keyboard"(t) {
    t.gateway.models = MODELS;
    const app = await t.open("/acme");
    await app.focusComposer(); await app.quiet();
    await app.page.keyboard.press("Tab"); await app.page.keyboard.press("Enter"); await app.quiet();
    await app.page.keyboard.press("ArrowDown"); await app.page.keyboard.press("ArrowDown"); await app.page.keyboard.press("ArrowDown");
    await app.quiet(); await t.shot("menu");
    await app.page.keyboard.press("Enter"); await app.quiet();
    await app.page.keyboard.type("Hello"); await app.page.keyboard.press("Enter");
    await app.until(() => t.gateway.sent.length > 0); await app.quiet(); await t.shot("sent");
    const made = t.gateway.log.filter(({ path, method }) => path === "/v1/chat/sessions" && method === "POST").map(({ body }) => body?.model);
    t.check(made.join() === "openai/gpt-6", `the chat starts with it, got ${made}`);
    t.check(configured(t).length === 0, "and needs no second call");
  },

  async "the menu fits a phone"(t) {
    t.gateway.models = MODELS;
    const app = await t.open("/acme/sessions/cs_1", { context: PHONE });
    await app.quiet(); await t.shot("chip");
    await app.page.touchscreen.tap(app.modelChip.x, app.modelChip.y); await app.quiet(); await t.shot("menu");
  },
};
