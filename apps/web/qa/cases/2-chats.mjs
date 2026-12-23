// Opening chats, sending, streaming.
const answered = (n) => (text) => text.messages.length >= n;

export default {
  async "open with the mouse"(t) {
    const app = await t.open("/acme");
    const rows = await app.lines({ x: 20, y: 130, width: 190, height: 500 });
    t.note({ rows: rows.length });
    const [top, bottom] = rows.at(-1);
    await app.click(90, (top + bottom) / 2);
    const text = await app.until(answered(12));
    t.check(text.messages.length === 12, `12 messages, got ${text.messages.length}`);
    t.check(/\/acme\/sessions\/cs_\d$/.test(app.url), `the chat's address, got ${app.url}`);
    t.check((await app.page.title()).startsWith(text.title), "the tab carries the chat's title");
    await app.quiet(); await t.shot("open");
  },

  async "a slow chat never replaces the one opened after it"(t) {
    t.gateway.core.fail("watchSession", 0, { times: 1, delayMs: 1500 });
    const app = await t.open("/acme");
    await app.openChat("cs_1"); await app.openChat("cs_2");
    await app.wait(2200);
    const text = await app.text();
    t.check(text.title === "Wasm size" && text.messages[0]?.text.includes("cs_2"), `shows cs_2, got ${text.title}`);
  },

  async "a new chat"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.click(90, 100);
    await app.until((text) => text.title === "New chat");
    t.check(app.url === "/acme", `the home address, got ${app.url}`);
    await app.page.keyboard.type("first words");
    await app.page.keyboard.press("Enter");
    await app.until(answered(2), 15_000);
    // The title comes with the list, after the answer.
    const text = await app.until((now) => now.title === "first words" && now.chats[0] === "first words");
    t.check(text.messages[0]?.text === "first words", "the composer has focus: typing goes in without a click");
    t.check(text.messages[1]?.text.startsWith("Here is an answer"), "the answer arrives");
    t.check(/sessions\/cs_new/.test(app.url), `the new chat's address, got ${app.url}`);
    t.check(text.title === "first words", `the title Gateway gave, got ${text.title}`);
    t.check(text.chats[0] === "first words", `first in the list, got ${text.chats[0]}`);
    t.check(text.alert === "", `no error, got ${text.alert}`);
    await app.quiet(); await t.shot("sent");
  },

  async "send in an open chat"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("one more question");
    await app.wait(700); await t.shot("streaming");
    const text = await app.until(answered(14), 15_000);
    t.check(text.messages.length === 14, `14 messages, got ${text.messages.length}`);
    t.check(t.gateway.sent.length === 1 && t.gateway.sent[0] === "one more question", `sent once, got ${JSON.stringify(t.gateway.sent)}`);
  },

  async "Shift+Enter makes a line, an empty message is not sent"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.focusComposer();
    await app.page.keyboard.press("Enter");
    await app.page.keyboard.type("   "); await app.page.keyboard.press("Enter");
    await app.wait(300);
    t.check(t.gateway.sent.length === 0, "nothing sent for spaces");
    await app.page.keyboard.type("line one"); await app.page.keyboard.press("Shift+Enter"); await app.page.keyboard.type("line two");
    await app.wait(150); await t.shot("two-lines");
    await app.page.keyboard.press("Enter"); await app.wait(500);
    t.check(t.gateway.sent[0] === "line one\nline two", `two lines sent, got ${JSON.stringify(t.gateway.sent[0])}`);
  },

  async "Enter twice sends once"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.type("only once");
    await app.page.keyboard.press("Enter"); await app.page.keyboard.press("Enter");
    await app.wait(800);
    t.check(t.gateway.sent.length === 1, `one message, got ${t.gateway.sent.length}`);
  },

  async "text typed while an answer streams stays"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("first");
    await app.wait(300);
    await app.page.keyboard.type("second"); await app.page.keyboard.press("Enter");
    await app.until(answered(14), 15_000);
    await app.wait(300);
    const queued = t.gateway.sent.includes("second");
    t.check(queued || (await app.draft()) === "second", "the second message is sent after, or still in the composer");
    t.note({ queued });
  },

  async "stop an answer"(t) {
    t.gateway.stream.words = Array(400).fill("word");
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("long one"); await app.wait(800);
    await app.page.keyboard.press("Escape");
    const text = await app.until(answered(14), 5000); await t.shot("stopped");
    t.check(text.messages.length === 14 && text.messages[13].text.startsWith("word") && text.messages[13].text.length < 1900, "Escape stops the answer and keeps what came");
    t.check(text.alert === "", `a stopped answer is no failure, got "${text.alert}"`);
    t.check(t.gateway.core.calls.filter(({ call }) => call === "interruptSession").length === 1, "Gateway is told once");
  },

  async "queue a message while an answer streams"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    t.gateway.stream.gapMs = 150;
    await app.send("first"); await app.wait(300);
    t.gateway.stream.gapMs = 25;
    await app.page.keyboard.type("second"); await app.page.keyboard.press("Enter");
    await app.wait(600); await t.shot("queued");
    const text = await app.until((x) => x.messages.length === 16 && x.messages[15].text.length > 200, 25_000);
    t.check(text.messages[14]?.text === "second" && text.messages[15]?.text.startsWith("Here is"), "the second message goes when the first answer ends");
  },

  "a message that waits keeps its words after a reload": { seconds: 120, async run(t) {
    // Where the first waiting message's words are, over the composer.
    const row = { x: 455, y: 663, width: 300, height: 22 };
    const app = await t.open("/acme/sessions/cs_1");
    t.check((await app.lines(row)).length === 0, "nothing waits at first");
    // The answer outlasts a reload on a slow computer. Once it ends, the waiting message goes, as it should.
    Object.assign(t.gateway.stream, { words: Array(4000).fill("word"), gapMs: 100 });
    await app.send("first"); await app.until((x) => x.messages.length === 14);
    await app.page.keyboard.type("second"); await app.page.keyboard.press("Enter");
    await app.wait(500); await t.shot("before");
    await app.page.reload(); await app.drawn();
    await app.until((x) => x.messages.length === 14 && x.messages[13].text.length > 20); await app.wait(300);
    await t.shot("after");
    t.check((await app.lines(row)).length === 1, "its words are still over the composer");
    Object.assign(t.gateway.stream, { words: ["Short", "answer."], gapMs: 25 });
    await app.page.keyboard.press("Escape"); await app.wait(1500); await t.shot("held");
    t.check((await app.text()).messages.length === 14, "nothing goes by itself after Stop");
    t.check((await app.lines(row)).length === 1, "it still waits over the composer");
    // Resume, at the end of the line over the messages.
    await app.page.mouse.click(1088, 642);
    const text = await app.until(answered(16), 10_000); await t.shot("resumed");
    t.check(text.messages[14]?.text === "second", "Resume lets it go");
  } },

  async "an answer goes on after switching away and back"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("keep going"); await app.wait(400);
    await app.openChat("cs_2"); await app.wait(400);
    let text = await app.text();
    t.check(!text.messages.some((one) => one.text?.startsWith("Here is an answer")), "the answer does not land in the other chat");
    await app.openChat("cs_1");
    text = await app.until(answered(14), 9000);
    await t.shot("back");
    t.check(text.messages.length === 14, `the finished answer shows without a reload, got ${text.messages.length} messages`);
  },

  async "a message sent while the chat still loads stays on screen"(t) {
    t.gateway.core.fail("watchSession", 0, { times: 1, delayMs: 1500 });
    t.gateway.stream.gapMs = 60;
    const app = await t.open("/acme");
    await app.openChat("cs_1");
    await app.send("quick follow-up");
    await app.wait(2600);
    await t.shot("after-load");
    const text = await app.until(answered(14), 12_000);
    const waits = (await app.draft()) === "quick follow-up";
    t.note({ waits });
    t.check(waits || (text.messages.length === 14 && text.messages.some((one) => one.text === "quick follow-up")), "it is sent, or waits in the composer");
  },

  async "each chat keeps its own draft"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.type("for release plan");
    await app.openChat("cs_2");
    const other = await app.draft();
    t.check(other === "", `another chat's composer is empty, got "${other}"`);
    await app.openChat("cs_1");
    t.check((await app.draft()) === "for release plan", "the draft comes back");
  },

  async "scrolling up while an answer streams stays put"(t) {
    t.gateway.stream = { words: Array.from({ length: 2000 }, (_, i) => (i % 12 === 11 ? "end.\n\n" : "word")), gapMs: 40, end: "finish" };
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("write a lot"); await app.wait(4000);
    await app.page.mouse.move(760, 350); await app.page.mouse.wheel(0, -900); await app.wait(150);
    const box = { x: 300, y: 60, width: 940, height: 560 };
    const before = (await app.page.screenshot({ clip: box })).toString("base64");
    await app.wait(700);
    const after = (await app.page.screenshot({ clip: box })).toString("base64");
    await t.shot("scrolled-up");
    t.check((await app.text()).messages.length === 13, "the answer still streams, else this shows nothing");
    t.check(before === after, "the text a person reads does not move while the answer grows");
  },

  async "a session on a computer never shows"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("hello"); await app.until(answered(14), 15_000);
    const { chats } = await app.text();
    t.check(chats.length === 4 && !chats.includes("On my laptop"), `4 chats and no local session, got ${JSON.stringify(chats)}`);
  },

  async "a chat changed elsewhere follows"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    const said = await Promise.all([
      t.gateway.core.ask({ id: 1, call: "updateSession", args: { session: "cs_2", title: "Renamed elsewhere", idempotencyKey: "other-1" } }),
      t.gateway.core.ask({ id: 1, call: "deleteSession", args: { session: "cs_3", idempotencyKey: "other-2" } }),
    ]);
    t.check(said.every((one) => one.ok), `Gateway makes both changes, got ${JSON.stringify(said)}`);
    const { chats } = await app.until((x) => x.chats.length === 3, 5000);
    t.check(JSON.stringify(chats) === '["Release plan","Renamed elsewhere","Hiring loop"]', `the list follows, and a new name moves nothing, got ${JSON.stringify(chats)}`);
  },

  async "a long list of chats"(t) {
    for (let i = 5; i < 40; i += 1) t.gateway.chats.push({ id: `cs_${i}`, title: `Older chat ${i}`, updatedAt: new Date(Date.now() - i * 7_200_000).toISOString(), messages: [] });
    const app = await t.open("/acme");
    await t.shot("folded");
    const rows = await app.lines({ x: 20, y: 130, width: 190, height: 560 });
    await app.click(60, (rows.at(-1)[0] + rows.at(-1)[1]) / 2);
    await app.quiet(); await t.shot("unfolded");
    const more = await app.lines({ x: 20, y: 130, width: 190, height: 560 });
    t.check(more.length > rows.length, `Show more shows more rows, ${rows.length} to ${more.length}`);
    await app.page.mouse.move(100, 400); await app.page.mouse.wheel(0, 600); await app.quiet();
    await t.shot("scrolled");
  },

  async "a new chat stays at the top of a long list"(t) {
    for (let i = 5; i < 12; i += 1) t.gateway.chats.push({ id: `cs_${i}`, title: `Older chat ${i}`, updatedAt: new Date(Date.now() - i * 7_200_000).toISOString(), messages: [] });
    const app = await t.open("/acme/sessions/cs_9");
    await app.send("bump this chat");
    await app.until(answered(2), 15_000); await app.quiet();
    const text = await app.text();
    await t.shot("bumped");
    t.check(text.chats[0] === "Older chat 9", `the chat just used is first, got ${text.chats[0]}`);
  },

  async "rename, archive or delete a chat"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    const rows = await app.lines({ x: 20, y: 130, width: 190, height: 500 });
    // The last row, "Hiring loop". Its menu opens under it: Rename, Archive, Delete.
    const y = (rows.at(-1)[0] + rows.at(-1)[1]) / 2;
    const choose = async (down) => { await app.click(90, y, { button: "right" }); await app.wait(400); await app.click(150, y + down); await app.wait(300); };
    await app.click(90, y, { button: "right" }); await app.wait(400); await t.shot("menu");
    await app.page.keyboard.press("Escape"); await app.wait(200);
    await choose(36);
    await app.page.keyboard.press("Control+a"); await app.page.keyboard.type("Hiring in May"); await t.shot("rename"); await app.page.keyboard.press("Enter");
    let { chats } = await app.until((x) => x.chats.includes("Hiring in May"), 4000);
    t.check(chats.includes("Hiring in May"), `renamed, got ${JSON.stringify(chats)}`);
    await choose(67);
    ({ chats } = await app.until((x) => x.chats.length === 3, 4000));
    t.check(!chats.includes("Hiring in May"), `archived, got ${JSON.stringify(chats)}`);
    await app.quiet(); await t.shot("archived");
    t.check(t.gateway.core.calls.some(({ call, args }) => call === "updateSession" && args.archived === true), "Gateway has it in its archive");
  },

  async "a message that fails comes back"(t) {
    t.gateway.core.fail("sendSessionMessage", 500, { times: 1 });
    const app = await t.open("/acme/sessions/cs_1");
    await app.send("please answer"); await app.wait(900);
    await t.shot("failed");
    t.check((await app.draft()) === "please answer", "one action sends it again: the text is back in the composer, or a Retry button");
  },
};
