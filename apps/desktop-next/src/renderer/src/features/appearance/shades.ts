/** The few colors that make a look. Each goes to the places of the app that wear it; one left out keeps the color of Nexus. */
export interface Shades {
  main?: string
  wall?: string
  panel?: string
  surface?: string
  text?: string
  muted?: string
  faint?: string
  line?: string
  primary?: string
  on?: string
  chip?: string
  hover?: string
  code?: string
}
const PLACES: Record<keyof Shades, readonly string[]> = {
  main: ['nx-bg'], wall: ['nx-frame', 'nx-bg-sunken'], panel: ['nx-bg-subtle'], surface: ['nx-bg-raised'], text: ['nx-fg'], muted: ['nx-fg-muted', 'nx-icon'],
  faint: ['nx-fg-faint'], line: ['nx-line'], primary: ['nx-primary'], on: ['nx-on-primary'], chip: ['nx-control-on'], hover: ['nx-hover'], code: ['nx-code-well'],
}
export const worn = (shades: Shades): Record<string, string> =>
  Object.fromEntries(Object.entries(shades).flatMap(([name, value]: [string, string | undefined]) => (value ? PLACES[name as keyof Shades].map((place) => [place, value]) : [])))
