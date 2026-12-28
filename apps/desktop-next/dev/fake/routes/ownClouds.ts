import { Refused, type Routes } from '../routes'
import type { World } from '../world'

// The organization's own clouds (`/v1/cloud/boat`, `/v1/cloud/daytona`). A world offers them with
// `rest: { ownClouds: { boat: {}, daytona: {} } }`. A cloud that it leaves out answers 404, as an older Gateway does.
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

const of = <K extends keyof Part>(world: World, cloud: K): NonNullable<Part[K]> => {
  const one = (world.rest?.ownClouds as Part | undefined)?.[cloud]
  if (!one) throw new Refused(404, 'not_found', 'no such route')
  return one as NonNullable<Part[K]>
}
const boatView = (boat: Boat) => ({ configured: true, connection: boat.connection ? { ...boat.connection, scopes: ['sandboxes'], connectedBy: 'usr_ana', connectedAt: '2026-12-20T09:00:00Z' } : null, broken: !!boat.connection && !!boat.broken })
const daytonaView = (daytona: Daytona) => ({ configured: true, connected: !!daytona.connected, image: daytona.image ?? null, region: daytona.region ?? null })

export default {
  'GET /v1/cloud/boat': ({ world }) => boatView(of(world, 'boat')),
  // This made-up boat.dev approves at once: the next read is connected.
  'POST /v1/cloud/boat/connect': ({ world }) => {
    const boat = of(world, 'boat')
    Object.assign(boat, { connection: { boatOrgId: 'org_boat_acme', boatOrgName: 'Acme' }, broken: false })
    return { connectId: 'bc_1', authorizeUrl: 'https://boat.example/authorize?connect=bc_1', expiresAt: new Date(Date.now() + 10 * 60_000).toISOString() }
  },
  'DELETE /v1/cloud/boat': ({ world }) => void (of(world, 'boat').connection = null),
  'GET /v1/cloud/daytona': ({ world }) => daytonaView(of(world, 'daytona')),
  'PUT /v1/cloud/daytona': ({ world, body }) => {
    const daytona = of(world, 'daytona')
    const { apiKey, image, region } = (body ?? {}) as { apiKey?: string; image?: string; region?: string | null }
    if (!apiKey?.trim() || !image?.trim()) throw new Refused(400, 'invalid_request', 'apiKey and image are required')
    Object.assign(daytona, { connected: true, image, region: region ?? null })
    return daytonaView(daytona)
  },
  'DELETE /v1/cloud/daytona': ({ world }) => {
    const daytona = of(world, 'daytona')
    if (daytona.machines) throw new Refused(409, 'daytona_machines_exist', "Delete the organization's Daytona machines before disconnecting")
    daytona.connected = false
    return { disconnected: true }
  },
} satisfies Routes
