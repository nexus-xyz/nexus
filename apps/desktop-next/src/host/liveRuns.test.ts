import { expect, it } from 'vitest'
import { runsByOrg } from './liveRuns'

it("keeps this server's organizations, by the organization the engine knows, and nothing else", () => {
  const liveRuns = { 'https://api.nexus.inc|bakery': 1, 'https://api.nexus.inc/|org_library': 2, 'https://other.example|bakery': 4, 'https://api.nexus.inc|idle': 0, broken: 3 }
  expect(runsByOrg(liveRuns, 'https://api.nexus.inc')).toEqual({ bakery: 1, org_library: 2 })
})

it('is empty for an engine that says nothing, or nothing it can read', () => {
  expect([undefined, null, 'x', { 'https://api.nexus.inc|bakery': '1' }].map((said) => runsByOrg(said, 'https://api.nexus.inc'))).toEqual([{}, {}, {}, {}])
})
