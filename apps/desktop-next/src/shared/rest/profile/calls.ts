import { newIdempotencyKey } from '../../nexus-kit/idempotency-key'
import { defineRest } from '../api'
import { list, nullIfMissing, obj, str } from '../read'

function profile(value: unknown) {
  const item = obj(value)
  if (typeof item.public !== 'boolean' || typeof item.shown !== 'boolean' || !Array.isArray(item.links)) throw new Error('Refresh to check your profile.')
  return {
    public: item.public, shown: item.shown, title: str(item.title), photoUrl: str(item.photoUrl),
    showActivity: item.showActivity !== false,
    links: list(item.links).map((link) => ({ label: str(link.label), url: str(link.url) })),
  }
}

export default defineRest<'profile'>({
  'profile.read': (_, rest) => rest.get('/v1/profile').then(profile).catch(nullIfMissing),
  'profile.update': async (change, rest) => profile(await rest.patch('/v1/profile', change)),
  'profile.handle': async (body, rest) => { await rest.put('/v1/people/me/handle', body) },
  'profile.photo': async ({ data }, rest) => {
    const path = '/v1/profile/photo'
    const body = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
    if (body.length > 1024 * 1024) throw new Error('Choose a smaller photo.')
    const response = await fetch(`${rest.base}${path}`, {
      method: 'POST', headers: { ...rest.headers('POST', path), 'content-type': 'image/jpeg', 'idempotency-key': newIdempotencyKey() },
      body, redirect: 'error', signal: AbortSignal.timeout(30_000),
    })
    if (!response.ok) throw new Error("Couldn't upload the photo. Try again later.")
    return profile(await response.json())
  },
})
