import type { AgentMessage } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { spokenReply, UNANSWERED } from "./voice";
import { ASK_FAILED, DETAILS, refusalLine, spokenText } from "./voice-spoken";

// What voice mode says for a refusal or a failed ask: one short human line, never the raw error or a command.

type Refused = Extract<AgentMessage, { kind: "refused" }>;
const refused = (fields: Partial<Refused>): Refused => ({ kind: "refused", rule: "r", detail: "", ...fields });

/** The detail the agent API sent for an organization with no model key. */
const NO_KEY =
  "no Anthropic key for this organization: the Gateway API and coding agents run on the organization's own key, never on Nexus credit … an owner or admin adds one with `nexus keys add anthropic <key>`";

describe("the line for a refusal", () => {
  it("never says the raw error or a command: a missing key is one short line", () => {
    const line = refusalLine(refused({ detail: NO_KEY }));
    expect(line).toBe(`I can't answer in this organization yet. ${DETAILS}`);
    expect(line).not.toMatch(/`|nexus keys|Anthropic/);
    expect(spokenReply([refused({ detail: NO_KEY })])).toEqual({ answer: "", needsYou: false, problem: line });
  });

  it("names what the refusal waits for, in plain words", () => {
    expect(refusalLine(refused({ detail: "Your budget is used up.", billingUrl: "https://nexus.example/billing" }))).toBe(`That needs a payment first. ${DETAILS}`);
    expect(refusalLine(refused({ code: "write_consent_required", consent: {} as Refused["consent"] }))).toBe(`That needs your OK first. ${DETAILS}`);
    expect(refusalLine(refused({ detail: "Booking needs Face ID on your phone." }))).toBe(`I can't do that here. ${DETAILS}`);
  });

  it("says one line however many refusals came, after the answer", () => {
    const answer: AgentMessage = { kind: "answer", text: "I tried.", model: "m", costUsd: 0 };
    expect(spokenReply([answer, refused({ detail: NO_KEY }), refused({ detail: "Other." })])).toEqual({
      answer: "I tried.",
      needsYou: false,
      problem: `I can't answer in this organization yet. ${DETAILS}`,
    });
  });

  it("a failed ask, or a reply with nothing to say, is one short line too", () => {
    expect(UNANSWERED.problem).toBe(ASK_FAILED);
    expect(ASK_FAILED).toBe(`I couldn't get an answer. ${DETAILS}`);
    expect(spokenReply([])).toBe(UNANSWERED);
  });
});

describe("an answer's Markdown as words to say", () => {
  it("reads prose and lists as sentences, and says where code, formulas and tables are", () => {
    expect(spokenText("**Booked.** See [the place](https://x.example).\n\n- Ana said yes\n- Sam has not")).toBe("Booked. See the place. Ana said yes. Sam has not.");
    expect(spokenText("Run this:\n\n```sh\nls\n```")).toBe("Run this: The code is in the thread.");
    expect(spokenText("| a |\n| - |\n| 1 |")).toBe("The table is in the thread.");
    expect(spokenText("$$\nx^2\n$$")).toBe("The formula is in the thread.");
  });
});
