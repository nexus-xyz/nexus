import { describe, expect, it } from "vitest";
import { createCoreClient } from "./core-client";

describe("a cloud machine's port link", () => {
  it("asks Gateway for a link to the port, with an idempotency key", async () => {
    const calls: { url: string; method?: string; body?: unknown; key: string | null }[] = [];
    const core = createCoreClient({
      baseUrl: "https://gateway.test",
      fetch: async (input, init) => {
        calls.push({ url: String(input), method: init?.method, body: JSON.parse(String(init?.body)), key: new Headers(init?.headers).get("idempotency-key") });
        return Response.json({ url: "https://p-5173.cm_1.nexus.run", expiresAt: null });
      },
    });
    expect(await core.cloudMachineLink("cm_1", { kind: "port", port: 5173 }, "key-1")).toEqual({ url: "https://p-5173.cm_1.nexus.run", expiresAt: null });
    expect(calls).toEqual([{ url: "https://gateway.test/v1/cloud/machines/cm_1/links", method: "POST", body: { kind: "port", port: 5173 }, key: "key-1" }]);
    await core.cloudMachineLink("cm_1", { kind: "port", port: 3000 });
    expect(calls[1]!.key).toMatch(/\S/);
  });
});
