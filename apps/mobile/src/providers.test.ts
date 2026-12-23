import { describe, expect, it } from "vitest";
import { AGENT_BRAND_MARKS } from "./agent-marks";
import { agentMaker, provider, providerOf, providerRank } from "./providers";

describe("providers", () => {
  it("draws a coding agent with its maker's mark, as the desktop does", () => {
    expect(["claude", "codex", "antigravity", "vibe", "muse"].map((agent) => providerOf(agentMaker(agent))))
      .toEqual(["anthropic", "openai", "google", "mistral", "meta"]);
    for (const maker of ["anthropic", "openai", "google", "mistral", "meta"]) expect(provider(maker).path, maker).toBeTruthy();
    expect(agentMaker("nexus")).toBe("nexus");
  });

  it("draws OpenCode and Grok with their own marks, in light and dark, not a letter or xAI's", () => {
    for (const agent of ["opencode", "grok"]) {
      const mark = AGENT_BRAND_MARKS[agentMaker(agent)];
      expect(mark, agent).toBeDefined();
      for (const layer of mark!.layers) expect([layer.d, layer.light, layer.dark].every(Boolean), agent).toBe(true);
    }
    expect(AGENT_BRAND_MARKS.opencode!.layers.map((layer) => layer.dark)).toEqual(["#4B4B4B", "#EEEEEE"]);
    expect(AGENT_BRAND_MARKS[agentMaker("grok")]).not.toBe(AGENT_BRAND_MARKS.xai);
    expect(providerOf("grok-4")).toBe("xai");
  });

  it("names the provider of an id or a bare family name, as Nexus UI does", () => {
    expect(providerOf("anthropic/claude-sonnet-5.5")).toBe("anthropic");
    expect(providerOf("claude-haiku-5-5")).toBe("anthropic");
    expect(providerOf("gpt-5")).toBe("openai");
    expect(providerOf("nexus/auto")).toBe("nexus");
    expect(providerOf("kimi-k3")).toBe("moonshot");
  });

  it("draws a mark for every catalog maker the phone showed as a letter", () => {
    for (const id of ["moonshot", "zai", "nvidia", "xai", "reflection", "thinkingmachines", "inclusionai", "typesafe"]) {
      expect(provider(id).path, id).toMatch(/^m/i);
    }
    expect(provider("zai").name).toBe("Z.ai");
    expect(provider("nvidia").name).toBe("NVIDIA");
    expect(provider("reflection").name).toBe("Reflection AI");
  });

  it("draws a known provider's mark, a chip for the rest, and orders them as Nexus UI lists them", () => {
    expect(provider("anthropic")).toMatchObject({ name: "Anthropic", hex: "D97757" });
    expect(provider("openai")).toMatchObject({ name: "OpenAI", path: expect.stringMatching(/^M/) });
    expect(provider("openai").hex).toBeUndefined();
    expect(provider("acme")).toEqual({ id: "acme", name: "Acme" });
    expect(providerRank("anthropic")).toBeLessThan(providerRank("openai"));
    expect(providerRank("acme")).toBeGreaterThan(providerRank("qwen"));
  });
});
