import { describe, expect, it } from "vitest";
import type { CataloguePlan } from "./api";
import { planName, planOf, sellablePlan } from "./plan";

describe("planName", () => {
  it("reads a previous plan key as its current name", () => {
    expect(["plus", "pro", "teams_plus", "teams_pro"].map((key) => planName(key))).toEqual(["Lite", "Plus", "Teams Lite", "Teams Plus"]);
  });

  it("reads a current plan key as its name", () => {
    expect(["v4_lite", "v4_plus", "v4_pro", "v4_max", "v4_teams_max"].map((key) => planName(key))).toEqual(["Lite", "Plus", "Pro", "Max", "Teams Max"]);
  });

  it("keeps Free and unknown keys readable", () => {
    expect(planName("teams_free")).toBe("Teams Free");
    expect(planName("max_100")).toBe("Max 100");
    expect(planName("pro", {})).toBe("Pro");
  });

  it("names a previous subscriber's plan by its current name", () => {
    expect(planOf(false, { plan: { plan: "pro", status: "active" } })).toEqual({ kind: "paid", name: "Plus" });
  });
});

describe("sellablePlan", () => {
  const entry = (plan: string, includedHours?: number) => ({ plan, includedHours }) as CataloguePlan;

  it("offers current and previous plans with cloud hours, and no older plan", () => {
    expect(["plus", "teams_pro", "v4_lite", "v4_teams_max"].map((key) => sellablePlan(entry(key, 10)))).toEqual([true, true, true, true]);
    expect(sellablePlan(entry("v4_plus"))).toBe(false);
    expect(sellablePlan(entry("max_100", 10))).toBe(false);
  });
});
