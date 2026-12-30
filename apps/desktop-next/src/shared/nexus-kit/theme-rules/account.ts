// The account's colour theme choice: `{ selected, imported: [{ id, theme }], version }`. `selected` names Nexus's own
// look (`NEXUS`), one of the imported themes, or the slug of a built-in or catalog theme. Checked as the server checks
// it, so an app accepts exactly the records the server keeps.
import { accountThemeJson, checkAccountTheme } from "./account-theme";
import { findBuiltin } from "./builtin";
import { type Json, type JsonObject, field, get, isObject } from "./json";
import { Refusal } from "./refusal";
import type { Theme } from "./theme";

/** The id of Nexus's own look: no theme. */
export const NEXUS = "nexus";
/** The most imported themes an account keeps. More is refused, never cut. */
export const MAX_IMPORTED = 8;
/** Nexus's look and the themes that ship with it, with their names, in the order Settings lists them. */
export const BUILT_IN = [[NEXUS, "Nexus"], ["graphite", "Graphite"], ["paper", "Paper"], ["harbor", "Harbor"]] as const;

/** An imported theme's id: `custom-` and 1 to 48 of `a-z`, `0-9` and `-`. */
export const isCustomId = (id: string): boolean => /^custom-[a-z0-9-]{1,48}$/.test(id);

/** A built-in or catalog theme's id: a lower-case slug of 1 to 64, starting with a letter. */
export const isSlug = (id: string): boolean => /^[a-z][a-z0-9-]{0,63}$/.test(id);

/** The account's record. Each imported theme is kept in the form the server stores. */
export type AccountRecord = { selected: string; imported: [id: string, theme: JsonObject][] };

/** What the choice puts on. */
export type Worn = { id: string; theme: Theme };

/** The record from the account's answer (which may carry its `version`), or every reason the server would refuse it. */
export const checkAccount = (answer: Json): AccountRecord | Refusal[] => checkKeys(answer, ["selected", "imported", "version"]);

/** A body for `PUT /v1/theme`: `selected` and `imported` only; the version travels in `If-Match`. */
export const checkAccountWrite = (body: Json): AccountRecord | Refusal[] => checkKeys(body, ["selected", "imported"]);

function checkKeys(answer: Json, allowed: readonly string[]): AccountRecord | Refusal[] {
  const one = (code: string, at: string) => [new Refusal(code, at)];
  if (!isObject(answer)) return one("bad_account", "");
  const extra = Object.keys(answer).find((key) => !allowed.includes(key));
  if (extra !== undefined) return one("unknown_field", extra);
  const selected = get(answer, "selected");
  if (typeof selected !== "string") return one("bad_account", "selected");
  const rawList = get(answer, "imported");
  const list = rawList === undefined ? [] : rawList;
  if (!Array.isArray(list)) return one("bad_account", "imported");
  if (list.length > MAX_IMPORTED) return one("too_many_imported", "imported");
  const imported: [string, JsonObject][] = [];
  for (const entry of list) {
    const id = field(entry, "id");
    if (typeof id !== "string" || !isCustomId(id)) return one("bad_import_id", "imported");
    if (imported.some(([known]) => known === id)) return one("duplicate_import", id);
    if (isObject(entry) && Object.keys(entry).some((key) => key !== "id" && key !== "theme")) {
      return one("unknown_field", "imported");
    }
    const checked = checkAccountTheme(field(entry, "theme") ?? null);
    if (Array.isArray(checked)) return checked.map((refusal) => refusal.under(id));
    imported.push([id, accountThemeJson(checked)]);
  }
  const known = selected === NEXUS || imported.some(([id]) => id === selected) || (isSlug(selected) && !isCustomId(selected));
  if (!known) return one("unknown_choice", selected);
  return { selected, imported };
}

/**
 * The theme `record.selected` puts on: `null` for Nexus's own look, and for a built-in or catalog slug this app does
 * not hold. Refused when it names an imported theme the record lacks, or one that does not check out.
 */
export function resolveAccount(record: AccountRecord): Worn | null | Refusal {
  const id = record.selected;
  if (id === NEXUS) return null;
  const builtin = findBuiltin(id);
  if (builtin) return { id, theme: builtin };
  if (!isCustomId(id)) return null;
  const raw = record.imported.find(([imported]) => imported === id);
  if (!raw) return new Refusal("unknown_choice", id);
  const checked = checkAccountTheme(raw[1]);
  if (Array.isArray(checked)) return checked[0]!.under(id);
  return { id, theme: checked.theme };
}
