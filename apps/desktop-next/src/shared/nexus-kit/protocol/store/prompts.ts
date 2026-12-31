// What an open prompt shows and which answers it takes, by the event that opened it: an `approval`, or the notice of a
// start that waits for a sign-in. The rules are those of crates/nexus-protocol/src/prompt_events.rs.
import type { EventBody, OpenPrompt, PromptOption, PromptQuestion, QuestionOption } from "../types";

export const QUESTION_TOOL = "AskUserQuestion";
/** An approval that must show its whole input before it offers "Allow". Any other feature is work for an app. */
const REVIEW_FULL = "review-full-approval";
/** The longest summary, in characters. */
const SUMMARY_CHARS = 200;

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;
const field = (value: unknown, key: string): string => {
  const found = isObject(value) ? value[key] : undefined;
  return typeof found === "string" ? found.trim().split(/\s+/).join(" ") : "";
};

/**
 * Whether the agent has a rule that ends with the session. A rule saved past the session never stands in for it, so
 * without one the answer is not offered.
 */
function hasSessionRule(suggestions: unknown): boolean {
  if (!Array.isArray(suggestions)) return false;
  return suggestions.some((suggestion: unknown) => {
    const raw = isObject(suggestion) ? suggestion.raw : undefined;
    if (raw === "acceptForSession") return true;
    if (!isObject(raw) || raw.destination !== "session" || raw.behavior === "deny") return false;
    return raw.type === "setMode" ? raw.mode === "acceptEdits" : raw.type === "addRules" || raw.type === "addDirectories";
  });
}

/** One line for the person: the question, the agent's own words, the command or file, or the tool's name. */
function summary(event: EventBody, tool: string): string {
  const { input } = event;
  const questions = isObject(input) ? input.questions : undefined;
  const question = tool === QUESTION_TOOL && Array.isArray(questions) ? field(questions[0], "question") : "";
  const command = field(input, "command");
  const path = field(input, "file_path");
  const line = question || field(event, "description") || (command && `Run \`${command}\``) || (path && `${tool} ${path}`)
    || tool || "The agent waits for an answer.";
  const characters = [...line];
  return characters.length > SUMMARY_CHARS ? `${characters.slice(0, SUMMARY_CHARS).join("")}…` : line;
}

/** The questions in the `input` of an agent's request, in order: each one that `answers` must name. */
export function questionsOf(input: unknown): PromptQuestion[] {
  const text = (value: unknown): string | undefined => (typeof value === "string" ? value : undefined);
  const list = (value: unknown): Record<string, unknown>[] => (Array.isArray(value) ? value.filter(isObject) : []);
  return list(isObject(input) ? input.questions : undefined).flatMap((asked) => {
    const name = text(asked.id) ?? text(asked.question);
    if (name === undefined) return [];
    const options = list(asked.options).flatMap((option): QuestionOption[] => {
      const [label, description] = [text(option.label), text(option.description)];
      return label === undefined ? [] : [{ label, ...(description !== undefined && { description }) }];
    });
    const header = text(asked.header);
    return [{
      name,
      question: text(asked.question) ?? name,
      ...(header !== undefined && { header }),
      options,
      multiple: asked.multiSelect === true,
      secret: asked.isSecret === true,
    }];
  });
}

/** The prompt that an `approval` event opens. */
export function promptOf(requestId: string, event: EventBody): OpenPrompt {
  const tool = typeof event.tool === "string" ? event.tool : "";
  const question = tool === QUESTION_TOOL;
  const options: PromptOption[] = [{ decision: "allow", label: question ? "Answer" : "Allow" }];
  if (hasSessionRule(event.suggestions)) options.push({ decision: "allowSession", label: "Allow for this session" });
  const deny: PromptOption = { decision: "deny", label: "Deny" };
  options.push(deny);
  const questions = question ? questionsOf(event.input) : [];
  const prompt: OpenPrompt = {
    requestId,
    kind: question ? "question" : "approval",
    summary: summary(event, tool),
    options,
    ...(questions.length > 0 && { questions }),
  };
  const { feature } = event;
  if (typeof feature !== "string") return prompt;
  if (feature !== REVIEW_FULL) return { ...prompt, kind: "ui", options: [deny], feature };
  return { ...prompt, options: event.input == null ? [deny] : options, feature };
}

/** What the person signs in to, by the agent's id. `sign_in_summary` has the same names. */
export const SIGN_IN_SERVICES: ReadonlyMap<string, string> = new Map([
  ["claude", "Claude Code"],
  ["codex", "ChatGPT"],
  ["antigravity", "Antigravity"],
  ["opencode", "OpenCode"],
  ["grok", "Grok"],
  ["copilot", "GitHub Copilot"],
  ["vibe", "Mistral Vibe"],
  ["muse", "Muse Code"],
  ["nexus", "Nexus"],
]);

/**
 * The prompt that a notice opens when the session's start waits for the person to sign its agent in. Its words come from
 * the agent alone, never from the notice's text. None for an agent that this app does not know.
 */
export function signInOf(event: EventBody): OpenPrompt | undefined {
  const { noticeKind: kind } = event;
  if (!isObject(kind) || kind.type !== "signInWait") return undefined;
  const { requestId, agent } = kind;
  if (typeof requestId !== "string" || typeof agent !== "string") return undefined;
  const service = SIGN_IN_SERVICES.get(agent);
  if (service === undefined) return undefined;
  const summary = `Sign in to ${service} to start this session.`;
  return { requestId, kind: "signIn", summary, options: [], agent };
}
