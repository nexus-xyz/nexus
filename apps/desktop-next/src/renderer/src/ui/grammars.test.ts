import { codeToTokens, createShikiPrimitiveAsync } from 'shiki/core'
import { createJavaScriptRegexEngine } from 'shiki/engine/javascript'
import { bundledLanguages } from 'shiki/langs'
import { expect, it } from 'vitest'
import { grammarOf, USUAL } from './grammars'
import { LANGUAGES } from './languages'

// The engine of the worker leaves out what it cannot read of a grammar and says nothing. So each language that people
// have in a project must give more than one colour here, with the worker's own settings.
const CODE: Record<string, string> = {
  astro: '---\nconst a = 1\n---\n<p class="b">{a}</p>', bash: 'if [ "$a" = b ]; then echo "c"; fi # d', c: 'int main(void) { return 0; } // a', cmake: 'set(A "b") # c',
  cpp: 'class A { public: int b = 1; }; // c', csharp: 'public class A { string b = "c"; }', css: '.a { color: red; }', scss: '$a: 1px; .b { &:hover { c: $a; } }',
  diff: '+a\n-b', elixir: 'def a(b), do: "c" # d', erb: '<p><%= a.b "c" %></p>', go: 'func main() { a := "b" } // c', graphql: 'type A { b: String! }',
  html: '<a href="b">c</a>', java: 'public class A { int b = 1; }', javascript: "/** @param {string} a */\nconst a = 'b'", json: '{ "a": [1, true] }',
  kotlin: 'fun main() { val a = "b" }', lua: 'local a = "b" -- c', make: 'a: b\n\t$(CC) -o a b', markdown: '# a\n\n**b** `c`', php: '<?php echo "a"; // b',
  proto: 'message A { string b = 1; }', python: "def a(b): return 'c'  # d", ruby: "def a = 'b' # c", rust: 'fn main() { let a = "b"; } // c', scala: 'val a: Int = 1 // b',
  sql: "select a from b where c = 'd'", svelte: '<script>let a = 1</script>\n<p>{a}</p>', swift: 'let a: String = "b" // c', toml: '[a]\nb = "c"',
  tsx: 'const A = () => <a b={1}>c</a>', typescript: "const a: string = 'b'", yaml: 'a: "b" # c', zig: 'const a: u8 = 1; // b',
}

it.each(Object.entries(CODE))('colours %s', async (language, code) => {
  const shiki = await createShikiPrimitiveAsync({ themes: [import('shiki/themes/github-light.mjs')], langs: [await grammarOf(language)], engine: createJavaScriptRegexEngine({ forgiving: true }) })
  const { tokens } = codeToTokens(shiki, code, { lang: language, theme: 'github-light', tokenizeTimeLimit: 0 })
  expect(new Set(tokens.flat().map(({ color }) => color)).size).toBeGreaterThan(1)
})

it('the usual languages are those of the whole list, by every name they have', async () => {
  const grammar = async (one: unknown) => (await (one as () => Promise<{ default: unknown }>)()).default
  const usual = new Map<unknown, string>()
  for (const [name, one] of Object.entries(USUAL)) {
    const same = await grammar(one)
    expect(same, name).toEqual(await grammar(bundledLanguages[name as keyof typeof bundledLanguages]))
    usual.set(JSON.stringify(same), name)
  }
  // Another name of one of them would load the whole list for a language that is here.
  for (const name of LANGUAGES) if (!(name in USUAL)) expect(usual.get(JSON.stringify(await grammar(bundledLanguages[name as keyof typeof bundledLanguages]))), name).toBeUndefined()
})
