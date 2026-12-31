import type { McpServerInput } from '../nexus-kit/protocol/types'
import { defineLater } from './api'

// The person's skills with their versions, promotion requests, and the public catalog.
// Shapes: crates/nexus-client (profile.rs, skills.rs).

export interface MySkill {
  id: string
  name: string
  description: string
  version: number
  updatedAt: string
}
export interface LibrarySkill extends MySkill {
  scope: string
  teamId: string
  approvedAt: string
}
export interface SkillDetail extends MySkill {
  versions: number[]
  files: { version: number; createdAt: string; bytes: number; sha256: string }[]
}
export interface Promotion {
  id: string
  name: string
  description: string
  state: string
  scope: string
  teamId: string
  requestedBy: string
  requestedAt: string
  note: string
  bytes: number
  sha256: string
  sourceVersion: number
  decidedBy: string
  decisionReason: string
  withdrawnBy: string
  withdrawnReason: string
  libraryVersion: number | null
}
export interface PromotionDetail extends Promotion {
  content: string
  previous: { libraryVersion: number; content: string } | null
}
export type Decision = 'approve' | 'refuse' | 'withdraw' | 'withdrawAll'
export interface Card {
  handle: string
  slug: string
  kind: string
  title: string
  summary: string
  trust: string
  installs: number | null
  /** Why staff picked it. */
  note: string
}
export type Kind = 'setup' | 'mcp' | 'theme' | 'bot'
/** One item as it was reviewed: consent is recorded for exactly this `revision`. */
export interface Install {
  handle: string
  slug: string
  kind: Kind
  title: string
  trust: string
  version: number
  revision: string
  contentHash: string
  skills: { name: string; content: string }[]
  rules: { name: string; content: string }[]
  /** What each would run or connect to, and the names of the values it needs. The catalog has no values. */
  servers: McpServerInput[]
  /** Of an MCP server: where people read about it. */
  source: string
  /** Of a theme: what it wears, as published. Null for any other kind. */
  theme: CatalogTheme | null
}
/**
 * A theme's manifest: its colours by mode in the catalog's token names (CATALOG in nexus-kit/theme-rules/tokens.ts), its
 * layout and its background. Only the shapes are read here: the theme rules check it again before the account keeps it.
 */
export interface CatalogTheme {
  light?: Record<string, string>
  dark?: Record<string, string>
  layout?: unknown
  background?: unknown
}

/** What the page of a setup says under its name. */
export const setupSummary = (skills: number, servers: number) => `My setup: ${[skills && `${skills} ${skills === 1 ? 'skill' : 'skills'}`, servers && `${servers} ${servers === 1 ? 'MCP server' : 'MCP servers'}`].filter(Boolean).join(' and ')}.`

declare module './api' {
  interface RestApi {
    'catalog.mine': { params: void; result: MySkill[] }
    /** Null: this Gateway has no library. */
    'catalog.library': { params: void; result: LibrarySkill[] | null }
    'catalog.skill': { params: { id: string }; result: SkillDetail }
    'catalog.skillFile': { params: { id: string; version: number }; result: { content: string } }
    /** A new skill, or the next version of one when `id` and `base` are set. */
    'catalog.save': { params: { content: string; id?: string; base?: number }; result: void }
    'catalog.remove': { params: { id: string }; result: void }
    /** `existing`: a request for this version is already open. */
    'catalog.requestPromotion': { params: { id: string; version: number; team?: string; note?: string }; result: { existing: string } }
    'catalog.promotions': { params: { mine: boolean; state: string; cursor?: string }; result: { promotions: Promotion[]; next: string } }
    'catalog.promotion': { params: { id: string }; result: PromotionDetail }
    /** Gateway demands a reason to refuse. */
    'catalog.decide': { params: { id: string; action: Decision; reason?: string }; result: void }
    /** The setups the person published, by slug; a setup published from here takes the skill's name. */
    'catalog.published': { params: void; result: { slug: string; handle: string; unlisted: boolean }[] }
    'catalog.publish': { params: { id: string; name: string; description: string; version: number; details?: { title: string; slug: string; summary: string; visibility: 'public' | 'unlisted'; update: boolean } }; result: { handle: string; slug: string } }
    /** Several skills and MCP servers as one setup, under the name "My setup". A server that may hold a key is refused. */
    'catalog.publishSetup': { params: { skills: { id: string; version: number }[]; servers: McpServerInput[] }; result: { handle: string; slug: string } }
    /** The kinds this Gateway refuses; their chips are left out. */
    'catalog.refusedKinds': { params: void; result: string[] }
    'catalog.picks': { params: void; result: Card[] }
    /** `refused`: the Gateway doesn't know this kind. */
    'catalog.browse': { params: { sort: 'installs' | 'recent'; kind?: string; q?: string; cursor?: string }; result: { items: Card[]; next: string; refused: boolean } }
    'catalog.installed': { params: void; result: { handle: string; slug: string; title: string; version: number; latest?: number; update: boolean }[] | null }
    'catalog.uninstall': { params: { handle: string; slug: string }; result: void }
    'catalog.preview': { params: { handle: string; slug: string }; result: Install }
    /** `renew`: the item changed since it was reviewed. Nothing was recorded. */
    'catalog.install': { params: { item: Install; referrer?: string }; result: { renew: boolean } }
    /** A theme's image by its hash (64 lower-case hex), as a `data:image/png` URL. Null: Gateway has none for this account. */
    'catalog.asset': { params: { hash: string }; result: string | null }
  }
}

export default defineLater<'catalog'>(
  {
    'catalog.mine': true,
    'catalog.library': true,
    'catalog.skill': true,
    'catalog.skillFile': true,
    'catalog.save': true,
    'catalog.remove': true,
    'catalog.requestPromotion': true,
    'catalog.promotions': true,
    'catalog.promotion': true,
    'catalog.decide': true,
    'catalog.published': true,
    'catalog.publish': true,
    'catalog.publishSetup': true,
    'catalog.refusedKinds': true,
    'catalog.picks': true,
    'catalog.browse': true,
    'catalog.installed': true,
    'catalog.uninstall': true,
    'catalog.preview': true,
    'catalog.install': true,
    'catalog.asset': true,
  },
  // Only the pages of skills and the consent to a link need these.
  async () => (await import('./catalog/calls')).default,
)
