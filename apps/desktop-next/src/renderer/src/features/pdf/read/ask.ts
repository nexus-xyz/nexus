import { quoteBlock } from '@/lib/quote'
import { isPdfPath } from '@/models/workbench/files'
import { citation, type Info, pagesInFile, shortTitle } from './citation'
import type { Labels } from './labels'

// A question about a passage, and how an answer to it is known to be about that file (nexus #2918, #2969).

const RULE = 'Cite the book as [p.N: "exact words"] with N the printed page; mark your own claims as yours.'

export interface Asked {
  info: Info
  path: string
  labels: Labels
  pages: readonly [first: number, last: number]
  /** The file's path as the agent reads it. */
  forAgent: string
}
/** The first message, up to where the question goes. Undefined for a passage of nothing but space. */
export function question(words: string, { info, path, labels, pages, forAgent }: Asked): string | undefined {
  const quote = quoteBlock(words)
  if (!quote) return
  const from = `${citation(info, path, labels, ...pages).split(', ').slice(0, -1).join(', ') || shortTitle(info, path)}, ${pagesInFile(labels, ...pages)}`
  return `${quote}\n\nFrom ${from}.\nPDF: ${forAgent}\n\n${RULE}\n\n`
}

/** The PDF that a message asks about. */
export function askedOf(message: string): string | undefined {
  const path = /^PDF: (.+)$/m.exec(message)?.[1]?.trim()
  return path && isPdfPath(path) ? path : undefined
}
