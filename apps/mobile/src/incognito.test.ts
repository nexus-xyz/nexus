import { describe, expect, it, vi } from "vitest";
import {
  HISTORY_LIMIT,
  IDLE_MS,
  confirmsLeave,
  createBody,
  idleOver,
  inMemoryOnly,
  incognitoToggle,
  lockReason,
  messageBody,
  type Kept,
} from "./incognito";

const turn = (id: string, role: "user" | "assistant", content: string, status = "complete") => ({ id, role, content, status });

describe("the incognito toggle", () => {
  it("shows only when the organization's setting is present and not off", () => {
    expect(incognitoToggle(undefined)).toBe("hidden");
    expect(incognitoToggle("off")).toBe("hidden");
    expect(incognitoToggle("allowed")).toBe("optional");
    expect(incognitoToggle("required")).toBe("required");
  });
});

describe("an incognito chat's requests", () => {
  it("asks Gateway for an incognito session only when the chat is incognito", () => {
    const base = { model: "nexus/auto", mode: "chat" as const, team: "mobile" };
    expect(createBody(base, false)).toEqual(base);
    expect(createBody(base, true)).toEqual({ ...base, incognito: true });
  });

  it("sends the settled prior turns, oldest first, and no history for a normal chat", () => {
    const prior = [
      turn("m1", "user", "First question"),
      turn("m2", "assistant", "First answer"),
      // A failed turn keeps the screen's ids: Gateway never answered it.
      turn("question-17", "user", "Lost question"),
      turn("answer-17", "assistant", "Network error", "failed"),
      turn("m3", "user", "Second question"),
      turn("m4", "assistant", "Refused", "refused"),
    ];
    const base = { content: "Third question", model: "nexus/auto" };
    expect(messageBody(base, false, prior)).toEqual(base);
    expect(messageBody(base, true, prior).history).toEqual([
      { role: "user", content: "First question" },
      { role: "assistant", content: "First answer" },
      { role: "user", content: "Second question" },
    ]);
  });

  it("sends at most Gateway's limit of turns, keeping the newest", () => {
    const prior = Array.from({ length: HISTORY_LIMIT + 5 }, (_, i) => turn(`m${i}`, i % 2 ? "assistant" : "user", `turn ${i}`));
    const history = messageBody({ content: "next" }, true, prior).history ?? [];
    expect(history).toHaveLength(HISTORY_LIMIT);
    expect(history[0]?.content).toBe("turn 5");
    expect(history.at(-1)?.content).toBe(`turn ${HISTORY_LIMIT + 4}`);
  });
});

describe("an incognito chat on the device", () => {
  it("reads and writes nothing in the store, while a normal chat keeps its draft", () => {
    const store: Kept<string> = { load: vi.fn(() => "kept draft"), save: vi.fn(), remove: vi.fn() };
    const hidden = inMemoryOnly(store, true);
    expect(hidden.load()).toBeUndefined();
    hidden.save("a private question");
    hidden.remove();
    expect(store.load).not.toHaveBeenCalled();
    expect(store.save).not.toHaveBeenCalled();
    expect(store.remove).not.toHaveBeenCalled();

    const normal = inMemoryOnly(store, false);
    normal.save("a normal draft");
    expect(store.save).toHaveBeenCalledWith("a normal draft");
    expect(normal.load()).toBe("kept draft");
  });

  it("ends after 30 minutes with no activity", () => {
    expect(idleOver(0, IDLE_MS - 1)).toBe(false);
    expect(idleOver(0, IDLE_MS)).toBe(true);
  });
});

describe("leaving an incognito chat", () => {
  it("asks first only when the incognito chat has messages", () => {
    expect(confirmsLeave(true, [])).toBe(false);
    expect(confirmsLeave(true, [turn("m1", "user", "hi")])).toBe(true);
    expect(confirmsLeave(false, [turn("m1", "user", "hi")])).toBe(false);
  });
});

describe("the model picker in an incognito chat", () => {
  it("locks only the models the catalog says keep data", () => {
    expect(lockReason(true, { zdr: false })).toBe("The host keeps requests");
    expect(lockReason(true, { zdr: true })).toBeUndefined();
    expect(lockReason(true, {})).toBeUndefined();
    expect(lockReason(false, { zdr: false })).toBeUndefined();
  });
});
