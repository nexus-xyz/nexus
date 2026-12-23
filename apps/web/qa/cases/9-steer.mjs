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

/** The second message, in the middle of its bubble. */
const MESSAGE = [1060, 489];
/** Its Rewind, left of Copy, while the pointer is on the message. */
const REWIND = [1044, 524];

const rewinds = Object.fromEntries(["light", "dark"].map((scheme) => [scheme, async (t) => {
  const app = await open(t, { context: { colorScheme: scheme } });
  await app.page.mouse.move(...MESSAGE, { steps: 3 }); await app.wait(500); await t.shot("over");
  await app.click(...REWIND); await app.wait(400); await app.quiet(); await t.shot("asks");
}]));

const row = [120, 399];
async function menu(app) {
  await app.click(...row, { button: "right" }); await app.wait(400); await app.quiet();
}

export default {
  "rewind a Code session, light": rewinds.light,
  "rewind a Code session, dark": rewinds.dark,

  async "end a Code session"(t) {
    const app = await open(t);
    await menu(app); await t.shot("menu");
    await app.click(96, 509); await app.wait(400); await app.quiet(); await t.shot("asks");
  },

  async "a Code session that ended"(t) {
    await open(t, { row: { state: "stopped" } });
    await t.shot("ended");
  },

  async "wake a snoozed Code session"(t) {
    const app = await open(t, { row: { listing: { pinned: false, settled: false, snoozedUntil: "2999-01-01T09:00:00Z" } } });
    await t.shot("open");
    await menu(app); await t.shot("menu");
  },

  async "a settled Code session comes back"(t) {
    const app = await open(t);
    // Settled on Desktop, meanwhile: a turn would bring it back.
    const { core } = t.gateway;
    core.ask({ id: 1, call: "updateSession", args: { session: "cs_code", settled: true, idempotencyKey: "settle" } });
    core.flush(); await app.wait(500); await app.quiet(); await t.shot("settled");
  },
};
