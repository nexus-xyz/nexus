import { Refused, type Routes } from '../routes'
import type { World } from '../world'

// The own clouds: the organization's (`/v1/cloud/boat`, `/v1/cloud/daytona`) and the person's (`/v1/me/cloud/...`).
// A world offers them with `rest: { ownClouds: { boat: {}, daytona: {}, me: { boat: {}, daytona: {} } } }`. A cloud
// that it leaves out answers 404, as an older Gateway does.
// `machines`: Daytona machines that are still there, so a disconnect is refused.

interface Boat {
  connection?: { boatOrgId: string; boatOrgName: string } | null
  broken?: boolean
}
interface Daytona {
  connected?: boolean
  image?: string | null
  region?: string | null
  machines?: number
}
type Part = { boat?: Boat; daytona?: Daytona }
type Scope = 'org' | 'me'

const of = <K extends keyof Part>(world: World, cloud: K, scope: Scope): NonNullable<Part[K]> => {
  const all = world.rest?.ownClouds as (Part & { me?: Part }) | undefined
  const one = (scope === 'me' ? all?.me : all)?.[cloud]
  if (!one) throw new Refused(404, 'not_found', 'no such route')
  return one as NonNullable<Part[K]>
}
const boatView = (boat: Boat) => ({ configured: true, connection: boat.connection ? { ...boat.connection, scopes: ['sandboxes'], connectedBy: 'usr_ana', connectedAt: '2026-12-20T09:00:00Z' } : null, broken: !!boat.connection && !!boat.broken })
const daytonaView = (daytona: Daytona) => ({
  configured: true,
  connected: !!daytona.connected,
  image: daytona.image ?? null,
  region: daytona.region ?? null,
  imageStatus: daytona.connected ? 'ready' : null,
  imageError: null,
})

const routes = (at: string, scope: Scope): Routes => ({
  [`GET ${at}/boat`]: ({ world }) => boatView(of(world, 'boat', scope)),
  // This made-up boat.dev approves at once: the next read is connected.
  [`POST ${at}/boat/connect`]: ({ world }) => {
    const boat = of(world, 'boat', scope)
    Object.assign(boat, { connection: { boatOrgId: 'org_boat_acme', boatOrgName: scope === 'me' ? 'Ana' : 'Acme' }, broken: false })
    return { connectId: 'bc_1', authorizeUrl: 'https://boat.example/authorize?connect=bc_1', expiresAt: new Date(Date.now() + 10 * 60_000).toISOString() }
  },
  [`DELETE ${at}/boat`]: ({ world }) => void (of(world, 'boat', scope).connection = null),
  [`GET ${at}/daytona`]: ({ world }) => daytonaView(of(world, 'daytona', scope)),
  [`PUT ${at}/daytona`]: ({ world, body }) => {
    const daytona = of(world, 'daytona', scope)
    const { apiKey, image, region } = (body ?? {}) as { apiKey?: string; image?: string; region?: string | null }
    if (!apiKey?.trim()) throw new Refused(400, 'invalid_request', 'apiKey is required')
    // Without an image, Gateway imports Nexus's public image under a name made from its tag.
    Object.assign(daytona, { connected: true, image: image?.trim() || 'nexus-daytona-0-15-4-fake', region: region ?? null })
    return daytonaView(daytona)
  },
  [`DELETE ${at}/daytona`]: ({ world }) => {
    const daytona = of(world, 'daytona', scope)
    if (daytona.machines) throw new Refused(409, 'daytona_machines_exist', 'Delete the Daytona machines before disconnecting')
    daytona.connected = false
    return { disconnected: true }
  },
})

export default { ...routes('/v1/cloud', 'org'), ...routes('/v1/me/cloud', 'me') } satisfies Routes
