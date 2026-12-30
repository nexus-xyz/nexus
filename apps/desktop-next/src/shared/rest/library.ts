import { defineLater } from './api'

/** A share (a page or a chat someone shared), or one of your own pages. */
export interface LibraryRow {
  /** The share's id, or `page:<id>` for one of your pages. */
  key: string
  id: string
  own: boolean
  page: boolean
  /** The page behind a share of one. */
  pageId: string
  title: string
  format: string
  version: number
  by: string
  mine: boolean
  outside: boolean
  revoked: boolean
  /** Shared with this person to edit, too. */
  edits?: boolean
  audience: string
  /** A link that lets people outside the organization in. */
  guests?: true
  /** The same in one of four. */
  reach: 'you' | 'some' | 'org' | 'link'
  link: string
  viewerUrl: string
  updatedAt: string
}
export interface LibraryList {
  rows: LibraryRow[]
  /** Where the next part begins. Empty: this was all. */
  next: string
}
export interface LibraryData {
  withMe: LibraryList
  byMe: LibraryList
  pages: LibraryList
}

/** What a card shows of a page: the server's picture of it, or the first of what is in it. */
export type Preview =
  | { kind: 'picture'; src: string }
  | { kind: 'doc'; blocks: DocBlock[] }
  | { kind: 'sheet'; rows: SheetCell[][] }
  | { kind: 'board'; box: [number, number, number, number]; shapes: BoardShape[] }
export interface DocBlock {
  is: 'h1' | 'h2' | 'p' | 'li' | 'quote' | 'code' | 'row' | 'line'
  text: string
}
export interface SheetCell {
  text: string
  number?: true
  bold?: true
  /** Its value comes from a formula, which only the page itself works out. */
  formula?: true
}
/** `at`: x, y, width and height. `line`: the points of a stroke or a connector. */
export interface BoardShape {
  is: 'rect' | 'ellipse' | 'diamond' | 'sticky' | 'text' | 'frame' | 'line'
  at: [number, number, number, number]
  color: string
  fill?: string
  size?: string
  text?: string
  line?: [number, number][]
  arrow?: true
}

declare module './api' {
  interface RestApi {
    'library.lists': { params: void; result: LibraryData }
    /** The next part of one of the lists. */
    'library.more': { params: { list: keyof LibraryData; next: string }; result: LibraryList }
    /** One share by its id, listed or not. Null: this person has no way to it. */
    'library.share': { params: { id: string }; result: LibraryRow | null }
    /** Null: there is none, and asking again changes nothing. */
    'library.preview': { params: { page: string; version: number; format: string; outside: boolean }; result: Preview | null }
    /** `live`: the latest version, with what its editors typed since. */
    'library.frame': { params: { kind: 'share' | 'page'; id: string; version?: number; live?: true }; result: { url: string; title: string; version?: number; /** The page in it. */ page?: string } }
    'library.markdown': { params: { id: string }; result: string }
    'library.stopSharing': { params: { id: string }; result: void }
    'library.deletePage': { params: { id: string }; result: void }
  }
}

export default defineLater<'library'>(
  { 'library.lists': true, 'library.more': true, 'library.share': true, 'library.preview': true, 'library.frame': true, 'library.markdown': true, 'library.stopSharing': true, 'library.deletePage': true },
  // Only its pages need these, so they load with the first call.
  async () => (await import('./library/calls')).default,
)
