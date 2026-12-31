// Which system the app runs on, in Gateway's words. Never a name of the computer or of the person.

const PLATFORMS: Record<string, string> = { darwin: 'macos', win32: 'windows', web: 'web' }

/** `app.info`'s words in Gateway's fields. The OS version is its major and minor parts only, as PRIVACY.md says; a browser's stays whole. */
export function deviceOf(version: string, system: string) {
  const at = system.indexOf(' ')
  const [appVersion, appBuild = null] = version.split('+')
  const platform = PLATFORMS[at < 0 ? system : system.slice(0, at)] ?? 'linux'
  const os = at < 0 ? '' : system.slice(at + 1)
  return { appVersion: appVersion || 'unknown', appBuild, platform, osVersion: platform === 'web' ? os.slice(0, 40) || 'unknown' : majorMinor(os) }
}

/** `10.0.26100` is `10.0`, `6.8.0-45-generic` is `6.8`, else `unknown`: the rule of `nexus_desktop_core::daily_active::major_minor`. */
export function majorMinor(raw: string): string {
  const parts = raw.split('.').slice(0, 2)
  return parts.every((part) => /^\d{1,4}$/.test(part)) ? parts.join('.') : 'unknown'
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
