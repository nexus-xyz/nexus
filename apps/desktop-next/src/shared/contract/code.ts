// What the editor asks about a file of a folder on this computer, and the core protocol has no word for: who wrote its
// lines, and what an installed language server knows. The page names a session or a project (`project:<id>`) and a path
// in its folder. The host finds the folder itself, and answers nothing about a file outside of it.

export interface BlameCommit {
  author: string
  /** Seconds since 1970. */
  time: number
  summary: string
}
export interface Blame {
  commits: BlameCommit[]
  /** For each line of the last commit's file: its commit in `commits`, or -1. */
  lines: number[]
}

/** From 0, in UTF-16 units, as the language servers count. */
export interface CodePosition {
  line: number
  character: number
}
export interface CodeRange {
  start: CodePosition
  end: CodePosition
}
export interface CodeEdit {
  range: CodeRange
  text: string
}
export interface CodeProblem {
  range: CodeRange
  severity: 'error' | 'warning' | 'info' | 'hint'
  message: string
  source?: string
}
export interface CodeCompletion {
  label: string
  detail?: string
  /** Markdown. */
  info?: string
  /** What the server calls it, such as `function` or `keyword`. */
  kind?: string
  sort?: string
  filter?: string
  insert: string
  /** `insert` has places to fill in: `${1:name}`. */
  snippet: boolean
  range?: CodeRange
}
export interface CodeTarget {
  /** In the folder, or from the root of the disk when it is outside of it. */
  path: string
  /** From 1. */
  line: number
}

/** Why there are no AI suggestions. */
export type SuggestProblem = 'auth' | 'missing' | 'policy' | 'policy-unknown' | 'configuration' | 'unavailable'

export interface CodeApi {
  /** Whether the person's organization, their Codex and its ChatGPT plan can suggest code. No code goes anywhere. */
  'code.suggestCheck': { params: void; result: SuggestProblem | null }
  /** The next words at the cursor, as the model gave them. A new question ends the one before it. */
  'code.suggest': { params: { language: string; prefix: string; suffix: string }; result: { text: string | null } | { problem: SuggestProblem } }
  /** Null: not in a repository, or not in its last commit. */
  'code.blame': { params: { place: string; path: string }; result: Blame | null }
  /**
   * Opens the text for the language server of its kind of file. `doc` is the page's own name for it. Null: no
   * server for it is installed here. `off`: there is one, and it runs once the person trusts the folder.
   */
  'code.open': { params: { doc: string; place: string; path: string; text: string }; result: { server: string; formats: boolean } | { server: string; off: 'trust' } | null }
  'code.change': { params: { doc: string; version: number; text: string }; result: void }
  'code.saved': { params: { doc: string; text: string }; result: void }
  'code.close': { params: { doc: string }; result: void }
  /** Still open: the host closes what no window has named for a while. The ones it does not have any more. */
  'code.keep': { params: { docs: string[] }; result: string[] }
  /** Markdown. */
  'code.hover': { params: { doc: string; version: number; at: CodePosition }; result: { text: string; range?: CodeRange } | null }
  'code.definition': { params: { doc: string; version: number; at: CodePosition }; result: CodeTarget | null }
  'code.complete': { params: { doc: string; version: number; at: CodePosition; typed?: string }; result: CodeCompletion[] }
  'code.format': { params: { doc: string; version: number; tab: number }; result: CodeEdit[] }
}

export interface CodeEvents {
  'code.problems': { doc: string; version: number; problems: CodeProblem[] }
  /** The server ended: nothing more comes for these. */
  'code.gone': { docs: string[] }
}
