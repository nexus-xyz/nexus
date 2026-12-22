import { describe, expect, it } from "vitest";
import { closeStep, type BotView } from "./bot-view";

describe("closeStep", () => {
  it("leaves the New bot form first, then a chat, else Bots", () => {
    expect(closeStep({ kind: "new" })).toBe("new");
    expect(closeStep({ kind: "chat", id: "bot_1", composer: true })).toBe("chat");
    const others: BotView[] = [{ kind: "loading" }, { kind: "off" }, { kind: "list", failed: false }, { kind: "list", failed: true }];
    expect(others.map(closeStep)).toEqual(["back", "back", "back", "back"]);
  });

  it("leaves a profile for where it was opened", () => {
    expect(closeStep({ kind: "profile", id: "bot_1", from: "chat" })).toBe("profile");
    expect(closeStep({ kind: "profile", id: "bot_1", from: "list" })).toBe("profile");
  });
});
