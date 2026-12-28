// Plays crates/nexus-session-types/fixtures/reply-reveal.json, which the Rust rules play too.
import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { DEFAULT_REPLY_STREAMING, REPLY_STREAMING, REPLY_STREAMING_KEY, Reveal, parseReplyStreaming, type ReplyStreaming } from "./reply-reveal";

type View = [string, number | null];
type Step = { at: number; add?: string; text?: string; end?: boolean } & Record<ReplyStreaming, View>;
type ModeStep = { at: number; mode: ReplyStreaming; add: string; shows: View };

const fixture = JSON.parse(
  readFileSync(new URL("../../../../crates/nexus-session-types/fixtures/reply-reveal.json", import.meta.url), "utf8"),
) as {
  setting: { key: string; default: string; ids: string[]; unknown: string[] };
  cases: { name: string; steps: Step[] }[];
  modeChange: { steps: ModeStep[] };
};

for (const mode of REPLY_STREAMING) {
  for (const { name, steps } of fixture.cases) {
    it(`${mode}: ${name}`, () => {
      const reveal = new Reveal();
      let text = "";
      for (const step of steps) {
        text = (step.text ?? text) + (step.add ?? "");
        if (step.add !== undefined || step.text !== undefined) reveal.push(mode, text, step.at);
        if (step.end) reveal.end(step.at);
        const shown = reveal.view(step.at);
        expect([shown.text, shown.wakeAt], `at ${step.at} ms`).toEqual(step[mode]);
      }
    });
  }
}

it("applies a mode change to the next text", () => {
  const reveal = new Reveal();
  let text = "";
  for (const { at, mode, add, shows } of fixture.modeChange.steps) {
    reveal.push(mode, (text += add), at);
    const shown = reveal.view(at);
    expect([shown.text, shown.wakeAt], `at ${at} ms`).toEqual(shows);
  }
});

it("reads the setting back", () => {
  expect([REPLY_STREAMING_KEY, DEFAULT_REPLY_STREAMING, [...REPLY_STREAMING]]).toEqual([fixture.setting.key, fixture.setting.default, fixture.setting.ids]);
  for (const id of fixture.setting.unknown) expect(parseReplyStreaming(id)).toBeUndefined();
});
