// Rewind, end and wake on a cloud Code session.
import { ENDED, FIRST, PROJECTS, SECOND, codeSession } from "../code-session.mjs";

const ASKED = "Add a test for it too.";
const calls = (t, name) => t.gateway.core.calls.filter(({ call }) => call === name).map(({ args }) => args);

async function open(t, { events = [...FIRST, ...SECOND, ENDED], row, ...options } = {}) {
  t.gateway.chats.push(codeSession(events, { listing: { pinned: false, settled: false }, ...row }));
  t.gateway.projects = PROJECTS;
  const app = await t.open("/acme/sessions/cs_code", options);
  await app.until((text) => text.title === "Keep people signed in" && text.messages.length > 0);
  await app.quiet();
  return app;
}

// Where things are at 1280 by 800. The message is on its own line of the transcript, and its actions show under it while
// the pointer is there. The question takes room under the message, so the transcript scrolls up.
const MESSAGE = [1060, 489];
const REWIND = [1044, 524];
const CONFIRM = [1089, 509];

async function ask(app) {
  await app.page.mouse.move(...MESSAGE, { steps: 3 }); await app.wait(500);
  await app.click(...REWIND); await app.wait(400); await app.quiet();
}

const rewinds = Object.fromEntries(["light", "dark"].map((scheme) => [scheme, async (t) => {
  const app = await open(t, { context: { colorScheme: scheme } });
  await ask(app); await t.shot("asks");
  t.check(calls(t, "rewindSession").length === 0, "it asks first");
  await app.click(...CONFIRM); await app.wait(600); await app.quiet(); await t.shot("rewound");
  const [call, ...more] = calls(t, "rewindSession");
  t.check(call?.session === "cs_code" && Number(call.to) === FIRST.length + 1 && more.length === 0, `one call, to the second message, got ${JSON.stringify(call)}`);
  t.check((await app.draft()) === ASKED, `the message is back in the composer, got ${await app.draft()}`);
  await app.page.keyboard.type(" With a fake clock."); await app.wait(200);
  t.check((await app.draft()) === `${ASKED} With a fake clock.`, "the composer has the caret, after the message");
}]));

/** Opens the menu of the row at `y` in the sidebar. Its first item is 38 under the row. */
async function menu(app, y = 399) {
  await app.click(120, y, { button: "right" }); await app.wait(400); await app.quiet();
}

const isAside = ({ snoozedUntil, settled }) => settled || snoozedUntil > new Date().toISOString();
const listing = (t) => t.gateway.core.ask({ id: 1, call: "getSession", args: { session: "cs_code" } }).ok.row.listing;

export default {
  "rewind a Code session, light": rewinds.light,
  "rewind a Code session, dark": rewinds.dark,

  async "a rewind that Gateway refuses"(t) {
    const app = await open(t);
    t.gateway.core.fail("rewindSession", "offline", { times: 1 });
    await ask(app); await app.click(...CONFIRM); await app.wait(600); await app.quiet(); await t.shot("refused");
    t.check(calls(t, "rewindSession").length === 1, "it went out");
    t.check((await app.draft()) === "", "the composer stays as it was");
  },

  async "end a Code session"(t) {
    const app = await open(t);
    await menu(app); await t.shot("menu");
    await app.click(96, 509); await app.wait(400); await app.quiet(); await t.shot("asks");
    t.check(calls(t, "stopSession").length === 0, "it asks first");
    await app.click(223, 516); await app.wait(600); await app.quiet(); await t.shot("ended");
    t.check(calls(t, "stopSession").length === 1, "it ends once");
    const { messages, chats } = await app.text();
    t.check(messages.length > 0 && chats.includes("Keep people signed in"), "it stays, to read");
  },

  async "wake a snoozed Code session"(t) {
    const app = await open(t, { row: { listing: { pinned: false, settled: false, snoozedUntil: "2999-01-01T09:00:00Z" } } });
    await menu(app); await t.shot("menu");
    await app.click(96, 437); await app.wait(400);
    t.check(!isAside(listing(t)), `it is awake, got ${JSON.stringify(listing(t))}`);
  },

  async "a settled Code session comes back"(t) {
    const app = await open(t);
    // Settled on Desktop, meanwhile: a turn would bring it back.
    const { core } = t.gateway;
    core.ask({ id: 1, call: "updateSession", args: { session: "cs_code", settled: true, idempotencyKey: "settle" } });
    core.flush(); await app.wait(500);
    t.check(isAside(listing(t)), "it is settled");
    await app.click(84, 323); await app.wait(400); await app.quiet();
    await menu(app, 323); await t.shot("menu");
    await app.click(96, 361); await app.wait(400); await app.quiet(); await t.shot("back");
    t.check(!isAside(listing(t)), `it is back, got ${JSON.stringify(listing(t))}`);
  },
};
