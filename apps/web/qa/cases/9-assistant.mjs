// The Assistant in the browser: its row and address, an answer that streams, Stop, asking again, reading back, and a
// change that waits for the person.
import { PHONE } from "../browser.mjs";
import { CARD } from "../assistant.mjs";

const has = (text, words) => text.messages.some((one) => one.text.includes(words));
const holds = (app, words, timeout) => app.until((text) => has(text, words), timeout);
const search = (app) => new URL(app.page.url()).search;

async function open(t, address = "/acme/agent", options) {
  t.gateway.serveAssistant();
  const app = await t.open(address, options);
  await app.quiet();
  return app;
}

/** Clicks in the text field at the window's foot. */
async function field(app) {
  const { width, height } = app.page.viewportSize();
  await app.click(Math.round(((width < 640 ? 0 : 256) + width) / 2), height - 80);
  await app.wait(100);
}

async function ask(app, question) { await field(app); await app.page.keyboard.type(question); await app.page.keyboard.press("Enter"); }

/** Waits until `test()` holds, for what the server was asked. */
async function until(app, test) { for (let i = 0; i < 80 && !test(); i += 1) await app.wait(100); return test(); }

const talks = Object.fromEntries(["light", "dark"].map((scheme) => [scheme, async (t) => {
  const app = await open(t, "/acme/agent", { context: { colorScheme: scheme } });
  t.check((await app.text()).title === "Nexus", "the Assistant is open");
  await t.shot("empty");
  t.gateway.assistant.held = true;
  await ask(app, "What is new?");
  await until(app, () => t.gateway.assistant.asked.length);
  await app.wait(1_500); await t.shot("streaming");
  t.gateway.assistant.held = false;
  const text = await holds(app, "Two things changed");
  t.check(text.messages.length === 2 && has(text, "What is new?"), `the question and its answer, got ${JSON.stringify(text.messages)}`);
  t.check(app.url === "/acme/agent" && search(app) === "?c=c-1", `the conversation's own address, got ${app.page.url()}`);
  await app.quiet(); await t.shot("answered");
  await ask(app, "Send Grace a note");
  t.check(has(await holds(app, "Send the note to Grace"), "Send the note to Grace"), "the change waits in the thread");
  t.check(t.gateway.assistant.asked[1]?.conversation === "c-1", "the second question is in the same conversation");
  await app.quiet(); await t.shot("waiting");
}]));

export default {
  ...talks,

  async "its row, and back to a chat"(t) {
    const app = await open(t, "/acme");
    t.check((await app.text()).chats[0] === "Nexus", "the first row is the Assistant's");
    await app.click(110, 114); await app.wait(300);
    const text = await app.until((now) => now.title === "Nexus");
    t.check(text.title === "Nexus" && app.url === "/acme/agent", `a press opens it, got ${text.title} at ${app.url}`);
    await app.page.goBack();
    t.check((await app.until((now) => now.title === "New session")).title === "New session" && app.url === "/acme", "Back shows the session again");
  },

  async "stop"(t) {
    const app = await open(t);
    t.gateway.assistant.held = true;
    await ask(app, "What is new?");
    await until(app, () => t.gateway.assistant.asked.length);
    await app.wait(1_200);
    await app.click(...stopButton(app));
    t.check(await until(app, () => t.gateway.assistant.stopped === 1), "the server hears it");
    await app.quiet(); await t.shot("stopped");
  },

  async "a question that was refused"(t) {
    const app = await open(t);
    t.gateway.assistant.refuse = { status: 429, body: { error: "rate_limited", detail: "Too many questions." } };
    await ask(app, "What is new?");
    const text = await app.until((now) => now.alert !== "");
    t.check(text.alert.length > 0 && has(text, "What is new?"), `it says why, and keeps the question, got ${JSON.stringify(text)}`);
    await app.quiet(); await t.shot("refused");
  },

  async "an address reads its conversation"(t) {
    const app = await open(t, "/acme/agent?c=c-old");
    const text = await holds(app, "large room");
    t.check(text.messages.length === 2 && search(app) === "?c=c-old", `both turns, got ${JSON.stringify(text.messages)}`);
    await app.quiet(); await t.shot("read");
  },

  async "a change that waits"(t) {
    const app = await open(t);
    await ask(app, "Send Grace a note");
    await holds(app, "Send the note to Grace"); await app.quiet(); await t.shot("waiting");
    await app.click(...APPROVE);
    t.check(await until(app, () => t.gateway.assistant.decided.length === 1), "Approve goes to the server");
    const [one] = t.gateway.assistant.decided;
    t.check(one?.card === CARD && one.decision === "approve", `for this card, got ${JSON.stringify(one)}`);
    await app.wait(500); await app.quiet(); await t.shot("approved");
  },

  async "the morning brief, and a watch"(t) {
    const day = new Date().toISOString().slice(0, 10);
    t.gateway.serveAssistant().brief = { day, at: `${day}T07:58:00.000Z`, head: "Good morning, Sam.", lines: ["Two reviews wait for you.", "Grace is out until Monday."] };
    const app = await t.open("/acme/agent");
    t.check(has(await holds(app, "Good morning"), "Two reviews wait"), "the brief opens the thread");
    await app.quiet(); await t.shot("brief");
    await ask(app, "Tell me when it merges");
    await holds(app, "I can watch it"); await app.quiet(); await t.shot("proposed");
    t.check(t.gateway.assistant.kept.length === 0, "nothing is kept before Keep");
    await app.click(...KEEP);
    t.check(await until(app, () => t.gateway.assistant.kept.length === 1), "Keep goes to the server");
    await app.wait(400); await app.quiet(); await t.shot("kept");
  },

  async "a skill and something to read"(t) {
    const app = await open(t);
    await field(app); await app.page.keyboard.type("/we"); await app.wait(400); await app.quiet(); await t.shot("skills");
    await app.page.keyboard.press("Enter"); await app.wait(200);
    t.check(t.gateway.assistant.asked.length === 0, "Enter picks the row and does not send");
    await app.page.keyboard.type("@"); await app.wait(600); await app.quiet(); await t.shot("context");
    await app.page.keyboard.press("ArrowDown"); await app.page.keyboard.press("Enter"); await app.wait(200);
    await app.page.keyboard.type("what do they cost?"); await app.quiet(); await t.shot("chips");
    await app.page.keyboard.press("Enter");
    await until(app, () => t.gateway.assistant.asked.length);
    const [one] = t.gateway.assistant.asked;
    t.check(one?.message === "what do they cost?" && one.skill === "web" && JSON.stringify(one.context) === '[{"kind":"note","id":"n6"}]', `the words, the skill and the note, got ${JSON.stringify(one)}`);
    t.check(has(await holds(app, "what do they cost?"), "@Vendor contracts"), "the thread shows what was picked");
  },

  async "another model"(t) {
    const app = await open(t);
    await app.click(...MODEL); await app.wait(500); await app.quiet(); await t.shot("menu");
    await app.click(...FAST);
    t.check(await until(app, () => t.gateway.assistant.model === "fast"), `the pick is saved, got ${t.gateway.assistant.model}`);
    await app.wait(300); await app.quiet(); await t.shot("picked");
    await app.click(...MODEL); await app.wait(300); await app.page.keyboard.press("Escape"); await app.wait(300); await app.quiet(); await t.shot("closed");
  },

  async "the first open"(t) {
    t.gateway.serveAssistant().intro = { firstOpen: true, line: "I can read your code and your calendar.", starters: ["What changed this week?"], reads: ["GitHub"] };
    const app = await t.open("/acme/agent"); await app.wait(500); await app.quiet(); await t.shot("first");
    t.check(await until(app, () => !t.gateway.assistant.intro.firstOpen), "the server hears that it was seen");
  },

  async "no Assistant for this page"(t) {
    const app = await t.open("/acme/agent");
    const text = await app.until((now) => now.title === "New session");
    t.check(text.title === "New session" && app.url === "/acme", `a new session, got ${text.title} at ${app.url}`);
    t.check(!text.chats.includes("Nexus"), "and no row for it");
  },

  async "on a phone"(t) {
    const app = await open(t, "/acme/agent?c=c-old", { context: PHONE });
    await holds(app, "large room"); await app.quiet(); await t.shot("read");
    await app.page.touchscreen.tap(24, 30); await app.wait(700); await app.quiet(); await t.shot("list");
  },
};

/** The round button at the right end of the composer. */
function stopButton(app) { const { width, height } = app.page.viewportSize(); return [Math.round((256 + width) / 2) + 335, height - 40]; }

/** The model's chip, and Fast in its menu. */
const MODEL = [460, 755];
const FAST = [500, 576];

const KEEP = [492, 600];
const APPROVE = [840, 385];
