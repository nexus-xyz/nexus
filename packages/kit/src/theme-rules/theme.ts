// A theme's colours (and its layout and background) from untrusted JSON, checked as a whole: one wrong colour, unknown token or unreadable pair refuses
// all of it, so an app never wears half a theme. `parseTheme` is a catalog manifest's check (the first refusal) and the
// built-ins'. The account form (account-theme.ts) adds a version, a name and a description, and names every refusal.
import { MIN_CONTRAST, type Rgba, contrast, contrastOverWhite, fixed, parse, parseCss, rgb, toHex } from "./colour";
import { type Background, backgroundJson, parseBackground } from "./background";
import { type Json, type JsonObject, get, isObject } from "./json";
import { type Layout, layoutJson, parseLayout } from "./layout";
import { Refusal } from "./refusal";
import { type TokenSet, aliasOf, canonical, defaultOf, inAPair } from "./tokens";
import { asciiLower } from "./text";

/** One mode's colours, by token. */
export type Colours = Map<string, Rgba>;

/** A theme: a light mode, a dark mode or both, an optional layout and an optional background. */
export type Theme = { light: Colours | null; dark: Colours | null; layout: Layout | null; background: Background | null };

/** One mode as the server stores it: each token to lower-case hex, tokens in order. */
export function modeJson(colours: Colours): JsonObject {
  const out: JsonObject = {};
  for (const token of [...colours.keys()].sort()) out[token] = toHex(colours.get(token)!);
  return out;
}

/**
 * The token whose colour an app paints for `token` (`TokenSet.aliases`): its token when the mode sets it, else the
 * alias when the mode sets that, else its token (Nexus's own value).
 */
function painted(colours: Colours, set: TokenSet, token: string): string {
  const own = canonical(set, token);
  const alias = aliasOf(set, own);
  return alias !== undefined && !colours.has(own) && colours.has(alias) ? alias : own;
}

/**
 * One mode's colours: known tokens and colours of the set's syntax only. Every refusal is named, in the mode's key
 * order; `not_object` when the mode is not an object, and `empty_mode` when it sets no token.
 */
export function readColours(value: Json, set: TokenSet): [Colours, Refusal[]] {
  const colours: Colours = new Map();
  if (!isObject(value)) return [colours, [new Refusal("not_object")]];
  const entries = Object.entries(value);
  if (entries.length === 0) return [colours, [new Refusal("empty_mode")]];
  const refusals: Refusal[] = [];
  for (const [token, text] of entries) {
    if (!set.tokens.includes(token)) {
      refusals.push(new Refusal("unknown_token", token));
      continue;
    }
    const colour = typeof text !== "string" ? null : set.syntax === "hex" ? parse(text) : parseCss(text);
    if (typeof text !== "string" || !colour) {
      refusals.push(new Refusal("bad_colour", token));
      continue;
    }
    // A text colour, or a surface text sits on, is opaque. A hex manifest writes it `#rrggbb`: no alpha pair, not even
    // `ff`.
    const translucent = set.syntax === "hex" ? text.length !== 7 : colour.a < 1;
    if (set.opaquePairs && translucent && inAPair(set, token)) {
      refusals.push(new Refusal("translucent_text", token));
      continue;
    }
    colours.set(token, colour);
  }
  return [colours, refusals];
}

/**
 * Each pair of text and surface below `MIN_CONTRAST`: first the set's pairs as written, in order, then each pair as an
 * app paints it when an alias makes that a pair not measured yet (`foreground on nx-bg`). A token left out has Nexus's
 * own value.
 */
export function contrastRefusals(colours: Colours, dark: boolean, set: TokenSet): Refusal[] {
  const value = (token: string) => colours.get(token) ?? rgb(defaultOf(set, dark, token));
  const pairs: (readonly [string, string])[] = [...set.pairs];
  for (const [text, surface] of set.pairs) {
    const pair = [painted(colours, set, text), painted(colours, set, surface)] as const;
    if (!pairs.some(([t, s]) => t === pair[0] && s === pair[1])) pairs.push(pair);
  }
  const refusals: Refusal[] = [];
  for (const [text, surface] of pairs) {
    let ratio: number;
    if (set.measure === "when_set") {
      if (!colours.has(text) && !colours.has(surface)) continue;
      ratio = contrast(value(text), value(surface));
    } else {
      ratio = contrastOverWhite(value(text), value(surface));
    }
    if (ratio < MIN_CONTRAST) {
      refusals.push(new Refusal("low_contrast", `${text} on ${surface} (${fixed(ratio, set.ratioDecimals)}:1)`));
    }
  }
  return refusals;
}

function readMode(object: JsonObject, name: string, dark: boolean, set: TokenSet): Colours | null | Refusal {
  const raw = get(object, name);
  if (raw === undefined) return null;
  let [colours, refusals] = readColours(raw, set);
  if (refusals.length === 0) refusals = contrastRefusals(colours, dark, set);
  return refusals[0] ? refusals[0].under(name) : colours;
}

/**
 * `value` as a theme of `set`, or the first reason it is not one. A mode, layout or background written as `null` is
 * refused.
 */
export function parseTheme(value: Json, set: TokenSet): Theme | Refusal {
  if (!isObject(value)) return new Refusal("not_object");
  const allowed = set.topLevel;
  const extra = allowed ? Object.keys(value).find((key) => !allowed.includes(key)) : undefined;
  if (extra !== undefined) return new Refusal("unknown_field", extra);
  const light = readMode(value, "light", false, set);
  if (light instanceof Refusal) return light;
  const dark = readMode(value, "dark", true, set);
  if (dark instanceof Refusal) return dark;
  if (!light && !dark) return new Refusal("no_mode");
  let layout: Layout | null = null;
  const raw = get(value, "layout");
  if (allowed && raw !== undefined) {
    const parsed = parseLayout(raw);
    if (parsed instanceof Refusal) return parsed.under("layout");
    layout = parsed;
  }
  let background: Background | null = null;
  const rawBackground = get(value, "background");
  if (allowed && rawBackground !== undefined) {
    const parsed = parseBackground(rawBackground);
    if (parsed instanceof Refusal) return parsed.under("background");
    background = parsed;
  }
  return { light, dark, layout, background };
}

/**
 * `value`, a theme of `set` that `parseTheme` accepts, as the server stores it. A hex colour stays as written,
 * lower-cased, `ff` alpha included, so a stored manifest (and its content hash) does not change; an account-form colour
 * becomes hex. The layout and background are rebuilt from what came in.
 */
export function storedJson(value: Json, set: TokenSet): JsonObject | Refusal {
  const theme = parseTheme(value, set);
  if (theme instanceof Refusal) return theme;
  const object = value as JsonObject;
  const out: JsonObject = {};
  for (const name of ["light", "dark"] as const) {
    const colours = theme[name];
    if (!colours) continue;
    if (set.syntax === "css") {
      out[name] = modeJson(colours);
    } else {
      const written = get(object, name) as JsonObject;
      const mode: JsonObject = {};
      for (const [token, text] of Object.entries(written)) if (typeof text === "string") mode[token] = asciiLower(text);
      out[name] = mode;
    }
  }
  if (theme.layout) out.layout = layoutJson(theme.layout);
  if (theme.background) out.background = backgroundJson(theme.background);
  return out;
}
