import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import type { BotListItem } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { botRows } from "./bot-rows";

const bot = (fields: Pick<BotListItem, "id" | "name"> & Partial<BotListItem>): BotListItem => ({
  kind: "custom",
  job: "Watch the build",
  ownerKind: "person",
  avatar: null,
  paused: false,
  pausedReason: null,
  ...fields,
});

const listed: BotListItem[] = [
  bot({ id: "nexus", kind: "nexus", name: "Nexus", job: "Help" }),
  bot({ id: "a2", name: "Ada", job: "Watch the build" }),
  bot({ id: "a1", name: "ada", job: "Sort mail" }),
  bot({ id: "nx", name: "Nexus", job: "A custom bot" }),
  bot({ id: "z", name: "Zed", job: "File notes", paused: true, pausedReason: "owner" }),
  bot({ id: "c2", name: "Bea", job: "Company mail", ownerKind: "company" }),
  bot({ id: "c1", name: "bea", job: "Company builds", ownerKind: "company" }),
  bot({ id: "c0", name: "Ada", job: "Company watch", ownerKind: "company" }),
];

describe("bot rows", () => {
  it("keeps all seven bots and leaves a Nexus-kind bot out", () => {
    const rows = botRows(listed);
    expect(rows).toHaveLength(7);
    expect(rows.map((row) => row.id)).not.toContain("nexus");
    expect(rows.map((row) => row.id)).toContain("nx");
    expect(rows.map((row) => ({ id: row.id, job: row.job, label: row.label }))).toEqual([
      { id: "a1", job: "Sort mail", label: null },
      { id: "a2", job: "Watch the build", label: null },
      { id: "nx", job: "A custom bot", label: null },
      { id: "z", job: "File notes", label: null },
      { id: "c0", job: "Company watch", label: "Company" },
      { id: "c1", job: "Company builds", label: "Company" },
      { id: "c2", job: "Company mail", label: "Company" },
    ]);
  });

  it("puts the person's bots before company bots", () => {
    const rows = botRows(listed);
    const firstCompany = rows.findIndex((row) => row.label === "Company");
    expect(firstCompany).toBeGreaterThan(0);
    expect(rows.slice(0, firstCompany).every((row) => row.label === null)).toBe(true);
    expect(rows.slice(firstCompany).every((row) => row.ownerKind === "company" && row.label === "Company")).toBe(true);
  });

  it("keeps id order when the folded names match", () => {
    const rows = botRows([
      bot({ id: "b", name: "Ada" }),
      bot({ id: "a", name: "Ada" }),
      bot({ id: "d", name: "Bea", ownerKind: "company" }),
      bot({ id: "c", name: "Bea", ownerKind: "company" }),
    ]);
    expect(rows.map((row) => row.id)).toEqual(["a", "b", "c", "d"]);
  });

  it("stays empty when the list is empty or only Nexus", () => {
    expect(botRows([])).toEqual([]);
    expect(botRows([bot({ id: "nexus", kind: "nexus", name: "Nexus" })])).toEqual([]);
  });

  it("does not reference the desktop row cap", () => {
    const source = readFileSync(fileURLToPath(new URL("./bot-rows.ts", import.meta.url)), "utf8");
    expect(source).not.toContain("SIDEBAR_ROWS");
  });
});
