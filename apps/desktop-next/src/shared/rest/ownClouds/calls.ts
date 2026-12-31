import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import type { BoatCloud, CloudScope, DaytonaCloud } from '../ownClouds'
import { obj, str } from '../read'

const boatAt = (scope: CloudScope) => (scope === 'me' ? '/v1/me/cloud/boat' : '/v1/cloud/boat')
const daytonaAt = (scope: CloudScope) => (scope === 'me' ? '/v1/me/cloud/daytona' : '/v1/cloud/daytona')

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

export const readDaytona = (answer: Record<string, unknown>): DaytonaCloud => ({
  connected: answer.connected === true,
  image: str(answer.image),
  region: str(answer.region),
  imageStatus: str(answer.imageStatus),
  imageError: str(answer.imageError),
})

export const machinesLeft = (scope: CloudScope) =>
  scope === 'me' ? 'You still have machines on Daytona. Delete them first, then disconnect.' : 'Your organization still has machines on Daytona. Delete them first, then disconnect.'

export default defineRest<'ownClouds'>({
  'ownClouds.boat': ({ scope }, rest) => shown(rest.get(boatAt(scope)), readBoat),
  'ownClouds.connectBoat': async ({ scope }, rest) => {
    const url = str(obj(await rest.post(`${boatAt(scope)}/connect`, {})).authorizeUrl)
    if (!url) throw new Error('Nexus sent no address to approve it at.')
    return { url }
  },
  'ownClouds.disconnectBoat': async ({ scope }, rest) => void (await rest.delete(boatAt(scope))),
  'ownClouds.daytona': ({ scope }, rest) => shown(rest.get(daytonaAt(scope)), readDaytona),
  'ownClouds.connectDaytona': async ({ scope, apiKey, image, region }, rest) =>
    readDaytona(obj(await rest.put(daytonaAt(scope), { apiKey: apiKey.trim(), ...(image?.trim() && { image: image.trim() }), ...(region?.trim() && { region: region.trim() }) }))),
  'ownClouds.disconnectDaytona': async ({ scope }, rest) => {
    try {
      await rest.delete(daytonaAt(scope))
    } catch (error) {
      if (error instanceof GatewayError && error.code === 'daytona_machines_exist') throw new Error(machinesLeft(scope), { cause: error })
      throw error
    }
  },
})
