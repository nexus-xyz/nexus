import { defineLater } from './api'
import type { Readers } from './share'

// One page of your own, and the comments on a page.

export type Audience = 'org' | 'teams' | 'people' | 'external' | 'public'
export interface PageShare {
  id: string
  audience: Audience
  role: 'view' | 'edit'
  people: string[]
  teams: string[]
  /** 0: always the latest. */
  version: number
  link: string
  expiresAt: string
  /** Of a link that goes outside the organization. Null: they could not be read. */
  readers?: Readers | null
}
export interface Sharing {
  latestVersion: number
  /** Active links, newest first. */
  shares: PageShare[]
  /** Why the organization's rules turn an audience off, for this person. */
  blocked: Partial<Record<Audience, string>>
  /** The organization's rule for public links. */
  expiry: { maxDays?: number; required: boolean }
  /** What may be picked: a team by its slug, a member by their email. */
  teams: Choice[]
  people: Choice[]
  /** Who shares: the owner of the page. */
  me: { name: string; email: string }
  /** The organization's name. Empty: a personal workspace, which has nobody else in it. */
  org: string
}
export interface Choice {
  id: string
  label: string
}
export interface ShareBody {
  audience: Audience
  role: 'view' | 'edit'
  people?: string[]
  teams?: string[]
  version?: number
  expiresIn?: string
  /** Keeps the open public link's own expiry. */
  expiresAt?: string
}
/** People who come to, or leave, a link for named people outside. The link and its history stay. */
export interface PeopleChange {
  id: string
  grant: string[]
  remove: string[]
}
/** A page as a file, as Gateway makes it. */
export type ExportFormat = 'png' | 'svg' | 'pdf' | 'pptx' | 'html' | 'zip'
export interface ExportedFile {
  name: string
  /** Base64. */
  data: string
  /** The boards or slides that are not in it. */
  missing: string[]
}
export interface PageVersion {
  version: number
  title: string
  at: string
}
/** What a design's board asks Nexus for. */
export type BoardAsk = 'regenerate' | 'variants' | 'keep'

export interface PageComment {
  id: string
  threadId: string
  author: string
  mine: boolean
  body: string
  quote: string
  /** The spot on a design's board, instead of a passage. */
  pin?: PagePin
  /** The version it was made on. */
  version: number
  resolved: boolean
  /** The session an older app's "Ask Nexus" opened: such a reply is only its mark. */
  chat?: string
  at: string
}
/** A point on a board, in the board's pixels, and the part under it when the canvas knew one. Gateway takes no other field. */
export interface PagePin {
  board: string
  x: number
  y: number
  at?: number
  tag?: string
  layer?: string
  path?: string
  px?: number
  py?: number
}
/** Where in the page a thread is. Nothing: it is about the whole page. */
export interface Anchor {
  quote?: string
  prefix?: string
  suffix?: string
  pin?: PagePin
}

/** The longest comment Gateway takes. */
export const MAX_COMMENT = 4000

declare module './api' {
  interface RestApi {
    /** A new page of the person's own. */
    'pages.create': { params: { title: string; format: string; content: string }; result: { id: string } }
    'pages.page': { params: { id: string }; result: { title: string; format: string; version: number } }
    'pages.sharing': { params: { id: string }; result: Sharing }
    /** Makes the new links, then changes the one for people outside, then ends the ones they replace. If one can't be made, all the old ones stay. */
    'pages.setAccess': { params: { id: string; create: ShareBody[]; end: string[]; people?: PeopleChange }; result: void }
    'pages.versions': { params: { id: string }; result: PageVersion[] }
    /** Of a design or a deck, `board` is one of its boards by name, or a slide by its number. */
    'pages.export': { params: { id: string; format: ExportFormat; version?: number; board?: string; scale?: 1 | 2 }; result: ExportedFile }
    /** Copies a page that someone shared into one of your own, with a session on the copy. Answers the session. */
    'pages.remix': { params: { share: string }; result: { session: string } }
    /** Opens a session on the page for a change of one board. `instruction` is the message to send there. */
    'pages.askBoard': { params: { id: string; ask: BoardAsk; board: string }; result: { session: string; instruction: string } }
    'pages.source': { params: { id: string; version: number }; result: string }
    'pages.comments': { params: { id: string }; result: { comments: PageComment[]; owner: boolean } }
    /** Answers the comment's id. */
    'pages.comment': { params: { id: string; body: string; threadId?: string; version?: number; anchor?: Anchor }; result: { id: string } }
    'pages.resolve': { params: { id: string; comment: string; resolved: boolean }; result: void }
    'pages.deleteComment': { params: { id: string; comment: string }; result: void }
  }
}

export default defineLater<'pages'>(
  { 'pages.create': true, 'pages.page': true, 'pages.sharing': true, 'pages.setAccess': true, 'pages.versions': true, 'pages.export': true, 'pages.remix': true, 'pages.askBoard': true, 'pages.source': true, 'pages.comments': true, 'pages.comment': true, 'pages.resolve': true, 'pages.deleteComment': true },
  // Only a page and its Share need these, so they load with the first call.
  async () => (await import('./pages/calls')).default,
)
