import { describe, expect, it } from "vitest";
import { newBotRequest } from "./bot-new";

const draft = { name: " Ada ", job: " Watch the build ", agent: "claude", owner: "person" as const, look: "triangle" as const };

describe("newBotRequest", () => {
  it("trims the name and the job and sends a cloud bot", () => {
    const asked = newBotRequest(draft);
    expect(asked).toEqual({
      ok: true,
      body: { name: "Ada", job: "Watch the build", ownerKind: "person", agent: "claude", runsOn: "cloud", avatar: "triangle" },
    });
    expect(asked.ok && Object.keys(asked.body).sort()).toEqual(["agent", "avatar", "job", "name", "ownerKind", "runsOn"]);
  });

  it("sends a company bot with the same fields", () => {
    const asked = newBotRequest({ ...draft, owner: "company", agent: "codex", look: "orbit" });
    expect(asked.ok && asked.body.ownerKind).toBe("company");
    expect(asked.ok && asked.body.agent).toBe("codex");
    expect(asked.ok && asked.body.avatar).toBe("orbit");
  });

  it("names the first empty field", () => {
    expect(newBotRequest({ ...draft, name: "  " })).toEqual({ ok: false, line: "Give the bot a name." });
    expect(newBotRequest({ ...draft, job: "" })).toEqual({ ok: false, line: "Say what the bot's job is." });
    expect(newBotRequest({ ...draft, agent: "" })).toEqual({ ok: false, line: "Pick a coding agent." });
    expect(newBotRequest({ ...draft, agent: "gpt" })).toEqual({ ok: false, line: "Pick a coding agent." });
  });
});
