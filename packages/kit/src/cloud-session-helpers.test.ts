import { describe, expect, it } from "vitest";
import type { CloudHistoryEvent } from "./api";
import { cloudEventsToOpened, mergeCloudHistoryEvents } from "./cloud-session-helpers";

const event = (seq: number, body: string | null): CloudHistoryEvent => ({ seq, at: 1_800_000_000_000 + seq, body });
const kinds = (events: readonly CloudHistoryEvent[]) => {
  const { opened, omitted, unreadable } = cloudEventsToOpened(events);
  return { kinds: opened.map((entry) => entry.state === "open" && entry.event.kind), omitted, unreadable };
};

describe("cloudEventsToOpened", () => {
  it("reads a page again the same after each merge, with the same counts", () => {
    let page = [event(1, '{"kind":"user","text":"hi"}'), event(2, null), event(3, "not json"), event(4, '{"no":"kind"}')];
    const first = kinds(page);
    expect(first).toEqual({ kinds: ["user"], omitted: 1, unreadable: 2 });
    expect(kinds(page)).toEqual(first);
    page = mergeCloudHistoryEvents(page, [event(5, '{"kind":"text","text":"done"}')]);
    expect(kinds(page)).toEqual({ kinds: ["user", "text"], omitted: 1, unreadable: 2 });
  });

  it("reads a later copy of an event, which replaces the earlier one", () => {
    const page = [event(1, '{"kind":"text","text":"first"}')];
    expect(cloudEventsToOpened(page).opened[0]).toMatchObject({ event: { text: "first" } });
    const merged = mergeCloudHistoryEvents(page, [event(1, '{"kind":"text","text":"second"}')]);
    expect(cloudEventsToOpened(merged).opened[0]).toMatchObject({ event: { text: "second" } });
  });

  it("names the thread each call asks for", () => {
    const page = [event(1, '{"kind":"user","text":"hi"}')];
    expect(cloudEventsToOpened(page, { threadId: "a" }).opened[0]).toMatchObject({ thread: { localId: "a" } });
    expect(cloudEventsToOpened(page, { threadId: "b" }).opened[0]).toMatchObject({ thread: { localId: "b" } });
  });
});
