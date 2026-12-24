// Addresses, history and tabs.
export default {
  async "back, forward and reload"(t) {
    const app = await t.open("/acme");
    await app.openChat("cs_1"); await app.openChat("cs_2");
    await app.back();
    t.check(app.url.endsWith("cs_1") && (await app.until((x) => x.title === "Release plan")).title === "Release plan", `Back opens cs_1, got ${app.url}`);
    await app.back();
    t.check(app.url === "/acme" && (await app.until((x) => x.title === "New session")).title === "New session", `Back again is the new chat, got ${app.url}`);
    await app.forward(); await app.forward();
    t.check((await app.until((x) => x.title === "Wasm size")).title === "Wasm size", "Forward twice opens cs_2");
    await app.page.reload(); await app.ready();
    const text = await app.until((x) => x.messages.length > 0);
    t.check(app.url.endsWith("cs_2") && text.messages.length === 12, "a reload keeps the chat");
  },

  async "Back while an answer streams"(t) {
    const app = await t.open("/acme/sessions/cs_2");
    await app.openChat("cs_1");
    await app.send("go"); await app.wait(300); await app.back();
    const text = await app.until((x) => x.title === "Wasm size" && x.messages.length === 12);
    t.check(text.title === "Wasm size" && text.messages.length === 12, `shows cs_2 whole, got ${text.title} ${text.messages.length}`);
  },

  async "deep link"(t) {
    const app = await t.open("/acme/sessions/cs_3");
    const text = await app.until((x) => x.messages.length > 0);
    t.check(text.title === "Trip to Lisbon", `the chat in the link, got ${text.title}`);
  },

  async "a page that is not here keeps its address"(t) {
    const app = await t.open("/acme/artifacts");
    const text = await app.until((x) => /not available/i.test(x.title));
    t.check(/not available/i.test(text.title) && app.url === "/acme/artifacts", `says so at the same address, got ${text.title} at ${app.url}`);
    await app.openChat("cs_1");
    const chat = await app.until((x) => x.title === "Release plan" && x.messages.length === 12);
    t.check(chat.title === "Release plan" && app.url === "/acme/sessions/cs_1", `a chat opens from there, got ${chat.title} at ${app.url}`);
    await app.back();
    t.check(/not available/i.test((await app.until((x) => /not available/i.test(x.title))).title) && app.url === "/acme/artifacts", `Back returns to it, got ${app.url}`);
  },

  async "a preview link keeps its chat"(t) {
    const app = await t.open("/preview/sessions/preview-1");
    const text = await app.until((x) => x.title === "Plan the launch week");
    t.check(text.title === "Plan the launch week" && app.url === "/preview/sessions/preview-1", `got ${text.title} at ${app.url}`);
  },

  async "a chat that is not there"(t) {
    const app = await t.open("/acme/sessions/cs_gone");
    const text = await app.until((x) => /not found/i.test(x.title));
    t.check(/not found/i.test(text.title), `says not found, got ${text.title}`);
    t.check(app.url.endsWith("cs_gone"), "keeps the address");
    await app.quiet(); await t.shot("missing");
    await app.openChat("cs_1");
    t.check((await app.until((x) => x.messages.length > 0)).messages.length === 12, "another chat opens from there");
  },

  async "an address with odd characters"(t) {
    t.gateway.chats[0].id = "cs 1/é?x#y";
    const app = await t.open("/acme");
    await app.page.evaluate(() => document.querySelector("#nexus-a11y nav li a").click());
    await app.until((x) => x.messages.length > 0);
    const at = app.page.url();
    await app.page.reload(); await app.ready();
    const text = await app.until((x) => x.messages.length > 0);
    t.note({ at });
    t.check(text.messages.length === 12, "opens again from its own address");
  },

  async "Ctrl-click and middle click open a tab"(t) {
    const ctx = await t.context();
    const app = await t.open("/acme", { ctx });
    const rows = await app.lines({ x: 20, y: 130, width: 190, height: 500 });
    const y = (rows.at(-1)[0] + rows.at(-1)[1]) / 2;
    const key = (await app.mac()) ? "Meta" : "Control";
    for (const [name, act] of [["Ctrl-click", async () => { await app.page.keyboard.down(key); await app.click(90, y); await app.page.keyboard.up(key); }], ["middle click", () => app.click(90, y, { button: "middle" })]]) {
      const opened = ctx.waitForEvent("page", { timeout: 4000 }).catch(() => null);
      await act();
      const page = await opened;
      if (page) await page.waitForURL(/sessions/, { timeout: 4000 }).catch(() => {});
      t.check(page && /sessions\/cs_/.test(page.url()), `${name} opens the chat in a tab, got ${page?.url()}`);
      t.check(app.url === "/acme", `${name} leaves this tab alone, got ${app.url}`);
      await page?.close();
    }
  },

  async "a link in an answer"(t) {
    t.gateway.chats[0].messages = [{ role: "user", content: "links" }, { role: "assistant", content: "[a safe link that is long enough](https://example.com/docs)\n\n[a script link that is long enough](javascript:document.title='owned')\n\n[a data link that is long enough](data:text/html,owned)" }];
    const ctx = await t.context();
    await ctx.route("https://example.com/**", (route) => route.fulfill({ contentType: "text/html", body: "<title>docs</title>" }));
    const app = await t.open("/acme/sessions/cs_1", { ctx });
    await app.until((x) => x.messages.length === 2); await app.quiet(); await t.shot("links");
    const lines = (await app.lines({ x: 300, y: 60, width: 600, height: 560 })).slice(-4, -1); // Copy is the last one.
    const { x } = app.composer;
    const seen = [];
    for (const [top, bottom] of lines) {
      const opened = ctx.waitForEvent("page", { timeout: 5000 }).catch(() => null);
      await app.click(x - 300, (top + bottom) / 2);
      const page = await opened;
      if (page) { await page.waitForLoadState().catch(() => {}); seen.push({ url: page.url(), opener: await page.evaluate(() => window.opener !== null).catch(() => "?") }); await page.close(); } else seen.push(null);
    }
    t.note({ seen });
    t.check(seen[0]?.url === "https://example.com/docs", `a link opens in a new tab, got ${JSON.stringify(seen[0])}`);
    t.check(seen[0]?.opener === false, "the page it opens cannot reach back into the app (window.opener)");
    t.check(!seen[1] && !seen[2] && (await app.page.title()) !== "owned", "script and data links do nothing");
  },

  async "two tabs"(t) {
    const ctx = await t.context();
    const one = await t.open("/acme/sessions/cs_1", { ctx });
    const two = await t.open("/acme/sessions/cs_1", { ctx });
    await two.until((x) => x.messages.length === 12);
    await one.page.bringToFront();
    await one.send("from the first tab");
    await one.until((x) => x.messages.length === 14, 15_000);
    t.check((await one.text()).messages.length === 14, "the first tab has its answer");
    await two.page.bringToFront();
    const text = await two.until((x) => x.messages.length === 14, 5000);
    t.check(text.messages.length === 14, `the second tab shows it without a reload, got ${text.messages.length}`);
    await t.shot("second-tab", two);
  },
};
