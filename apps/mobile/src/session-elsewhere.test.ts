import type { OrgSummary } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { sessionElsewhere } from "./session-elsewhere";

const org = (id: string, name: string, fields: Partial<OrgSummary> = {}): OrgSummary => ({ id, name, kind: "company", ...fields });
const personal = org("ten_me", "Ana", { kind: "personal" });
const acme = org("ten_acme", "Acme", { slug: "acme" });
const zeta = org("ten_zeta", "Zeta");

describe("a session that is not in this organization", () => {
  it("names the organization it is not in, and offers the one other organization", () => {
    const shown = sessionElsewhere([{ ...personal, current: true }, acme], "Personal");
    expect(shown.title).toBe("This session isn't in Personal");
    expect(shown.body).toBe("It may be in Acme. Switch to open it there.");
    expect(shown.choices.map((choice) => choice.id)).toEqual(["ten_acme"]);
  });

  it("offers every other organization, Personal first, then by name", () => {
    const shown = sessionElsewhere([zeta, { ...acme, current: true }, personal], "Acme");
    expect(shown.title).toBe("This session isn't in Acme");
    expect(shown.choices.map((choice) => choice.id)).toEqual(["ten_me", "ten_zeta"]);
    expect(shown.body).toMatch(/another of your organizations/);
  });

  it("offers no switch when the person has one organization, or before the list loads", () => {
    const alone = sessionElsewhere([{ ...personal, current: true }], "Personal");
    expect(alone.choices).toEqual([]);
    expect(alone.body).not.toMatch(/Switch/);
    const loading = sessionElsewhere(null, "Acme");
    expect(loading.title).toBe("This session isn't in Acme");
    expect(loading.choices).toEqual([]);
    expect(sessionElsewhere(null, undefined).title).toBe("This session isn't in this organization");
  });
});
