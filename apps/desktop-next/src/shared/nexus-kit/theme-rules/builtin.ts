// The themes that ship with Nexus besides its own look, by the ids the account keeps: Graphite, Paper and Harbor. Each
// is a small palette laid on the account's tokens, and checked like any theme.
import type { JsonObject } from "./json";
import { Refusal } from "./refusal";
import { type Theme, parseTheme } from "./theme";
import { ACCOUNT } from "./tokens";

/** main, panel, surface, fg, muted, faint, line, focus, primary, on, chip, hover, wall (frame and sunken), code. */
type Look = readonly [string, string, string, string, string, string, string, string, string, string, string, string, string, string];

function tokens([main, panel, surface, fg, muted, faint, line, focus, primary, on, chip, hover, wall, code]: Look): JsonObject {
  return {
    "nx-bg": main, "nx-bg-subtle": panel, "nx-bg-raised": surface, popover: surface, "nx-control-fill": surface,
    "nx-fg": fg, "nx-fg-strong": fg, "nx-fg-muted": muted, "nx-icon": muted, "nx-fg-faint": faint, "nx-line": line,
    "nx-ring": focus, "nx-primary": primary, "nx-on-primary": on, "nx-control-on": chip, "nx-fill-strong": chip,
    "nx-hover": hover, "nx-frame": wall, "nx-bg-sunken": wall, "nx-code-well": code,
  };
}

const GRAPHITE: Look = ["#22211f", "#252423", "#2c2b29", "#dad7d2", "#a8a49e", "#8c8882", "#3a3835", "#8c8882", "#dad7d2", "#1e1d1c", "#34322f", "#302e2c", "#1e1d1c", "#1e1d1c"];
const PAPER: Look = ["#f7f4ee", "#f4f1eb", "#fbf9f5", "#26231f", "#5e5850", "#6f685e", "#ddd7cc", "#6f685e", "#26231f", "#fbf9f5", "#e9e4da", "#ece7df", "#efebe4", "#f1ede5"];
const HARBOR: Look = ["#121b25", "#141e29", "#1a2633", "#d5dee8", "#9aabbd", "#8597ab", "#243243", "#8db4da", "#8db4da", "#0f1720", "#213042", "#1e2c3c", "#0f1720", "#0f1720"];

/** The ids of the built-in themes, in the order Settings lists them (after Nexus's own look). */
export const BUILTIN_IDS = ["graphite", "paper", "harbor"] as const;

/** The built-in theme with this id, as the account's manifest would write it. */
export function builtinManifest(id: string): JsonObject | null {
  if (id === "graphite") return { dark: tokens(GRAPHITE) };
  if (id === "paper") return { light: tokens(PAPER) };
  if (id === "harbor") return { dark: tokens(HARBOR) };
  return null;
}

/** The built-in theme with this id, or `null`. */
export function findBuiltin(id: string): Theme | null {
  const manifest = builtinManifest(id);
  const theme = manifest && parseTheme(manifest, ACCOUNT);
  return theme && !(theme instanceof Refusal) ? theme : null;
}
