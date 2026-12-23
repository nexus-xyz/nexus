// Plays the view models' transcript fixtures, as crates/nexus-view-models/tests/transcript.rs does.
import { describe, expect, it } from "vitest";

import stepsFile from "../../../../crates/nexus-view-models/fixtures/transcript/steps.json";
import toolsFile from "../../../../crates/nexus-view-models/fixtures/transcript/tools.json";
import { earlierLabel, thoughtLabel, transcriptEntries, type TranscriptRow } from "./steps";
import { answeredLabel, mcpTool, toolAsk, toolAskLine, toolDone, toolKind, toolNow, toolTarget, toolVerb } from "./tool-words";

describe("the words of a tool call", () => {
  for (const { name, tool, input, expect: wanted } of toolsFile.tools) {
    it(name, () => {
      const app = mcpTool(tool)?.app;
      expect({
        kind: toolKind(tool),
        verb: toolVerb(tool),
        done: toolDone(tool),
        now: toolNow(tool),
        ask: toolAsk(tool),
        askLine: toolAskLine(tool),
        ...(input !== undefined && { target: toolTarget(input) }),
        ...(app !== undefined && { app }),
      }).toEqual(wanted);
    });
  }
});

describe("an answered request says its answer", () => {
  for (const { tool, answer, moved, expect: wanted } of toolsFile.answers) {
    it(`${tool}: ${wanted}`, () => expect(answeredLabel(tool, answer, moved)).toBe(wanted));
  }
});

type FixtureRow = string | { tool: string; failed?: boolean; marked?: boolean };

const row = (row: FixtureRow): TranscriptRow =>
  row === "thought" || row === "message" || row === "other"
    ? { kind: row }
    : { kind: "call", ...(typeof row === "string" ? { tool: row } : row) };

describe("steps fold into cards", () => {
  for (const { name, rows, expect: wanted } of stepsFile.cases) {
    it(name, () => {
      const shown = transcriptEntries((rows as FixtureRow[]).map(row)).map((entry) => {
        if (typeof entry === "number") return entry;
        const { kind: _, rows, failed, parts, ...rest } = entry;
        return {
          card: rows,
          ...rest,
          ...(failed > 0 && { failed }),
          parts: parts.map((part) => (typeof part === "number" ? part : { fold: part.rows, label: part.label, facts: part.facts })),
        };
      });
      expect(shown).toEqual(wanted);
    });
  }
});

describe("the words around the steps", () => {
  for (const { ms, expect: wanted } of stepsFile.thoughts) it(`${ms}: ${wanted}`, () => expect(thoughtLabel(ms)).toBe(wanted));
  for (const { steps, expect: wanted } of stepsFile.earlier) it(wanted, () => expect(earlierLabel(steps)).toBe(wanted));
});
