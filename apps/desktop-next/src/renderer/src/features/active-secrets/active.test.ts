import { describe, expect, it } from 'vitest'
import { heldFrom, serviceIn, stillHeld, timeLeft } from './active'

describe('a secret that an agent holds', () => {
  it('counts its time in whole minutes until the last one', () => {
    expect([60_001, 60_000, 58_400, 1, 0].map(timeLeft)).toEqual(['2 min left', '1 min left', '59s left', '1s left', '1s left'])
  })

  it('leaves the list when its time is over, unless its file could not be removed', () => {
    const held = heldFrom([1, 5_000, 1].map((ms, at) => ({ id: String(at), thread: 't', name: 'K', ms, failed: at === 2 })), 1_000)
    expect(stillHeld(held, 2_000).map((one) => one.id)).toEqual(['1', '2'])
  })

  it('shows the logo of the service that its name speaks of', () => {
    const known = (id: string) => ['github', 'googledrive', 'google', 'x'].includes(id)
    expect(['GITHUB_TOKEN', 'google-drive key', 'DATABASE_URL', 'X_KEY'].map((name) => serviceIn(name, known))).toEqual(['github', 'googledrive', undefined, undefined])
  })
})
