// The pages that features add to the settings, in one part: the app gets it when it is idle, and Settings and the palette
// wait for it (`settingsPages` of models/registry).
export const pages = import.meta.glob('../features/*/settingsPages.ts', { eager: true })
