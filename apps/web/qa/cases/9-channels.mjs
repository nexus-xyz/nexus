// Channels in the browser: the way in and out, reading, writing, a thread, live messages, and a Board that refuses.
import { PHONE } from "../browser.mjs";

const said = (text) => text.messages.map((one) => one.text);
const has = (text, words) => said(text).some((one) => one.includes(words));
const asked = (t, method, path) => t.gateway.board.log.filter((one) => one.method === method && path.test(one.path));
/** Where the sidebar's rows are, in a window with four chats: Board's own, then its channels and direct messages. */
const ROW = { board: 147, design: 212, releases: 268, grace: 324 };

async function open(t, address = "/acme/board", options) {
  t.gateway.serveBoard();
  const app = await t.open(address, options);
  await app.quiet();
  return app;
}

const holds = (app, words, timeout) => app.until((text) => has(text, words), timeout);

async function press(app, row) { await app.click(110, ROW[row]); await app.wait(300); await app.quiet(); }

/** The idle composer is one row high. Click its text field, away from the tools. */
async function field(app, x = 700) { await app.click(x, app.page.viewportSize().height - 46); await app.wait(100); }

const reads = Object.fromEntries(["light", "dark"].map((scheme) => [scheme, async (t) => {
  const app = await open(t, "/acme", { context: { colorScheme: scheme } });
  t.check((await app.text()).chats.includes("Board"), "the sidebar has Board");
  await press(app, "board");
  let text = await holds(app, "New icons");
  t.check(app.url === "/acme/board", `Channels' address, got ${app.url}`);
  t.check(text.title === "# design", `the first channel is open, got ${text.title}`);
  await t.shot("board");
  await press(app, "releases");
  text = await holds(app, "Windows");
  t.check(text.title === "# releases" && has(text, "Release 0.16"), `the channel they pressed, got ${JSON.stringify(text)}`);
  await t.shot("releases");
  await app.click(440, 258); await app.wait(300);
  text = await holds(app, "send the notes at noon");
  t.check(text.title === "Thread in # releases" && text.messages.length === 3, `the thread, got ${JSON.stringify(text)}`);
  await app.quiet(); await t.shot("thread");
  await press(app, "grace");
  text = await holds(app, "my draft");
  t.check(text.title === "@ Grace Hopper", `the direct message carries the person's name, got ${text.title}`);
  await t.shot("direct");
}]));

export default {
  "read, light": reads.light,
  "read, dark": reads.dark,

  async "go back to the chat"(t) {
    const app = await open(t, "/acme/sessions/cs_1");
    await press(app, "board"); await holds(app, "New icons");
    await app.page.keyboard.press("Escape");
    let text = await app.until((now) => now.title === "Release plan");
    t.check(text.title === "Release plan" && app.url === "/acme/sessions/cs_1", `Escape goes back to the chat, got ${text.title} at ${app.url}`);
    await app.page.goBack(); await app.wait(300);
    text = await holds(app, "New icons");
    t.check(app.url === "/acme/board" && text.title === "# design", `Back opens Channels again, got ${text.title} at ${app.url}`);
    await app.page.reload(); await app.ready();
    text = await holds(app, "New icons");
    t.check(text.title === "# design", `a reload stays there, got ${text.title}`);
  },

  async "write and hear"(t) {
    const app = await open(t);
    await holds(app, "New icons");
    await field(app);
    await app.page.keyboard.type("Thanks, they look good."); await t.shot("written");
    await app.page.keyboard.press("Enter");
    let text = await holds(app, "Thanks, they");
    t.check(has(text, "Thanks, they look good."), "the message shows");
    for (let i = 0; i < 50 && !asked(t, "POST", /^\/messages$/).length; i += 1) await app.wait(100);
    const sent = asked(t, "POST", /^\/messages$/);
    t.check(sent.length === 1 && sent[0].body.channel === "design" && sent[0].body.text === "Thanks, they look good.", `sent once, got ${JSON.stringify(sent)}`);
    t.gateway.board.add("design", "I will add the last two tonight.", { by: "usr_grace" });
    text = await holds(app, "last two tonight");
    t.check(text.messages.at(-1)?.who === "Grace Hopper", `a new message comes by itself, got ${JSON.stringify(text.messages.at(-1))}`);
    // The feed is cut, as a server that restarts does; what came meanwhile is not lost.
    t.gateway.board.drop();
    t.gateway.board.add("design", "Done.", { by: "usr_grace" });
    t.check(has(await holds(app, "Done.", 20_000), "Done."), "the feed goes on where it was cut");
    t.check(said(await app.text()).filter((one) => one === "Thanks, they look good.").length === 1, "nothing shows twice");
    await t.shot("after");
  },

  async "react to a message"(t) {
    const app = await open(t);
    await press(app, "releases"); await holds(app, "Windows");
    const reacted = () => asked(t, "POST", /^\/messages\/1\/reactions$/);
    await app.click(364, 224);
    for (let i = 0; i < 50 && !reacted().length; i += 1) await app.wait(100);
    t.check(reacted().length === 1 && reacted()[0].body.emoji === "eyes" && !reacted()[0].body.remove, `the person's own eyes, got ${JSON.stringify(reacted())}`);
    await app.wait(500); await app.quiet(); await t.shot("mine");
  },

  async "complete a mention and paste an image"(t) {
    const app = await open(t);
    await holds(app, "New icons");
    await field(app);
    await app.page.keyboard.type("Thanks @gra");
    await app.page.keyboard.press("Enter");
    await app.quiet();
    const posts = () => asked(t, "POST", /^\/messages$/);
    t.check(posts().length === 0, "Enter picks the teammate and leaves the draft in place");
    await app.pasteImage(64, 64, "look here");
    await app.until(() => t.gateway.board.files.size === 1, 5000);
    await app.quiet();
    const [file] = t.gateway.board.files.values();
    t.check(file?.view.type === "image/png" && file.bytes.length > 0, "the Board gets the pasted PNG");
    await app.page.keyboard.press("Enter");
    await app.until(() => posts().length > 0, 5000);
    const sent = posts()[0]?.body;
    t.check(posts().length === 1 && sent?.text === "Thanks @[nexus:user:usr_grace] look here",
      `the second Enter sends one exact mention with the pasted words, got ${JSON.stringify(sent)}`);
    t.check(sent?.attachments?.length === 1 && sent.attachments[0] === file?.view.id, "the same post carries the image");
  },

  async "attach a file"(t) {
    const app = await open(t);
    await holds(app, "New icons");
    const chooser = app.page.waitForEvent("filechooser", { timeout: 8_000 });
    await app.click(320, app.page.viewportSize().height - 45); await app.wait(500); await t.shot("menu");
    await (await chooser).setFiles({ name: "notes.txt", mimeType: "text/plain", buffer: Buffer.from("Two icons are left.") });
    await app.wait(500); await app.quiet(); await t.shot("picked");
    // The file's chip is under the text, so the text is higher than before.
    await app.click(700, app.page.viewportSize().height - 113); await app.page.keyboard.type("My notes"); await app.page.keyboard.press("Enter");
    await holds(app, "My notes");
    for (let i = 0; i < 50 && !asked(t, "POST", /^\/messages$/).length; i += 1) await app.wait(100);
    const [file] = t.gateway.board.files.values();
    t.check(file?.bytes.toString() === "Two icons are left." && file.view.name === "notes.txt", `the Board has the file, got ${JSON.stringify(file?.view)}`);
    t.check(asked(t, "POST", /^\/messages$/)[0]?.body.attachments?.length === 1, "the message carries it");
    await app.quiet(); await t.shot("sent");
    const saved = app.page.waitForEvent("download", { timeout: 8_000 });
    await app.click(778, 280);
    t.check((await saved).suggestedFilename() === "notes.txt", "and it downloads again under its name");
  },

  async "search"(t) {
    const app = await open(t);
    await holds(app, "New icons");
    await app.command("f"); await app.wait(400); await t.shot("open");
    await app.page.keyboard.type("Windows"); await app.page.keyboard.press("Enter");
    for (let i = 0; i < 50 && !asked(t, "GET", /^\/search$/).length; i += 1) await app.wait(100);
    t.check(asked(t, "GET", /^\/search$/).length > 0, "the words go to the Board");
    t.check(asked(t, "POST", /^\/messages$/).length === 0, "a search never posts the query to the channel");
    await app.wait(400); await app.quiet(); await t.shot("found");
    await app.page.keyboard.press("Enter");
    const result = await holds(app, "Who can test it on Windows?");
    t.check(result.title === "Thread in # releases", `Enter opens the matching thread, got ${result.title}`);
    t.check(asked(t, "POST", /^\/messages$/).length === 0, "opening a result sends nothing");
    await t.shot("thread");
  },

  async "a sign-in that ran out"(t) {
    const app = await open(t);
    await holds(app, "New icons");
    const before = t.gateway.count("POST", /session$/);
    for (let i = 1; i < t.gateway.token; i += 1) t.gateway.expired.add(`token-${i}`);
    await press(app, "releases");
    const text = await holds(app, "Windows");
    t.check(has(text, "Windows"), `the channel opens with a new token, got ${JSON.stringify(text)}`);
    t.check(t.gateway.count("POST", /session$/) - before <= 2, `few new tokens, got ${t.gateway.count("POST", /session$/) - before}`);
    await field(app); await app.page.keyboard.type("Still here"); await app.page.keyboard.press("Enter");
    await holds(app, "Still here"); await app.wait(800);
    t.check(asked(t, "POST", /^\/messages$/).length === 1, "and a message goes out once");
  },

  async "a Board that is down"(t) {
    t.gateway.serveBoard().down = 503;
    const app = await t.open("/acme/board"); await app.wait(1_500); await app.quiet(); await t.shot("down");
    t.gateway.board.down = 0;
    const text = await holds(app, "New icons", 20_000);
    t.note({ back: text });
    await t.shot("back");
    await app.page.keyboard.press("Escape");
    t.check((await app.until((now) => now.title === "New chat")).title === "New chat", "the chat is still there");
  },

  async "no Board for this page"(t) {
    const app = await t.open("/acme/board");
    const text = await app.until((now) => now.title === "New chat");
    t.check(text.title === "New chat" && app.url === "/acme", `a new chat, got ${text.title} at ${app.url}`);
    t.check(!text.chats.includes("Board"), "and no Board in the sidebar");
  },

  async "a folded sidebar"(t) {
    const app = await open(t);
    await holds(app, "New icons");
    await app.click(32, 30); await app.wait(700); await app.quiet(); await t.shot("folded");
  },

  async "on a phone"(t) {
    const app = await open(t, "/acme/board", { context: PHONE });
    await holds(app, "New icons"); await t.shot("channel");
    await app.page.touchscreen.tap(24, 30); await app.wait(700); await app.quiet(); await t.shot("list");
    await app.page.touchscreen.tap(110, ROW.releases); await app.wait(300);
    const text = await holds(app, "Windows");
    t.check(text.title === "# releases", `a press in the list opens the channel, got ${text.title}`);
    await app.quiet(); await t.shot("releases");
  },
};
