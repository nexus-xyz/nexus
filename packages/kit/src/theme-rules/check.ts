// What a check answers, in the shared fixtures' terms (packages/kit/fixtures/theme-rules).
import { checkAccount, checkAccountWrite, resolveAccount } from "./account";
import { backgroundJson } from "./background";
import { accountThemeJson, checkAccountTheme } from "./account-theme";
import { type Json, type JsonObject, toJson } from "./json";
import { type Layout, layoutJson, parseLayout } from "./layout";
import { Refusal } from "./refusal";
import { type Theme, modeJson, parseTheme, storedJson } from "./theme";
import { CATALOG } from "./tokens";

/**
 * What to check: a theme with the account's or a catalog manifest's token set, a layout, the account's choice, a
 * catalog manifest as the server stores it, or a body for `PUT /v1/theme`.
 */
export type ThemeRulesKind = "account_theme" | "catalog_manifest" | "layout" | "account" | "catalog_stored" | "account_write";

/** One refusal: a stable code (see refusal.ts) and where it applies (`dark.nx-bg`). */
export type ThemeRulesProblem = { code: string; at: string };

/** A refused input: the first refusal's `code` and `at`, then every refusal (`codes`, `refusals`). */
export type ThemeRulesRefusal = { ok: false; code: string; at: string; codes: string[]; refusals: ThemeRulesProblem[] };

/** An accepted input, with the fields its kind answers (see `check`). */
export type ThemeRulesAccepted = { ok: true } & Record<string, unknown>;

export type ThemeRulesAnswer = ThemeRulesAccepted | ThemeRulesRefusal;

/** A refusal answer: the first refusal's code and place, then every refusal. */
export function refused(refusals: readonly Refusal[]): ThemeRulesRefusal {
  return {
    ok: false,
    code: refusals[0]?.code ?? "",
    at: refusals[0]?.at ?? "",
    codes: refusals.map((refusal) => refusal.code),
    refusals: refusals.map(({ code, at }) => ({ code, at })),
  };
}

/**
 * A theme's fields: its modes, whether it has a layout, each mode as stored, the layout as stored, whether it has a
 * background and the background as stored.
 */
function themeFields(theme: Theme): JsonObject {
  return {
    modes: [...(theme.light ? ["light"] : []), ...(theme.dark ? ["dark"] : [])],
    layout: theme.layout !== null,
    light: theme.light ? modeJson(theme.light) : null,
    dark: theme.dark ? modeJson(theme.dark) : null,
    layoutJson: theme.layout ? layoutJson(theme.layout) : null,
    background: theme.background !== null,
    backgroundJson: theme.background ? backgroundJson(theme.background) : null,
  };
}

function layoutFields(layout: Layout): JsonObject {
  return { focus: layout.focus?.tool ?? null, tools: layout.tools ? [...layout.tools] : null, json: layoutJson(layout) };
}

function fields(kind: string, input: Json): JsonObject | Refusal[] {
  const one = <T>(got: T | Refusal): T | Refusal[] => (got instanceof Refusal ? [got] : got);
  switch (kind) {
    case "account_theme": {
      const checked = checkAccountTheme(input);
      if (Array.isArray(checked)) return checked;
      return { ...themeFields(checked.theme), name: checked.name, json: accountThemeJson(checked) };
    }
    case "catalog_manifest": {
      const theme = one(parseTheme(input, CATALOG));
      return Array.isArray(theme) ? theme : themeFields(theme);
    }
    case "layout": {
      const layout = one(parseLayout(input));
      return Array.isArray(layout) ? layout : layoutFields(layout);
    }
    case "catalog_stored": {
      const stored = one(storedJson(input, CATALOG));
      return Array.isArray(stored) ? stored : { stored };
    }
    case "account_write": {
      const record = checkAccountWrite(input);
      return Array.isArray(record) ? record : { imported: record.imported.length };
    }
    case "account": {
      const record = checkAccount(input);
      if (Array.isArray(record)) return record;
      const worn = one(resolveAccount(record));
      if (Array.isArray(worn)) return worn;
      const out: JsonObject = { imported: record.imported.length };
      return worn ? { ...out, ...themeFields(worn.theme), worn: worn.id } : { ...out, worn: null };
    }
    default:
      return [new Refusal("unknown_kind", kind)];
  }
}

/**
 * `input` checked as `kind`: `{ ok: true, ... }`, or `{ ok: false, code, at, codes, refusals }`.
 *
 * - `account_theme`: answers `name`, `modes`, `layout` (whether it carries one), each mode as stored (`light`,
 *   `dark`), the layout as stored (`layoutJson`), `background` (whether it carries one), the background as stored
 *   (`backgroundJson`) and the whole theme as stored (`json`).
 * - `catalog_manifest`: the same theme fields, without `name` and `json`.
 * - `layout`: `focus`, `tools` and the layout as stored (`json`).
 * - `account`: `imported` (how many), `worn` (an id, or `null` for Nexus's own look) and a worn theme's fields.
 * - `catalog_stored`: the manifest as the server stores it (`stored`).
 * - `account_write`: `imported` (how many).
 *
 * An input with no JSON form is refused as `not_json`.
 */
export function check(kind: ThemeRulesKind, input: unknown): ThemeRulesAnswer {
  const value = toJson(input);
  const got = value === undefined ? [new Refusal("not_json")] : fields(kind, value);
  return Array.isArray(got) ? refused(got) : { ...got, ok: true };
}
