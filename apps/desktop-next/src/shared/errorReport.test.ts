import { describe, expect, it } from 'vitest'
import { browserOf, deviceOf } from './device'
import { errorSeen, keyOf, tellNow } from './errorReport'
import errorsRest from './rest/errors'
import feedbackRest from './rest/feedback'
import noticesRest from './rest/notices'

const folder = 'https://nexus.example/app/gpui-bundle/'
const FRAME = `    at Hn (${folder}assets/index-Ab_1-x.js:12:345)`
/** What could be a person's, in the words of their files, sessions, sign-in and organization. */
const PLANTED = ['Acme-Falcon merger', 'falcon', '/Users/ana/falcon/plan.md', 'C:\\Users\\ana\\plan.md', 'plan.md', 'ana@example.com', 'nxs_4f9a8b7c6d5e4f3a2b1c', 'sk-ant-abc123def456ghi789', 'https://acme.example/falcon?key=1', 'cs_4f9a8b7c', 'acme.example', 'Ana Souza']

const errorWith = (message: string, { name, stack, ...more }: { name?: string; stack?: string; [key: string]: unknown } = {}) =>
  Object.assign(new Error(message), { name: name ?? 'Error', stack: stack ?? `Error: ${message}\n${FRAME}`, ...more })

describe('a report', () => {
  it('has nothing of the person, wherever it stands in the error', async () => {
    for (const secret of PLANTED) {
      const errors = [
        errorWith(secret),
        errorWith(`Couldn't open ${secret}`),
        errorWith(`${secret}\nat ${secret} (${secret}:1:2)`),
        errorWith(`Cannot read properties of undefined (reading '${secret}')`),
        errorWith(`t["${secret}"] is not a function`),
        errorWith(`Unexpected token 'F', "${secret}" is not valid JSON`),
        errorWith(`Failed to fetch dynamically imported module: ${secret}`),
        errorWith('x', { name: secret }),
        errorWith('x', { code: secret, status: secret, path: secret, cause: new Error(secret) }),
        // A function that has the name of a thing, and a script that is not ours.
        errorWith('x', { stack: `Error: x\n    at Object.${secret} (${folder}assets/index-Ab_1-x.js:1:2)\n    at ${secret} (https://acme.example/${secret}.js:3:4)\n    at file:///${secret}:5:6` }),
      ]
      for (const error of errors) {
        const seen = errorSeen(error, { folder })
        expect(seen).toBeDefined()
        let sent = ''
        // A field that somebody adds to it stays here too.
        await errorsRest['errors.send']!({ errors: [{ ...seen!, title: secret }], version: '0.1.0', system: 'darwin 15.1' }, { post: async (path: string, body: unknown) => void (sent = path + JSON.stringify(body)) } as never)
        expect(sent).toContain('/v1/diagnostics/reports')
        for (const word of PLANTED) expect(sent.toLowerCase()).not.toContain(word.toLowerCase())
      }
    }
  })

  it('has these fields and no other', async () => {
    let body: unknown
    const seen = errorSeen(errorWith("Cannot read properties of undefined (reading 'x')", { name: 'TypeError' }), { folder, now: new Date(0) })!
    await errorsRest['errors.send']!({ errors: [seen], version: '0.1.0+ab12', system: 'web Chrome 143' }, { post: async (_: string, sent: unknown) => void (body = sent) } as never)
    expect(body).toEqual({
      reports: [{ kind: 'error', fatal: false, name: 'TypeError', message: 'Cannot read properties of undefined', stack: ['at index-Ab_1-x.js:12:345'], occurredAt: '1970-01-01T00:00:00.000Z', appVersion: '0.1.0', appBuild: 'ab12', platform: 'web', osVersion: 'Chrome 143' }],
    })
  })

  it('reads the places of each browser, of main and of Windows', () => {
    const stack = (text: string, of = folder) => errorSeen(errorWith('', { stack: text }), { folder: of })?.stack
    expect(stack(`Hn@${folder}assets/a-1.js:1:2\n@${folder}boot.js:3:4`)).toEqual(['at a-1.js:1:2', 'at boot.js:3:4'])
    expect(stack('Error\n    at x (/opt/Nexus App/resources/app.asar/out/main/chunks/b-2.js:5:6)', '/opt/Nexus App/resources/app.asar/out/main')).toEqual(['at b-2.js:5:6'])
    expect(stack('Error\n    at x (file:///C:/Program%20Files/Nexus/out/main/host.js:7:8)', 'C:\\Program Files\\Nexus\\out\\main')).toEqual(['at host.js:7:8'])
  })

  it('is not made of what is not ours, or is no error', () => {
    expect(errorSeen(errorWith('x', { stack: 'Error: x\n    at a (chrome-extension://abc/content.js:1:2)' }), { folder })).toBeUndefined()
    for (const thrown of ['Acme', undefined, null, { message: 'Acme' }]) expect(errorSeen(thrown, { folder })).toBeUndefined()
  })
})

it('one error is told once in six hours, and few in an hour', () => {
  const at = 1_000_000_000_000
  const hours = (count: number) => at + count * 3_600_000
  let told: Record<string, number> = {}
  const tell = (key: string, now: number) => {
    const next = tellNow(told, key, now)
    if (next) told = next
    return !!next
  }
  expect([tell('a', at), tell('a', at + 1), tell('a', hours(5)), tell('a', hours(6.1))]).toEqual([true, false, false, true])
  told = {}
  expect(Array.from({ length: 30 }, (_, one) => tell(`e${one}`, at)).filter(Boolean)).toHaveLength(10)
  expect(tell('later', hours(1.1))).toBe(true)
  // A clock that was set back holds nothing up.
  expect(tell('a', hours(-50))).toBe(true)
  const seen = errorSeen(errorWith('x'), { folder })!
  expect(keyOf(seen)).toBe('error|Error||at index-Ab_1-x.js:12:345')
})

it('says the system in words that Gateway takes', () => {
  expect(deviceOf('0.1.0', 'win32 10.0.26100')).toEqual({ appVersion: '0.1.0', appBuild: null, platform: 'windows', osVersion: '10.0' })
  expect(deviceOf('', 'web')).toEqual({ appVersion: 'unknown', appBuild: null, platform: 'web', osVersion: 'unknown' })
  expect(deviceOf('0.1.0+ab12', 'web Chrome 143')).toEqual({ appVersion: '0.1.0', appBuild: 'ab12', platform: 'web', osVersion: 'Chrome 143' })
  expect(browserOf('Mozilla/5.0 (Macintosh) AppleWebKit/605 (KHTML, like Gecko) Version/18.1 Safari/605')).toBe('Safari 18.1')
  expect(browserOf('Mozilla/5.0 Chrome/143.0.0.0 Safari/537.36 Edg/143.0.1')).toBe('Edge 143')
})

it('sends only the major and minor parts of the OS version', () => {
  const sent = (system: string) => deviceOf('0.1.0', system).osVersion
  expect(sent('win32 10.0.26100')).toBe('10.0')
  expect(sent('darwin 15.1.1')).toBe('15.1')
  expect(sent('linux 6.8.0-45-generic')).toBe('6.8')
  expect(sent('linux 24')).toBe('24')
  for (const garbled of ['linux', 'linux ', 'darwin .1', 'win32 10.0-rc', 'linux 6.8-rc1', 'darwin 12345.1', 'linux Fedora 44', 'win32 ١٠.٠']) expect(sent(garbled)).toBe('unknown')
})

it('a crash, an error report and feedback send the short OS version', async () => {
  const bodies: unknown[] = []
  const rest = { post: async (_: string, body: unknown) => void bodies.push(body) } as never
  const seen = errorSeen(errorWith('x'), { folder })!
  await errorsRest['errors.send']!({ errors: [seen], version: '0.1.0', system: 'darwin 15.1.1' }, rest)
  await noticesRest['notices.crash']!({ name: 'panic', message: 'x', occurredAt: '1970-01-01T00:00:00.000Z', version: '0.1.0', system: 'win32 10.0.26100', note: '' }, rest)
  await feedbackRest['feedback.send']!({ kind: 'bug', message: 'x', screen: '/home', version: '0.1.0', system: 'linux 6.8.0-45-generic' }, rest)
  const [report, crash, feedback] = bodies as [{ reports: { osVersion: string }[] }, { osVersion: string; crash: { osVersion: string } }, { osVersion: string }]
  expect(report.reports[0]!.osVersion).toBe('15.1')
  expect([crash.osVersion, crash.crash.osVersion]).toEqual(['10.0', '10.0'])
  expect(feedback.osVersion).toBe('6.8')
})
