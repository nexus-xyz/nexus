import { expect, it, vi } from "vitest";
import { delegate } from "./agent-control";
import type { Client } from "./client";

vi.mock("./second-client", () => ({ takeOver: async () => ({}) }));

it("returns delegated sessions oldest first when timestamps have different precision", async () => {
  const parent = "cs_lead";
  const client = {
    call: vi.fn()
      .mockResolvedValueOnce({ row: { id: parent }, turn: "tu_1" })
      .mockResolvedValueOnce({
        rows: [
          { id: "cs_second", parent, createdAt: "2026-12-23T04:18:00.250Z" },
          { id: "cs_first", parent, createdAt: "2026-12-23T04:18:00Z" },
        ],
      }),
  } as unknown as Client;

  const result = await delegate(client, { project: "pr_test", text: "Delegate two tasks" });

  expect(result.children.map(({ row }) => row.id)).toEqual(["cs_first", "cs_second"]);
});
