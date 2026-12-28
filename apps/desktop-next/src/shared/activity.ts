import { appVersionOf, osOf, type Os } from './clientError'

// That a person used the app in a browser, about once a minute: the website's own signal, so that its numbers go on when
// the app takes its place (its src/lib/usage-signals.ts). Every value is from a list in this file or the build's version.
// No address, no title, no id. The desktop app sends none. Gateway refuses what does not fit its patterns.

export type Surface = 'code' | 'chat' | 'review' | 'pages' | 'other'
type Browser = 'chrome' | 'safari' | 'firefox' | 'edge' | 'other'
export interface Activity {
  surface: Surface
  app: 'web'
  appVersion: string
  os: Os
  osVersion?: string
  browser: Browser
  browserVersion?: string
}

/** In this order: Opera and Samsung's name Chrome, Edge names Chrome too, and Chrome names Safari. */
const BROWSERS: [Browser, RegExp][] = [
  ['other', /\b(?:OPR|SamsungBrowser|YaBrowser|Vivaldi)\//],
  ['edge', /\bEdg(?:e|A|iOS)?\/(\d+)/],
  ['firefox', /\b(?:Firefox|FxiOS)\/(\d+)/],
  ['chrome', /\b(?:Chrome|CriOS)\/(\d+)/],
  ['safari', /\bVersion\/(\d+)[\d.]*.*\bSafari\//],
]
function browserOf(agent: string): Pick<Activity, 'browser' | 'browserVersion'> {
  for (const [browser, shape] of BROWSERS) {
    const found = shape.exec(agent)
    if (found) return { browser, ...(/^\d{1,4}$/.test(found[1] ?? '') && { browserVersion: found[1] }) }
  }
  return { browser: 'other' }
}

export const activityOf = (surface: Surface, version: string, agent: string): Activity => ({ surface, app: 'web', appVersion: appVersionOf(version), ...osOf(agent), ...browserOf(agent) })
