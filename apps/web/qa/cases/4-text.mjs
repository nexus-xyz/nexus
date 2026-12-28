// The clipboard, text input and selection.
import { DEVTOOLS } from "../browser.mjs";
const answered = (n) => (text) => text.messages.length >= n;

export default {
  async "select and copy an answer"(t) {
    // One answer of several lines fills the view, so the drag starts and ends on its text.
    const lines = Array.from({ length: 6 }, (_, i) => `Line ${i + 1} of the answer has these words in it.`);
    t.gateway.chats[0].messages = [{ role: "user", content: "hi" }, { role: "assistant", content: lines.join("\n\n") }];
    const app = await t.open("/acme/sessions/cs_1");
    await app.until((page) => page.messages.length === 2); await app.quiet();
    const drawn = await app.lines({ x: 300, y: 130, width: 560, height: 400 });
    const [first, last] = [drawn.at(-4), drawn.at(-1)];
    await app.page.evaluate(() => navigator.clipboard.writeText("(untouched)"));
    await app.drag(420, (first[0] + first[1]) / 2, 700, (last[0] + last[1]) / 2);
    await app.wait(200); await t.shot("selected");
    await app.command("c"); await app.wait(150);
    const copied = await app.clipboard();
    t.note({ copied: copied.slice(0, 80) });
    t.check(copied.split("\n").filter(Boolean).length > 2, `the answer's text is copied, got "${copied.slice(0, 60)}"`);
  },

  async "a double click selects a word"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.quiet();
    const [top, bottom] = (await app.lines({ x: 300, y: 200, width: 900, height: 420 })).at(-1);
    await app.page.evaluate(() => navigator.clipboard.writeText("(untouched)"));
    await app.page.mouse.move(470, (top + bottom) / 2, { steps: 3 }); await app.wait(100);
    await app.page.mouse.dblclick(470, (top + bottom) / 2); await app.wait(150);
    await app.command("c"); await app.wait(150);
    const copied = await app.clipboard();
    t.check(/^\w+$/.test(copied.trim()), `one word, got "${copied.slice(0, 40)}"`);
  },

  async "copy the person's own message"(t) {
    t.gateway.chats[0].messages = [{ role: "user", content: "copy these exact words of mine please" }, { role: "assistant", content: "ok" }];
    const app = await t.open("/acme/sessions/cs_1");
    await app.quiet();
    const [top, bottom] = (await app.lines({ x: 700, y: 56, width: 520, height: 560 }))[0];
    const y = (top + bottom) / 2;
    await app.page.evaluate(() => navigator.clipboard.writeText("(untouched)"));
    await app.drag(870, y, 1100, y);
    await app.command("c"); await app.wait(150);
    await t.shot("own");
    const copied = await app.clipboard();
    t.check(copied !== "(untouched)" && "copy these exact words of mine please".includes(copied), `a person can copy what they wrote, got "${copied}"`);
  },

  /** A browser asks before a page may read the clipboard. A paste the person makes needs no such permission. */
  async "paste without the clipboard permission"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.focusComposer(); await app.quiet();
    await app.page.evaluate(() => navigator.clipboard.writeText("two\nlines"));
    await app.page.context().clearPermissions();
    await app.command("v"); await app.page.keyboard.type(" typed at once");
    await app.page.keyboard.press("Enter"); await app.until(() => t.gateway.sent.length > 0);
    t.check(t.gateway.sent[0] === "two\nlines typed at once", `the paste comes first, then the letters, got ${JSON.stringify(t.gateway.sent)}`);
  },

  /** The page takes this browser for a Mac's. Linux gives Cmd no meaning of its own, so what works here is the app's. */
  "a Mac's keys": { skip: { firefox: "one browser is enough", webkit: "one browser is enough" }, async run(t) {
    const app = await t.open("/acme/sessions/cs_1", { context: { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/151.0.0.0 Safari/537.36" } });
    const clear = () => app.page.evaluate(() => navigator.clipboard.writeText("(untouched)"));
    const press = async (...keys) => { for (const key of keys) { await app.page.keyboard.press(key); await app.wait(120); } };
    await app.type("one two"); await clear(); await press("Meta+a", "Meta+c");
    t.check((await app.clipboard()) === "one two", `Cmd+A and Cmd+C copy the message, got "${await app.clipboard()}"`);
    await press("Meta+x", "Meta+z", "Meta+ArrowRight", "Alt+Backspace", "Meta+a", "Meta+c");
    t.check((await app.clipboard()) === "one ", `Cmd+X, Cmd+Z and Option+Backspace edit it, got "${await app.clipboard()}"`);
    await clear(); const [top, bottom] = (await app.lines({ x: 300, y: 200, width: 700, height: 380 })).at(-1);
    await app.drag(420, (top + bottom) / 2, 700, (top + bottom) / 2); await app.wait(200); await press("Meta+c");
    t.check(!["(untouched)", "one "].includes(await app.clipboard()), `Cmd+C copies what a drag selected in an answer, got "${await app.clipboard()}"`);
  } },

  /** The menu's Paste has to ask the browser for the clipboard. A person can refuse. */
  async "the menu's Paste, refused"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.page.evaluate(() => { const { read, readText } = navigator.clipboard; window.allow = () => Object.assign(navigator.clipboard, { read, readText }); navigator.clipboard.read = navigator.clipboard.readText = async () => { throw new DOMException("refused", "NotAllowedError"); }; });
    await app.focusComposer(); await app.page.keyboard.type("before"); await app.quiet();
    const { x, y } = app.composer;
    await app.click(x - 200, y, { button: "right" }); await app.wait(400); await app.quiet(); await t.shot("menu");
    await app.page.keyboard.press("ArrowUp"); // Select All is the menu's last row, Paste the one over it.
    await app.page.keyboard.press("ArrowUp"); await app.page.keyboard.press("Enter");
    const { alert } = await app.until((text) => text.alert !== "", 4000); await app.quiet(); await t.shot("refused");
    t.check(/clipboard/.test(alert) && /Ctrl\+V|⌘V/.test(alert), `the app says so, and names the way that works, got "${alert}"`);
    await app.focusComposer(); await app.page.keyboard.type(" after"); await app.wait(300);
    t.check((await app.text()).alert === "", "the sentence goes once the person types");
    await app.page.evaluate(() => window.allow());
    t.check((await app.draft()) === "before after", `the text stays, got "${await app.draft()}"`);
  },

  async "a large paste"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.focusComposer();
    const text = Array.from({ length: 4000 }, (_, i) => `line ${i} of a pasted log with some words in it`).join("\n");
    const from = Date.now();
    await app.paste(text); await app.quiet(300, 60_000);
    t.note({ bytes: text.length, settledMs: Date.now() - from });
    await t.shot("pasted");
    const typed = Date.now();
    await app.page.keyboard.type(" end"); await app.quiet(200, 60_000);
    t.note({ typeAfterMs: Date.now() - typed });
    await app.page.keyboard.press("Enter"); await app.until(() => t.gateway.sent.length > 0);
    t.check(t.gateway.sent[0]?.length === text.length + 4, `all of it is sent, ${t.gateway.sent[0]?.length} of ${text.length + 4}`);
    await app.quiet(); await t.shot("sent");
  },

  async "paste an image"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.focusComposer(); await app.quiet();
    await app.pasteImage(64, 64);
    const one = await app.until((text) => text.attached !== "", 5000); await app.quiet(); await t.shot("attached");
    t.check(one.attached === "Attached: Pasted image.png", `its card shows, got "${one.attached}"`);
    await app.page.keyboard.type("What is this?");
    await app.pasteImage(640, 400, "Copied with words. ");
    const two = await app.until((text) => /, /.test(text.attached), 5000); await app.quiet(); await t.shot("two");
    t.check(two.attached.split(", ").length === 2, `and the next one's, got "${two.attached}"`);
    await app.page.keyboard.press("Enter");
    await app.until(() => t.gateway.sent.length > 0); await app.quiet(); await t.shot("sent");
    const { core } = t.gateway;
    const uploads = core.calls.filter(({ call }) => call === "uploadAttachment").map(({ args }) => args);
    t.check(uploads.length === 2 && uploads.every((one) => one.done && one.mediaType === "image/png" && one.data.startsWith("iVBOR")), "both go up, whole");
    const message = core.calls.find(({ call }) => call === "sendSessionMessage")?.args;
    t.check(message?.attachments.length === 2 && message.text === "What is this?Copied with words.", `with the words, got ${JSON.stringify(message)}`);
    t.check((await app.text()).attached === "", "the composer is empty again");
  },

  async "pick and drop files"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.quiet();
    // The "+" at the left end of the composer.
    const picker = app.page.waitForEvent("filechooser", { timeout: 5000 });
    await app.attachButton();
    await (await picker).setFiles([{ name: "sales.csv", mimeType: "text/csv", buffer: Buffer.from("month,total\nMay,12\n") }]);
    const one = await app.until((text) => text.attached !== "", 5000); await app.quiet(); await t.shot("picked");
    t.check(one.attached === "Attached: sales.csv", `the picked file shows, got "${one.attached}"`);
    await app.dragFiles("dragover", []); await app.quiet(); await t.shot("over");
    await app.dragFiles("dragleave", []); await app.quiet(); await t.shot("left");
    await app.dragFiles("drop", [["notes.md", "", "# Notes"], ["film.mov", "video/quicktime", "x"]]);
    const two = await app.until((text) => /, /.test(text.attached), 5000); await app.quiet(); await t.shot("dropped");
    t.check(two.attached === "Attached: sales.csv, notes.md", `and the dropped one, got "${two.attached}"`);
    t.check(two.alert.startsWith("A session takes images and data files"), `it says why the film stays out, got "${two.alert}"`);
    // No click: the drop puts the caret in the composer.
    await app.page.keyboard.type("Sum it");
    await app.page.keyboard.press("Enter");
    await app.until(() => t.gateway.sent.length > 0); await app.quiet(); await t.shot("sent");
    const { core } = t.gateway;
    const uploads = core.calls.filter(({ call }) => call === "uploadAttachment").map(({ args }) => `${args.name} ${args.mediaType} ${Buffer.from(args.data, "base64").length}`);
    t.check(uploads.join() === "sales.csv text/csv 19,notes.md text/markdown 7", `both go up, got ${uploads}`);
    const message = core.calls.find(({ call }) => call === "sendSessionMessage")?.args;
    t.check(message?.attachments.length === 2 && message.text === "Sum it", `with the words, got ${JSON.stringify(message)}`);
  },

  async "an image alone, and a large one"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.focusComposer(); await app.quiet();
    // How long the page stands still after the paste, and when the message goes.
    await app.page.evaluate(() => addEventListener("paste", () => {
      let last = performance.now(); window.still = 0; window.pastedAt = Date.now();
      setInterval(() => { const now = performance.now(); window.still = Math.max(window.still, now - last); last = now; }, 10);
    }, true));
    await app.pasteImage(3840, 2400);
    await app.page.keyboard.press("Enter");
    await app.until(() => t.gateway.sent.length > 0, 60_000);
    const [still, pastedAt] = await app.page.evaluate(() => [window.still, window.pastedAt]);
    const { at } = t.gateway.core.calls.find(({ call }) => call === "sendSessionMessage");
    t.note({ stillMs: Math.round(still), sentAfterMs: at - pastedAt });
    await app.quiet(); await t.shot("sent");
    const uploads = t.gateway.core.calls.filter(({ call }) => call === "uploadAttachment").map(({ args }) => args);
    const bytes = Buffer.concat(uploads.map(({ data }) => Buffer.from(data, "base64")));
    t.check(bytes.readUInt32BE(16) === 2048 && bytes.readUInt32BE(20) === 1280, `it goes out at 2048 × 1280, got ${bytes.readUInt32BE(16)} × ${bytes.readUInt32BE(20)}`);
    t.check(t.gateway.sent[0] === "", "Enter pressed too early sends it once it is ready");
  },

  async "take an image out"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.type("just words"); await app.pasteImage(64, 64);
    await app.until((text) => text.attached !== "", 5000); await app.quiet();
    // Back over the "+" to the card.
    await app.page.keyboard.press("Shift+Tab"); await app.page.keyboard.press("Shift+Tab"); await app.page.keyboard.press("Enter");
    const text = await app.until((text) => text.attached === "", 3000); await app.quiet(); await t.shot("out");
    t.check(text.attached === "", "its ✕ takes it out, with the keyboard too");
    t.check((await app.draft()) === "just words", "the words stay");
  },

  async "cut, undo, redo and word keys"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.type("alpha beta gamma");
    await app.page.keyboard.press((await app.mac()) ? "Alt+Backspace" : "Control+Backspace");
    t.check((await app.draft()) === "alpha beta ", "Ctrl+Backspace removes a word");
    await app.command("a"); await app.command("x"); await app.wait(100);
    t.check((await app.clipboard()) === "alpha beta ", "Ctrl+X cuts");
    await app.command("z"); await app.wait(100);
    const undone = await app.draft();
    t.check(undone === "alpha beta ", `Ctrl+Z brings it back, got "${undone}"`);
  },

  "Japanese input": { skip: DEVTOOLS, async run(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.focusComposer();
    const cdp = await app.page.context().newCDPSession(app.page);
    await cdp.send("Input.imeSetComposition", { text: "にほ", selectionStart: 2, selectionEnd: 2 });
    await app.wait(200); await t.shot("composing");
    // Enter while composing accepts the word: the browser marks it isComposing (key code 229).
    await cdp.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Process", code: "Enter", windowsVirtualKeyCode: 229 });
    await app.wait(150);
    t.check(t.gateway.sent.length === 0, "Enter inside the composition does not send");
    await cdp.send("Input.imeSetComposition", { text: "日本", selectionStart: 2, selectionEnd: 2 });
    await cdp.send("Input.insertText", { text: "日本語" });
    await app.wait(200); await t.shot("committed");
    await app.page.keyboard.press("Enter"); await app.until(() => t.gateway.sent.length > 0);
    t.check(t.gateway.sent[0] === "日本語", `sends the accepted word, got ${JSON.stringify(t.gateway.sent)}`);
    // A composition given up leaves nothing behind.
    await cdp.send("Input.imeSetComposition", { text: "かな", selectionStart: 2, selectionEnd: 2 });
    await cdp.send("Input.imeSetComposition", { text: "", selectionStart: 0, selectionEnd: 0 });
    await app.wait(150);
    t.check((await app.draft()) === "", `a cancelled composition leaves the composer empty, got "${await app.draft()}"`);
  } },

  async "emoji"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.focusComposer();
    await app.paste("a👩‍👩‍👧‍👦👍🏽é🇧🇷"); await app.wait(200); await t.shot("emoji");
    await app.page.keyboard.press("Backspace"); await app.page.keyboard.press("Backspace");
    t.check((await app.draft()) === "a👩‍👩‍👧‍👦👍🏽", `Backspace takes one character as people count them, got "${await app.draft()}"`);
    await app.page.keyboard.press("Backspace"); await app.page.keyboard.press("Backspace");
    t.check((await app.draft()) === "a", `down to one letter, got "${await app.draft()}"`);
  },

  async "right-to-left"(t) {
    t.gateway.chats[0].messages = [{ role: "user", content: "مرحبا، هل يمكنك تلخيص خطة الإصدار؟" }, { role: "assistant", content: "بالتأكيد. خطة الإصدار لها ثلاث خطوات: نبني الحزمة، نختبرها على المتصفحات، ثم ننشرها. كل خطوة تأخذ يوما واحدا تقريبا، ونراجع النتائج في نهاية الأسبوع مع الفريق كله قبل أن نقرر الموعد النهائي.\n\nMixed English then עברית inside." }];
    const app = await t.open("/acme/sessions/cs_1");
    await app.wait(1500); await app.focusComposer(); await app.paste("שלום abc 123"); await app.quiet();
    await t.shot("rtl");
    const column = { x: 400, y: 130, width: 752, height: 400 };
    t.check((await app.lines(column)).length >= 4, "a long paragraph wraps in its column");
    t.check((await app.lines({ ...column, x: 272, width: 120 })).length === 0, "no text runs out of the column");
    t.check((await app.draft()) === "שלום abc 123", `the composer keeps the order typed, got "${await app.draft()}"`);
  },

  async "Chinese, Korean and symbols draw"(t) {
    t.gateway.chats[0].messages = [{ role: "user", content: "scripts" }, { role: "assistant", content: "中文测试 한국어 ✓ → ∑ Ελληνικά Українська ไทย" }];
    const app = await t.open("/acme/sessions/cs_1");
    await app.wait(2000); await app.quiet(); await t.shot("scripts");
  },
};
