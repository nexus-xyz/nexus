import { defineLater } from './api'

export interface Palette {
  version: 1
  name: string
  description?: string
  light?: Record<string, string>
  dark?: Record<string, string>
  /** How the theme arranges the workspace. Kept as it came, so that a save never drops it; features/appearance/themeLayout.ts wears what the rules accept. */
  layout?: unknown
  /** What the theme draws behind the page (a pixel scene). Kept as it came, like `layout`; features/backgrounds reads it. */
  background?: unknown
}
export interface Choices {
  selected: string
  imported: { id: string; theme: Palette }[]
  version: number
}
declare module './api' {
  interface RestApi {
    'colours.read': { params: void; result: Choices | null }
    'colours.save': { params: Choices; result: Choices }
    'colours.publish': { params: { slug: string; title: string; summary: string; manifest: object }; result: { handle: string; slug: string } }
  }
}

export default defineLater<'colours'>({ 'colours.read': true, 'colours.save': true, 'colours.publish': true }, async () => (await import('./colours/calls')).default)
