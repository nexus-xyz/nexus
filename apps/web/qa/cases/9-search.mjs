// The search over the page: Ctrl or Cmd + K, or the head's button.
const asked = (t) => t.gateway.log.filter((one) => one.path === "/v1/search").map((one) => new URLSearchParams(one.query).get("q"));

export default {
  async "the key searches everything"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.until((text) => text.messages.length > 0); await app.quiet();
    await app.page.keyboard.press("Control+k"); await app.wait(500); await app.quiet(); await t.shot("latest");
    await app.page.keyboard.type("tile", { delay: 20 }); await app.wait(900); await app.quiet(); await t.shot("found");
    t.check(asked(t).at(-1) === "tile", `asks for the whole word, got ${JSON.stringify(asked(t))}`);
    await app.page.keyboard.press("Enter");
    const text = await app.until((text) => text.title === "Wasm size");
    t.check(/sessions\/cs_2$/.test(app.url), `opens the chat that has the word, got ${app.url}`);
    t.check(text.title === "Wasm size", `got ${text.title}`);
  },

  async "Escape goes back to the message"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.until((text) => text.messages.length > 0); await app.quiet();
    await app.page.keyboard.press("Control+k"); await app.wait(400);
    await app.page.keyboard.type("zz"); await app.wait(300); await app.page.keyboard.press("Escape"); await app.wait(400);
    await app.page.keyboard.type("my words"); await app.wait(300);
    t.check((await app.draft()) === "my words", `the caret is back, got "${await app.draft()}"`);
  },

  async "the search fits a phone"(t) {
    const app = await t.open("/acme/sessions/cs_1", { context: { viewport: { width: 390, height: 844 } } });
    await app.until((text) => text.messages.length > 0); await app.quiet();
    await app.page.keyboard.press("Control+k"); await app.wait(500); await app.page.keyboard.type("tile"); await app.wait(900);
    await app.quiet(); await t.shot("found");
  },
};
