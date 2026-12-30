import { START } from '../data'
import { part, Refused, type Routes } from '../routes'
import type { World } from '../world'
import { here, orgs } from './account'

// Hosted apps, with Gateway's own rules: off is a 404, and a member sets no cap above $10.

const at = (hours: number) => new Date(START - hours * 3_600_000).toISOString()
export const hosted = (id: string, name: string, more: object = {}) => ({ id, name, url: `https://${name}.example`, state: 'READY' as string | null, deployedAt: at(30), costToDate: '14.2', cost30d: '6.41', costUpdatedAt: at(9), billingError: null, monthlyCapUsd: '10', monthSpendUsd: '3.18', pauseAt: null, pausedReason: null as string | null, ...more })
type App = ReturnType<typeof hosted>
const apps = (world: World) => part(world, 'apps', (): App[] => [])
const one = (world: World, id?: string) => {
  const found = apps(world).find((app) => app.id === id)
  if (!found) throw new Refused(404, 'not_found', 'No such app.')
  return found
}

export default {
  'GET /v1/apps': ({ world }) => {
    if (!world.rest?.apps) throw new Refused(404, 'apps_off', 'Nexus Apps is off on this server')
    return { apps: apps(world) }
  },
  'GET /v1/apps/:id': ({ world, params }) => one(world, params.id),
  'PUT /v1/apps/:id/cap': ({ world, params, body }) => {
    const { monthlyCapUsd } = body as { monthlyCapUsd: string }
    const member = orgs(world).find(({ id }) => id === here(world).id)?.role === 'member'
    if (member && Number(monthlyCapUsd) > 10) throw new Refused(403, 'role_required', 'Your role cannot do this.')
    return Object.assign(one(world, params.id), { monthlyCapUsd, pausedReason: null, pauseAt: null })
  },
  'DELETE /v1/apps/:id': ({ world, params }) => {
    const all = apps(world)
    all.splice(all.indexOf(one(world, params.id)), 1)
    return { id: params.id, deleted: true }
  },
  'POST /v1/apps/:id/claim': ({ world, params }) => ({ id: one(world, params.id).id, claimUrl: 'https://vercel.com/claim-deployment?code=fake', expiresAt: at(-24) }),
} satisfies Routes
