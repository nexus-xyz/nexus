import type { BundledLanguage } from 'shiki/langs'
import type { CodeHighlighterPlugin, HighlightResult } from 'streamdown/core'
import type { Answer, Ask } from './highlight.worker'
import { LANGUAGES } from './languages'

// The highlighter of Markdown (ui/Markdown.tsx) and of anything else that shows code. The work is in a worker.

const names = LANGUAGES as BundledLanguage[]
const known = new Set<string>(names)
const MAX = 300
/** Finished blocks, the oldest first: a row that scrolls back has its colours at once. */
const done = new Map<string, HighlightResult>()
const waiting = new Map<number, (result: HighlightResult) => void>()
let worker: Worker | undefined
let next = 1

function start(): Worker {
  const made = new Worker(new URL('./highlight.worker.ts', import.meta.url), { type: 'module' })
  made.onmessage = ({ data }: MessageEvent<Answer>) => {
    waiting.get(data.id)?.({ tokens: data.tokens as HighlightResult['tokens'] })
    waiting.delete(data.id)
  }
  return made
}

/** Gets the worker ready while the app is idle, so that the first block shows with its colours. What is asked goes first. */
export const warmHighlighter = () => (worker ??= start()).postMessage('warm' satisfies Ask)

/** The colours of a finished block, if it was coloured before: they can then be there from its first draw. */
export const coloured = (code: string, language: string) => done.get(keyOf(code, language))
const keyOf = (code: string, language: string) => `${language}\n${code}`

export const highlighter: CodeHighlighterPlugin = {
  name: 'shiki',
  type: 'code-highlighter',
  supportsLanguage: (language) => known.has(language),
  getSupportedLanguages: () => names,
  getThemes: () => ['github-light', 'github-dark'],
  highlight({ code, language, isIncomplete }, answer) {
    const key = keyOf(code, language)
    const had = done.get(key)
    if (had) return had
    if (!known.has(language)) return null
    const id = next++
    waiting.set(id, (result) => {
      if (!isIncomplete) {
        done.set(key, result)
        if (done.size > MAX) done.delete(done.keys().next().value!)
      }
      answer?.(result)
    })
    ;(worker ??= start()).postMessage({ id, code, language } satisfies Ask)
    return null
  },
}
