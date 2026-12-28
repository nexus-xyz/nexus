/**
 * The colour theme and layout rules every Nexus app follows, in TypeScript. The Rust crate crates/nexus-theme-rules
 * keeps the same rules for the desktop and the server; both run the shared cases in packages/kit/fixtures/theme-rules,
 * so they accept and refuse the same input with the same codes.
 *
 *   const checked = check("account_theme", theme);
 *   if (!checked.ok) show(checked.code, checked.at);
 */
import { check, type ThemeRulesAnswer, type ThemeRulesKind } from "./check";
import { contrast as contrastOf, parse, parseCss } from "./colour";

export { check, refused } from "./check";
export type { ThemeRulesAccepted, ThemeRulesAnswer, ThemeRulesKind, ThemeRulesProblem, ThemeRulesRefusal } from "./check";
export { MIN_CONTRAST } from "./colour";
export { contentHash, decide, pageHost, themePage, trusted } from "./page-notice";
export type { Answer, Arrival, Decision, ThemePage } from "./page-notice";

/** WCAG contrast of two colours, in any syntax the rules read, or `NaN` when either is not one. */
export function contrast(a: string, b: string): number {
  const read = (text: string) => parse(text) ?? parseCss(text);
  const first = read(a);
  const second = read(b);
  return first && second ? contrastOf(first, second) : NaN;
}

export interface ThemeRules {
  /** `input` checked as `kind`. */
  check(kind: ThemeRulesKind, input: unknown): ThemeRulesAnswer;
  /** WCAG contrast of two colours, in any syntax the rules read, or `NaN` when either is not one. */
  contrast(a: string, b: string): number;
}

const RULES: ThemeRules = { check, contrast };

/** The rules, as an object. They need no loading; the promise is kept for callers of the WebAssembly build. */
export function loadThemeRules(): Promise<ThemeRules> {
  return Promise.resolve(RULES);
}
