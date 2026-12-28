import { useEffect, useReducer } from 'react'
import { coloured, highlighter } from '@/ui/highlighter'
import type { Line, ParsedHunk } from './diff'

/** A run of one colour. */
export interface Token {
  content: string
  color?: string
}

type Raw = { content: string; color?: string; htmlStyle?: Record<string, string> | string }
const read = (line: Raw[]): Token[] =>
  line.map(({ content, color, htmlStyle }) => {
    const style = typeof htmlStyle === 'object' ? htmlStyle : undefined
    const dark = style?.['--shiki-dark']
    const light = style?.color ?? color
    // The highlighter's own two colours.
    // eslint-disable-next-line no-restricted-syntax
    return { content, color: light && dark ? `light-dark(${light}, ${dark})` : light }
  })

/** The old or the new text of a hunk. Its rows share it: a hunk can be a file of thousands of lines. */
interface Side {
  code: string
  places: Map<Line, number>
  colours?: Raw[][]
  /** The rows that wait for the colours. Undefined until one asks. */
  waiting?: Set<() => void>
}

const sides = new WeakMap<ParsedHunk, { old: Side; now: Side }>()
function sidesOf(hunk: ParsedHunk, language: string | undefined) {
  const side = (without: '+' | '-'): Side => {
    const lines = hunk.lines.filter((line) => line.sign !== without)
    const code = lines.map((line) => line.text).join('\n')
    // A file that was open before has its colours from the first draw.
    return { code, colours: language ? (coloured(code, language)?.tokens as Raw[][] | undefined) : undefined, places: new Map(lines.map((line, at) => [line, at])) }
  }
  return sides.get(hunk) ?? sides.set(hunk, { old: side('+'), now: side('-') }).get(hunk)!
}

function ask(side: Side, language: string) {
  side.waiting = new Set()
  const take = (result: { tokens: unknown }) => {
    side.colours = result.tokens as Raw[][]
    side.waiting!.forEach((draw) => draw())
  }
  const now = highlighter.highlight({ code: side.code, language: language as never, themes: ['github-light', 'github-dark'] }, take)
  if (now) take(now)
}

/** The colours of the hunk's lines, once the worker has them. None before, and for a language it lacks. */
export function useTokens(hunk: ParsedHunk, language: string | undefined): (line: Line) => Token[] | undefined {
  const { old, now } = sidesOf(hunk, language)
  const [, draw] = useReducer((n: number) => n + 1, 0)
  useEffect(() => {
    if (!language || !highlighter.supportsLanguage(language as never)) return
    const open = [old, now].filter((side) => !side.colours)
    for (const side of open) {
      if (!side.waiting) ask(side, language)
      side.waiting!.add(draw)
    }
    // They came at once, before this row was on the list.
    if (open.some((side) => side.colours)) draw()
    return () => open.forEach((side) => side.waiting!.delete(draw))
  }, [old, now, language])
  return (line) => {
    const side = line.sign === '-' ? old : now
    const colours = side.colours?.[side.places.get(line)!]
    return colours && read(colours)
  }
}
