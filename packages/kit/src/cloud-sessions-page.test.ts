import { expect, it } from "vitest";
import { createCoreClient } from "./core-client";

function clientAnswering(body: unknown) {
  const urls: string[] = [];
  const core = createCoreClient({
    baseUrl: "https://gateway.test",
    fetch: async (input) => {
      urls.push(String(input));
      return Response.json(body);
    },
  });
  return { core, urls };
}

it("reads the first page with no query", async () => {
  const { core, urls } = clientAnswering({ sessions: [], nextCursor: "c_1" });
  await expect(core.cloudSessions()).resolves.toStrictEqual({ sessions: [], nextCursor: "c_1" });
  expect(urls).toEqual(["https://gateway.test/v1/sessions"]);
});

it.each([
  { enabledCloudAgents: [] },
  { enabledCloudAgents: ["codex"] },
  { enabledCloudAgents: ["claude", "opencode", "future-agent"] },
])("keeps the enabled Cloud agents: $enabledCloudAgents", async ({ enabledCloudAgents }) => {
  const { core } = clientAnswering({ sessions: [], enabledCloudAgents });
  await expect(core.cloudSessions()).resolves.toStrictEqual({ sessions: [], nextCursor: null, enabledCloudAgents });
});

it.each([
  {},
  { sessions: [], enabledCloudAgents: null },
  { sessions: [], enabledCloudAgents: "codex" },
  { sessions: [], enabledCloudAgents: ["codex", 1] },
])("rejects a malformed page instead of reporting an older Gateway: %j", async (body) => {
  const { core } = clientAnswering(body);
  await expect(core.cloudSessions()).rejects.toMatchObject({ status: 502 });
});

it("sends the cursor and the limit, encoded", async () => {
  const { core, urls } = clientAnswering({ sessions: [], nextCursor: null });
  await core.cloudSessions({ cursor: "a+b/c=", limit: 100 });
  expect(urls).toEqual(["https://gateway.test/v1/sessions?cursor=a%2Bb%2Fc%3D&limit=100"]);
});

it("reads an absent nextCursor from an older Gateway as the last page", async () => {
  const { core } = clientAnswering({ sessions: [{ id: "cs_1" }] });
  await expect(core.cloudSessions({ limit: 50 })).resolves.toEqual({ sessions: [{ id: "cs_1" }], nextCursor: null });
});
