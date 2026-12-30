import { describe, expect, it } from "vitest";
import { DISCOVER_IDEAS, DISCOVER_NEWS, ideasFor, seenNewsOf, unseenNews } from "./agent-discover";

// Discover's static words (A15): the ideas, what each connector unlocks, and the dot on What's new.

describe("Discover's static lists", () => {
  it("has about seven ideas, each with its own id and a line Nexus can take as it is", () => {
    expect(DISCOVER_IDEAS.length).toBe(7);
    expect(new Set(DISCOVER_IDEAS.map((idea) => idea.id)).size).toBe(DISCOVER_IDEAS.length);
    for (const idea of DISCOVER_IDEAS) {
      expect(idea.title.length).toBeLessThanOrEqual(24);
      expect(idea.line.trim()).toBe(idea.line);
      // A line starts no command: it reads as the person's own words.
      expect(idea.line).not.toMatch(/^[!/]/);
    }
  });


  it("keeps each What's new id unique", () => {
    expect(new Set(DISCOVER_NEWS.map((item) => item.id)).size).toBe(DISCOVER_NEWS.length);
  });
});

describe("the ideas Nexus can answer here", () => {
  const ids = (catalog?: Parameters<typeof ideasFor>[0]) => ideasFor(catalog).map((idea) => idea.id);
  const free = ["draft-reply", "my-spend", "what-it-knows"];

  it("keeps an idea only where its connector is offered and available to the person", () => {
    expect(ids([{ name: "linear", offered: true, usable: true }, { name: "google-calendar", offered: false, usable: false }])).toEqual(["draft-reply", "my-issues", "my-spend", "what-it-knows"]);
    expect(ids([{ name: "gmail", offered: true, usable: false }, { name: "notion", offered: true, usable: null }])).toEqual(free);
    expect(ids([{ name: "google-calendar", offered: false, usable: true }])).toEqual(free);
  });

  it("keeps only the ideas that need no connector without a catalog", () => {
    expect(ids(undefined)).toEqual(free);
    expect(ids([])).toEqual(free);
  });
});

describe("What's new's dot", () => {
  const news = [
    { id: "a", title: "A", line: "a", action: { kind: "view" as const, view: "chat" as const } },
    { id: "b", title: "B", line: "b", action: { kind: "ask" as const, line: "b" } },
  ];

  it("marks the lines not seen yet, in order", () => {
    expect(unseenNews([], news)).toEqual(["a", "b"]);
    expect(unseenNews(["a"], news)).toEqual(["b"]);
    expect(unseenNews(["a", "b", "gone"], news)).toEqual([]);
  });

  it("reads what the device kept strictly: anything else is nothing seen", () => {
    expect(seenNewsOf(null)).toEqual([]);
    expect(seenNewsOf("not json")).toEqual([]);
    expect(seenNewsOf('{"a":1}')).toEqual([]);
    expect(seenNewsOf('["a", 2, "b"]')).toEqual(["a", "b"]);
  });
});
