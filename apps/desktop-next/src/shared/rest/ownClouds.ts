import { GatewayError } from '../gateway'
import { defineRest } from './api'
import { obj, str } from './read'

// The clouds of its own that an organization can run its cloud sessions on: boat.dev and Daytona. Each one bills the
// organization itself. Only those who may change the organization's settings reach these calls.

export interface BoatCloud {
  /** Null: not connected. */
  connection: { orgName: string } | null
  /** Connected, but boat.dev no longer takes the connection. */
  broken: boolean
}

export interface DaytonaCloud {
  connected: boolean
  image: string
  region: string
}

export interface DaytonaConnect {
  apiKey: string
  image: string
  region?: string
}

declare module './api' {
  interface RestApi {
    /** Null: this Gateway has no boat.dev, or the person may not see it. */
    'ownClouds.boat': { params: void; result: BoatCloud | null }
    /** The address at boat.dev where the person approves the connection. */
    'ownClouds.connectBoat': { params: void; result: { url: string } }
    'ownClouds.disconnectBoat': { params: void; result: void }
    /** Null: this Gateway has no Daytona, or the person may not see it. */
    'ownClouds.daytona': { params: void; result: DaytonaCloud | null }
    'ownClouds.connectDaytona': { params: DaytonaConnect; result: DaytonaCloud }
    'ownClouds.disconnectDaytona': { params: void; result: void }
  }
}

const BOAT = '/v1/cloud/boat'
const DAYTONA = '/v1/cloud/daytona'

/** Nothing to show: no right to it, an older Gateway, or a Gateway where this cloud is not set up. */
const hidden = (error: unknown) => error instanceof GatewayError && ([403, 404, 405].includes(error.status) || (error.status === 503 && error.code === 'not_configured'))

/** What `read` gives, or null when Gateway has nothing to show. */
async function shown<T>(read: Promise<unknown>, of: (answer: Record<string, unknown>) => T): Promise<T | null> {
  try {
    const answer = obj(await read)
    return answer.configured === true ? of(answer) : null
  } catch (error) {
    if (hidden(error)) return null
    throw error
  }
}

export function readBoat(answer: Record<string, unknown>): BoatCloud {
  const at = answer.connection === null || answer.connection === undefined ? null : obj(answer.connection)
  const connection = at && { orgName: str(at.boatOrgName).trim() || str(at.boatOrgId) || 'your boat.dev organization' }
  return { connection, broken: !!connection && answer.broken === true }
}

export const readDaytona = (answer: Record<string, unknown>): DaytonaCloud => ({ connected: answer.connected === true, image: str(answer.image), region: str(answer.region) })

export const MACHINES_LEFT = 'Your organization still has machines on Daytona. Delete them first, then disconnect.'

export default defineRest<'ownClouds'>({
  'ownClouds.boat': (_p, rest) => shown(rest.get(BOAT), readBoat),
  'ownClouds.connectBoat': async (_p, rest) => {
    const url = str(obj(await rest.post(`${BOAT}/connect`, {})).authorizeUrl)
    if (!url) throw new Error('Nexus sent no address to approve it at.')
    return { url }
  },
  'ownClouds.disconnectBoat': async (_p, rest) => void (await rest.delete(BOAT)),
  'ownClouds.daytona': (_p, rest) => shown(rest.get(DAYTONA), readDaytona),
  'ownClouds.connectDaytona': async ({ apiKey, image, region }, rest) => readDaytona(obj(await rest.put(DAYTONA, { apiKey: apiKey.trim(), image: image.trim(), ...(region?.trim() && { region: region.trim() }) }))),
  'ownClouds.disconnectDaytona': async (_p, rest) => {
    try {
      await rest.delete(DAYTONA)
    } catch (error) {
      if (error instanceof GatewayError && error.code === 'daytona_machines_exist') throw new Error(MACHINES_LEFT, { cause: error })
      throw error
    }
  },
})
