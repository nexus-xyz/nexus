import { describe, expect, it } from "vitest";
import { agentSessionAuditOn, appsOn, botsOn, wikiOn } from "./features";

describe("wikiOn", () => {
  it("is on only when the Gateway says so", () => {
    expect(wikiOn({ features: { wiki: true } })).toBe(true);
    expect(wikiOn({ features: { wiki: false } })).toBe(false);
    expect(wikiOn({})).toBe(false);
    expect(wikiOn(undefined)).toBe(false);
    expect(wikiOn(null)).toBe(false);
  });
});

describe("appsOn", () => {
  it("is on only when the Gateway says so", () => {
    expect(appsOn({ features: { wiki: false, apps: true } })).toBe(true);
    expect(appsOn({ features: { wiki: true, apps: false } })).toBe(false);
    expect(appsOn({ features: { wiki: true } })).toBe(false);
    expect(appsOn(undefined)).toBe(false);
  });
});

describe("agentSessionAuditOn", () => {
  it("is on only when the Gateway says so", () => {
    expect(agentSessionAuditOn({ features: { wiki: false, agentSessionAudit: true } })).toBe(true);
    expect(agentSessionAuditOn({ features: { wiki: true, agentSessionAudit: false } })).toBe(false);
    expect(agentSessionAuditOn({ features: { wiki: true } })).toBe(false);
    expect(agentSessionAuditOn(undefined)).toBe(false);
  });
});

describe("botsOn", () => {
  it("is on only when features.bots is true", () => {
    expect(botsOn({ features: { wiki: false, bots: true } })).toBe(true);
    expect(botsOn({ features: { wiki: false, apps: true } })).toBe(false);
    expect(botsOn({ features: { wiki: false, bots: false } })).toBe(false);
    expect(botsOn({})).toBe(false);
    expect(botsOn(undefined)).toBe(false);
    expect(botsOn(null)).toBe(false);
  });
});
