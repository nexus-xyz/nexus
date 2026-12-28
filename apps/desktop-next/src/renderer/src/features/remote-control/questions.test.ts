import { describe, expect, it } from 'vitest'
import type { RemoteControlState, RemoteView } from '@shared/contract'
import { controlledLine, keyOf, nextQuestion, titleOf } from './questions'

const view = (control: Partial<RemoteControlState> | null, rest: Partial<RemoteView> = {}): RemoteView => ({
  device: { state: 'trusted', code: 'S6324WBKGOCM3TNW', trust: 'approvals' },
  control: control && { available: true, enabled: false, endToEnd: false, ...control },
  freshSignIn: true,
  names: {},
  ...rest,
})
const phone = { deviceId: 'dev_phone', name: 'iPhone', askedAt: 10 }
const none = new Set<string>()

describe('what Remote control asks', () => {
  it('asks once whether to turn it on, after a sign-in', () => {
    const question = nextQuestion(view({}), none)
    expect(question).toEqual({ kind: 'consent' })
    expect(titleOf(question!)).toBe('Enable Remote control on this computer?')
    // "Not now" holds for the run, and an answer ends it.
    expect(nextQuestion(view({}), new Set([keyOf(question!)]))).toBeNull()
    expect(nextQuestion(view({ consent: true, enabled: true }), none)).toBeNull()
    expect(nextQuestion(view({ consent: false }), none)).toBeNull()
  })

  it('never asks an organization that keeps sessions end-to-end encrypted, nor before Gateway said', () => {
    expect(nextQuestion(view({ endToEnd: true }), none)).toBeNull()
    expect(nextQuestion(view({ endToEnd: undefined }), none)).toBeNull()
  })

  it('asks nothing while it cannot work', () => {
    expect(nextQuestion(view({ available: false }), none)).toBeNull()
    expect(nextQuestion(view(null), none)).toBeNull()
    expect(nextQuestion(view({}, { blocked: 'update' }), none)).toBeNull()
    expect(nextQuestion(null, none)).toBeNull()
  })

  it('asks first about a device that waits, by its name', () => {
    const question = nextQuestion(view({ consent: true, enabled: true, asks: [phone] }), none)
    expect(question).toEqual({ kind: 'control', ask: phone })
    expect(titleOf(question!)).toBe('Allow iPhone to control this computer?')
    expect(titleOf({ kind: 'control', ask: { deviceId: 'd', browser: true, askedAt: 1 } })).toBe('Allow a browser to control this computer?')
    // "Later" holds this ask; the same device asking again later asks again.
    expect(nextQuestion(view({ consent: true, enabled: true, asks: [phone] }), new Set([keyOf(question!)]))).toBeNull()
    expect(nextQuestion(view({ consent: true, enabled: true, asks: [{ ...phone, askedAt: 11 }] }), new Set([keyOf(question!)]))).not.toBeNull()
  })

  it('asks when a phone wants Remote control on', () => {
    const question = nextQuestion(view({ consent: true, turnOnAsks: [phone] }), none)
    expect(question).toEqual({ kind: 'turn-on', ask: phone })
    expect(titleOf(question!)).toBe('iPhone wants to use this computer')
    expect(titleOf({ kind: 'turn-on', ask: { deviceId: 'd', askedAt: 1 } })).toBe('Your phone wants to use this computer')
  })
})

describe('the session that a device controlled', () => {
  it('says which one and when, for ten minutes', () => {
    const at = 1_000_000_000
    expect(controlledLine({ deviceId: 'dev_phone', name: 'iPhone', at }, at + 2 * 60_000)).toBe('Controlled from iPhone · 2 min ago')
    expect(controlledLine({ deviceId: 'dev_phone', at }, at)).toBe('Controlled from another device · just now')
    expect(controlledLine({ deviceId: 'dev_phone', name: 'iPhone', at }, at + 10 * 60_000)).toBeNull()
    expect(controlledLine(null)).toBeNull()
  })
})
