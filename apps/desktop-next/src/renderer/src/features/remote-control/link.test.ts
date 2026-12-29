import { describe, expect, it } from 'vitest'
import type { RemoteSetup, RemoteView } from '@shared/contract'
import { linkLine, stepOf } from './RemoteControl'

const approver = { id: 'phone', name: 'iPhone', code: 'K7QH2MZP4XWDJRTA' }
const view = (setup: RemoteSetup | null): RemoteView => ({ device: { state: 'trusted', code: null, trust: setup?.offered ?? 'approvals' }, setup, control: null, freshSignIn: true, names: {} })

describe('why phones cannot reach this computer', () => {
  it("says the setup's reason instead of the network's", () => {
    expect(linkLine({ state: 'error', reason: 'network' }, "confirm this computer's approver by its code").text).toBe("Can't be reached: confirm this computer's approver by its code")
    expect(linkLine({ state: 'error', reason: 'network' }).text).toBe("Can't be reached: Nexus can't be reached")
    // The engine's own reason stands.
    expect(linkLine({ state: 'error', reason: 'revoked' }, 'anything').text).toBe("Can't be reached: this computer is not a trusted device")
  })
  it('asks for the approver under approvals, and for the opt-in where Gateway offers its trust', () => {
    expect(stepOf(view({ offered: 'approvals', followed: 'approvals', approver: { state: 'unconfirmed', ...approver } }))).toEqual({ kind: 'confirm', approver })
    expect(stepOf(view({ offered: 'gateway', followed: 'approvals', approver: { state: 'unconfirmed', ...approver } }))).toEqual({ kind: 'opt-in' })
    expect(stepOf(view({ offered: 'gateway', followed: 'gateway', approver: { state: 'unconfirmed', ...approver } }))).toBeNull()
    expect(stepOf(view({ offered: 'approvals', followed: 'approvals', approver: { state: 'root' } }))).toBeNull()
    expect(stepOf(view(null))).toBeNull()
  })
})
