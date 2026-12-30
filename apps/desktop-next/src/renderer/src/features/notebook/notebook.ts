// A notebook as the view draws it. `read.ts` makes it from the file. A part that cannot be read is a value here, so that
// one broken cell never hides the rest.

export interface Notebook {
  /** The language of its code, as the highlighter names it. */
  language: string
  cells: readonly Cell[]
}

export type Opened = { kind: 'notebook'; notebook: Notebook } | { kind: 'unreadable'; why: 'not-json' | 'not-a-notebook' } | { kind: 'old-format'; version: number }

/** `key` stays the same while the file changes around the cell. `at` counts from 1. */
export type Cell = { key: string; at: number } & (
  | { kind: 'markdown'; source: string; attachments: ReadonlyMap<string, Picture> }
  | { kind: 'code'; source: string; count?: number; outputs: readonly Output[] }
  | { kind: 'raw'; source: string }
  | { kind: 'broken' }
)

export const PICTURE_TYPES = ['image/png', 'image/jpeg', 'image/gif', 'image/webp', 'image/svg+xml'] as const

export interface Picture {
  type: (typeof PICTURE_TYPES)[number]
  /** The markup of an SVG. Base64 of any other. */
  data: string
}

/** The richest form of an output that can be shown safely. `plain` is what the notebook gives for a reader without it. */
export type Output =
  /** Text with its terminal colours. Neighbours of one stream are one output. */
  | { kind: 'text'; from: 'stdout' | 'stderr' | 'result'; text: string }
  /** `trace` has terminal colours. */
  | { kind: 'error'; name: string; message: string; trace: string }
  | { kind: 'picture'; picture: Picture; plain?: string }
  /** Hostile: never draw it in the app's own page. `scripts`: a part of it will not show. */
  | { kind: 'html'; html: string; scripts: boolean; plain?: string }
  | { kind: 'latex'; tex: string; plain?: string }
  | { kind: 'markdown'; text: string }
  | { kind: 'unsupported'; type: string; plain?: string }
