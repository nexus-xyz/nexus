/**
 * How a transcript's steps fold. The tool calls and thoughts between two answers share a card, whose header says what
 * they did ("Explored 6 files, ran 2 commands"). In a card, four or more routine steps beside a step that matters fold
 * into one row. A long card shows its last parts, and offers the earlier ones. The TypeScript copy of
 * `crates/nexus-view-models/src/steps.rs`; both play `crates/nexus-view-models/fixtures/transcript/steps.json`. Change
 * the rules there and here together.
 */

import { toolKind } from "./tool-words";

/** One row of a transcript, as the folds read it. */
export type TranscriptRow =
  | { kind: "thought" }
  /** `marked`: it stays in view, because it waits for the person, they denied it, or its result holds images. */
  | { kind: "call"; tool: string; failed?: boolean; marked?: boolean }
  /**
   * A message of the person or of another session. It ends a run of steps, but not the agent's work: a message sent
   * while a call runs lands after that call.
   */
  | { kind: "message" }
  /** Any other row: an answer, a turn's end, a note, or a call that has a card of its own. */
  | { kind: "other" };

/** Routine steps in one row of a card. */
export interface Fold {
  kind: "fold";
  rows: number[];
  label: string;
  /** "6 steps · 1 failed", beside its label. */
  facts: string;
}

/** Two steps or more under one header. */
export interface Card {
  kind: "card";
  rows: number[];
  /** What the steps did: "Explored 6 files, ran 2 commands". */
  label: string;
  /** How many of the steps failed. The header says "2 failed" when any did. */
  failed: number;
  parts: (number | Fold)[];
  /** How many first parts an open card leaves out until the person asks for them, and the steps in them. */
  earlier?: { parts: number; steps: number };
}

type Step = Extract<TranscriptRow, { kind: "thought" | "call" }>;

/** A shorter stretch of routine steps beside a step that matters shows its steps as rows of their own. */
const FOLD_MIN = 4;
/** How many parts an open card shows. */
const CARD_PARTS = 40;

/**
 * Whether a call takes no row. `ToolSearch` loads another tool's definition, and that tool's own call shows. A question
 * shows as the question. Waiting on a subsession and messaging one show in the subsession's card.
 */
export function hiddenTool(name: string): boolean {
  if (name === "ToolSearch" || name === "AskUserQuestion") return true;
  const own = name.replace(/^mcp__nexus_app__/, "");
  return own === "wait_sessions" || own === "message_session";
}

/**
 * What a transcript shows, in order: cards, and rows of their own by their place in `rows`. A call that shows nothing
 * is in none. Which cards are open is the view's own; they start closed.
 */
export function transcriptEntries(rows: readonly TranscriptRow[]): (number | Card)[] {
  const step = (at: number): Step | undefined => {
    const row = rows[at];
    return row?.kind === "thought" || row?.kind === "call" ? row : undefined;
  };
  // The last row of the agent's work. A run that reaches it is still going on.
  let tail = rows.length - 1;
  while (rows[tail]?.kind === "message") tail--;

  const out: (number | Card)[] = [];
  let at = 0;
  while (at < rows.length) {
    const run: [number, Step][] = [];
    const start = at;
    for (let next = step(at); next; next = step(++at)) {
      if (next.kind === "thought" || !hiddenTool(next.tool)) run.push([at, next]);
    }
    if (at > start) foldRun(run, tail < at, out);
    else out.push(at++);
  }
  return out;
}

/** The entries of one run of steps. `live`: the agent's work ends with it. */
function foldRun(run: readonly [number, Step][], live: boolean, out: (number | Card)[]): void {
  let calls: [number, Step][] = [];
  const flush = (last: boolean) => {
    if (calls.length > 1) out.push(card(calls, live && last));
    else out.push(...calls.map(([at]) => at));
    calls = [];
  };
  for (const [at, step] of run) {
    const kind = step.kind === "call" ? toolKind(step.tool) : undefined;
    if (kind === "plan" || kind === "agent") {
      flush(false);
      out.push(at);
    } else calls.push([at, step]);
  }
  flush(true);
}

function card(steps: readonly [number, Step][], live: boolean): Card {
  const parts: (number | Fold)[] = [];
  let routine: [number, Step][] = [];
  const flush = () => {
    if (routine.length >= FOLD_MIN) parts.push(fold(routine));
    else parts.push(...routine.map(([at]) => at));
    routine = [];
  };
  if (steps.some(([, step]) => important(step))) {
    steps.forEach(([at, step], index) => {
      const running = live && index === steps.length - 1 && step.kind === "call";
      if (important(step) || running) {
        flush();
        parts.push(at);
      } else routine.push([at, step]);
    });
    flush();
  } else parts.push(...steps.map(([at]) => at));

  const early = parts.slice(0, Math.max(0, parts.length - CARD_PARTS));
  const hidden = early.reduce<number>((sum, part) => sum + (typeof part === "number" ? 1 : part.rows.length), 0);
  return {
    kind: "card",
    rows: steps.map(([at]) => at),
    label: stepsLabel(steps.map(([, step]) => step)),
    failed: failures(steps),
    parts,
    ...(early.length > 0 && { earlier: { parts: early.length, steps: hidden } }),
  };
}

function fold(steps: readonly [number, Step][]): Fold {
  const failed = failures(steps);
  return {
    kind: "fold",
    rows: steps.map(([at]) => at),
    label: stepsLabel(steps.map(([, step]) => step)),
    facts: `${steps.length === 1 ? "1 step" : `${steps.length} steps`}${failed > 0 ? ` · ${failed} failed` : ""}`,
  };
}

/** A step that shows as its own row, never folded away. */
function important(step: Step): boolean {
  return step.kind === "call" && (step.marked === true || ["plan", "edit", "write", "agent"].includes(toolKind(step.tool)));
}

function failures(steps: readonly [number, Step][]): number {
  return steps.filter(([, step]) => step.kind === "call" && step.failed).length;
}

/** What a group of steps did, for one and for many. */
const PHRASES = {
  explore: ["explored a file", "explored # files"],
  command: ["ran a command", "ran # commands"],
  edit: ["edited a file", "edited # files"],
  write: ["wrote a file", "wrote # files"],
  search: ["searched once", "searched # times"],
  fetch: ["fetched a page", "fetched # pages"],
  web: ["searched the web", "searched the web # times"],
  todo: ["updated the plan", "updated the plan # times"],
  tool: ["used a tool", "used # tools"],
} as const;

function groupOf(tool: string): keyof typeof PHRASES {
  if (tool === "WebFetch") return "fetch";
  const kind = toolKind(tool);
  switch (kind) {
    case "read":
      return "explore";
    case "find":
      return "search";
    case "command":
    case "edit":
    case "write":
    case "search":
    case "web":
    case "todo":
      return kind;
    default:
      return "tool";
  }
}

/**
 * "Explored 6 files, ran 2 commands". Exploring leads, then each other kind in the order it first came. Searches beside
 * a read are part of exploring. Thinking alone is "Thought".
 */
function stepsLabel(steps: readonly Step[]): string {
  const counts = new Map<keyof typeof PHRASES, number>();
  for (const step of steps) {
    if (step.kind !== "call") continue;
    const group = groupOf(step.tool);
    counts.set(group, (counts.get(group) ?? 0) + 1);
  }
  if (counts.size === 0) return "Thought";
  if (counts.has("explore")) counts.delete("search");
  const text = [...counts]
    .sort(([a], [b]) => Number(b === "explore") - Number(a === "explore"))
    .map(([group, count]) => PHRASES[group][count === 1 ? 0 : 1].replace("#", String(count)))
    .join(", ");
  return text[0]!.toUpperCase() + text.slice(1);
}

/** A thought's line, by the milliseconds it took: "Thought for 14 s" from a second on, else "Thought". */
export function thoughtLabel(ms = 0): string {
  if (ms < 1000) return "Thought";
  const seconds = Math.round(ms / 1000);
  return seconds < 60 ? `Thought for ${seconds} s` : `Thought for ${Math.floor(seconds / 60)} min ${seconds % 60} s`;
}

/** The button for a card's earlier steps: "Show 12 earlier steps". */
export function earlierLabel(steps: number): string {
  return steps === 1 ? "Show 1 earlier step" : `Show ${steps} earlier steps`;
}
