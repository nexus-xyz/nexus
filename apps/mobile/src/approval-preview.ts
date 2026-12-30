/**
 * What an approval card shows before you answer, as the desktop's approval card shows it (`Permission.tsx`): the
 * request in one line, then what it would do: a command in a code box, an edit or a write as its diff, a plan as its
 * text. Any other tool falls back to its input. The body is always whole: a long one folds, and Allow waits until it
 * is open. A request that did not reach the phone whole can't be allowed here. Pure: no React Native, so vitest runs it.
 */
import { CUT_MARK } from "@nexus/kit";
import { diffRows, firstLine, summarize, verbFor, type DiffRow } from "./code-timeline";
import { showHidden } from "./hidden-chars";

export type PreviewBody =
  | { kind: "command"; text: string }
  | { kind: "diff"; rows: DiffRow[] }
  | { kind: "plan"; text: string }
  | { kind: "input"; text: string };

export interface ApprovalPreview {
  /** "Wants to run", "Wants to edit", or the tool's own name. */
  verb: string;
  /** The command, path or URL the request acts on; mono when `code`. */
  detail: string;
  code: boolean;
  /** "+24 −9", "12 lines". */
  extra?: string;
  body?: PreviewBody;
  /** A compact command can show its folder separately. */
  folder?: string;
  /** The answers the card offers. A plan has no "always": approving it starts the work. */
  choices: { allow: string; deny: string; always: string | null };
  /** Why the phone can't show all of it, so the card offers only Deny: no input came, or it came cut short. */
  withheld?: "missing" | "cut";
}

const PLAN_TOOL = "ExitPlanMode";
/** The rows a folded body shows. A body longer than this folds, and Allow waits until it is open. */
export const FOLDED_ROWS = 8;
/** Monospace characters in one row at a narrow phone's width: a longer line wraps onto more rows. */
const ROW_CHARS = 36;

/** The rows `body` takes once its long lines wrap, counted for the narrowest phone so it never shows less than it says. */
export function bodyRows(body: PreviewBody): number {
  const lines = body.kind === "diff" ? body.rows.map((row) => `${row.sign} ${row.text}`) : body.text.split("\n");
  return lines.reduce((rows, line) => rows + Math.max(1, Math.ceil(line.length / ROW_CHARS)), 0);
}

/** Whether the card folds `body`: it would take more than [`FOLDED_ROWS`]. */
export function folds(body: PreviewBody | undefined): boolean {
  return !!body && bodyRows(body) > FOLDED_ROWS;
}

/**
 * Whether Allow can be pressed: the phone has the whole request, and all of it is in view. A folded body must be
 * opened first, as the desktop shows Allow only once the whole request was in view.
 */
export function canAllow(preview: ApprovalPreview, open: boolean): boolean {
  return !preview.withheld && (open || !folds(preview.body));
}

/** What the card says in place of a request it can't show whole. Deny still works; Allow waits for the computer. */
export function withheldText(withheld: "missing" | "cut"): string {
  return withheld === "cut"
    ? "This request was shortened before it reached your phone, so you can't allow it here. Open Nexus on your computer to read all of it, or deny it."
    : "Your phone didn't receive this request's details, which happens when it is too large to send. You can't allow it here. Open Nexus on your computer to read it, or deny it.";
}

/** Whether any string in `value` ends with the mark a snapshot puts on input it cut to fit (the kit's `CUT_MARK`). */
function wasCut(value: unknown): boolean {
  if (typeof value === "string") return value.endsWith(CUT_MARK);
  if (Array.isArray(value)) return value.some(wasCut);
  return !!value && typeof value === "object" && Object.values(value).some(wasCut);
}

const COMMAND_FIELDS = new Set(["command", "cmd", "Command", "CommandLine"]);
const FOLDER_FIELDS = ["cwd", "workdir", "working_directory"];

// Match the Desktop command formatter. The shared fixture checks both versions.
function compactCommand(agent: string | undefined, tool: string, input: Record<string, unknown>): { command: string; folder?: string } | undefined {
  const folders = FOLDER_FIELDS.filter((key) => Object.hasOwn(input, key)).map((key) => input[key]);
  const folder = folders[0];
  if (folders.length && (typeof folder !== "string" || folders.length > 2 || folders.some((value) => value !== folder))) return;
  const fields = Object.entries(input).filter(([key, value]) => !(
    FOLDER_FIELDS.includes(key) || key === "description" || key === "timeout"
    || (agent === "claude" && tool === "Bash" && key === "run_in_background")
    || (agent === "codex" && (
      key === "timeout_ms" || key === "yield_time_ms" || key === "max_output_tokens" || key === "justification"
      || (key === "environmentId" && value === "local")
    ))
  ));
  if (fields.length !== 1) return;
  const [key, command] = fields[0]!;
  if (COMMAND_FIELDS.has(key) && typeof command === "string") {
    return { command, folder: typeof folder === "string" ? folder : undefined };
  }
}

/** The preview, with the hidden characters of everything it shows written out. */
export function approvalPreview(tool: string, raw: unknown, agent?: string): ApprovalPreview {
  const preview = previewOf(tool, raw, agent);
  const withheld = raw === undefined || raw === null ? "missing" : wasCut(raw) ? "cut" : undefined;
  return {
    ...preview,
    ...(withheld ? { withheld } : {}),
    verb: showHidden(preview.verb),
    detail: showHidden(preview.detail),
    ...(preview.folder === undefined ? {} : { folder: showHidden(preview.folder) }),
    ...(preview.body ? { body: shownBody(preview.body) } : {}),
  };
}

function shownBody(body: PreviewBody): PreviewBody {
  if (body.kind === "diff") return { ...body, rows: body.rows.map((row) => ({ ...row, text: showHidden(row.text) })) };
  return { ...body, text: showHidden(body.text) };
}

function previewOf(tool: string, raw: unknown, agent?: string): ApprovalPreview {
  const input = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  const text = (key: string) => (typeof input[key] === "string" ? (input[key] as string) : "");
  if (tool === PLAN_TOOL) {
    return { verb: "Ready to build", detail: "", code: false, body: text("plan").trim() ? { kind: "plan", text: text("plan") } : undefined, choices: { allow: "Implement", deny: "Keep planning", always: null } };
  }
  const summary = summarize(tool, raw);
  const head = { verb: verbFor(summary.verb, "asking"), detail: summary.detail, code: summary.code, ...(summary.extra ? { extra: summary.extra } : {}) };
  const choices = { allow: "Allow once", deny: "Deny", always: "Always allow" };
  switch (tool) {
    case "Bash":
    case "exec_command": {
      const compact = compactCommand(agent, tool, input);
      if (compact) {
        const { command, folder } = compact;
        return { ...head, detail: firstLine(command, 80), folder, body: { kind: "command", text: command }, choices };
      }
      const exact = JSON.stringify(raw ?? {}, null, 2);
      return { ...head, body: exact === "{}" ? undefined : { kind: "input", text: exact }, choices };
    }
    case "Edit":
      return { ...head, body: { kind: "diff", rows: diffRows(text("old_string"), text("new_string")) }, choices };
    case "Write":
      return { ...head, body: { kind: "diff", rows: diffRows("", text("content")) }, choices };
    case "MultiEdit": {
      const edits = Array.isArray(input.edits) ? (input.edits as Record<string, unknown>[]) : [];
      const rows = edits.flatMap((edit) => diffRows(typeof edit.old_string === "string" ? edit.old_string : "", typeof edit.new_string === "string" ? edit.new_string : ""));
      return { ...head, body: { kind: "diff", rows }, choices };
    }
  }
  const json = JSON.stringify(raw ?? {}, null, 2);
  return { ...head, ...(json === "{}" ? {} : { body: { kind: "input", text: json } }), choices };
}
