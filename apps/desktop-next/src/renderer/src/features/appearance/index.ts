// What other features use of the appearance: the colour theme the person chose, and how a theme's tokens map to this
// app's colours.
export { chosenPalette, wearChosen } from './chosenPalette'
export { catalogColours, fromCatalog, manifest } from './palette'

/** The question before a theme with a page is worn (themeLayout.ts), read when it is needed: it brings the sessions. */
export const askBeforeWearing = async (theme: unknown) => (await import('./themeLayout')).askBeforeWearing(theme)
