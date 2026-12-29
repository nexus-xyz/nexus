/**
 * The colour theme and layout rules every Nexus app follows (crates/nexus-theme-rules), for JavaScript: the very Rust
 * the desktop runs, built to WebAssembly into this folder by packages/kit/scripts/build-theme-rules.mjs. The module is
 * inlined (bytes.ts), so it loads the same in a browser, a bundler and Node, with no file to serve.
 *
 * Not for the phone app yet: Hermes runs no WebAssembly.
 *
 *   const rules = await loadThemeRules();
 *   const checked = rules.check("account_theme", theme);
 *   if (!checked.ok) show(checked.code, checked.at);
 */
import init, {
  check as checkJson,
  contrast as contrastOf,
  decide as decideJson,
  pageHost as pageHostJson,
  themePage as themePageJson,
  trusted as trustedOf,
} from "./glue.js";
import { WASM_BASE64 } from "./bytes";

/** What to check: a theme with the account's or a catalog manifest's token set, a layout, or the account's choice. */
export type ThemeRulesKind = "account_theme" | "catalog_manifest" | "layout" | "account";

/** One refusal: a stable code (see `Refusal` in crates/nexus-theme-rules) and where it applies (`dark.nx-bg`). */
export type ThemeRulesProblem = { code: string; at: string };

/** A refused input: the first refusal's `code` and `at`, then every refusal (`codes`, `refusals`). */
export type ThemeRulesRefusal = { ok: false; code: string; at: string; codes: string[]; refusals: ThemeRulesProblem[] };

/** An accepted input, with the fields its kind answers (crates/nexus-theme-rules-wasm/src/lib.rs). */
export type ThemeRulesAccepted = { ok: true } & Record<string, unknown>;

export type ThemeRulesAnswer = ThemeRulesAccepted | ThemeRulesRefusal;

/** A theme's page, and what an answer about it covers: the theme's id, its content as written and the page. */
export type ThemePage = {
  theme: string;
  /** The theme's name, for the notice. */
  name: string;
  /** The theme as written: a new version is a new question. */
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

export interface ThemeRules {
  /** `input` checked as `kind`. */
  check(kind: ThemeRulesKind, input: unknown): ThemeRulesAnswer;
  /** WCAG contrast of two colours, in any syntax the rules read, or `NaN` when either is not one. */
  contrast(a: string, b: string): number;
  /** The page of `theme` (in the form the account keeps it) under `id`, when its layout opens the browser at one. */
  themePage(id: string, theme: unknown): ThemePage | null;
  /** The page's host, as the notice shows it: never its path. */
  pageHost(page: ThemePage): string;
  /** Whether a catalog theme's `trust` skips the question: Nexus's own (`nexus`) and `verified` do. */
  trusted(trust: string | null | undefined): boolean;
  /**
   * What to do about `page` (crates/nexus-theme-rules/src/page_notice.rs). `isTrusted`: a built-in theme, a catalog
   * theme `trusted` vouches for, or the person's own on this device. `answer`: what the person answered on this device
   * about this exact page, if anything.
   */
  decide(page: ThemePage | null, isTrusted: boolean, answer: Answer | null, arrival: Arrival): Decision;
}

function bytes(): Uint8Array {
  const text = atob(WASM_BASE64);
  const out = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i++) out[i] = text.charCodeAt(i);
  return out;
}

let loading: Promise<ThemeRules> | undefined;

/** The rules, once their WebAssembly has loaded (once per page or process). */
export function loadThemeRules(): Promise<ThemeRules> {
  loading ??= init({ module_or_path: bytes() }).then(() => ({
    check: (kind, input) => JSON.parse(checkJson(kind, JSON.stringify(input) ?? "null")) as ThemeRulesAnswer,
    contrast: (a, b) => contrastOf(a, b),
    themePage: (id, theme) => JSON.parse(themePageJson(id, JSON.stringify(theme) ?? "null")) as ThemePage | null,
    pageHost: (page) => pageHostJson(JSON.stringify(page)),
    trusted: (trust) => trustedOf(trust ?? undefined),
    decide: (page, isTrusted, answer, arrival) => decideJson(JSON.stringify(page), isTrusted, answer ?? "", arrival) as Decision,
  }));
  return loading;
}
