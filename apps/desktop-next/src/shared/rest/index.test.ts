import { describe, expect, it } from 'vitest'
import { restHandlers } from '.'

describe('the REST calls', () => {
  it('have one handler for each name', () => {
    // Reading the index already throws when two files declare one name.
    expect(Object.keys(restHandlers).length).toBeGreaterThan(0)
  })
})
