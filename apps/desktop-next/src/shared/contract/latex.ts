export type LatexPhase = 'idle' | 'waiting' | 'compiling' | 'packages'
export type LatexTrouble =
  | 'no-main' | 'choose-main' | 'main-gone' | 'untrusted' | 'offline'
  | 'too-long' | 'too-big' | 'no-compiler' | 'biber' | 'pdftex' | 'crashed'

export interface LatexProblem {
  severity: 'error' | 'warning'
  /** In the place's folder; from the root of the disk when outside; absent when the compiler names none. */
  path?: string
  /** From 1. */
  line?: number
  message: string
  /** Up to 5 lines of the log around it. */
  detail?: string
}
export interface LatexPdf {
  /** Goes up with each new PDF of this document. */
  rev: number
  size: number
  /** ms since 1970. */
  made: number
}
export interface LatexState {
  doc: string
  /** In the place's folder. */
  main: string
  run: number
  phase: LatexPhase
  /** Files downloaded so far, in phase `packages`. */
  packages?: number
  outcome?: 'ok' | 'failed' | 'stopped'
  trouble?: LatexTrouble
  /** Errors first, at most 200, no repeats. */
  problems: LatexProblem[]
  /** Last good PDF. It is old when `outcome` is not `ok`. */
  pdf?: LatexPdf
  /** The last finished run, in ms. */
  took?: number
}
export type LatexOpened =
  | { view: string; state: LatexState }
  | { view?: undefined; trouble: LatexTrouble; mains?: string[] }

/** PDF points, from the top left of the page. `page` from 1. */
export interface LatexSpot { page: number; x: number; y: number; width: number; height: number }

type Doc = { doc: string }
export interface LatexApi {
  /** `main` is a choice of the person; it is kept for `path`. Compiles if there is no PDF or an input is newer. */
  'latex.open': { params: { place: string; path: string; main?: string }; result: LatexOpened }
  'latex.keep': { params: { views: string[] }; /** Those that are gone. */ result: string[] }
  'latex.close': { params: { view: string }; result: void }
  'latex.compile': { params: Doc; result: void }
  'latex.cancel': { params: Doc; result: void }
  /** null when a newer one took its place. */
  'latex.pdf': { params: Doc & { rev: number }; result: Uint8Array | null }
  'latex.toPdf': { params: Doc & { path: string; line: number }; result: LatexSpot | null }
  'latex.toSource': { params: Doc & { page: number; x: number; y: number }; result: { path: string; line: number } | null }
}
export interface LatexEvents { 'latex.state': LatexState }
