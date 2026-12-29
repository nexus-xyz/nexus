import type { BoatCloud, CloudScope, DaytonaCloud, DaytonaConnect } from '@shared/rest/ownClouds'

// What the rows of "Your own cloud" say. Each cloud bills its holder itself, so each row says who pays.

/** The query key of one cloud in one scope. The settings search reads the same keys. */
export const ownCloudKey = (scope: CloudScope, cloud: 'boat' | 'daytona') => ['ownClouds', scope, cloud]

/** Under each section: who the account is for, and which one comes first. */
export const SCOPE_FOOT: Record<CloudScope, string> = {
  org: 'For everyone in the organization. A person’s own account comes first for them.',
  me: 'Only for you, and it comes before your organization’s. Your organization decides whether machines can run on your own cloud.',
}

export const BOAT_PAYS = 'Cloud sessions run on your boat.dev account. boat bills you.'
export const DAYTONA_PAYS = 'Cloud sessions run on your Daytona account. Daytona bills you.'

/** How a row stands: still read, failed to read, hidden (null), or the cloud's answer. */
export interface Read<T> {
  data?: T | null
  failed: boolean
}

/** A row shows when its cloud answered, or when the read failed and the person can try again. */
export const rowShows = <T>(read: Read<T>) => read.failed || (read.data !== undefined && read.data !== null)

/** The section shows when one of its rows does. */
export const sectionShows = (...reads: Read<unknown>[]) => reads.some(rowShows)

/** The line under boat.dev's name, after who pays. */
export function boatAccount(boat: BoatCloud): string {
  const { connection } = boat
  if (!connection) return ''
return boat.broken ? `boat.dev no longer accepts the connection to ${connection.orgName}. Reconnect it.` : `Connected to ${connection.orgName}.`
}

/** The line under Daytona's name, after who pays. */
export function daytonaAccount(daytona: DaytonaCloud): string {
  if (!daytona.connected) return ''
  const line = [daytona.image && `image ${daytona.image}`, daytona.region && `region ${daytona.region}`].filter(Boolean).join(', ')
  return line ? `Connected, ${line}.` : 'Connected.'
}

/** Gateway's limits on each field (ConnectDaytonaCloud). */
const LIMITS = { apiKey: 4096, image: 256, region: 128 }

/** What stops the Daytona form from being sent, or '' when it can go. */
export function daytonaProblem({ apiKey, image, region = '' }: DaytonaConnect): string {
  if (!apiKey.trim()) return 'Enter the API key of your Daytona project.'
  if (!image.trim()) return 'Enter the name of the Nexus image in your Daytona project.'
  if (apiKey.trim().length > LIMITS.apiKey) return 'That API key is too long.'
  if (image.trim().length > LIMITS.image) return `The image name can have up to ${LIMITS.image} characters.`
  if (region.trim().length > LIMITS.region) return `The region can have up to ${LIMITS.region} characters.`
  return ''
}
