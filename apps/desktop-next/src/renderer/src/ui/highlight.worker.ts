import { codeToTokens, createShikiPrimitiveAsync, type GrammarState, type ThemedToken } from 'shiki/core'
import { createJavaScriptRegexEngine } from 'shiki/engine/javascript'
import { grammarOf } from './grammars'

// Colours code away from the page's own thread, so a long answer never makes typing wait.

interface Block {
  id: number
  code: string
  language: string
}
/** `warm`: read what most answers have before one has it. */
export type Ask = Block | 'warm'
export interface Answer {
  id: number
  tokens: ThemedToken[][]
}

const themes = { light: 'github-light', dark: 'github-dark' }
// Not `createHighlighterCore`: that brings what writes HTML too, 18 KB that nothing here asks for.
const ready = createShikiPrimitiveAsync({
  themes: [import('shiki/themes/github-light.mjs'), import('shiki/themes/github-dark.mjs')],
  langs: [],
  engine: createJavaScriptRegexEngine({ forgiving: true }),
})

/** The whole lines read last, by language. A block that grows reads only its new lines. */
const read = new Map<string, { code: string; tokens: ThemedToken[][]; state: GrammarState | undefined }>()

async function colour({ code, language }: Pick<Block, 'code' | 'language'>): Promise<ThemedToken[][]> {
  const shiki = await ready
  if (!shiki.getLoadedLanguages().includes(language)) await shiki.loadLanguage(await grammarOf(language))
  // Shiki stops a line after half a second by default. On a busy computer that leaves it half coloured.
  const tokens = (text: string, grammarState?: GrammarState) => codeToTokens(shiki, text, { lang: language, themes, grammarState, tokenizeTimeLimit: 0 })
  const had = read.get(language)
  let known = had && code.startsWith(had.code) ? had : { code: '', tokens: [], state: undefined }
  const whole = code.slice(known.code.length, code.lastIndexOf('\n') + 1)
  if (whole) {
    const next = tokens(whole.slice(0, -1), known.state)
    known = { code: known.code + whole, tokens: [...known.tokens, ...next.tokens], state: next.grammarState }
    read.set(language, known)
  }
  return [...known.tokens, ...tokens(code.slice(known.code.length), known.state).tokens]
}

/** What most answers have, with a line of each: the first line of a language is what takes long. */
const USUAL = { ts: "const a: string = f('b') // c", bash: 'cd a && b --c "d" # e', json: '{ "a": [1, true] }', tsx: 'const A = () => <a b={1}>c</a>', python: "def a(b): return f'{b}'  # c", diff: '+a', html: '<a b="c">d</a>', css: 'a { b: 1px }' }

let last: Promise<unknown> = Promise.resolve()
async function warm() {
  for (const [language, code] of Object.entries(USUAL)) {
    // Between two languages, what the page asked for meanwhile.
    await last
    await colour({ code, language }).catch(() => {})
    await new Promise((resolve) => setTimeout(resolve))
  }
}

self.onmessage = ({ data }: MessageEvent<Ask>) => {
  if (data === 'warm') return void warm()
  last = last.then(async () => {
    const tokens = await colour(data).catch((error: unknown) => {
      console.error("couldn't colour the code", error)
      return data.code.split('\n').map((content) => [{ content, offset: 0 }])
    })
    self.postMessage({ id: data.id, tokens } satisfies Answer)
  })
}
