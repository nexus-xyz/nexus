// Where the web app is, as the desktop app computes it (crates/nexus-client/src/config.rs `ui_url`, nexus-desktop-values
// `web_url.rs`). The Gateway's address is not the web app's: `api.nexus.inc` serves no pages.

export type UiUrlSources = {
  /** An administrator's managed config, then the person's `uiUrl` in settings.json. */
  managed?: string
  saved?: string
  env?: Record<string, string | undefined>
}

const trim = (url: string) => url.trim().replace(/\/+$/, '')

export function uiUrlFor(gateway: string, { managed, saved, env }: UiUrlSources = {}): string {
  const preset = managed || saved
  if (preset) return trim(preset)
  const core = trim(gateway)
  // The installer sets NEXUS_UI_URL with NEXUS_URL, so it is for that Gateway only.
  if (env?.NEXUS_UI_URL && (!env.NEXUS_URL || trim(env.NEXUS_URL) === core)) return trim(env.NEXUS_UI_URL)
  if (core === 'https://api.nexus.inc') return 'https://nexus.inc/app'
  if (/^https?:\/\/(localhost|127\.0\.0\.1|\[::1\]):3100$/.test(core)) return 'http://localhost:3000/app'
  return `${core}/app`
}

/** `text` when it is a page of `site` itself, over https (or on this very computer, for the makers of Nexus). */
export function ownPage(text: string, site: string): string | undefined {
  if (!URL.canParse(text) || !URL.canParse(site)) return undefined
  const url = new URL(text)
  const safe = url.protocol === 'https:' || (url.protocol === 'http:' && ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname))
  return safe && url.origin === new URL(site).origin && !url.username && !url.password ? url.href : undefined
}

/** The web app's site: its address without a trailing `/app`. */
export const webSite = (uiUrl: string) => trim(uiUrl).replace(/\/app$/, '')
