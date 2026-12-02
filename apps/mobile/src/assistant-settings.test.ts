import { describe, expect, it } from "vitest";
import { assistantFooter, assistantSections } from "./assistant-settings";

// Account › Assistant on the phone (A4·B): the sections the phone has, in the desktop's order, and no placeholder.

const uiLink = (path: string) => `https://nexus.inc/app/acme${path}`;

describe("Account › Assistant", () => {
  it("lists the sections the phone has, with Memory on the phone and Approvals on Nexus UI's Assistant page", () => {
    const sections = assistantSections(uiLink);
    expect(sections.map((s) => [s.label, s.href ?? s.url])).toEqual([
      ["Integrations", "/integrations"],
      ["Proactivity", "/proactivity"],
      ["Approvals", "https://nexus.inc/app/acme/agent?view=approvals"],
      ["Passwords and payments", "/vault"],
      ["Memory", "/assistant-memory"],
      ["Privacy", "/assistant-privacy"],
    ]);
    expect(assistantFooter(sections)).toBe("Approvals opens Nexus on the web in Safari.");
  });

  it("shows no placeholder: a section with no page on the phone is left out", () => {
    const labels = assistantSections(uiLink).map((s) => s.label);
    expect(labels).not.toContain("Personality");
    expect(labels).not.toContain("Channels");
  });

  it("leaves the web sections out without a link to Nexus UI", () => {
    const sections = assistantSections(undefined);
    expect(sections.some((s) => s.url)).toBe(false);
    expect(sections.map((s) => s.label)).not.toContain("Approvals");
    expect(assistantFooter(sections)).toBeUndefined();
  });
});
