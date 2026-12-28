import { expect, it } from 'vitest'
import { activityOf } from './activity'

const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko)'
it.each([
  [`${MAC} Chrome/143.0.0.0 Safari/537.36`, { os: 'macos', browser: 'chrome', browserVersion: '143' }],
  [`${MAC} Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0`, { os: 'macos', browser: 'edge', browserVersion: '143' }],
  [`${MAC} Chrome/143.0.0.0 Safari/537.36 OPR/120.0.0.0`, { os: 'macos', browser: 'other' }],
  ['Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.1 Safari/605.1.15', { os: 'macos', browser: 'safari', browserVersion: '19' }],
  ['Mozilla/5.0 (X11; Linux x86_64; rv:146.0) Gecko/20100101 Firefox/146.0', { os: 'linux', browser: 'firefox', browserVersion: '146' }],
  ['Mozilla/5.0 (iPhone; CPU iPhone OS 19_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/143.0.1 Mobile/15E148 Safari/604.1', { os: 'ios', osVersion: '19.1', browser: 'chrome', browserVersion: '143' }],
  ['Mozilla/5.0 (Linux; Android 16; SM-S931B) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/29.0 Chrome/136.0.0.0 Mobile Safari/537.36', { os: 'android', osVersion: '16', browser: 'other' }],
  ['what is this', { os: 'other', browser: 'other' }],
])('names the browser and the system, and nothing else of %s', (agent, named) => {
  expect(activityOf('code', '0.1.0+ab12', agent)).toEqual({ surface: 'code', app: 'web', appVersion: '0.1.0+ab12', ...named })
})
