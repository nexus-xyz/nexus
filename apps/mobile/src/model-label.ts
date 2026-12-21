/**
 * A model's name for a composer chip, where the provider's mark already stands beside it: "Claude Opus 5.5" reads
 * "Opus 5.5". A bare id reads as the desktop says it (`nexus_workbench::cycle::model_label`): "claude-opus-5-5" and
 * "anthropic/claude-opus-5.5" read "Opus 5.5". No React Native, so vitest runs it.
 */

import { PROVIDERS } from "./generated/providers";

/**
 * Words that only name the maker, which the mark shows. "Claude" is Anthropic's family name for every model. Not
 * "Mistral" or "DeepSeek": there the maker's word starts the model's own name ("Mistral Large 3").
 */
const MAKER = /^(?:anthropic|openai|google|xai|meta|moonshot ai|alibaba|mistral ai|claude)\s+/i;
const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
/** A provider's name as a prefix: "Anthropic: Claude Opus 5.5". */
const PREFIX = new RegExp(`^(?:${[...new Set(PROVIDERS.map((p) => p.name))].map(escape).join("|")}):\\s+`, "i");
/** A trailing release date: "Opus 5.5 (2026-11-01)" or "Opus 5.5 20261101". */
const DATE = /\s*\(?\b\d{4}-?\d{2}-?\d{2}\)?$/;

export function chipModelName(name: string): string {
  const text = name.trim();
  if (!text) return text;
  if (!/\s/.test(text) && /[-/]/.test(text)) return idLabel(text);
  let out = text.replace(PREFIX, "").replace(DATE, "");
  for (let match = MAKER.exec(out); match; match = MAKER.exec(out)) {
    const rest = out.slice(match[0].length);
    // "Claude 3.5 Sonnet" keeps its family word: "3.5 Sonnet" alone says nothing.
    if (!rest || /^\d/.test(rest)) break;
    out = rest;
  }
  return out || text;
}

/** A model id as a name: the provider's prefix and a date suffix go, and a Claude id reads "Family major.minor". */
function idLabel(id: string): string {
  const tail = id.slice(id.lastIndexOf("/") + 1) || id;
  if (!tail.startsWith("claude-")) return tail;
  const name = tail.slice("claude-".length).replace(/-\d{8}$/, "");
  const parsed = /^([a-z]+)-(\d+)(?:[-.](\d+))?$/.exec(name);
  if (!parsed) return name;
  const [, family, major, minor] = parsed;
  return `${family[0].toUpperCase()}${family.slice(1)} ${major}${minor ? `.${minor}` : ""}`;
}
