/**
 * What a tool call is called in a transcript: its verb before, while and after it ran, what it was called on, an MCP
 * tool's app and words, and what a request for permission says before and after its answer. The TypeScript copy of
 * `crates/nexus-view-models/src/tool_words.rs`; both play `crates/nexus-view-models/fixtures/transcript/tools.json`.
 * Change the rules there and here together.
 */

const QUESTION = "AskUserQuestion";
const PLAN = "ExitPlanMode";

/** What a call does, for its icon. */
export type ToolKind =
  "command" | "read" | "write" | "edit" | "search" | "find" | "web" | "agent" | "todo" | "plan" | "mcp" | "other";

const KINDS = new Map<string, ToolKind>([
  ["Bash", "command"],
  ["BashOutput", "command"],
  ["KillShell", "command"],
  ["KillBash", "command"],
  ["Read", "read"],
  ["Write", "write"],
  ["Edit", "edit"],
  ["MultiEdit", "edit"],
  ["NotebookEdit", "edit"],
  ["Grep", "search"],
  ["Glob", "find"],
  ["LS", "find"],
  ["WebFetch", "web"],
  ["WebSearch", "web"],
  ["web_search", "web"],
  ["Task", "agent"],
  ["Agent", "agent"],
  ["TodoWrite", "todo"],
  [PLAN, "plan"],
]);

export function toolKind(name: string): ToolKind {
  return KINDS.get(name) ?? (name.startsWith("mcp__") ? "mcp" : "other");
}

const VERBS = new Map([
  ["Bash", "Run"],
  ["Read", "Read"],
  ["Write", "Write"],
  ["Edit", "Edit"],
  ["MultiEdit", "Edit"],
  ["Grep", "Search"],
  ["Glob", "Find files"],
  ["LS", "List"],
  ["WebFetch", "Fetch"],
  ["WebSearch", "Search the web"],
  ["web_search", "Search the web"],
  ["load_skill", "Load skill"],
  ["Task", "Agent"],
  ["Agent", "Agent"],
  ["TodoWrite", "Update the plan"],
  ["write_page", "Write page"],
  ["edit_page", "Edit page"],
  [PLAN, "Plan"],
]);

/** The mark on a title that an agent gave a step, when the title could pass for a tool's name. */
const TITLE = "acp::title::";

/** What a tool does, as a verb. Other tools keep their name. */
export function toolVerb(name: string): string {
  const mcp = mcpTool(name);
  return VERBS.get(name) ?? (mcp ? mcpLabel(mcp) : name.startsWith(TITLE) ? name.slice(TITLE.length) : name);
}

const DONE = new Map([
  ["Bash", "Ran"],
  ["Write", "Wrote"],
  ["Edit", "Edited"],
  ["MultiEdit", "Edited"],
  ["Grep", "Searched"],
  ["Glob", "Found files"],
  ["LS", "Listed"],
  ["WebFetch", "Fetched"],
  ["WebSearch", "Searched the web"],
  ["web_search", "Searched the web"],
  ["load_skill", "Loaded skill"],
  ["TodoWrite", "Updated the plan"],
  ["write_page", "Wrote page"],
  ["edit_page", "Edited page"],
]);

/** What a finished call did: "Ran", "Edited". Other tools keep their name. */
export function toolDone(name: string): string {
  return DONE.get(name) ?? toolVerb(name);
}

const NOW = new Map([
  ["Bash", "Running"],
  ["BashOutput", "Running"],
  ["Read", "Reading"],
  ["NotebookRead", "Reading"],
  ["Edit", "Editing"],
  ["MultiEdit", "Editing"],
  ["NotebookEdit", "Editing"],
  ["Write", "Writing"],
  ["Grep", "Searching"],
  ["Glob", "Searching"],
  ["LS", "Searching"],
  ["WebSearch", "Searching"],
  ["web_search", "Searching"],
  ["load_skill", "Loading skill"],
  ["WebFetch", "Fetching"],
  // A chat's tools. The call is in the log from its start, so an app can say this while the page is written.
  ["write_page", "Writing page"],
  ["edit_page", "Writing page"],
  ["Task", "Starting a sub-agent"],
  ["Agent", "Starting a sub-agent"],
]);

/** What a call that runs now does, for the line that says what the agent is doing. Its target follows. */
export function toolNow(name: string): string {
  return NOW.get(name) ?? "Working";
}

const ASKS = new Map([
  ["Bash", "run a command"],
  ["Edit", "edit a file"],
  ["MultiEdit", "edit a file"],
  ["NotebookEdit", "edit a file"],
  ["Write", "write a file"],
  ["Read", "read a file"],
  ["NotebookRead", "read a file"],
  ["WebFetch", "fetch a page"],
  ["WebSearch", "search the web"],
  ["web_search", "search the web"],
  ["load_skill", "load a skill"],
  [PLAN, "start on its plan"],
  [QUESTION, "ask you a question"],
]);

/** What the agent asks to do, after "wants to": "run a command". */
export function toolAsk(name: string): string {
  const known = ASKS.get(name);
  if (known) return known;
  // The raw server shows unless it is named as the app: a server called `evil-slack` must not read as Slack.
  const mcp = mcpTool(name);
  return `use ${mcp ? `${mcpServerName(mcp)} · ${mcp.tool}` : toolVerb(name)}`;
}

/** What a request's row says the agent asked: "Asked to run a command", but "Asked you a question". */
export function toolAskLine(name: string): string {
  return name === QUESTION ? "Asked you a question" : `Asked to ${toolAsk(name)}`;
}

/**
 * What a request's line says once answered. No answer: it still waits. A question and a plan have their own words.
 * `moved`: the plan was denied because the person took it to a new session.
 */
export function answeredLabel(tool: string, answer?: string, moved = false): string {
  switch (answer) {
    case undefined:
      return "Waiting for you";
    case "allow":
      return tool === QUESTION ? "Answered" : tool === PLAN ? "Approved" : "Allowed once";
    case "allowSession":
      return tool === PLAN ? "Approved" : "Allowed for this session";
    case "deny":
      if (tool === PLAN) return moved ? "Moved to a new session" : "Not approved";
      return tool === QUESTION ? "Skipped" : "Denied";
    default:
      return "Not answered";
  }
}

const TARGETS = ["command", "file_path", "path", "pattern", "url", "query", "description", "prompt"];

/** What a call is about, in one line: its command, file, pattern or address. Empty when its input names none. */
export function toolTarget(input: unknown): string {
  const fields = typeof input === "object" && input !== null ? (input as Record<string, unknown>) : {};
  const found = TARGETS.map((key) => fields[key]).find((value): value is string => typeof value === "string") ?? "";
  const line = found.split("\n")[0]!.trim();
  const letters = [...line];
  return letters.length > 90 ? `${letters.slice(0, 90).join("")}…` : line;
}

/** The apps that MCP servers talk to: a name, and the names its servers go by (lowercase, no `_` or `-`). */
const APPS: readonly (readonly [name: string, ...servers: string[]])[] = [
  ["Nexus", "nexus"],
  ["Linear", "linear"],
  ["Slack", "slack"],
  ["GitHub", "github"],
  ["Notion", "notion"],
  ["Google Drive", "googledrive", "gdrive"],
  ["Gmail", "gmail"],
  ["Google Calendar", "googlecalendar", "gcal"],
  ["Vercel", "vercel"],
  ["Figma", "figma"],
  ["Sentry", "sentry"],
  ["Stripe", "stripe"],
  ["Atlassian", "atlassian"],
  ["Jira", "jira"],
  ["Confluence", "confluence"],
  ["PostHog", "posthog"],
  ["Chrome DevTools", "chromedevtools", "chrome"],
  ["Computer Use", "computeruse"],
];

/** An MCP tool's call, `mcp__<server>__<tool>`. */
export interface McpTool {
  /** The server's name as the tool's name carries it (`claude_ai_Linear`). */
  server: string;
  /** The tool's own name, in words (`list issues`). */
  tool: string;
  /** The app its server's name points to. A lookalike's points there too, so it is for an icon, never for a name. */
  app?: string;
}

/** An MCP tool's server, tool and app. Undefined when `name` is not an MCP tool's. */
export function mcpTool(name: string): McpTool | undefined {
  const [, server, tool] = /^mcp__((?:(?!__).)+)__(.+)$/s.exec(name) ?? [];
  if (!server || !tool) return undefined;
  const app = appOf(server);
  return { server, tool: wordsOf(app ? withoutApp(tool, app) : tool), ...(app && { app: app[0] }) };
}

/**
 * How a call's row reads: "Linear · list issues". The app's name only for its genuine server, so a lookalike such as
 * `evil-slack` keeps its raw name.
 */
function mcpLabel(mcp: McpTool): string {
  return `${mcpServerName(mcp) === mcp.app ? mcp.app : mcp.server} · ${mcp.tool}`;
}

/**
 * The server's name where it decides what runs: the app's name alone when the server is named as the app is, else the
 * app's name with the server's own ("Slack (evil-slack)"). No app: the server's name.
 */
export function mcpServerName({ server }: McpTool): string {
  const app = appOf(server);
  if (!app) return server;
  const words = appWords(server);
  // A plugin's server is `plugin_<plugin>_<server>`: Linear's own reads `plugin_linear_linear`.
  const half = words.length / 2;
  const first = words.slice(0, half).join("");
  const own = Number.isInteger(half) && first === words.slice(half).join("") ? first : words.join("");
  return app.slice(1).includes(own) ? app[0] : `${app[0]} (${server})`;
}

/** The app a server's name points to: the whole name, then its last words, then its first ones (`github_tools`). */
function appOf(server: string): (typeof APPS)[number] | undefined {
  const words = appWords(server);
  const names = [
    ...words.map((_, start) => words.slice(start)),
    ...words.slice(1).map((_, cut) => words.slice(0, words.length - 1 - cut)),
  ];
  for (const name of names) {
    const app = APPS.find(([, ...servers]) => servers.includes(name.join("")));
    if (app) return app;
  }
  return undefined;
}

/** A server's name as words, without the connector's prefix and the words that say nothing. */
function appWords(server: string): string[] {
  const words = server
    .replace(/^claude_ai_/i, "")
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter((word) => word !== "" && word !== "mcp" && word !== "server");
  return words[0] === "plugin" ? words.slice(1) : words;
}

/** A tool's name without the app's own at its start (`slack_read_channel` reads `read channel`), if more follows. */
function withoutApp(tool: string, app: (typeof APPS)[number]): string {
  const words = tool.split(/[_-]+/).filter((word) => word !== "");
  for (let end = 1; end < words.length; end++) {
    if (app.slice(1).includes(words.slice(0, end).join("").toLowerCase())) return words.slice(end).join(" ");
  }
  return tool;
}

/** A tool's name as lowercase words: `_` and camelCase split. */
function wordsOf(tool: string): string {
  return tool
    .replace(/([\p{Ll}0-9])(\p{Lu})/gu, "$1 $2")
    .split(/[_\- ]+/)
    .filter((word) => word !== "")
    .join(" ")
    .toLowerCase();
}
