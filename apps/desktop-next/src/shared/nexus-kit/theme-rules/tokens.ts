// The two sets of token names a theme may use. The account keeps themes in the web app's token names (`ACCOUNT`); a
// catalog item's manifest uses the shorter app token names (`CATALOG`). Each set has the pairs of text and surface that
// must read well, and Nexus's own value of each token in a pair, for a theme that sets only one side of it.

export type TokenSet = {
  tokens: readonly string[];
  /** Text over the surface it sits on: each pair needs `MIN_CONTRAST`. */
  pairs: readonly (readonly [text: string, surface: string])[];
  /**
   * `[token, alias]`: the one table of precedence. An app paints `token`'s colour where either name is used: the
   * theme's `token` when it sets one, else its `alias`, else Nexus's own value of `token`. So a pair is also measured as
   * the app paints it (theme.ts), whichever of the two names a theme sets.
   */
  aliases: readonly (readonly [token: string, alias: string])[];
  /** `[token, light, dark]`: Nexus's own value of each token in a pair. */
  defaults: readonly (readonly [token: string, light: number, dark: number])[];
  /** `hex`: `#rrggbb` or `#rrggbbaa` only. `css`: the account form's syntaxes too. */
  syntax: "hex" | "css";
  /** `when_set`: pairs as written, a pair neither side of which is set left out. `over_white`: every pair, composited. */
  measure: "when_set" | "over_white";
  /**
   * Whether a token in a pair must be opaque, refused as `translucent_text` otherwise. In the hex syntax it must be
   * written `#rrggbb` (no alpha pair at all, even `ff`); in the account form's syntaxes its alpha must round to 1.
   */
  opaquePairs: boolean;
  /** The keys a theme may hold, when the set refuses any other; `null`: the account form checks its own keys. */
  topLevel: readonly string[] | null;
  /** How many decimals a contrast refusal gives the ratio, as the server writes it for this set. */
  ratioDecimals: number;
};

/** The token whose colour `token` paints: itself, or the token it is an alias of. */
export function canonical(set: TokenSet, token: string): string {
  return set.aliases.find(([, alias]) => alias === token)?.[0] ?? token;
}

/** The alias of `token`, if it has one. */
export function aliasOf(set: TokenSet, token: string): string | undefined {
  return set.aliases.find(([name]) => name === token)?.[1];
}

/** Whether `token`, or the token it is an alias of, is text or a surface text sits on. */
export function inAPair(set: TokenSet, token: string): boolean {
  const own = canonical(set, token);
  return set.pairs.some(([text, surface]) => canonical(set, text) === own || canonical(set, surface) === own);
}

/** Nexus's own value of `token` (an alias: of its token) in this mode; black for a token the defaults do not name. */
export function defaultOf(set: TokenSet, dark: boolean, token: string): number {
  const own = canonical(set, token);
  const found = set.defaults.find(([name]) => name === own);
  return found ? (dark ? found[2] : found[1]) : 0x000000;
}

export const ACCOUNT: TokenSet = {
  tokens: [
    "background", "foreground", "card", "card-foreground", "popover", "popover-foreground", "primary",
    "primary-foreground", "secondary", "secondary-foreground", "muted", "muted-foreground", "accent",
    "accent-foreground", "border", "input", "ring", "selection-background", "selection-foreground", "nx-frame", "nx-bg",
    "nx-bg-subtle", "nx-bg-sunken", "nx-bg-raised", "nx-code-well", "nx-terminal", "nx-terminal-text", "nx-fill",
    "nx-fill-strong", "nx-hover", "nx-control-fill", "nx-control-on", "nx-edge", "nx-edge-strong", "nx-line",
    "nx-line-strong", "nx-fg", "nx-fg-strong", "nx-fg-soft", "nx-fg-muted", "nx-fg-faint", "nx-icon", "nx-primary",
    "nx-on-primary", "nx-ring",
  ],
  pairs: [
    ["foreground", "background"],
    ["nx-fg", "nx-bg"],
    ["nx-fg", "nx-bg-subtle"],
    ["card-foreground", "card"],
    ["popover-foreground", "popover"],
    ["nx-fg-muted", "nx-bg"],
    ["nx-on-primary", "nx-primary"],
    ["primary-foreground", "primary"],
  ],
  // Each app paints the `nx-` token where the web app's older name is used; the `nx-` token wins when a theme sets both.
  aliases: [
    ["nx-bg", "background"],
    ["nx-fg", "foreground"],
    ["nx-fg-muted", "muted-foreground"],
    ["nx-primary", "primary"],
    ["nx-on-primary", "primary-foreground"],
  ],
  defaults: [
    ["foreground", 0x1c1c1e, 0xececec],
    ["card-foreground", 0x1c1c1e, 0xececec],
    ["popover-foreground", 0x1c1c1e, 0xececec],
    ["nx-fg", 0x1c1c1e, 0xececec],
    ["background", 0xfbfbfc, 0x18181a],
    ["nx-bg", 0xfbfbfc, 0x18181a],
    ["card", 0xffffff, 0x212123],
    ["popover", 0xffffff, 0x212123],
    ["nx-bg-subtle", 0xf2f2f4, 0x1c1c1e],
    ["nx-fg-muted", 0x5c5c60, 0xa1a1a6],
    ["primary", 0x000000, 0xffffff],
    ["nx-primary", 0x000000, 0xffffff],
    ["primary-foreground", 0xfbfbfc, 0x18181a],
    ["nx-on-primary", 0xfbfbfc, 0x18181a],
  ],
  syntax: "css",
  measure: "over_white",
  // A translucent text colour or surface would be measured over white, not over what the app draws under it.
  opaquePairs: true,
  topLevel: null,
  ratioDecimals: 1,
};

/** A catalog item's manifest: `light`, `dark`, an optional `layout` and an optional `background`, nothing else. */
export const CATALOG: TokenSet = {
  tokens: [
    "window", "sidebar", "sidebar-end", "main", "raised", "hover", "selected", "hairline", "icon", "text", "text-2",
    "text-3", "primary", "swipe-1", "swipe-2", "status-waiting", "control-edge", "on-primary", "icon-tile-top",
    "icon-tile-bottom", "icon-tile-light-top", "icon-tile-light-bottom", "input", "code", "terminal", "terminal-text",
  ],
  pairs: [
    ["text", "main"],
    ["text", "sidebar"],
    ["text", "raised"],
    ["text", "window"],
    ["text", "input"],
    ["text-2", "main"],
    ["text-2", "raised"],
    ["text-3", "main"],
    ["on-primary", "primary"],
    ["terminal-text", "terminal"],
  ],
  aliases: [],
  defaults: [
    ["text", 0x1c1c1e, 0xececec],
    ["text-2", 0x5c5c60, 0xa1a1a6],
    ["text-3", 0x676767, 0x919191],
    ["main", 0xfbfbfc, 0x18181a],
    ["sidebar", 0xf2f2f4, 0x1c1c1e],
    ["raised", 0xffffff, 0x212123],
    ["window", 0xe4e4e7, 0x161617],
    ["input", 0xfafafb, 0x232326],
    ["primary", 0x000000, 0xffffff],
    ["on-primary", 0xffffff, 0x000000],
    ["terminal", 0xf4f4f5, 0x0b0b0c],
    ["terminal-text", 0x1d1d1f, 0xd1d1d6],
  ],
  syntax: "hex",
  measure: "when_set",
  opaquePairs: true,
  topLevel: ["light", "dark", "layout", "background"],
  ratioDecimals: 2,
};
