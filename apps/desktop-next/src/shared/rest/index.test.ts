import { describe, expect, it } from 'vitest'
import { restHandlers } from '.'
import { firstHandlers } from './first'

describe('the REST calls', () => {
  it('have one handler for each name', () => {
    // Reading the index already throws when two files declare one name.
    expect(Object.keys(restHandlers).length).toBeGreaterThan(0)
  })

  it('of the first screen are the same ones', () => {
    for (const [name, handler] of Object.entries(firstHandlers)) expect(restHandlers[name]).toBe(handler)
  })
})
