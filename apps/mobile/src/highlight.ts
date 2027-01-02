import type { HighlighterCore, ThemedToken } from "shiki/core";

// Nexus UI's code blocks (code-block.tsx): Shiki with github-light and github-dark-default, the same aliases and
// colour replacements, so code is coloured alike on the web and the phone. The JavaScript regex engine at ES2018,
// because Hermes runs no WebAssembly and lacks the newer RegExp flags; forgiving, because Hermes still rejects a few
// patterns in some grammars (Python's and Bash's left whole blocks plain), and this skips just those patterns.
// A fixed set of languages (about 1 MB of grammars); any other stays plain. Load more on demand if missed.
// Shiki loads with the first code block, not with the app. The root layout draws Markdown, Metro runs every module a
// file imports when that file loads, and each grammar parses its JSON as it loads: imported above, all of it ran at
// each start.
/* eslint-disable @typescript-eslint/no-require-imports */
function setUp(): HighlighterCore {
  const { createHighlighterCoreSync } = require("shiki/core") as typeof import("shiki/core");
  const { createJavaScriptRegexEngine } = require("shiki/engine/javascript") as typeof import("shiki/engine/javascript");
  const langs = [
    require("shiki/langs/bash.mjs") as typeof import("shiki/langs/bash.mjs"),
    require("shiki/langs/css.mjs") as typeof import("shiki/langs/css.mjs"),
    require("shiki/langs/diff.mjs") as typeof import("shiki/langs/diff.mjs"),
    require("shiki/langs/go.mjs") as typeof import("shiki/langs/go.mjs"),
    require("shiki/langs/html.mjs") as typeof import("shiki/langs/html.mjs"),
    require("shiki/langs/javascript.mjs") as typeof import("shiki/langs/javascript.mjs"),
    require("shiki/langs/json.mjs") as typeof import("shiki/langs/json.mjs"),
    require("shiki/langs/kotlin.mjs") as typeof import("shiki/langs/kotlin.mjs"),
    require("shiki/langs/python.mjs") as typeof import("shiki/langs/python.mjs"),
    require("shiki/langs/rust.mjs") as typeof import("shiki/langs/rust.mjs"),
    require("shiki/langs/sql.mjs") as typeof import("shiki/langs/sql.mjs"),
    require("shiki/langs/swift.mjs") as typeof import("shiki/langs/swift.mjs"),
    require("shiki/langs/tsx.mjs") as typeof import("shiki/langs/tsx.mjs"),
    require("shiki/langs/typescript.mjs") as typeof import("shiki/langs/typescript.mjs"),
    require("shiki/langs/yaml.mjs") as typeof import("shiki/langs/yaml.mjs"),
  ].map((module) => module.default);
  const githubLight = (require("shiki/themes/github-light.mjs") as typeof import("shiki/themes/github-light.mjs")).default;
  const githubDark = (require("shiki/themes/github-dark-default.mjs") as typeof import("shiki/themes/github-dark-default.mjs")).default;
  return createHighlighterCoreSync({ engine: createJavaScriptRegexEngine({ target: "ES2018", forgiving: true }), langs, themes: [githubLight, githubDark] });
}
/* eslint-enable @typescript-eslint/no-require-imports */
const ALIASES: Record<string, string> = { sh: "bash", shell: "bash", zsh: "bash", console: "bash", py: "python", ts: "typescript", js: "javascript", yml: "yaml", rs: "rust", golang: "go", jsx: "javascript" };
// Shiki's github-light at WCAG AA on a light code ground (Nexus UI's lib/code-colors.ts).
const REPLACEMENTS: Record<string, string> = { "#d73a49": "#cf222e", "#e36209": "#bc4c00", "#22863a": "#1a7f37" };

let highlighter: HighlighterCore | undefined;
// A language's first call also compiles its grammar's regexes, and Shiki counts that time against its per-line limit
// (500 ms). On a slow phone or CI runner the line ran out of time and came back as one plain token. So the first call
// runs with no limit (0), and later calls keep Shiki's.
const compiled = new Set<string>();

/** The code's lines as coloured tokens, or undefined for a language not loaded (or a grammar that fails). */
export function highlight(code: string, language: string | undefined, dark: boolean): ThemedToken[][] | undefined {
  if (!language) return undefined;
  const lang = ALIASES[language.toLowerCase()] ?? language.toLowerCase();
  try {
    highlighter ??= setUp();
    if (!highlighter.getLoadedLanguages().includes(lang)) return undefined;
    const theme = dark ? "github-dark-default" : "github-light";
    const tokens = highlighter.codeToTokensBase(code, { lang, theme, colorReplacements: REPLACEMENTS, ...(compiled.has(lang) ? {} : { tokenizeTimeLimit: 0 }) });
    compiled.add(lang);
    return tokens;
  } catch {
    return undefined;
  }
}
