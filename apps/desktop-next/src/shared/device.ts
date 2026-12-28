// Which system the app runs on, in Gateway's words. Never a name of the computer or of the person.

const PLATFORMS: Record<string, string> = { darwin: 'macos', win32: 'windows', web: 'web' }

/** `app.info`'s words in Gateway's fields. */
export function deviceOf(version: string, system: string) {
  const at = system.indexOf(' ')
  const [appVersion, appBuild = null] = version.split('+')
  return { appVersion: appVersion || 'unknown', appBuild, platform: PLATFORMS[at < 0 ? system : system.slice(0, at)] ?? 'linux', osVersion: (at < 0 ? '' : system.slice(at + 1, at + 41)) || 'unknown' }
}

/** In this order: Edge names Chrome too, and Chrome names Safari. */
const BROWSERS: [string, RegExp][] = [
  ['Edge', /Edg\/(\d+)/],
  ['Firefox', /Firefox\/(\d+)/],
  ['Chrome', /Chrome\/(\d+)/],
  ['Safari', /Version\/(\d+(?:\.\d+)?).*Safari/],
]
/** `Chrome 143` */
export function browserOf(agent: string): string {
  for (const [name, version] of BROWSERS) {
    const found = version.exec(agent)
    if (found) return `${name} ${found[1]}`
  }
  return 'unknown'
}
