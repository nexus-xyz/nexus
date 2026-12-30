import type { Api, Blame, CodeCompletion, CodeEvents, CodeProblem } from '@shared/contract'

// What the dev page's computer says about code. A small part of what a language server would say, for the pictures.

type Push = (event: 'code.problems', payload: CodeEvents['code.problems']) => void
type Of<M extends keyof Api> = Api[M]['params']

export const blame = (path: string): Blame | null =>
  path.endsWith('.local')
    ? null
    : { commits: [{ author: 'Maya Ortiz', time: 1_764_000_000, summary: 'Sign in with a passkey' }, { author: 'Sam Example', time: 1_762_500_000, summary: 'Start of the site' }], lines: Array.from({ length: 80 }, (_, line) => (line > 2 ? 0 : 1)) }

const texts = new Map<string, string>()

/** `unknownName` is a name that the file does not have. */
const problemsIn = (text: string): CodeProblem[] =>
  text.split('\n').flatMap((line, at) => [...line.matchAll(/unknownName/g)].map(({ index }) => ({ range: { start: { line: at, character: index }, end: { line: at, character: index + 11 } }, severity: 'error' as const, message: "Cannot find name 'unknownName'.", source: 'ts' })))

const tell = (doc: string, version: number, text: string, push: Push) => {
  texts.set(doc, text)
  setTimeout(() => push('code.problems', { doc, version, problems: problemsIn(text) }), 100)
}

export function open({ doc, path, text }: Of<'code.open'>, push: Push): Api['code.open']['result'] {
  if (path.endsWith('.rs')) return { server: 'rust-analyzer', off: 'trust' }
  if (!/\.tsx?$/.test(path)) return null
  tell(doc, 1, text, push)
  return { server: 'typescript-language-server', formats: true }
}
export const change = ({ doc, version, text }: Of<'code.change'>, push: Push) => tell(doc, version, text, push)

export function hover({ doc, at }: Of<'code.hover'>): Api['code.hover']['result'] {
  const line = texts.get(doc)?.split('\n')[at.line] ?? ''
  const word = [...line.matchAll(/\w+/g)].find(({ index, 0: found }) => index <= at.character && at.character <= index + found.length)
  if (word?.[0] !== 'safeNext') return null
  return { text: '```typescript\n(alias) function safeNext(next: string | null): string\n```\nOnly paths of this site.', range: { start: { line: at.line, character: word.index }, end: { line: at.line, character: word.index + word[0].length } } }
}

export const completions: CodeCompletion[] = [
  { label: 'session', kind: 'constant', detail: 'const session: Sessions', insert: 'session', snippet: false },
  { label: 'searchParams', kind: 'property', detail: 'URLSearchParams', insert: 'searchParams', snippet: false },
  { label: 'setTimeout', kind: 'function', detail: 'function setTimeout()', insert: 'setTimeout(${1:run}, ${2:wait})', snippet: true },
]
