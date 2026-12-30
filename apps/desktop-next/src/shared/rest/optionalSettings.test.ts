import { expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import catalog from './catalog/calls'
import profile from './profile/calls'
import review from './repoReview'

const reads = {
  profile: (rest: Rest) => profile['profile.read']!(undefined, rest),
  installed: (rest: Rest) => catalog['catalog.installed']!(undefined, rest),
  review: (rest: Rest) => review['repoReview.status']!({ repo: 'org/project' }, rest),
}
for (const [name, read] of Object.entries(reads)) {
  it(`shows a missing ${name} endpoint as unavailable but lets the person retry a failed read`, async () => {
    const failing = (error: Error) => ({ get: () => Promise.reject(error) }) as unknown as Rest
    expect(await read(failing(new GatewayError('Not found', 404, null, null)))).toBeNull()
    for (const error of [new GatewayError('Try later', 503, null, null), new Error('Offline')]) {
      await expect(read(failing(error))).rejects.toBe(error)
    }
  })
}

it('does not mistake an invalid profile for a missing endpoint', async () => {
  await expect(reads.profile({ get: async () => ({}) } as unknown as Rest)).rejects.toThrow('Refresh to check your profile.')
})
