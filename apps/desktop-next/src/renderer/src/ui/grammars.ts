import type { LanguageInput } from 'shiki/core'

// The grammar of a language, for the colouring worker. Shiki's list has every language there is and is 10 KB packed, so
// it loads with the first one that is not among these.

const bash = () => import('shiki/langs/bash.mjs')
const c = () => import('shiki/langs/c.mjs')
const cpp = () => import('shiki/langs/cpp.mjs')
const csharp = () => import('shiki/langs/csharp.mjs')
const css = () => import('shiki/langs/css.mjs')
const diff = () => import('shiki/langs/diff.mjs')
const docker = () => import('shiki/langs/docker.mjs')
const go = () => import('shiki/langs/go.mjs')
const html = () => import('shiki/langs/html.mjs')
const java = () => import('shiki/langs/java.mjs')
const javascript = () => import('shiki/langs/javascript.mjs')
const json = () => import('shiki/langs/json.mjs')
const jsonc = () => import('shiki/langs/jsonc.mjs')
const jsx = () => import('shiki/langs/jsx.mjs')
const kotlin = () => import('shiki/langs/kotlin.mjs')
const make = () => import('shiki/langs/make.mjs')
const markdown = () => import('shiki/langs/markdown.mjs')
const php = () => import('shiki/langs/php.mjs')
const python = () => import('shiki/langs/python.mjs')
const ruby = () => import('shiki/langs/ruby.mjs')
const rust = () => import('shiki/langs/rust.mjs')
const scss = () => import('shiki/langs/scss.mjs')
const sql = () => import('shiki/langs/sql.mjs')
const svelte = () => import('shiki/langs/svelte.mjs')
const swift = () => import('shiki/langs/swift.mjs')
const toml = () => import('shiki/langs/toml.mjs')
const tsx = () => import('shiki/langs/tsx.mjs')
const typescript = () => import('shiki/langs/typescript.mjs')
const vue = () => import('shiki/langs/vue.mjs')
const xml = () => import('shiki/langs/xml.mjs')
const yaml = () => import('shiki/langs/yaml.mjs')

/** What most answers and files are in, by every name of it. */
export const USUAL: Readonly<Record<string, LanguageInput>> = {
  bash, shellscript: bash, sh: bash, shell: bash, zsh: bash,
  c,
  cpp, 'c++': cpp,
  csharp, 'c#': csharp, cs: csharp,
  css,
  diff,
  docker, dockerfile: docker,
  go,
  html,
  java,
  javascript, js: javascript, cjs: javascript, mjs: javascript,
  json,
  jsonc,
  jsx,
  kotlin, kt: kotlin, kts: kotlin,
  make, makefile: make,
  markdown, md: markdown,
  php,
  python, py: python,
  ruby, rb: ruby,
  rust, rs: rust,
  scss,
  sql,
  svelte,
  swift,
  toml,
  tsx,
  typescript, ts: typescript, cts: typescript, mts: typescript,
  vue,
  xml,
  yaml, yml: yaml,
}

export const grammarOf = async (language: string): Promise<LanguageInput> =>
  USUAL[language] ?? ((await import('shiki/langs')).bundledLanguages as Readonly<Record<string, LanguageInput>>)[language]!
