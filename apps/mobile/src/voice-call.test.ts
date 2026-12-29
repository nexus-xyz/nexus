import { describe, expect, it } from "vitest";
import { DENIED, FAILED, HEARD_NOTHING, NETWORK, PROBLEMS } from "./voice";
import { callNotice } from "./voice-call";
import { ASK_FAILED } from "./voice-spoken";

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
});
