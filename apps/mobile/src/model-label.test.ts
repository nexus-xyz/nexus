import { describe, expect, it } from "vitest";
import { chipModelName } from "./model-label";

describe("chipModelName", () => {
  it("drops the maker the mark already shows", () => {
    expect(chipModelName("Claude Opus 5.5")).toBe("Opus 5.5");
    expect(chipModelName("Anthropic: Claude Sonnet 5.5")).toBe("Sonnet 5.5");
    expect(chipModelName("Google Gemini 3 Pro")).toBe("Gemini 3 Pro");
  });

  it("keeps names whose first word is the model, not the maker", () => {
    expect(chipModelName("GPT-5.5")).toBe("GPT-5.5");
    expect(chipModelName("Auto")).toBe("Auto");
    expect(chipModelName("Claude 3.5 Sonnet")).toBe("Claude 3.5 Sonnet");
    expect(chipModelName("Claude")).toBe("Claude");
    expect(chipModelName("Mistral Large 3")).toBe("Mistral Large 3");
    expect(chipModelName("Kimi K2: Thinking")).toBe("Kimi K2: Thinking");
  });

  it("drops a release date", () => {
    expect(chipModelName("Claude Haiku 5.5 (2026-10-01)")).toBe("Haiku 5.5");
  });

  it("reads a bare id as the desktop does", () => {
    expect(chipModelName("claude-opus-5-5")).toBe("Opus 5.5");
    expect(chipModelName("anthropic/claude-opus-5.5-20261101")).toBe("Opus 5.5");
    expect(chipModelName("openai/gpt-5.5")).toBe("gpt-5.5");
    expect(chipModelName("claude-fable-5-2")).toBe("Fable 5.2");
  });
});
