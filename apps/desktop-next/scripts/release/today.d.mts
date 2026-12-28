export interface Next {
  version: string
  url: string
  signature: string
  minimumSystem: string
  /** Not in a version from before 0.16.0-beta.4. */
  sha256?: string
  size?: number
}
/** Today's app's `latest.json`, as far as the switch looks at it. */
export interface Today {
  version: string
  readsNext?: boolean
  platforms: Record<string, { url: string; signature: string }>
  downloads: Record<string, object>
  next?: Record<string, Next>
}
export function writeNext(folder: string, version: string, base: string): Record<string, Next>
export function offered(next: Record<string, Next>, now: Today | null, systems: string[]): Today
export function withdrawn(now: Today): Today
export function text(feed: Today): string
