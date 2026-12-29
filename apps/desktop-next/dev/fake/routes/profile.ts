import { createHash } from 'node:crypto'
import { faces } from '../faces'
import { part, type Routes } from '../routes'
import type { World } from '../world'

const ME = 'u_sam'
const settings = (world: World) => part(world, 'profile', () => ({ public: false, shown: false, title: '', showActivity: true, links: [] as unknown[] }))
const answer = (world: World) => {
  const mine = faces(world).of[ME]
  return { ...settings(world), ...(mine && { photoUrl: `https://api.fake/v1/profile-photos/${mine}` }) }
}

export default {
  'GET /v1/profile': ({ world }) => answer(world),
  'PATCH /v1/profile': ({ world, body }) => {
    const { photoUrl, ...rest } = body as Record<string, unknown>
    if (photoUrl === null) delete faces(world).of[ME]
    Object.assign(settings(world), rest)
    return answer(world)
  },
  'POST /v1/profile/photo': ({ world, body }) => {
    const name = createHash('sha256').update(body as Buffer).digest('hex').slice(0, 32)
    faces(world).files[name] = body as Buffer
    faces(world).of[ME] = name
    return answer(world)
  },
} satisfies Routes
