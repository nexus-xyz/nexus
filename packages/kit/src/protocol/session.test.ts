/** Plays the session fixtures that the Rust view model plays (`crates/nexus-view-models/tests/session.rs`). */

import { describe, expect, test } from "vitest";

import streaming from "../../../../crates/nexus-view-models/fixtures/session/streaming.json";
import settings from "../../../../crates/nexus-view-models/fixtures/session/settings.json";
import words from "../../../../crates/nexus-view-models/fixtures/session/words.json";
import { parseReplyStreaming } from "./reply-reveal";
import { type Draft, eventNote, type SessionInput, sessionSettings, sessionStatus, SessionView, type StoredEvent } from "./session";

interface Step {
  at: number;
  partials?: Draft[];
  events?: StoredEvent["event"][];
  stop?: boolean;
  expect: { drafts: Draft[]; wakeAt: number | null };
}

describe("replies that stream show by the person's choice", () => {
  for (const { name, mode, steps } of streaming.cases) {
    test(name, () => {
      const view = new SessionView();
      const events: StoredEvent[] = [];
      let partials: Draft[] = [];
      for (const step of steps as Step[]) {
        for (const event of step.events ?? []) events.push({ seq: events.length + 1, event });
        partials = step.partials ?? partials;
        if (step.partials || step.events) view.update({ events, partials, prompts: 0 }, parseReplyStreaming(mode)!, step.at);
        if (step.stop) view.stop(step.at);
        expect(view.streaming(step.at), `at ${step.at}`).toEqual(step.expect);
      }
    });
  }
});

describe("a session's state in words", () => {
  for (const { name, expect: wanted, ...given } of words.status) {
    test(name, () => {
      const input = { events: [], partials: [], prompts: 0, ...given } as SessionInput;
      expect(sessionStatus(input) ?? null).toEqual(wanted);
    });
  }
});

describe("a session's settings", () => {
  for (const { name, row, expect: wanted } of settings.cases) {
    test(name, () => {
      expect(sessionSettings(row)).toEqual(wanted);
    });
  }
});

describe("an event that cannot show leaves a note", () => {
  for (const { name, event, note } of words.events) {
    test(name, () => {
      expect(eventNote(event, (kind) => kind !== "hologram") ?? null).toBe(note);
    });
  }
});
