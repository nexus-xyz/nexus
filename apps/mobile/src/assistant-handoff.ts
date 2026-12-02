import { AGENT_MAX_CHARS } from "@nexus/kit";

/**
 * Hand words to the Assistant: a link opens it with the words in its `ask` parameter, and the screen sends them once.
 * Discover's ideas use it.
 */

/** The link: the Assistant, with the words to send, cut to what the agent API takes. */
export const askNexusHref = (query: string) => ({ pathname: "/agent" as const, params: { ask: query.trim().slice(0, AGENT_MAX_CHARS) } });

/** The words handed to the Assistant, from its `ask` parameter. Expo Router gives a list for a repeated parameter. */
export function handedWords(ask: string | string[] | undefined): string | undefined {
  const words = (Array.isArray(ask) ? ask[0] : ask)?.trim();
  return words ? words.slice(0, AGENT_MAX_CHARS) : undefined;
}
