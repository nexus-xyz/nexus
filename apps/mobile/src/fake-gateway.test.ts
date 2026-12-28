import type { AddressInfo } from "node:net";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { CoreError, createCoreClient } from "@nexus/kit";
import { consentText, providerName, providersFor } from "./ai-consent";
import { keySignIn } from "./debug-key-sign-in";
import { AUTO } from "./meta";
// @ts-expect-error: a plain .mjs script, with no types.
import { FAILED, fakeGateway, reply } from "../.maestro/test-gateway/fake-gateway.mjs";

// The fake Gateway that the signed-in Maestro flows run against (`.maestro/test-gateway`). The kit's own client reads
// it here, so a flow's pass means the app's calls reached it, and a change to the kit's wire format fails here first.
describe("the fake Gateway of the signed-in flows", () => {
  const KEY = "nxk_aaaaaaaaaa";
  let server: ReturnType<typeof fakeGateway>;
  let base = "";
  const client = (key = KEY) => createCoreClient({ baseUrl: base, apiKey: key, client: "test" });
  beforeAll(async () => {
    server = fakeGateway(KEY);
    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
    base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  });
  afterAll(() => new Promise<void>((resolve) => server.close(() => resolve())));

  it("signs in with the right key", async () => {
    expect(await keySignIn({ gateway: base, key: KEY }, (gateway, key) => createCoreClient({ baseUrl: gateway, apiKey: key, client: "test" }).me()))
      .toEqual({ gateway: base, token: KEY, org: "test-org", orgName: "Test Org", name: "Maestro Tester", user: "u_test" });
  });

  it("refuses any other key, on every Gateway route", async () => {
    await expect(keySignIn({ gateway: base, key: "nxk_bbbbbbbbbb" }, (gateway, key) => createCoreClient({ baseUrl: gateway, apiKey: key, client: "test" }).me()))
      .rejects.toThrow("refused this API key");
    await expect(client("nxk_bbbbbbbbbb").connections()).rejects.toMatchObject({ status: 401 });
  });

  it("answers 404, never 401, on any other path", async () => {
    const response = await fetch(`${base}/v1/anything`, { headers: { authorization: `Bearer ${KEY}` } });
    expect(response.status).toBe(404);
  });

  it("streams an answer the kit reads, and keeps it in the chat", async () => {
    const core = client();
    const { id } = await core.createChatSession({ model: "nexus/auto", mode: "chat" });
    let streamed = "";
    const done = await core.streamChatMessage(id, { content: "hello" }, (chunk) => { streamed += chunk.choices[0]?.delta.content ?? ""; });
    expect(streamed).toBe(reply("hello"));
    expect(done.message).toMatchObject({ role: "assistant", content: reply("hello"), status: "complete" });
    expect(done.question).toMatchObject({ role: "user", content: "hello" });
    expect((await core.chatSession(id)).messages.map((m) => m.content)).toEqual(["hello", reply("hello")]);
  });

  it("fails a message with \"fail\" in it once, then answers it", async () => {
    const core = client();
    const { id } = await core.createChatSession({});
    const failed = await core.streamChatMessage(id, { content: "please fail once" }, () => undefined).catch((error: unknown) => error);
    expect(failed).toBeInstanceOf(CoreError);
    expect((failed as CoreError).message).toBe(FAILED);
    const done = await core.streamChatMessage(id, { content: "please fail once" }, () => undefined);
    expect(done.message.content).toBe(reply("please fail once"));
  });

  it("lists one provider, so the chat's consent names it and keeps an Allow (first-chat.yaml asks once)", async () => {
    const core = client();
    const providers = providersFor(AUTO, (await core.models()).data);
    expect(providers).toEqual(["fake"]);
    const listed = (await core.listProviders()).data;
    const names = providers.map((id) => providerName(id, listed));
    expect(consentText(names).title).toBe("Send your chats to Fake Provider?");
  });

  it("lists no Cloud session and no GitHub account, and starts GitHub's authorization on another host", async () => {
    const core = client();
    expect((await core.cloudSessions()).sessions).toEqual([]);
    expect((await core.connections()).connections).toEqual([]);
    const { authorizeUrl } = await core.startOAuth("github", "user");
    expect(new URL(authorizeUrl).hostname).toBe("localhost");
  });

  it("reports each page a browser opened and whether it carried a session", async () => {
    await fetch(`${base}/app/settings/account?via=ios`);
    await fetch(`${base}/fake-github/authorize`, { headers: { cookie: "session=1" } });
    const requests = await (await fetch(`${base}/__test/requests`)).json();
    expect(requests).toEqual([{ path: "/app/settings/account", session: false }, { path: "/fake-github/authorize", session: true }]);
  });

  it("will not start without a key", () => {
    expect(() => fakeGateway("")).toThrow("FAKE_GATEWAY_KEY");
  });
});
