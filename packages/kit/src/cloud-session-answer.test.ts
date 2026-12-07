import { expect, it } from "vitest";
import { createCoreClient } from "./core-client";

it("posts a cloud session's answer to its approvals route, with the body Gateway reads", async () => {
  const calls: { url: string; method?: string; body?: unknown }[] = [];
  const core = createCoreClient({
    baseUrl: "https://gateway.test",
    fetch: async (input, init) => {
      calls.push({ url: String(input), method: init?.method, body: JSON.parse(String(init?.body)) });
      return Response.json({ id: "cs_1" }, { status: 202 });
    },
  });
  await core.answerCloudSession("cs_1", { requestId: "r_1", decision: "deny", message: "Run the tests first" });
  expect(calls).toEqual([{ url: "https://gateway.test/v1/sessions/cs_1/approvals", method: "POST", body: { requestId: "r_1", decision: "deny", message: "Run the tests first" } }]);
});
