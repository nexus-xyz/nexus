// When a theme's web page may open, and when the person must agree first.
//
// A theme's layout may open the browser at a page (`Focus.url`). A built-in theme, a catalog theme from Nexus or a
// verified publisher (`trusted`), or one the person wrote on this device opens it as the layout says. Any other theme
// opens it only once the person agreed on this device, to that theme as written and that page (`ThemePage`). A changed
// theme or page asks again.
//
// - A theme the person picks here asks first, with Apply and Cancel (`ask`).
// - A theme that arrives from the account is worn, but its page stays closed. A small notice offers it, with Open and
//   Not now (`offer`). Not now keeps that version closed for good.
//
// A theme with no page asks nothing.
import { type Json, field, serdeText, str, toJson } from "./json";
import { httpsDomain, opensOnStart, parseLayout } from "./layout";
import { Refusal } from "./refusal";
import { trim } from "./text";

/** A theme's page, and what an answer about it covers: the theme's id, its content as written and the page. */
export type ThemePage = {
  theme: string;
  /** The theme's name, for the notice. */
  name: string;
  /** The theme as written (`contentHash`): a new version is a new question. */
  hash: string;
  url: string;
  /** Whether the page opens when Nexus starts (`openOnStart`), or only when the person opens the browser. */
  onStart: boolean;
};

/** What the person answered on this device about one `ThemePage`. */
export type Answer = "agreed" | "not_now";

/** How the theme came to be worn: `picked` here, or `synced` from the account. */
export type Arrival = "picked" | "synced";

/** `nothing` to ask; `open` as the layout says; `ask` before wearing; wear and `offer` the page; wear, page `closed`. */
export type Decision = "nothing" | "open" | "ask" | "offer" | "closed";

/** A short, stable fingerprint of `theme` as written (FNV-1a, 64 bits, over the Rust crate's JSON text of it). */
export function contentHash(theme: Json): string {
  let hash = 0xcbf29ce484222325n;
  for (const byte of new TextEncoder().encode(serdeText(theme))) {
    hash = ((hash ^ BigInt(byte)) * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return hash.toString(16).padStart(16, "0");
}

/** The page of `theme` (in the form the account keeps it) under `id`, when its layout opens the browser at one. */
export function themePage(id: string, input: unknown): ThemePage | null {
  const theme = toJson(input);
  const raw = field(theme, "layout");
  if (theme === undefined || raw === undefined) return null;
  const layout = parseLayout(raw);
  const focus = layout instanceof Refusal ? null : layout.focus;
  if (!focus || focus.url === null) return null;
  return { theme: id, name: trim(str(field(theme, "name")) ?? id), hash: contentHash(theme), url: focus.url, onStart: opensOnStart(focus) };
}

/** The page's host, as the notice shows it: never its path. */
export function pageHost(page: ThemePage): string {
  const host = httpsDomain(page.url) ?? "";
  return host.endsWith(".") ? host.slice(0, -1) : host;
}

/** Whether a catalog theme's `trust` skips the question: Nexus's own (`nexus`) and `verified` do. */
export const trusted = (trust: string | null | undefined): boolean => trust === "nexus" || trust === "verified";

/**
 * What to do about `page`. `isTrusted`: a built-in theme, a catalog theme `trusted` vouches for, or the person's own on
 * this device. `answer`: what the person answered on this device about this exact page, if anything.
 */
export function decide(page: ThemePage | null, isTrusted: boolean, answer: Answer | null, arrival: Arrival): Decision {
  if (!page) return "nothing";
  if (isTrusted || answer === "agreed") return "open";
  if (arrival === "picked") return "ask";
  // A page that waits for the browser opens nothing by itself.
  if (!page.onStart) return "nothing";
  return answer === "not_now" ? "closed" : "offer";
}
