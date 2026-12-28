import { expect, it } from 'vitest'
import { clientErrorOf, osOf } from './clientError'
import { errorSeen } from './errorReport'

const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36'
const folder = 'https://nexus.example/app/bundle/'

it('says fixed words only, whatever is in the error', () => {
  const planted = ['Dismiss Ana', 'ana@acme.example', '/home/ana/secret.txt', 'cs_4f9a', 'nxa_token', 'acme']
  const error = new TypeError(`${planted.join(' ')} is not a function`)
  error.stack = `TypeError: ${error.message}\n    at ${planted[0]} (${folder}assets/index-Ab12.js:1:2345)\n    at https://nexus.example/app/acme/sessions/cs_4f9a:1:1`
  const seen = errorSeen(error, { folder, now: new Date(0) })!
  const told = clientErrorOf({ ...seen, caught: true, view: 'session' }, '0.4.0+abc1234', MAC)
  expect(told).toEqual({ app: 'web', appVersion: '0.4.0+abc1234', os: 'macos', kind: 'render', component: 'app.session', code: 'type_error', fatal: false, occurredAt: '1970-01-01T00:00:00.000Z' })
  for (const word of [...planted, 'index-Ab12', 'nexus.example']) expect(JSON.stringify(told)).not.toContain(word)
})

it('names what it does not know by a word of its own', () => {
  const odd = clientErrorOf({ kind: 'error', fatal: true, name: 'Ana’s error', message: 'A part of the app did not load', stack: [], occurredAt: '', view: 'Ana / notes' }, '', '')
  expect(odd).toMatchObject({ appVersion: 'dev', os: 'other', kind: 'crash', component: 'app', code: 'chunk_load_error' })
  expect(clientErrorOf({ kind: 'error', fatal: false, name: 'Ana’s error', message: '', stack: [], occurredAt: '' }, '1', MAC)).toMatchObject({ kind: 'other', code: 'error' })
})

it('tells the version of a system only where the browser says the real one', () => {
  expect(osOf(MAC)).toEqual({ os: 'macos' })
  expect(osOf('Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) Version/18.1 Safari/604.1')).toEqual({ os: 'ios', osVersion: '18.1' })
  expect(osOf('Mozilla/5.0 (Linux; Android 15; Pixel 9) Chrome/143.0 Mobile')).toEqual({ os: 'android', osVersion: '15' })
  expect(osOf('Mozilla/5.0 (Windows NT 10.0; Win64; x64) Firefox/140.0')).toEqual({ os: 'windows' })
  expect(osOf('Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0')).toEqual({ os: 'linux' })
})
