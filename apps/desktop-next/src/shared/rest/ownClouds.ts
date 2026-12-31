import { defineLater } from './api'

// The clouds of its own that cloud sessions can run on: boat.dev and Daytona. Each one bills its holder itself.
// `org`: the organization's account, for those who may change its settings. `me`: the person's own account.

export type CloudScope = 'org' | 'me'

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
  /** Daytona's state of the image (`queued`, `pending`, `building`, `ready`, `failed`, `missing`); empty when unknown. */
  imageStatus: string
  imageError: string
}

export interface DaytonaConnect {
  apiKey: string
  /** Empty: Gateway imports Nexus's own image into the Daytona project. */
  image?: string
  region?: string
}

declare module './api' {
  interface RestApi {
    /** Null: this Gateway has no boat.dev for this scope, or the person may not see it. */
    'ownClouds.boat': { params: { scope: CloudScope }; result: BoatCloud | null }
    /** The address at boat.dev where the person approves the connection. */
    'ownClouds.connectBoat': { params: { scope: CloudScope }; result: { url: string } }
    'ownClouds.disconnectBoat': { params: { scope: CloudScope }; result: void }
    /** Null: this Gateway has no Daytona for this scope, or the person may not see it. */
    'ownClouds.daytona': { params: { scope: CloudScope }; result: DaytonaCloud | null }
    'ownClouds.connectDaytona': { params: DaytonaConnect & { scope: CloudScope }; result: DaytonaCloud }
    'ownClouds.disconnectDaytona': { params: { scope: CloudScope }; result: void }
  }
}

export default defineLater<'ownClouds'>(
  { 'ownClouds.boat': true, 'ownClouds.connectBoat': true, 'ownClouds.disconnectBoat': true, 'ownClouds.daytona': true, 'ownClouds.connectDaytona': true, 'ownClouds.disconnectDaytona': true },
  // Only the Cloud machines pages need these.
  async () => (await import('./ownClouds/calls')).default,
)
