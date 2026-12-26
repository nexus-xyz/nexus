/**
 * "Show replies" (Settings › Appearance): how much of a streamed reply shows while the agent writes it. The phone's
 * copy of `crates/nexus-session-types/src/reply_reveal.rs` and `reply_paragraphs.rs`; both play
 * `crates/nexus-session-types/fixtures/reply-reveal.json`. Change the rules there and here together.
 *
 * The paragraph boundaries follow T3 Code's `apps/server/src/orchestration-v2/assistantStreaming.ts`
 * (github.com/pingdotgg/t3code), rewritten here.
 */

export const REPLY_STREAMING_KEY = "replyStreaming";
/** Held text shows after this long without new text in its message. */
export const IDLE_FLUSH_MS = 800;
/** Paragraph mode shows new text at most this often per message. */
export const PARAGRAPH_EVERY_MS = 400;

/** A paragraph, list item or code block at a time; nothing until the reply is done; each piece as it arrives. */
export const REPLY_STREAMING = ["paragraph", "whole", "word"] as const;
export type ReplyStreaming = (typeof REPLY_STREAMING)[number];
export const DEFAULT_REPLY_STREAMING: ReplyStreaming = "paragraph";

/** The mode of a stored id; anything else is undefined. */
export function parseReplyStreaming(id: string): ReplyStreaming | undefined {
  return REPLY_STREAMING.find((mode) => mode === id);
}

export interface Shown {
  text: string;
  /** When more shows without new text, in ms. Null: nothing waits on a clock. */
  wakeAt: number | null;
}

/** One streamed message: its text so far, and how much of it shows. Times are ms on any clock that only moves forward. */
export class Reveal {
  private text = "";
  private shown = "";
  /** When text last showed (paragraph mode's pace). */
  private shownAt: number | null = null;
  /** When held text shows on its own. Null: it waits for the message's end. */
  private due: number | null = null;
  private paragraphs = new Paragraphs();

  /** The message's text so far is `text`. A `mode` changed since the last call applies from here. */
  push(mode: ReplyStreaming, text: string, now: number): void {
    if (this.due !== null && this.due <= now && this.text !== this.shown) this.showAll(this.due);
    // The agent rewrote its text: read it again from the start.
    if (!text.startsWith(this.text)) this.paragraphs = new Paragraphs();
    this.text = text;
    if (mode === "word") return this.showAll(now);
    if (mode === "whole") {
      this.due = null;
      return;
    }
    this.due = now + IDLE_FLUSH_MS;
    if (this.shownAt !== null && now - this.shownAt < PARAGRAPH_EVERY_MS) return;
    this.paragraphs.advance(text);
    const ready = text.slice(0, this.paragraphs.ready(text) ?? 0);
    // An idle flush may already show more than the next boundary: never take text back. A rewrite is no prefix and
    // replaces what shows.
    if (this.shown.startsWith(ready)) return;
    this.shown = ready;
    this.shownAt = now;
  }

  /** No more text comes: the turn ended, the person stopped it, or it failed. All of it shows. */
  end(now: number): void {
    this.showAll(now);
  }

  /** What shows at `now`, and when to look again. */
  view(now: number): Shown {
    if (this.due === null || this.text === this.shown) return { text: this.shown, wakeAt: null };
    return this.due <= now ? { text: this.text, wakeAt: null } : { text: this.shown, wakeAt: this.due };
  }

  private showAll(at: number): void {
    this.shown = this.text;
    this.shownAt = at;
    this.due = null;
  }
}

interface Fence {
  marker: string;
  length: number;
  indent: number;
  /** For a fence opened on a list item's line: the column its content must keep. 0: none. */
  minIndent: number;
}

/** What is known of a message's complete lines. */
class Paragraphs {
  private read = 0;
  private lineStart = 0;
  private fence: Fence | null = null;
  private boundary: number | null = null;
  /** The last complete line is a heading or a bold title with nothing under it yet. */
  private titleWaits = false;

  /** Reads the complete lines of `text` past what was read (`text` extends what was read before). */
  advance(text: string): void {
    let newline = text.indexOf("\n", Math.max(this.read, this.lineStart));
    while (newline >= 0) {
      this.line(text.slice(this.lineStart, newline).replace(/[ \t\r]+$/, ""), newline);
      this.lineStart = newline + 1;
      newline = text.indexOf("\n", this.lineStart);
    }
    this.read = text.length;
  }

  /** Where the text can be cut now: the last boundary, or the start of a list item being written. */
  ready(text: string): number | null {
    if (!this.fence && this.lineStart > 0 && !this.titleWaits && PARTIAL_LIST_ITEM.test(text.slice(this.lineStart))) return this.lineStart;
    return this.boundary;
  }

  private line(line: string, newline: number): void {
    const first = this.lineStart === 0;
    // A fence opened on a list item ends with the item.
    if (this.fence && this.fence.minIndent > 0 && line && skipIndent(line, 0, 0).column < this.fence.minIndent) this.fence = null;
    if (!this.fence && !first && !this.titleWaits && LIST_ITEM.test(line)) this.boundary = this.lineStart;
    const fence = fenceOf(line);
    if (fence) {
      const open = this.fence;
      if (!open) {
        this.fence = { marker: fence.marker, length: fence.length, indent: fence.indent, minIndent: 0 };
        this.titleWaits = false;
      } else if (fence.marker === open.marker && fence.length >= open.length && fence.indent <= open.indent + 3 && fence.bare) {
        // CommonMark: a closing fence uses the same character, is at least as long, sits at most three columns deeper
        // and carries no info string.
        this.fence = null;
        this.boundary = newline + 1;
      }
      return;
    }
    if (this.fence) return;
    const inItem = listItemFence(line);
    if (inItem) {
      this.fence = inItem;
      this.titleWaits = false;
    } else if (!line && !first) {
      if (!this.titleWaits) this.boundary = newline + 1;
    } else {
      if (!first && !this.titleWaits && HEADING.test(line)) this.boundary = this.lineStart;
      this.titleWaits = sectionTitle(line);
    }
  }
}

const LIST_MARKER = /^(?:[-*+]|[0-9]{1,9}[.)])/;
/** A complete line that starts a list item. */
const LIST_ITEM = /^[ \t]*(?:[-*+]|[0-9]{1,9}[.)])[ \t]/;
/** An incomplete line that already reads as a list item: a marker, a space, and some text. */
const PARTIAL_LIST_ITEM = /^[ \t]*(?:[-*+]|[0-9]{1,9}[.)])[ \t][ \t\r]*[^ \t\r]/;
const HEADING = /^#{1,6}(?:[ \t]|$)/;

/** Past the spaces and tabs from `at`, at column `column`: tabs stop every four. */
function skipIndent(line: string, at: number, column: number): { at: number; column: number } {
  for (; line[at] === " " || line[at] === "\t"; at++) column += line[at] === " " ? 1 : 4 - (column % 4);
  return { at, column };
}

/** A code fence line. A backtick fence's info string has no backtick, so "```npm test``` runs" is inline code. */
function fenceOf(line: string): { marker: string; length: number; indent: number; bare: boolean } | null {
  const { at, column } = skipIndent(line, 0, 0);
  const run = /^(?:`{3,}|~{3,})/.exec(line.slice(at))?.[0];
  if (!run) return null;
  const after = line.slice(at + run.length);
  if (run[0] === "`" && after.includes("`")) return null;
  return { marker: run[0]!, length: run.length, indent: column, bare: !after };
}

/** A fence opened after list markers ("- ```", "1. - ~~~"). */
function listItemFence(line: string): Fence | null {
  let { at, column } = skipIndent(line, 0, 0);
  let matched = false;
  for (let marker = LIST_MARKER.exec(line.slice(at))?.[0]; marker; marker = LIST_MARKER.exec(line.slice(at))?.[0]) {
    const afterMarker = column + marker.length;
    ({ at, column } = skipIndent(line, at + marker.length, afterMarker));
    if (column === afterMarker || column - afterMarker > 4) return null;
    matched = true;
  }
  const fence = matched ? fenceOf(line.slice(at)) : null;
  return fence && { marker: fence.marker, length: fence.length, indent: column, minIndent: column };
}

/** A line that titles what follows: a heading (up to three spaces in), or a line that is all bold, colon optional. */
function sectionTitle(line: string): boolean {
  const rest = line.replace(/^ {0,3}/, "");
  if (HEADING.test(rest)) return true;
  const inner = /^\*\*(.+)\*\*:?$/.exec(rest)?.[1];
  return inner !== undefined && !inner.includes("**") && !inner.endsWith("*");
}
