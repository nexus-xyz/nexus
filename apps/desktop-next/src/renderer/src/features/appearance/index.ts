import type { Background } from '@shared/nexus-kit/theme-rules/background'
import type { CatalogTheme } from '@shared/rest/catalog'
import type { Colours } from './publish/agentScene'

// What other features use of the appearance: the colour theme the person chose, and how a theme's tokens map to this
// app's colours.
export { chosenPalette, wearChosen } from './chosenPalette'
export { catalogColours, manifest } from './palette'

/** A catalog theme as the account keeps it (catalogTheme.ts), read when a theme is installed. Throws why it can't be. */
export const fromCatalog = async (title: string, published: CatalogTheme) => (await import('./catalogTheme')).fromCatalog(title, published)

/** An agent's proposed background, ready to show, and worn on the person's Keep (publish/agentScene.ts), read when an agent proposes one. */
export const sceneOfProposal = async (raw: unknown) => (await import('./publish/agentScene')).sceneOfProposal(raw)
export const wearProposal = async (scene: Background, colours: Colours) => (await import('./publish/agentScene')).wearProposal(scene, colours)

/** The question before a theme with a page is worn (themeLayout.ts), read when it is needed: it brings the sessions. */
export const askBeforeWearing = async (theme: unknown) => (await import('./themeLayout')).askBeforeWearing(theme)
