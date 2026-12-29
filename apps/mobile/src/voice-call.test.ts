import { describe, expect, it } from "vitest";
import { DENIED, FAILED, HEARD_NOTHING, NETWORK, PROBLEMS } from "./voice";
import { callDots, callNotice, callWord, POOR_CONNECTION, USED_UP } from "./voice-call";
import { ASK_FAILED } from "./voice-spoken";

describe("the state word and the dots", () => {
  it("says muted over any state, and holds the dots still and grey", () => {
    expect(callWord("speaking", "Nexus", { muted: true, reconnecting: true })).toBe("Muted. Nexus can't hear you");
    expect(callDots("listening", { muted: true })).toBe("off");
  });

  it("says reconnecting over the engine's state, with the dots pulsing", () => {
    expect(callWord("thinking", "Nexus", { reconnecting: true })).toBe("Reconnecting…");
    expect(callDots("speaking", { reconnecting: true })).toBe("pulse");
  });

  it("says working only while it thinks", () => {
    expect(callWord("thinking", "Nexus", { working: true })).toBe("Working on it…");
    expect(callWord("speaking", "Nexus", { working: true })).toBe("Nexus is speaking…");
  });
});

describe("the notice above the composer", () => {
  it("sends a refused microphone to Settings, and other recognizer errors to text", () => {
    expect(callNotice(DENIED)?.action).toBe("settings");
    expect(callNotice(NETWORK)).toMatchObject({ title: "Poor connection", action: "text" });
    expect(callNotice(PROBLEMS["language-not-supported"])).toEqual({ body: PROBLEMS["language-not-supported"], action: "text" });
    expect(callNotice(FAILED)?.action).toBe("text");
  });

  it("shows none for silence, or for what the thread already shows", () => {
    expect(callNotice(undefined)).toBeUndefined();
    expect(callNotice(HEARD_NOTHING), "the state word says it").toBeUndefined();
    expect(callNotice(ASK_FAILED), "the thread shows the failed ask").toBeUndefined();
    expect(callNotice("You need a paid plan for that."), "a refusal's next step is in the thread").toBeUndefined();
  });

  it("puts a poor connection first and used-up minutes last", () => {
    expect(callNotice(DENIED, { reconnecting: true, usedUp: true })).toBe(POOR_CONNECTION);
    expect(callNotice(DENIED, { usedUp: true })?.action).toBe("settings");
    expect(callNotice(HEARD_NOTHING, { usedUp: true })).toBe(USED_UP);
  });
});
