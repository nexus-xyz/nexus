// A theme as the account keeps it, the form `PUT /v1/theme` stores for each imported theme:
// `{ version: 1, name, description?, light?, dark?, layout?, background? }`, in the web app's token names. Every refusal
// is named at once, as the server names them, and a theme that passes comes back in the one form the server stores
// (`accountThemeJson`): lower-case hex colours, a trimmed name and description, the layout and background rebuilt.
import { backgroundJson, parseBackground } from "./background";
import { type Json, type JsonObject, get, isObject } from "./json";
import { layoutJson, parseLayout } from "./layout";
import { Refusal } from "./refusal";
import { type Colours, type Theme, contrastRefusals, modeJson, readColours } from "./theme";
import { ACCOUNT } from "./tokens";
import { chars, isControl, isFormat, trim } from "./text";

/** The keys a theme may hold. */
export const KEYS = ["version", "name", "description", "light", "dark", "layout", "background"] as const;
/** The longest name, in characters. */
export const NAME_MAX = 40;
/** The longest description, in characters. */
export const DESCRIPTION_MAX = 120;

/** A theme that passed, as the server keeps it. */
export type Checked = { name: string; description: string | null; theme: Theme };

const WORD = /^[\p{L}\p{N}]$/u;

/** A name: 1 to `NAME_MAX` letters, numbers, spaces or `. _ ' -`, starting with a letter or a number. */
export function nameOk(name: string): boolean {
  const all = chars(name);
  return (
    all.length <= NAME_MAX &&
    all.length > 0 &&
    WORD.test(all[0]!) &&
    all.every((c) => WORD.test(c) || c === " " || c === "." || c === "_" || c === "'" || c === "-")
  );
}

/**
 * Plain text of at most `DESCRIPTION_MAX` characters, no control characters (C0, delete or C1), no format characters
 * (Cf: bidi controls, zero-width characters, the byte order mark) and no `<` or `>`.
 */
function descriptionOk(text: string): boolean {
  const all = chars(text);
  return all.length <= DESCRIPTION_MAX && !all.some((c) => isControl(c) || isFormat(c) || c === "<" || c === ">");
}

/** A mode's colours, or `null` with its refusals added. */
function readMode(object: JsonObject, name: string, refusals: Refusal[]): Colours | null {
  const raw = get(object, name);
  if (raw === undefined) return null;
  const [colours, found] = readColours(raw, ACCOUNT);
  refusals.push(...found.map((refusal) => refusal.under(name)));
  return found.some((refusal) => refusal.code === "not_object") ? null : colours;
}

/**
 * `value` as a theme the account keeps, or every reason it is not one. The contrast of each mode is measured only once
 * nothing else is wrong; a wrong layout is its own refusal, after the colours, and a wrong background after that.
 */
export function checkAccountTheme(value: Json): Checked | Refusal[] {
  if (!isObject(value)) return [new Refusal("not_object")];
  const refusals = Object.keys(value)
    .filter((key) => !(KEYS as readonly string[]).includes(key))
    .map((key) => new Refusal("unknown_field", key));
  if (get(value, "version") !== 1) refusals.push(new Refusal("bad_version", "version"));
  const rawName = get(value, "name");
  const name = typeof rawName === "string" ? trim(rawName) : "";
  if (!nameOk(name)) refusals.push(new Refusal("bad_name", "name"));
  let description: string | null = null;
  const rawDescription = get(value, "description");
  if (rawDescription !== undefined) {
    if (typeof rawDescription === "string" && descriptionOk(rawDescription)) {
      description = trim(rawDescription) || null;
    } else {
      refusals.push(new Refusal("bad_description", "description"));
    }
  }
  const light = readMode(value, "light", refusals);
  const dark = readMode(value, "dark", refusals);
  if (!light && !dark) refusals.push(new Refusal("no_mode"));
  if (refusals.length === 0) {
    if (light) refusals.push(...contrastRefusals(light, false, ACCOUNT).map((refusal) => refusal.under("light")));
    if (dark) refusals.push(...contrastRefusals(dark, true, ACCOUNT).map((refusal) => refusal.under("dark")));
  }
  if (refusals.length > 0) return refusals;
  const rawLayout = get(value, "layout");
  const layout = rawLayout === undefined ? null : parseLayout(rawLayout);
  if (layout instanceof Refusal) return [layout.under("layout")];
  const rawBackground = get(value, "background");
  const background = rawBackground === undefined ? null : parseBackground(rawBackground);
  if (background instanceof Refusal) return [background.under("background")];
  return { name, description, theme: { light, dark, layout, background } };
}

/** The theme as the server stores it. */
export function accountThemeJson(checked: Checked): JsonObject {
  const out: JsonObject = { version: 1, name: checked.name };
  if (checked.description !== null) out.description = checked.description;
  if (checked.theme.light) out.light = modeJson(checked.theme.light);
  if (checked.theme.dark) out.dark = modeJson(checked.theme.dark);
  if (checked.theme.layout) out.layout = layoutJson(checked.theme.layout);
  if (checked.theme.background) out.background = backgroundJson(checked.theme.background);
  return out;
}
