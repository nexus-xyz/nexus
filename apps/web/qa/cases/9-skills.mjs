// The composer's "/": the skills a chat can use.

const sent = (t) => t.gateway.core.calls.filter((call) => call.call === "sendSessionMessage").map((call) => call.args.text);

export default {
  async "a slash lists the skills"(t) {
    const app = await t.open("/acme/sessions/cs_1");
    await app.until((text) => text.messages.length > 0); await app.quiet();
    await app.page.keyboard.type("Use /"); await app.wait(800); await app.quiet(); await t.shot("menu");
    await app.page.keyboard.type("rev"); await app.wait(300); await app.quiet(); await t.shot("found");
    await app.page.keyboard.press("Tab"); await app.wait(300);
    t.check((await app.draft()) === "Use /review ", `Tab writes the name, got "${await app.draft()}"`);
    await app.page.keyboard.type("on this"); await app.page.keyboard.press("Enter"); await app.wait(800);
    t.check(sent(t).at(-1) === "Use /review on this", `it goes out, got ${JSON.stringify(sent(t))}`);
  },

  async "the skills fit a phone"(t) {
    const app = await t.open("/acme/sessions/cs_1", { context: { viewport: { width: 390, height: 844 } } });
    await app.until((text) => text.messages.length > 0); await app.quiet();
    await app.click(120, 790); await app.wait(300);
    await app.page.keyboard.type("/"); await app.wait(800); await app.quiet(); await t.shot("menu");
  },
};
