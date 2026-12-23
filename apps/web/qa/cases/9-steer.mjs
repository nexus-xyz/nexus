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

/** The window's middle column: its right edge, where the person's messages end. */
const right = (app) => {
  const { width } = app.page.viewportSize();
  return width < 640 ? width - 16 : 256 + (width - 256 + Math.min(width - 256 - 64, 720)) / 2;
};

/** The middle of the last message's bubble: it is the last one with a ground of its own at the right edge. */
async function bubble(app) {
  const { height } = app.page.viewportSize();
  const lines = await app.lines({ x: right(app) - 150, y: 60, width: 130, height: height - 200, ink: 60 });
  return lines;
}

const rewinds = Object.fromEntries(["light", "dark"].map((scheme) => [scheme, async (t) => {
  const app = await open(t, { context: { colorScheme: scheme } });
  await t.shot("before");
  console.log(JSON.stringify(await bubble(app)));
}]));

export default {
  "rewind a Code session, light": rewinds.light,
  "rewind a Code session, dark": rewinds.dark,
};
